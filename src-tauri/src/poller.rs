use chrono::Utc;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use usage_core::aggregate::aggregate;
use usage_core::book::{reconcile, Book};
use usage_core::config::save_json;
use usage_core::credentials::{choose_token, plan_of};
use usage_core::daily::prune_days;
use usage_core::locale::resolve_language;
use usage_core::monthly::month_key;
use usage_core::notify::{due_alerts, mark_notified};
use usage_core::quota::{QuotaIssue, QuotaSource, QuotaWindow};
use usage_core::statusline::{read_store, windows_from_store};
use usage_core::record::UsageRecord;
use usage_core::scan::LogScanner;
use usage_core::scan_cache::{capture, save_cache};
use usage_core::snapshot::{LogSource, SourceKind, SourceStatus};
use usage_core::store::RecordStore;
use usage_core::stats::{compute_stats, needs_recompute, with_titles, StatsInputs};
use usage_core::winfmt::{seen_distros, stopped_distros, wsl_distro_of};

use crate::paths::{statusline_path, windows_claude_dir, wsl_claude_dirs};
use crate::quota_client;
use crate::state::{local_offset, read_book, AppState, ScanState, ViewState};
use crate::{i18n, tray, wsl};

const QUOTA_MIN_GAP_SECS: i64 = 60;
/// ログイン情報を使わないとき、statusline の保存ファイル（小さなローカルファイル）を読み直す間隔
const STATUSLINE_READ_SECS: u64 = 30;
/// 429 を受けた後、枠の取得を控える時間
const QUOTA_BACKOFF_MINUTES: i64 = 15;
/// 走査の結果を保存する間隔の下限。終了時にも保存する
const CACHE_SAVE_EVERY: Duration = Duration::from_secs(300);
/// 動いているディストリの確認結果を使い回す時間（wsl.exe の打ち切りと同じ長さ）
const WSL_REUSE: Duration = Duration::from_secs(5);
/// 保存に残す応答の日数。画面が使うのは最長365日と月ごとの記録（monthly.json、daily.json）。
/// Claude Code の cleanupPeriodDays を長くしてログを1年残している人の分も保てるよう、少し余裕を持たせる
const CACHE_KEEP_DAYS: i64 = 400;

/// ログと枠を、それぞれ設定の間隔で読み直す。間隔は毎回設定から読むので、変えるとその次から効く
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut next_log = Instant::now();
        let mut next_quota = Instant::now();
        loop {
            let (log_every, quota_every, use_token) = {
                let st = app.state::<AppState>();
                let v = st.view.lock().expect("view lock");
                let quota_secs = if v.config.use_login_token { v.config.quota_interval_secs } else { STATUSLINE_READ_SECS };
                (Duration::from_secs(v.config.log_interval_secs), Duration::from_secs(quota_secs), v.config.use_login_token)
            };
            if Instant::now() >= next_quota {
                // 枠を先に取って出す。ログの読み込みは、起動直後だと WSL 越しに全件を読むので時間がかかる。
                // 枠の認証情報に WSL 側も含めるよう、WSL が動いているかを先に確かめておく
                if use_token {
                    detect_wsl(&app).await;
                }
                quota(&app, true).await;
                publish(&app);
                next_quota = Instant::now() + quota_every;
            }
            if Instant::now() >= next_log {
                scan(&app).await;
                publish(&app);
                next_log = Instant::now() + log_every;
            }
            // 設定で間隔を短くしたときにも早めに気付けるよう、待つのは長くても15秒ずつにする
            let wake = next_log.min(next_quota).min(Instant::now() + Duration::from_secs(15));
            tokio::time::sleep_until(wake).await;
        }
    });
}

/// 動いているディストリ。直前（5秒以内）に wsl.exe で確かめた結果があればそれを使い、枠の取得と走査が
/// 続けて呼ばれても wsl.exe を何度も起動しない。5秒を超えて古い結果は使わない（止まった WSL へアクセスすると起動してしまう）。
/// wsl.exe を呼ぶのでブロッキングの文脈で呼ぶ
fn running_distros_recent(st: &AppState) -> Vec<String> {
    {
        let v = st.view.lock().expect("view lock");
        if v.wsl_checked_at.is_some_and(|t| t.elapsed() < WSL_REUSE) {
            return v.wsl_running.clone();
        }
    }
    let running = wsl::running_distros();
    let mut v = st.view.lock().expect("view lock");
    v.wsl_running = running.clone();
    v.wsl_checked_at = Some(std::time::Instant::now());
    running
}

/// 枠の認証情報を読む欄。WSL 側は、読む直前（5秒以内）に wsl.exe で動いているかを確かめた結果で含める。wsl.exe を呼ぶのでブロッキングの文脈で呼ぶ
fn claude_dirs_blocking(st: &AppState) -> Vec<PathBuf> {
    let known = st.view.lock().expect("view lock").wsl_distros.clone();
    let running = running_distros_recent(st);
    let mut dirs: Vec<PathBuf> = windows_claude_dir().into_iter().collect();
    for d in known.iter().filter(|d| running.iter().any(|r| r.eq_ignore_ascii_case(d))) {
        dirs.extend(wsl_claude_dirs(d));
    }
    dirs
}

fn monthly_slot(v: &mut ViewState) -> &mut Option<Book> {
    &mut v.monthly_saved
}

fn daily_slot(v: &mut ViewState) -> &mut Option<Book> {
    &mut v.daily_saved
}

fn save_scan_cache(path: &Path, scanner: &LogScanner, store: &RecordStore, now: chrono::DateTime<Utc>) {
    let keep_after = now - chrono::Duration::days(CACHE_KEEP_DAYS);
    let _ = save_cache(path, &capture(scanner, store, keep_after));
}

/// 終了の直前に呼ぶ。前回の保存より後に読んだ分があれば保存する。
/// 走査の最中（ロックが取れない）なら待たずに諦める。保存しなかった分は次の起動で読み直すだけで済む
pub fn save_scan_cache_on_exit(app: &AppHandle) {
    let st = app.state::<AppState>();
    let Ok(s) = st.scan.try_lock() else { return };
    if s.cache_dirty {
        save_scan_cache(&st.scan_cache_path, &s.scanner, &s.store, Utc::now());
    }
}

/// Windows 側の場所の見せ方。ユーザーのフォルダの下なら %USERPROFILE% に置き換える（画面写真に名前が写らないように）
fn windows_display(d: &Path) -> String {
    let full = d.display().to_string();
    match std::env::var("USERPROFILE") {
        Ok(home) if !home.is_empty() && full.starts_with(&home) => format!("%USERPROFILE%{}", &full[home.len()..]),
        _ => full,
    }
}

/// WSL 側の場所の見せ方。\\wsl.localhost\Ubuntu\home\<名前>\.claude を「Ubuntu: ~/.claude」の形にする
fn wsl_display(d: &Path) -> String {
    let full = d.display().to_string();
    let rest = full.trim_start_matches(r"\\wsl.localhost\");
    let mut parts = rest.split('\\');
    let distro = parts.next().unwrap_or_default();
    let tail: Vec<&str> = parts.collect();
    let unix = match tail.as_slice() {
        ["home", _, rest @ ..] => format!("~/{}", rest.join("/")),
        other => format!("/{}", other.join("/")),
    };
    format!("{distro}: {unix}")
}

/// 設定画面に出す、ログを読んでいる場所の一覧。場所は .claude のフォルダで示す（extraLogRoots は書かれたまま）。
/// 止まっているディストリは名前で1行ずつ、止まっているディストリの中を指す追加の場所はそのまま停止中として出す
fn log_sources(
    win: Option<&Path>,
    wsl: &[PathBuf],
    extra: &[PathBuf],
    unreadable: &[PathBuf],
    stopped: &[String],
    extra_stopped: &[PathBuf],
) -> Vec<LogSource> {
    let status = |root: PathBuf| if unreadable.contains(&root) { SourceStatus::Missing } else { SourceStatus::Read };
    let mut out: Vec<LogSource> = win
        .map(|d| LogSource { kind: SourceKind::Windows, path: windows_display(d), status: status(d.join("projects")) })
        .into_iter()
        .collect();
    out.extend(wsl.iter().map(|d| LogSource { kind: SourceKind::Wsl, path: wsl_display(d), status: status(d.join("projects")) }));
    out.extend(stopped.iter().map(|d| LogSource { kind: SourceKind::Wsl, path: d.clone(), status: SourceStatus::Stopped }));
    out.extend(extra.iter().map(|d| LogSource {
        kind: SourceKind::Extra,
        path: d.display().to_string(),
        status: if extra_stopped.contains(d) { SourceStatus::Stopped } else { status(d.clone()) },
    }));
    out
}

/// 動いているディストリを調べて覚える。返すのは WSL が入っているか、読む対象のディストリ（設定の wslDistro があれば
/// それが動いているときだけ、なければ動いているものすべて）、動いているディストリのすべて。
/// wsl.exe を呼ぶので止まっている WSL は起動しない
fn detect_wsl_blocking(st: &AppState) -> (bool, Vec<String>, Vec<String>) {
    let configured = st.view.lock().expect("view lock").config.wsl_distro.clone();
    let installed = configured.is_some() || wsl::default_distro().is_some();
    let running = if installed { running_distros_recent(st) } else { Vec::new() };
    let distros: Vec<String> = match configured {
        Some(c) => running.iter().filter(|r| r.eq_ignore_ascii_case(&c)).cloned().collect(),
        None => running.clone(),
    };
    let mut v = st.view.lock().expect("view lock");
    v.wsl_installed = installed;
    v.wsl_distros = distros.clone();
    v.wsl_running = running.clone();
    (installed, distros, running)
}

async fn detect_wsl(app: &AppHandle) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        detect_wsl_blocking(&app.state::<AppState>());
    })
    .await;
}

pub async fn scan(app: &AppHandle) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let (extra, pricing, project_roots) = {
            let v = st.view.lock().expect("view lock");
            (v.config.extra_log_roots.clone(), v.config.pricing.clone(), v.config.project_roots.clone())
        };
        let (installed, distros, running) = detect_wsl_blocking(&st);
        let wsl_dirs: Vec<PathBuf> = distros.iter().flat_map(|d| wsl_claude_dirs(d)).collect();
        let win_dir = windows_claude_dir();
        let mut roots: Vec<PathBuf> = win_dir.iter().map(|d| d.join("projects")).collect();
        roots.extend(wsl_dirs.iter().map(|d| d.join("projects")));
        // WSL の中を指す追加の場所は、そのディストリが動いているときだけ読む（止まっていると起動してしまう）
        let (extra_read, extra_stopped): (Vec<PathBuf>, Vec<PathBuf>) = extra.iter().cloned().partition(|p| {
            wsl_distro_of(&p.to_string_lossy()).is_none_or(|d| running.iter().any(|r| r.eq_ignore_ascii_case(d)))
        });
        roots.extend(extra_read);
        let now = Utc::now();
        let tz = local_offset();
        let (agg, stats, months, days) = {
            // 走査ロックを保持したまま月ごと、日ごとの再突き合わせと保存まで行い、同時書き込みを防ぐ
            let mut s = st.scan.lock().expect("scan lock");
            let ScanState { store, scanner, cache_dirty, cache_saved_at, stats_cache } = &mut *s;
            let report = scanner.poll(&roots, store);
            let seen = seen_distros(scanner.paths().map(|p| p.to_string_lossy()));
            // 停止中の注記と同じく、WSL が入っていないときは出さない
            let stopped = if installed { stopped_distros(&seen, &running) } else { Vec::new() };
            let sources = log_sources(win_dir.as_deref(), &wsl_dirs, &extra, &report.unreadable_roots, &stopped, &extra_stopped);
            {
                let mut v = st.view.lock().expect("view lock");
                v.wsl_seen = seen;
                v.sources = sources;
            }
            *cache_dirty |= report.bytes_read > 0;
            // 初めての保存はすぐ、以後は間隔を空ける（ログは使っている間ずっと伸びるので毎回は書かない）
            if *cache_dirty && cache_saved_at.is_none_or(|t| t.elapsed() >= CACHE_SAVE_EVERY) {
                save_scan_cache(&st.scan_cache_path, scanner, store, now);
                *cache_dirty = false;
                *cache_saved_at = Some(std::time::Instant::now());
            }
            let recs: Vec<&UsageRecord> = store.iter().collect();
            let agg = aggregate(recs.iter().copied(), now, tz, &pricing);
            // 新しく読んだログがなく、日付と設定も前回と同じなら、重い統計は前回の結果を使い回す
            let inputs = StatsInputs::new(now, tz, &pricing, &project_roots);
            let stats = match stats_cache {
                Some((prev, cached)) if !needs_recompute(Some(prev), &inputs, report.bytes_read) => cached.clone(),
                _ => {
                    let fresh = with_titles(compute_stats(&recs, now, tz, &pricing, &project_roots), &store.titles());
                    *stats_cache = Some((inputs, fresh.clone()));
                    fresh
                }
            };
            let today = now.with_timezone(&tz).date_naive();
            let current = month_key(today);
            let months = update_book(
                &st,
                &st.monthly_path,
                monthly_slot,
                &stats.months,
                |b| b,
                // monthly.json が壊れていれば、今月の計算値だけを出す
                |computed| computed.iter().filter(|(k, _)| **k == current).map(|(k, e)| (k.clone(), e.clone())).collect(),
            );
            let days = update_book(
                &st,
                &st.daily_path,
                daily_slot,
                &stats.days,
                // 今日と過去365日だけを残す
                |b| prune_days(&b, today),
                // daily.json が壊れていれば、ログから計算できる日だけを出す
                |computed| prune_days(computed, today),
            );
            (agg, stats, months, days)
        };
        let mut v = st.view.lock().expect("view lock");
        v.aggregate = agg;
        v.stats = stats;
        v.months = months;
        v.days = days;
        v.scanned_at = Some(now);
    })
    .await;
}

/// 保存済みの集計とログからの計算値を突き合わせ、変わったときだけファイルに書く（monthly.json と daily.json で共用）。
/// slot は ViewState の中の保存済みの値。ファイルが壊れていれば上書きせず fallback の結果を返し、壊れたファイルは走査のたびに読み直す。
/// finish は突き合わせの後の後処理（日ごとなら古い日の削除）。
/// 呼び出し元が走査ロックを保持しているので、ここでのファイル読み書きは表示用ロックの外で行う
fn update_book(
    st: &AppState,
    path: &Path,
    slot: fn(&mut ViewState) -> &mut Option<Book>,
    computed: &Book,
    finish: impl Fn(Book) -> Book,
    fallback: impl Fn(&Book) -> Book,
) -> Book {
    let cached = {
        let mut v = st.view.lock().expect("view lock");
        slot(&mut *v).clone()
    };
    let saved = cached.or_else(|| read_book(path));
    let Some(saved) = saved else {
        let mut v = st.view.lock().expect("view lock");
        *slot(&mut *v) = None;
        return fallback(computed);
    };
    let merged = finish(reconcile(&saved, computed));
    let mut to_store = saved.clone();
    if merged != saved {
        // config.json の保存と同じ save_lock で直列化する。ビュー用ロックは保持しない
        let _guard = st.save_lock.lock().expect("save lock");
        if save_json(path, &merged).is_ok() {
            to_store = merged.clone();
        }
    }
    let mut v = st.view.lock().expect("view lock");
    *slot(&mut *v) = Some(to_store);
    merged
}

/// statusline が残した値。まだ届いていなければ None。値と、Claude Code から最後に届いた時刻
fn statusline_windows(now: chrono::DateTime<Utc>) -> Option<(Vec<QuotaWindow>, chrono::DateTime<Utc>)> {
    let store = read_store(&statusline_path())?;
    let windows = windows_from_store(&store, now);
    (!windows.is_empty()).then(|| (windows, store.received_at.unwrap_or(now)))
}

type QuotaResult = Result<(Vec<QuotaWindow>, QuotaSource, chrono::DateTime<Utc>), QuotaIssue>;

/// scheduled が false のとき（パネルを開いたとき）は、直前の試行から60秒以内なら呼ばない。
/// 429 を受けてから15分の間は、トークンでの取得はしない（statusline の値は読む）。
/// 設定でトークンを使う（既定）ときは、ログイン情報で使用量 API を呼び、失敗したら statusline の値を使う。
/// 使わない設定のときは、ログイン情報のファイルを開かず statusline の値だけを使う
pub async fn quota(app: &AppHandle, scheduled: bool) {
    let now = Utc::now();
    let st = app.state::<AppState>();
    let use_token = {
        let mut v = st.view.lock().expect("view lock");
        let use_token = v.config.use_login_token;
        if use_token && v.quota_backoff_until.is_some_and(|t| now < t) {
            return;
        }
        if use_token && !scheduled && v.quota_attempted_at.is_some_and(|t| (now - t).num_seconds() < QUOTA_MIN_GAP_SECS) {
            return;
        }
        v.quota_attempted_at = Some(now);
        use_token
    };
    let mut plan = None;
    let mut rate_limited = false;
    let result: QuotaResult = if use_token {
        // \\wsl.localhost の読み込みと wsl.exe の呼び出しは非同期の処理の外で行う
        let creds = {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                quota_client::load_credentials(&claude_dirs_blocking(&app.state::<AppState>()))
            })
            .await
            .unwrap_or_default()
        };
        // プランは期限切れの認証情報からも読む
        plan = plan_of(&creds);
        let chosen = choose_token(creds, now);
        let fetched = match &chosen {
            Ok(c) => quota_client::fetch(&c.access_token).await,
            Err(issue) => Err(*issue),
        };
        match fetched {
            Ok(windows) => Ok((windows, QuotaSource::Token, now)),
            Err(issue) => {
                rate_limited = issue == QuotaIssue::RateLimited;
                // トークンで取れないときの代わり。値があれば問題の表示は出さない
                statusline_windows(now).map(|(w, at)| (w, QuotaSource::Statusline, at)).ok_or(issue)
            }
        }
    } else {
        statusline_windows(now)
            .map(|(w, at)| (w, QuotaSource::Statusline, at))
            .ok_or(QuotaIssue::NoStatuslineData)
    };
    let (alerts, lang, notified) = {
        let mut v = st.view.lock().expect("view lock");
        if plan.is_some() {
            v.plan = plan;
        }
        v.quota_backoff_until = rate_limited.then(|| now + chrono::Duration::minutes(QUOTA_BACKOFF_MINUTES));
        match result {
            Ok((windows, source, at)) => {
                v.quota_windows = windows;
                v.quota_fetched_at = Some(at);
                v.quota_source = source;
                v.quota_issue = None;
            }
            Err(QuotaIssue::NoStatuslineData) => {
                // 前の取得元の古い値を残さない
                v.quota_windows = Vec::new();
                v.quota_fetched_at = None;
                v.quota_source = QuotaSource::None;
                v.quota_issue = Some(QuotaIssue::NoStatuslineData);
            }
            Err(issue) => v.quota_issue = Some(issue),
        }
        let lang = resolve_language(v.config.language, v.locale.as_deref());
        let (alerts, notified) = if v.quota_issue.is_some() {
            (Vec::new(), None)
        } else {
            let alerts = due_alerts(&v.quota_windows, &v.config.thresholds, &v.notified);
            v.notified = mark_notified(&v.notified, &alerts);
            (alerts, Some(v.notified.clone()))
        };
        (alerts, lang, notified)
    };
    // notified.json は表示用ロックを手放してから書く
    if let Some(n) = notified {
        let _guard = st.save_lock.lock().expect("save lock");
        let _ = save_json(&st.notified_path, &n);
    }
    for a in alerts {
        let _ = app
            .notification()
            .builder()
            .title(i18n::app_title(lang))
            .body(i18n::alert_body(lang, a.kind, a.used_percent))
            .show();
    }
}

pub fn publish(app: &AppHandle) {
    let snap = app.state::<AppState>().snapshot();
    tray::update(app, &snap);
    let _ = app.emit("snapshot", &snap);
}
