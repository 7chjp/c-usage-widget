use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;
use usage_core::config::{Config, Theme};
use usage_core::quota::{usage_level, UsageLevel, WindowKind};
use usage_core::snapshot::Snapshot;
use usage_core::tray_digits::{badge_text, render_badge, BADGE_SIZE};
use usage_core::winfmt::truncate_utf16;

use crate::commands::{apply_theme, refresh};
use crate::state::AppState;
use crate::{i18n, panel};

/// Windows のツールチップに出せる長さ（UTF-16 の単位で、終端を除く）
const TOOLTIP_MAX: usize = 127;

pub const TRAY_ID: &str = "main";

/// 数字は通常は白、使用率90％以上（critical）で赤
fn colors(theme: Theme, critical: bool) -> ([u8; 4], [u8; 4]) {
    let fg = if critical { [255, 110, 100, 255] } else { [240, 240, 240, 255] };
    let bg = match theme {
        Theme::Terracotta => [200, 100, 63, 255],
        Theme::System => [10, 95, 180, 255],
        Theme::Graphite => [43, 45, 49, 255],
        Theme::Neon => [40, 14, 60, 255],
        Theme::Amethyst => [110, 50, 170, 255],
    };
    (fg, bg)
}

/// used は5時間枠の表示用の使用率（display_percent）
fn badge(theme: Theme, used: Option<f64>) -> Image<'static> {
    let critical = used.is_some_and(|u| usage_level(u) == UsageLevel::Critical);
    let (fg, bg) = colors(theme, critical);
    Image::new_owned(render_badge(&badge_text(used), fg, bg), BADGE_SIZE, BADGE_SIZE)
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let st = app.state::<AppState>();
    let (theme, autostart, pinned, always_on_top, use_token) = {
        let v = st.view.lock().expect("view lock");
        (v.config.theme, v.config.autostart, v.config.pinned, v.config.always_on_top, v.config.use_login_token)
    };
    let t = i18n::menu(st.lang());
    let item = |id: &str, label: &str, th: Theme| CheckMenuItemBuilder::with_id(id, label).checked(theme == th).build(app);
    MenuBuilder::new(app)
        .item(&item("theme-system", t.theme_system, Theme::System)?)
        .item(&item("theme-terracotta", t.theme_terracotta, Theme::Terracotta)?)
        .item(&item("theme-graphite", t.theme_graphite, Theme::Graphite)?)
        .item(&item("theme-neon", t.theme_neon, Theme::Neon)?)
        .item(&item("theme-amethyst", t.theme_amethyst, Theme::Amethyst)?)
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&CheckMenuItemBuilder::with_id("pinned", t.pinned).checked(pinned).build(app)?)
        .item(&CheckMenuItemBuilder::with_id("always-on-top", t.always_on_top).checked(always_on_top).build(app)?)
        .item(&CheckMenuItemBuilder::with_id("autostart", t.autostart).checked(autostart).build(app)?)
        .item(&CheckMenuItemBuilder::with_id("use-login-token", t.use_login_token).checked(use_token).build(app)?)
        .item(&MenuItemBuilder::with_id("refresh", t.refresh).build(app)?)
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&MenuItemBuilder::with_id("quit", t.quit).build(app)?)
        .build()
}

pub fn build(app: &App) -> tauri::Result<()> {
    let st = app.state::<AppState>();
    let theme = st.view.lock().expect("view lock").config.theme;
    let title = i18n::app_title(st.lang());
    let menu = build_menu(app.handle())?;
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(badge(theme, None))
        .tooltip(title)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "theme-system" => apply_theme(app, Theme::System),
            "theme-terracotta" => apply_theme(app, Theme::Terracotta),
            "theme-graphite" => apply_theme(app, Theme::Graphite),
            "theme-neon" => apply_theme(app, Theme::Neon),
            "theme-amethyst" => apply_theme(app, Theme::Amethyst),
            "pinned" => panel::set_pinned(app, !current_config(app).pinned),
            "always-on-top" => panel::set_always_on_top(app, !current_config(app).always_on_top),
            "autostart" => toggle_autostart(app),
            "use-login-token" => crate::commands::apply_use_login_token(app, !current_config(app).use_login_token),
            "refresh" => refresh(app.clone()),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            panel::remember_tray(tray.app_handle(), &event);
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                panel::on_tray_click(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn rebuild_menu(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ID), build_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn sync_autostart(app: &AppHandle, enabled: bool) {
    let launcher = app.autolaunch();
    let _ = if enabled { launcher.enable() } else { launcher.disable() };
}

fn current_config(app: &AppHandle) -> Config {
    app.state::<AppState>().view.lock().expect("view lock").config.clone()
}

fn toggle_autostart(app: &AppHandle) {
    let config = app.state::<AppState>().update_config(|c| Config { autostart: !c.autostart, ..c });
    sync_autostart(app, config.autostart);
    rebuild_menu(app);
}

pub fn update(app: &AppHandle, snap: &Snapshot) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    let used = if snap.quota.issue.is_some() { None } else { snap.five_hour_used() };
    let _ = tray.set_icon(Some(badge(snap.theme, used)));
    // 5時間枠と週次枠を1行ずつ。Windows のツールチップは改行で行を分けられるが、127文字までしか出ないので
    // モデル別の週次枠は載せず、念のため最後に切り詰める
    let now = chrono::Local::now();
    let tip = snap
        .quota
        .windows
        .iter()
        .filter(|w| matches!(w.kind, WindowKind::FiveHour | WindowKind::SevenDay))
        .map(|w| {
            let resets = w.resets_at.map(|r| r.with_timezone(&chrono::Local));
            i18n::tooltip_window(snap.language, w.kind, w.display_percent, resets, now)
        })
        .collect::<Vec<_>>()
        .join("\n");
    let tip = if tip.is_empty() { i18n::app_title(snap.language).to_string() } else { tip };
    let _ = tray.set_tooltip(Some(truncate_utf16(&tip, TOOLTIP_MAX)));
}
