use chrono::{DateTime, Local, Offset, Utc};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use usage_core::aggregate::{aggregate, Aggregate};
use usage_core::book::{load_book, Book, BookLoad};
use usage_core::config::{load_config, save_json, Config, LoadOutcome};
use usage_core::locale::{resolve_currency, resolve_language, Lang};
use usage_core::notify::NotifiedState;
use usage_core::panel_rules::{PhysPos, PhysRect, PhysSize};
use usage_core::plan::PlanInfo;
use usage_core::quota::{QuotaIssue, QuotaSource, QuotaWindow};
use usage_core::scan::LogScanner;
use usage_core::scan_cache::load_cache;
use usage_core::snapshot::{build_snapshot, LogSource, Note, Snapshot, SnapshotInput};
use usage_core::stats::{Stats, StatsInputs};
use usage_core::store::RecordStore;
use usage_core::winfmt::stopped_distros;

use crate::paths::{app_data_dir, local_data_dir};

/// 走査中は長くロックするので、表示用の状態とは別のロックにする
pub struct ScanState {
    pub store: RecordStore,
    pub scanner: LogScanner,
    /// 前回の保存から新しく読んだ分があるか
    pub cache_dirty: bool,
    pub cache_saved_at: Option<Instant>,
    /// 前回計算した統計と、そのときの入力。新しく読んだログがなく入力も同じなら使い回す
    pub stats_cache: Option<(StatsInputs, Stats)>,
}

pub struct ViewState {
    pub config: Config,
    pub config_invalid: bool,
    pub aggregate: Aggregate,
    pub stats: Stats,
    /// 保存済みと突き合わせた後の月ごとの集計（表示に使う）
    pub months: Book,
    /// monthly.json の内容。壊れていれば None（上書きしない）
    pub monthly_saved: Option<Book>,
    /// 保存済みと突き合わせた後の日ごとの集計（稼働マスに使う）
    pub days: Book,
    /// daily.json の内容。壊れていれば None（上書きしない）
    pub daily_saved: Option<Book>,
    /// 起動時に読んだ OS のロケール名（"ja-JP" など）。読めなければ None
    pub locale: Option<String>,
    pub scanned_at: Option<DateTime<Utc>>,
    /// WSL が入っているか（既定のディストリがあるか、設定で指定されているか）
    pub wsl_installed: bool,
    /// Claude Code のログを読んだことのあるディストリ（走査の保存に残っている \\wsl.localhost\<名前>\ の名前）。
    /// このうち動いていないものがあるときだけ停止中の注記を出す（WSL で Claude Code を使っていない人には出さない）
    pub wsl_seen: Vec<String>,
    /// 直近に wsl.exe で確かめた、動いているディストリのすべて（設定の wslDistro では絞らない）
    pub wsl_running: Vec<String>,
    /// wsl_running を wsl.exe で確かめた時刻。続けて呼ばれる枠の取得と走査が、同じ結果を使い回すために見る
    pub wsl_checked_at: Option<std::time::Instant>,
    /// 直近の走査で読んだログの場所。設定画面に出す
    pub sources: Vec<LogSource>,
    /// 読む対象の、動いているディストリ。設定の wslDistro があればそれだけ、なければ動いているものすべて
    pub wsl_distros: Vec<String>,
    pub quota_windows: Vec<QuotaWindow>,
    pub quota_fetched_at: Option<DateTime<Utc>>,
    pub quota_attempted_at: Option<DateTime<Utc>>,
    /// 429 を受けたら、この時刻まで枠を取得しない
    pub quota_backoff_until: Option<DateTime<Utc>>,
    pub quota_issue: Option<QuotaIssue>,
    pub quota_source: QuotaSource,
    pub plan: Option<PlanInfo>,
    pub notified: NotifiedState,
    pub accent_color: Option<String>,
}

/// パネルの置き場所、トレイのクリックの判定、幅の変更に使う
#[derive(Default)]
pub struct WindowState {
    pub tray_rect: Option<PhysRect>,
    pub last_blur: Option<Instant>,
    /// 直近の高さ合わせで幅に足した、枠の目減りの分（論理 px）
    pub extra_width: f64,
    /// fit が直近に要求した物理サイズ。この大きさと一致する Resized は自分自身の set_size による
    /// ものとみなし、利用者のドラッグとは区別する（±1px のずれは許す）
    pub last_set_size: Option<PhysSize>,
    /// ひとつ前に fit が要求した物理サイズ。二段階のフィット（枠の目減り分を測ってからもう一度
    /// 合わせ直す）の間に前段の Resized が遅れて届いても自分自身の変更と分かるよう、直近2件を覚えておく
    pub last_set_size_prev: Option<PhysSize>,
    /// 自分で set_position した直近の位置。同じ位置の Moved は利用者のドラッグではないので保存しない
    /// （トレイの上への配置や作業領域への寄せを、利用者が選んだ位置と取り違えないため）
    pub last_move_target: Option<PhysPos>,
    /// 書き出しの保存ダイアログを開いている。その間はフォーカスが外れてもパネルを隠さない
    pub dialog_open: bool,
}

pub struct AppState {
    pub view: Mutex<ViewState>,
    pub scan: Mutex<ScanState>,
    pub window: Mutex<WindowState>,
    /// config.json、monthly.json、daily.json への書き込みを直列化する。デバウンスされた位置や幅の保存と
    /// メニュー操作の保存が入れ替わって古い内容を残すことを防ぐ
    pub save_lock: Mutex<()>,
    pub config_path: PathBuf,
    pub notified_path: PathBuf,
    pub monthly_path: PathBuf,
    pub daily_path: PathBuf,
    /// 走査の結果の保存先。次の起動で全件を読み直さずに済ませる
    pub scan_cache_path: PathBuf,
    /// config.json がなかった（初めての起動）。トレイに入っただけだと気付けないので、パネルを開いて知らせる
    pub first_run: bool,
}

pub fn local_offset() -> chrono::FixedOffset {
    Local::now().offset().fix()
}

/// monthly.json と daily.json を読む。ないときは空、壊れていれば None（上書きしない）
pub fn read_book(path: &Path) -> Option<Book> {
    match load_book(path) {
        BookLoad::Loaded(b) => Some(b),
        BookLoad::Missing => Some(Book::new()),
        BookLoad::Invalid => None,
    }
}

/// 走査の結果を読む。新しい置き場所（LocalAppData）になければ、以前の版が Roaming に置いたものを一度だけ読んで消す。
/// 2つ目の値が真なら古い置き場所から読んだので、最初の走査で新しい置き場所へ保存し直す
fn load_scan_cache(path: &Path, legacy: &Path) -> (Option<(LogScanner, RecordStore)>, bool) {
    if let Some(loaded) = load_cache(path) {
        return (Some(loaded), false);
    }
    if path == legacy || !legacy.exists() {
        return (None, false);
    }
    let loaded = load_cache(legacy);
    let _ = std::fs::remove_file(legacy);
    let migrated = loaded.is_some();
    (loaded, migrated)
}

impl AppState {
    pub fn load() -> Self {
        let dir = app_data_dir();
        let config_path = dir.join("config.json");
        let notified_path = dir.join("notified.json");
        let monthly_path = dir.join("monthly.json");
        let daily_path = dir.join("daily.json");
        let scan_cache_path = local_data_dir().join("scan-cache.json");
        let (loaded, migrated) = load_scan_cache(&scan_cache_path, &dir.join("scan-cache.json"));
        let (scanner, store) = loaded.unwrap_or_else(|| (LogScanner::new(), RecordStore::new()));
        let outcome = load_config(&config_path);
        let is_missing = matches!(outcome, LoadOutcome::Missing(_));
        let config_invalid = matches!(outcome, LoadOutcome::Invalid(_));
        let config = outcome.config().clone();
        let notified = std::fs::read_to_string(&notified_path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let monthly_saved = read_book(&monthly_path);
        let daily_saved = read_book(&daily_path);
        let empty = aggregate(std::iter::empty(), Utc::now(), local_offset(), &config.pricing);
        let state = Self {
            view: Mutex::new(ViewState {
                config,
                config_invalid,
                aggregate: empty,
                stats: Stats::default(),
                months: monthly_saved.clone().unwrap_or_default(),
                monthly_saved,
                days: daily_saved.clone().unwrap_or_default(),
                daily_saved,
                locale: sys_locale::get_locale(),
                scanned_at: None,
                wsl_installed: false,
                wsl_seen: Vec::new(),
                wsl_running: Vec::new(),
                wsl_checked_at: None,
                sources: Vec::new(),
                wsl_distros: Vec::new(),
                quota_windows: Vec::new(),
                quota_fetched_at: None,
                quota_attempted_at: None,
                quota_backoff_until: None,
                quota_issue: None,
                quota_source: QuotaSource::None,
                plan: None,
                notified,
                accent_color: crate::wsl::accent_color(),
            }),
            scan: Mutex::new(ScanState { store, scanner, cache_dirty: migrated, cache_saved_at: None, stats_cache: None }),
            window: Mutex::new(WindowState::default()),
            save_lock: Mutex::new(()),
            config_path,
            notified_path,
            monthly_path,
            daily_path,
            scan_cache_path,
            first_run: is_missing,
        };
        if is_missing {
            state.save_config_locked();
        }
        state
    }

    /// 設定を書き換えて保存する。壊れた config.json は上書きせず、メモリ上だけで反映する
    pub fn update_config(&self, f: impl FnOnce(Config) -> Config) -> Config {
        let config = {
            let mut v = self.view.lock().expect("view lock");
            v.config = f(v.config.clone());
            v.config.clone()
        };
        self.save_config_locked();
        config
    }

    /// config.json への書き込みを save_lock で直列化する。保存する内容は save_lock を取った
    /// 「後」に view から読み直すので、デバウンスされた位置保存とメニュー操作の保存が入れ替わっても
    /// 最後に書かれるのは常にそのとき一番新しい設定になる
    fn save_config_locked(&self) {
        let _guard = self.save_lock.lock().expect("save lock");
        let (config, invalid) = {
            let v = self.view.lock().expect("view lock");
            (v.config.clone(), v.config_invalid)
        };
        if !invalid {
            let _ = save_json(&self.config_path, &config);
        }
    }

    /// 判定済みの言語。トレイと通知が Snapshot と同じ値を使う
    pub fn lang(&self) -> Lang {
        let v = self.view.lock().expect("view lock");
        resolve_language(v.config.language, v.locale.as_deref())
    }

    pub fn snapshot(&self) -> Snapshot {
        let v = self.view.lock().expect("view lock");
        let mut notes = Vec::new();
        // WSL のディストリがない環境では出さない
        if v.wsl_installed && !stopped_distros(&v.wsl_seen, &v.wsl_running).is_empty() {
            notes.push(Note::WslStopped);
        }
        if v.config_invalid {
            notes.push(Note::ConfigInvalid);
        }
        if v.monthly_saved.is_none() {
            notes.push(Note::MonthlyInvalid);
        }
        if v.daily_saved.is_none() {
            notes.push(Note::DailyInvalid);
        }
        let language = resolve_language(v.config.language, v.locale.as_deref());
        build_snapshot(SnapshotInput {
            plan: v.plan.clone(),
            plan_monthly_usd: v.config.plan_monthly_usd,
            usd_jpy: v.config.usd_jpy,
            prices: &v.config.pricing,
            tz: local_offset(),
            stats: &v.stats,
            months: &v.months,
            days: &v.days,
            language,
            currency: resolve_currency(v.config.currency, language),
            language_setting: v.config.language,
            currency_setting: v.config.currency,
            panel_width: v.config.panel_width,
            opacity: v.config.opacity,
            custom_accent: v.config.custom_accent.clone(),
            custom_sub: v.config.custom_sub.clone(),
            custom_background: v.config.custom_background.clone(),
            log_interval_secs: v.config.log_interval_secs,
            quota_interval_secs: v.config.quota_interval_secs,
            sections: v.config.sections.clone(),
            tabs: v.config.tabs,
            periods: v.config.periods,
            model_sort: v.config.model_sort,
            session_sort: v.config.session_sort,
            project_sort: v.config.project_sort,
            list_limit: v.config.list_limit,
            pinned: v.config.pinned,
            always_on_top: v.config.always_on_top,
            theme: v.config.theme,
            accent_color: v.accent_color.clone(),
            quota_windows: &v.quota_windows,
            quota_fetched_at: v.quota_fetched_at,
            quota_issue: v.quota_issue,
            quota_source: v.quota_source,
            use_login_token: v.config.use_login_token,
            token_notice_shown: v.config.token_notice_shown,
            show_quota: v.config.show_quota,
            aggregate: v.aggregate.clone(),
            scanned_at: v.scanned_at,
            notes,
            sources: v.sources.clone(),
            now: Utc::now(),
        })
    }
}
