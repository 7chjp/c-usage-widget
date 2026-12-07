use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use usage_core::export::{build_export, default_file_stem, to_json, ExportInput};
use usage_core::export_md::export_markdown;
use usage_core::record::UsageRecord;
use usage_core::config::{valid_hex_color, Config, Currency, Language, SectionKey, Theme};
use usage_core::view_prefs::{ListSort, SessionSort, ModelSort, Periods, Tabs};
use usage_core::panel_rules::{sanitize_measure, PanelLayout};
use usage_core::snapshot::Snapshot;

use crate::state::{local_offset, AppState};
use crate::{panel, poller, tray};

#[tauri::command]
pub fn get_snapshot(state: State<'_, AppState>) -> Snapshot {
    state.snapshot()
}

#[tauri::command]
pub fn set_theme(app: AppHandle, theme: Theme) {
    apply_theme(&app, theme);
}

#[tauri::command]
pub fn refresh(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        poller::scan(&app).await;
        poller::quota(&app, false).await;
        poller::publish(&app);
    });
}

#[tauri::command]
pub fn set_section(app: AppHandle, key: SectionKey, visible: bool) {
    app.state::<AppState>().update_config(|c| {
        let mut sections = c.sections.clone();
        sections.insert(key, visible);
        Config { sections, ..c }
    });
    poller::publish(&app);
}

/// パネルの背景の不透明度を保存し、Snapshot を送り直す
#[tauri::command]
pub fn set_opacity(app: AppHandle, opacity: f64) {
    let config = app.state::<AppState>().update_config(|c| Config { opacity: usage_core::config::clamp_opacity(opacity), ..c });
    // 100% 未満なら後ろの画面をぼかす効果をかけ、100% なら外して不透明にする
    panel::apply_effects(&app, config.opacity < 1.0);
    poller::publish(&app);
}

/// メイン、サブ、背景の色を差し替える。"#rrggbb" でない値は配色のまま（None）に戻す
#[tauri::command]
pub fn set_custom_colors(app: AppHandle, accent: Option<String>, sub: Option<String>, background: Option<String>) {
    let custom_accent = valid_hex_color(accent.as_deref());
    let custom_sub = valid_hex_color(sub.as_deref());
    let custom_background = valid_hex_color(background.as_deref());
    app.state::<AppState>().update_config(|c| Config { custom_accent, custom_sub, custom_background, ..c });
    poller::publish(&app);
}

/// ログと枠を読み直す間隔（秒）を保存する。選べない値は既定値に戻す
#[tauri::command]
pub fn set_refresh_intervals(app: AppHandle, log_secs: u64, quota_secs: u64) {
    use usage_core::config::{pick_interval, LOG_INTERVALS, QUOTA_INTERVALS};
    let log_interval_secs = pick_interval(log_secs, &LOG_INTERVALS, 60);
    let quota_interval_secs = pick_interval(quota_secs, &QUOTA_INTERVALS, 300);
    app.state::<AppState>().update_config(|c| Config { log_interval_secs, quota_interval_secs, ..c });
    poller::publish(&app);
}

/// タブ、期間、並べ替え（モデル×役割、会話、プロジェクト）をまとめて保存し、Snapshot を送り直す。時間帯の7日は1か月に直す。
/// 壊れた config.json は update_config がメモリ上だけで反映する（上書きしない）
#[tauri::command]
pub fn set_view_prefs(
    app: AppHandle,
    tabs: Tabs,
    periods: Periods,
    model_sort: ModelSort,
    session_sort: SessionSort,
    project_sort: ListSort,
) {
    app.state::<AppState>().update_config(|c| Config {
        tabs,
        periods: periods.normalized(),
        model_sort,
        session_sort,
        project_sort,
        ..c
    });
    poller::publish(&app);
}

/// 会話とプロジェクトの一覧の件数を保存する。1〜20 に収め、数でなければ既定の5件にする
#[tauri::command]
pub fn set_list_limit(app: AppHandle, limit: f64) {
    let list_limit = usage_core::config::clamp_list_limit(limit);
    app.state::<AppState>().update_config(|c| Config { list_limit, ..c });
    poller::publish(&app);
}

/// 言語を変えたら、トレイのメニューも作り直す
#[tauri::command]
pub fn set_language(app: AppHandle, language: Language) {
    app.state::<AppState>().update_config(|c| Config { language, ..c });
    tray::rebuild_menu(&app);
    poller::publish(&app);
}

/// 通貨を変えたときも、言語と同じくトレイのメニューを作り直す
#[tauri::command]
pub fn set_currency(app: AppHandle, currency: Currency) {
    app.state::<AppState>().update_config(|c| Config { currency, ..c });
    tray::rebuild_menu(&app);
    poller::publish(&app);
}

/// 見出しの×。ピン留めの有無にかかわらずパネルをトレイに隠す（次の起動でも隠したまま）
#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    panel::hide(&app);
}

/// 設定メニューの「終了」。トレイの「終了」と同じ経路（片付ける処理は無い）
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// 設定メニューの「位置と幅を初期に戻す」
#[tauri::command]
pub fn reset_panel_geometry(app: AppHandle) {
    panel::reset_geometry(&app);
}

#[tauri::command]
pub fn set_pinned(app: AppHandle, pinned: bool) {
    panel::set_pinned(&app, pinned);
}

/// ログイン情報を読んで枠を取るかを切り替える。切り替えたらすぐ枠を取り直す（オフなら読まずに statusline の値へ）
pub fn apply_use_login_token(app: &AppHandle, on: bool) {
    app.state::<AppState>().update_config(|c| Config { use_login_token: on, ..c });
    tray::rebuild_menu(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        poller::quota(&app, true).await;
        poller::publish(&app);
    });
}

#[tauri::command]
pub fn set_use_login_token(app: AppHandle, on: bool) {
    apply_use_login_token(&app, on);
}

/// 枠の欄を出すかを切り替える
#[tauri::command]
pub fn set_show_quota(app: AppHandle, on: bool) {
    app.state::<AppState>().update_config(|c| Config { show_quota: on, ..c });
    poller::publish(&app);
}

/// 初回のお知らせの「OK」。二度と出さない
#[tauri::command]
pub fn ack_token_notice(app: AppHandle) {
    app.state::<AppState>().update_config(|c| Config { token_notice_shown: true, ..c });
    poller::publish(&app);
}

#[tauri::command]
pub fn set_always_on_top(app: AppHandle, on: bool) {
    panel::set_always_on_top(&app, on);
}

/// UI が測った内容の高さ（論理）と設定の幅でパネルの大きさと位置を合わせる。
/// 数でない値や極端な値で窓が消えたり巨大になったりしないよう、寸法は先に収める
#[tauri::command]
pub fn fit_panel(app: AppHandle, content_height: f64, extra_width: f64) -> PanelLayout {
    panel::fit(&app, sanitize_measure(content_height), sanitize_measure(extra_width))
}

pub fn apply_theme(app: &AppHandle, theme: Theme) {
    app.state::<AppState>().update_config(|c| Config { theme, ..c });
    tray::rebuild_menu(app);
    poller::publish(app);
}


/// 統計の書き出しの結果。画面は設定メニューの中に短く出す
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum ExportResult {
    /// 保存した JSON のファイル名
    #[serde(rename_all = "camelCase")]
    Saved { file_name: String },
    Cancelled,
    /// 別の書き出しが進行中
    Busy,
    Failed { message: String },
}

/// 書き出しの同時実行を防ぐ。ダイアログの開閉フラグを別の書き出しが落とさないようにする
static EXPORTING: AtomicBool = AtomicBool::new(false);

/// 選ばれた場所から、JSON と同じ語幹の Markdown の場所を決める。拡張子は .json に揃える
fn export_paths(picked: &Path) -> (PathBuf, PathBuf) {
    let json = picked.with_extension("json");
    let md = json.with_extension("md");
    (json, md)
}

/// 一時ファイルに書いてから置き換える。途中で失敗しても既存のファイルを壊さない
fn write_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// JSON と Markdown を書く。JSON の場所を返す
fn write_export(picked: &Path, json: &str, markdown: &str) -> std::io::Result<PathBuf> {
    let (json_path, md_path) = export_paths(picked);
    write_atomic(&json_path, json)?;
    write_atomic(&md_path, markdown)?;
    Ok(json_path)
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// 統計を JSON と Markdown に書き出す。保存の場所は Rust 側から開くダイアログで選ぶ。
/// ダイアログとファイルの書き込みはブロッキングの文脈で行い、画面を止めない
#[tauri::command]
pub async fn export_stats(app: AppHandle) -> ExportResult {
    if EXPORTING.swap(true, Ordering::SeqCst) {
        return ExportResult::Busy;
    }
    let result = export_inner(app).await;
    EXPORTING.store(false, Ordering::SeqCst);
    result
}

async fn export_inner(app: AppHandle) -> ExportResult {
    let tz = local_offset();
    let st = app.state::<AppState>();
    let snap = st.snapshot();
    let (prices, roots, months, plan_monthly_usd) = {
        let v = st.view.lock().expect("view lock");
        (v.config.pricing.clone(), v.config.project_roots.clone(), v.months.clone(), v.config.plan_monthly_usd)
    };
    // 会話ごとの詳細は画面の Snapshot に載せず、書き出すときに応答の記録から計算する
    let doc = {
        let scan = st.scan.lock().expect("scan lock");
        let records: Vec<&UsageRecord> = scan.store.iter().collect();
        let titles = scan.store.titles();
        let compactions: Vec<_> = scan.store.compactions().cloned().collect();
        build_export(&ExportInput {
            snap: &snap,
            records: &records,
            compactions: &compactions,
            titles: &titles,
            prices: &prices,
            roots: &roots,
            months: &months,
            plan_monthly_usd,
            tz,
        })
    };
    let json = match to_json(&doc) {
        Ok(j) => j,
        Err(e) => return ExportResult::Failed { message: e.to_string() },
    };
    let markdown = export_markdown(&doc, snap.language);
    let stem = default_file_stem(snap.generated_at, tz);
    let set_dialog_open = |app: &AppHandle, open: bool| {
        app.state::<AppState>().window.lock().expect("window lock").dialog_open = open;
    };
    set_dialog_open(&app, true);
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = worker.dialog().file().set_file_name(format!("{stem}.json")).add_filter("JSON", &["json"]);
        // 最前面のパネルの後ろに隠れないよう、パネルを親にする
        if let Some(w) = worker.get_webview_window("panel") {
            dialog = dialog.set_parent(&w);
        }
        let picked = dialog.blocking_save_file();
        // ダイアログを閉じたらパネルを隠す扱いに戻す（書き込みの前に戻し、失敗しても残らないように）
        set_dialog_open(&worker, false);
        let Some(picked) = picked else { return ExportResult::Cancelled };
        let path = match picked.into_path() {
            Ok(p) => p,
            Err(e) => return ExportResult::Failed { message: e.to_string() },
        };
        match write_export(&path, &json, &markdown) {
            Ok(saved) => ExportResult::Saved { file_name: file_name(&saved) },
            Err(e) => ExportResult::Failed { message: e.to_string() },
        }
    })
    .await;
    set_dialog_open(&app, false);
    result.unwrap_or_else(|e| ExportResult::Failed { message: e.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 拡張子は_json_に揃え_md_は同じ語幹() {
        let (j, m) = export_paths(Path::new("/x/report.md"));
        assert_eq!(j, PathBuf::from("/x/report.json"));
        assert_eq!(m, PathBuf::from("/x/report.md"));
        let (j, m) = export_paths(Path::new("/x/notes"));
        assert_eq!(j, PathBuf::from("/x/notes.json"));
        assert_eq!(m, PathBuf::from("/x/notes.md"));
    }

    #[test]
    fn md_を選んでも_json_が消えない() {
        let dir = std::env::temp_dir().join(format!("cuw-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let saved = write_export(&dir.join("report.md"), "{}", "# md").unwrap();
        assert_eq!(saved, dir.join("report.json"));
        assert_eq!(std::fs::read_to_string(dir.join("report.json")).unwrap(), "{}");
        assert_eq!(std::fs::read_to_string(dir.join("report.md")).unwrap(), "# md");
        assert!(!dir.join("report.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
