#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod i18n;
mod panel;
mod paths;
mod poller;
mod quota_client;
mod state;
mod statusline_cli;
mod tray;
mod wsl;

use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;

fn main() {
    // statusLine の受け口。画面もトレイも作らず、標準入力を読んで終わる
    if std::env::args().nth(1).as_deref() == Some("--statusline") {
        statusline_cli::run();
        return;
    }
    tauri::Builder::default()
        // 二つ目の起動は新しいプロセスを立てず、動いているほうのパネルを出す。ほかのプラグインより先に登録する
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            panel::show(app);
        }))
        .plugin(tauri_plugin_notification::init())
        // 統計の書き出しの保存ダイアログ。Rust 側から開くので、画面に権限は足さない
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .manage(state::AppState::load())
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::set_theme,
            commands::refresh,
            commands::set_section,
            commands::set_view_prefs,
            commands::set_opacity,
            commands::set_custom_colors,
            commands::set_refresh_intervals,
            commands::set_list_limit,
            commands::export_stats,
            commands::set_language,
            commands::set_currency,
            commands::set_pinned,
            commands::hide_panel,
            commands::quit_app,
            commands::reset_panel_geometry,
            commands::set_always_on_top,
            commands::set_use_login_token,
            commands::set_show_quota,
            commands::ack_token_notice,
            commands::fit_panel
        ])
        .setup(|app| {
            let (opacity, autostart, pinned, panel_visible, always_on_top) = {
                let st = app.state::<state::AppState>();
                let v = st.view.lock().expect("view lock");
                (v.config.opacity, v.config.autostart, v.config.pinned, v.config.panel_visible, v.config.always_on_top)
            };
            tray::build(app)?;
            panel::setup(app.handle(), opacity < 1.0, always_on_top);
            tray::sync_autostart(app.handle(), autostart);
            let (first_run, lang) = {
                let st = app.state::<state::AppState>();
                (st.first_run, st.lang())
            };
            // 出しておく設定（ピン留めかつ×で隠していない）か初回起動のときだけ出す。それ以外はトレイに入ったまま
            if (pinned && panel_visible) || first_run {
                panel::show(app.handle());
            }
            if first_run {
                use tauri_plugin_notification::NotificationExt;
                let _ = app
                    .notification()
                    .builder()
                    .title(i18n::app_title(lang))
                    .body(i18n::welcome_body(lang))
                    .show();
            }
            poller::start(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                poller::save_scan_cache_on_exit(app);
            }
        });
}
