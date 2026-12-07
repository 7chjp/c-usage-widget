use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::tray::TrayIconEvent;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};
use usage_core::config::Config;
use usage_core::panel_rules::{
    clamp_into, clamp_panel_width, is_programmatic_move, layout_panel, max_panel_width, panel_width_on,
    place_above_tray, restore_position, tray_click_action, PanelLayout, PanelState, PhysPos, PhysRect, PhysSize,
    TrayAction, DEFAULT_PANEL_WIDTH, MIN_PANEL_WIDTH,
};

use crate::state::AppState;
use crate::{poller, tray};

pub const PANEL: &str = "panel";
/// ドラッグ中は Moved と Resized が続けて届くので、止まってからこの時間後に一度だけ保存する
const SAVE_DEBOUNCE_MS: u64 = 500;
static MOVE_GENERATION: AtomicU64 = AtomicU64::new(0);
static WIDTH_GENERATION: AtomicU64 = AtomicU64::new(0);

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(PANEL)
}

fn is_pinned(app: &AppHandle) -> bool {
    app.state::<AppState>().view.lock().expect("view lock").config.pinned
}

fn work_of(m: &Monitor) -> PhysRect {
    let w = m.work_area();
    PhysRect { x: w.position.x, y: w.position.y, width: w.size.width, height: w.size.height }
}

fn size_of(w: &WebviewWindow) -> Option<PhysSize> {
    w.outer_size().ok().map(|s| PhysSize { width: s.width, height: s.height })
}

/// 自分で動かす。届く Moved が利用者のドラッグと区別できるよう、先に目標の位置を記録する
/// （Windows では set_position の中で同期的に Moved が届くことがある）
fn move_to(app: &AppHandle, w: &WebviewWindow, p: PhysPos) {
    app.state::<AppState>().window.lock().expect("window lock").last_move_target = Some(p);
    let _ = w.set_position(PhysicalPosition::new(p.x, p.y));
}

pub fn setup(app: &AppHandle, translucent: bool, always_on_top: bool) {
    if let Some(w) = window(app) {
        let handle = app.clone();
        w.on_window_event(move |e| match e {
            WindowEvent::Focused(false) => {
                let dialog_open = {
                    let st = handle.state::<AppState>();
                    let mut ws = st.window.lock().expect("window lock");
                    // 隠れたあとのフォーカス喪失（×ボタンで隠した直後など）は数えない。数えると直後のトレイクリックが空振りする
                    if window(&handle).is_some_and(|w| w.is_visible().unwrap_or(false)) {
                        ws.last_blur = Some(Instant::now());
                    }
                    ws.dialog_open
                };
                if !is_pinned(&handle) && !dialog_open {
                    if let Some(w) = window(&handle) {
                        let _ = w.hide();
                    }
                }
            }
            WindowEvent::Moved(p) => remember_position(&handle, PhysPos { x: p.x, y: p.y }),
            WindowEvent::Resized(s) => remember_width(&handle, *s),
            // 別の拡大率のモニターへ動いた。論理 px の上下限は拡大率で物理サイズが変わるので引き直す
            WindowEvent::ScaleFactorChanged { .. } => apply_size_limits(&handle),
            _ => {}
        });
        let _ = w.set_always_on_top(always_on_top);
        // 幅はピン留めの有無によらず変えられる。tauri.conf.json の resizable は false のままにして、ここで有効にする
        // （Windows では resizable が有効だと Win+矢印のスナップも効く）
        let _ = w.set_resizable(true);
        apply_size_limits(app);
    }
    apply_effects(app, translucent);
}

/// 半透明のときはアクリル効果（後ろの画面をぼかす）をかけ、不透明なら外す
pub fn apply_effects(app: &AppHandle, translucent: bool) {
    let Some(w) = window(app) else { return };
    let _ = if translucent {
        w.set_effects(EffectsBuilder::new().effect(Effect::Acrylic).build())
    } else {
        w.set_effects(None)
    };
}

/// トレイアイコンの位置と大きさを覚える（パネルをトレイの上に置くため）
pub fn remember_tray(app: &AppHandle, event: &TrayIconEvent) {
    let rect = match event {
        TrayIconEvent::Click { rect, .. }
        | TrayIconEvent::Enter { rect, .. }
        | TrayIconEvent::Move { rect, .. }
        | TrayIconEvent::Leave { rect, .. } => rect,
        _ => return,
    };
    let p = rect.position.to_physical::<i32>(1.0);
    let s = rect.size.to_physical::<u32>(1.0);
    app.state::<AppState>().window.lock().expect("window lock").tray_rect =
        Some(PhysRect { x: p.x, y: p.y, width: s.width, height: s.height });
}

/// 利用者がドラッグで動かした位置を覚え、止まってから保存する（ピン留めの有無によらない）。
/// 自分で動かした分（トレイの上への配置、作業領域への寄せ）と、隠れている間に届いた Moved は保存しない
fn remember_position(app: &AppHandle, pos: PhysPos) {
    if !window(app).is_some_and(|w| w.is_visible().unwrap_or(false)) {
        return;
    }
    let st = app.state::<AppState>();
    if is_programmatic_move(st.window.lock().expect("window lock").last_move_target, pos) {
        return;
    }
    {
        let mut v = st.view.lock().expect("view lock");
        if v.config.panel_position == Some(pos) {
            return;
        }
        v.config = Config { panel_position: Some(pos), ..v.config.clone() };
    }
    let generation = MOVE_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(SAVE_DEBOUNCE_MS)).await;
        if MOVE_GENERATION.load(Ordering::SeqCst) == generation {
            app.state::<AppState>().update_config(|c| c);
        }
    });
}

/// fit が要求した物理サイズと同じかどうか（±1px は端数として許す）
fn matches_last_set_size(last: Option<PhysSize>, size: PhysicalSize<u32>) -> bool {
    let Some(last) = last else { return false };
    (last.width as i64 - size.width as i64).abs() <= 1 && (last.height as i64 - size.height as i64).abs() <= 1
}

/// つかみのドラッグ（またはその他のリサイズ）で変わった幅を覚え、止まってから保存する。
/// fit 自身の set_size による Resized は、直近2件のうち fit が記録した物理サイズと一致するので無視する
/// （二段階のフィットの間に前段の Resized が遅れて届いても取り違えない）。
/// fit がまだ一度も大きさを記録していなければ、起動直後のスタイル変更などによる Resized とみなして無視する
fn remember_width(app: &AppHandle, size: PhysicalSize<u32>) {
    if size.width == 0 {
        return;
    }
    let st = app.state::<AppState>();
    let (last, prev, extra) = {
        let ws = st.window.lock().expect("window lock");
        (ws.last_set_size, ws.last_set_size_prev, ws.extra_width)
    };
    if last.is_none() {
        return;
    }
    if matches_last_set_size(last, size) || matches_last_set_size(prev, size) {
        return;
    }
    let Some(w) = window(app) else { return };
    let scale = w.scale_factor().unwrap_or(1.0);
    let requested = size.width as f64 / scale - extra;
    let width = match w.current_monitor().ok().flatten() {
        Some(m) => panel_width_on(requested, work_of(&m).width, scale),
        None => clamp_panel_width(requested),
    };
    {
        let mut v = st.view.lock().expect("view lock");
        if v.config.panel_width == width {
            return;
        }
        v.config = Config { panel_width: width, ..v.config.clone() };
    }
    let generation = WIDTH_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(SAVE_DEBOUNCE_MS)).await;
        if WIDTH_GENERATION.load(Ordering::SeqCst) == generation {
            // config.panel_width への反映は上ですでに済んでいるので、ここは保存だけ。
            // fit も publish も呼ばない。ドラッグの続きが来ても、ここで巻き戻させない
            app.state::<AppState>().update_config(|c| c);
        }
    });
}

/// OS のリサイズで許す幅と高さの範囲（論理 px）。
/// 幅の下限は260 + extra_width、上限は（600とモニタの作業領域の幅の90％のうち小さいほう）+ extra_width。
/// 高さは fit が決める大きさを妨げないよう、作業領域の高さいっぱいまで許す
fn size_limits(app: &AppHandle, w: &WebviewWindow) -> Option<(LogicalSize<f64>, LogicalSize<f64>)> {
    let monitor = w.current_monitor().ok().flatten()?;
    let work = work_of(&monitor);
    let scale = w.scale_factor().unwrap_or(1.0);
    let extra = app.state::<AppState>().window.lock().expect("window lock").extra_width;
    let cap = max_panel_width(work.width, scale);
    let max_height = (work.height as f64 / scale).max(1.0);
    Some((LogicalSize::new(MIN_PANEL_WIDTH + extra, 1.0), LogicalSize::new(cap + extra, max_height)))
}

/// 幅と高さの上下限を設定する（常に有効）
fn apply_size_limits(app: &AppHandle) {
    let Some(w) = window(app) else { return };
    if let Some((min, max)) = size_limits(app, &w) {
        let _ = w.set_min_size(Some(min));
        let _ = w.set_max_size(Some(max));
    }
}

/// トレイがあるモニタ。トレイの位置がまだ分からなければ主モニタ
fn tray_monitor(app: &AppHandle, w: &WebviewWindow) -> Option<Monitor> {
    let tray = app.state::<AppState>().window.lock().expect("window lock").tray_rect;
    tray.and_then(|t| w.monitor_from_point(t.x as f64, t.y as f64).ok().flatten())
        .or_else(|| w.primary_monitor().ok().flatten())
        .or_else(|| w.current_monitor().ok().flatten())
}

fn place_near_tray(app: &AppHandle, w: &WebviewWindow) {
    let (Some(m), Some(size)) = (tray_monitor(app, w), size_of(w)) else { return };
    let tray = app.state::<AppState>().window.lock().expect("window lock").tray_rect;
    move_to(app, w, place_above_tray(tray, size, work_of(&m)));
}

/// 利用者が動かして保存した位置を、いまのモニタ構成で使える形にして返す。
/// 保存がない、または見出しがどの作業領域にも届かない（外部モニターを外した後など）なら None
fn saved_position_usable(app: &AppHandle, w: &WebviewWindow) -> Option<PhysPos> {
    let pos = app.state::<AppState>().view.lock().expect("view lock").config.panel_position?;
    let works: Vec<PhysRect> = w.available_monitors().ok()?.iter().map(work_of).collect();
    restore_position(pos, size_of(w)?, &works)
}

/// 保存した位置があればそこへ、なければトレイの上へ置く
fn place(app: &AppHandle, w: &WebviewWindow) {
    match saved_position_usable(app, w) {
        Some(p) => move_to(app, w, p),
        None => place_near_tray(app, w),
    }
}

pub fn show(app: &AppHandle) {
    let Some(w) = window(app) else { return };
    place(app, &w);
    let _ = w.show();
    let _ = w.set_focus();
    set_panel_visible(app, true);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // scan で読む対象の WSL を直前に更新してから quota に渡す。
        // 停止中に \\wsl.localhost へアクセスして WSL を起動してしまうのを防ぐ
        poller::scan(&app).await;
        poller::quota(&app, false).await;
        poller::publish(&app);
    });
}

/// 「パネルを出しておく状態」を覚える（起動時に出すかの判断に使う）。変わったときだけ保存する
fn set_panel_visible(app: &AppHandle, visible: bool) {
    let st = app.state::<AppState>();
    if st.view.lock().expect("view lock").config.panel_visible != visible {
        st.update_config(|c| Config { panel_visible: visible, ..c });
    }
}

/// 利用者が明示して隠す（×ボタン、ピン留め中のトレイのクリック）。次の起動でも隠したままにするため panel_visible を false にする。
/// フォーカスを失っての自動の非表示（ピン留めなし）は、ここを通らず panel_visible を変えない。
/// ピン留めなしは起動時に出さないので値は効かず、変えると表示のたびに保存が走るだけになるため。
/// 隠すときのフォーカス喪失を「直前のブラー」と数えると、すぐトレイを押しても開き直せない
/// （tray_click_action が Nothing を返す）ので、記録を消す
pub fn hide(app: &AppHandle) {
    let Some(w) = window(app) else { return };
    let _ = w.hide();
    app.state::<AppState>().window.lock().expect("window lock").last_blur = None;
    set_panel_visible(app, false);
}

pub fn on_tray_click(app: &AppHandle) {
    let Some(w) = window(app) else { return };
    let blurred_ms_ago = app
        .state::<AppState>()
        .window
        .lock()
        .expect("window lock")
        .last_blur
        .map(|t| t.elapsed().as_millis() as u64);
    let action = tray_click_action(PanelState {
        pinned: is_pinned(app),
        visible: w.is_visible().unwrap_or(false),
        focused: w.is_focused().unwrap_or(false),
        blurred_ms_ago,
    });
    match action {
        TrayAction::Show => show(app),
        TrayAction::Focus => {
            let _ = w.show();
            let _ = w.set_focus();
        }
        TrayAction::Hide => {
            // ピン留め中は、利用者がトレイで隠した。X と同じく次の起動でも隠したままにする。
            // ピン留めなしのトレイでの切り替えは自動の非表示と同じ扱い（panel_visible は変えない）
            if is_pinned(app) {
                hide(app);
            } else {
                let _ = w.hide();
            }
        }
        TrayAction::Nothing => {}
    }
}

/// 内容の高さと設定の幅で大きさを変える。位置は、利用者が動かして保存した位置があればそれを保ち
/// （作業領域からはみ出すときだけ寄せる）、なければトレイの上に置き直す（高さが変わっても下辺がトレイの上に揃う）。
/// 幅は設定の panelWidth（モニタの上限で抑える）で、300 に戻さない
pub fn fit(app: &AppHandle, content_height: f64, extra_width: f64) -> PanelLayout {
    let st = app.state::<AppState>();
    let requested = st.view.lock().expect("view lock").config.panel_width;
    let fallback = PanelLayout { width: clamp_panel_width(requested), height: content_height.ceil(), scroll: false };
    let Some(w) = window(app) else { return fallback };
    let monitor = w.current_monitor().ok().flatten();
    let scale = w.scale_factor().unwrap_or(1.0);
    let layout = monitor
        .as_ref()
        .map(|m| layout_panel(content_height, requested, work_of(m), scale))
        .unwrap_or(fallback);
    let logical = LogicalSize::new(layout.width + extra_width, layout.height);
    {
        // set_size より前に記録する。Windows では SetWindowPos が WM_SIZE を同期的に届けるため、
        // set_size が返る前に Resized（remember_width）が走ることがあり、後書きだと前回の値と
        // 比べてしまい、自分自身の変更を利用者のリサイズと取り違える
        let mut ws = st.window.lock().expect("window lock");
        ws.extra_width = extra_width;
        // ひとつ前の要求も残しておく。二段階のフィットの間に前段の Resized が遅れて届いても
        // 自分自身の変更と分かるようにするため
        ws.last_set_size_prev = ws.last_set_size;
        // Resized で届く物理サイズと比べられるよう、いま要求する大きさを覚えておく
        ws.last_set_size =
            Some(PhysSize { width: (logical.width * scale).round() as u32, height: (logical.height * scale).round() as u32 });
    }
    // 幅の上下限を先に合わせておく。extra_width が変わった直後にここを飛ばすと、
    // 古い上下限に阻まれて直後の set_size が意図した大きさに届かないことがある
    apply_size_limits(app);
    let _ = w.set_size(logical);
    let has_saved = st.view.lock().expect("view lock").config.panel_position.is_some();
    if has_saved {
        // 利用者が動かした位置は動かさない。作業領域からはみ出すときだけ寄せる
        if let (Some(m), Some(size), Ok(pos)) = (monitor, size_of(&w), w.outer_position()) {
            let now = PhysPos { x: pos.x, y: pos.y };
            let clamped = clamp_into(now, size, work_of(&m));
            if clamped != now {
                move_to(app, &w, clamped);
            }
        }
    } else {
        place_near_tray(app, &w);
    }
    layout
}

/// 「開いたままにする」を切り替える。窓の枠や位置には触れない（リサイズも移動もつねに可能）
pub fn set_pinned(app: &AppHandle, pinned: bool) {
    app.state::<AppState>().update_config(|c| Config { pinned, ..c });
    tray::rebuild_menu(app);
    poller::publish(app);
}

/// 位置と幅を初期に戻す。保存した位置と幅を消し、既定の幅にして、トレイの上へ置き直す
pub fn reset_geometry(app: &AppHandle) {
    app.state::<AppState>().update_config(|c| Config {
        panel_position: None,
        panel_width: DEFAULT_PANEL_WIDTH,
        ..c
    });
    if let Some(w) = window(app) {
        place_near_tray(app, &w);
    }
    // 画面が新しい幅で fit を呼び直す（置き直しもそこで行われる）
    poller::publish(app);
}

pub fn set_always_on_top(app: &AppHandle, on: bool) {
    app.state::<AppState>().update_config(|c| Config { always_on_top: on, ..c });
    if let Some(w) = window(app) {
        let _ = w.set_always_on_top(on);
    }
    tray::rebuild_menu(app);
    poller::publish(app);
}
