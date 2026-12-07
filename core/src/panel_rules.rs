use serde::{Deserialize, Serialize};

/// 高さの上限は、ウィンドウがあるモニタの作業領域の高さに対するこの割合
const HEIGHT_CAP_RATIO: f64 = 0.9;
/// 設定できる幅の下限と上限（論理ピクセル）
pub const MIN_PANEL_WIDTH: f64 = 260.0;
/// 初回起動時のパネルの幅（論理ピクセル）
pub const DEFAULT_PANEL_WIDTH: f64 = 440.0;
pub const MAX_PANEL_WIDTH: f64 = 600.0;
/// 幅の上限は、ウィンドウがあるモニタの作業領域の幅に対するこの割合（600 より小さければ）
const WIDTH_CAP_RATIO: f64 = 0.9;
/// トレイのクリック直前にパネルがフォーカスを失っていたら、クリックで失ったとみなす幅
pub const RECENT_BLUR_MS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysPos {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysSize {
    pub width: u32,
    pub height: u32,
}

/// 物理座標の矩形（モニタ、作業領域、トレイアイコン）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl PhysRect {
    fn right(&self) -> i32 {
        self.x + self.width as i32
    }

    fn bottom(&self) -> i32 {
        self.y + self.height as i32
    }

    pub fn contains(&self, p: PhysPos) -> bool {
        self.x <= p.x && p.x < self.right() && self.y <= p.y && p.y < self.bottom()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelFit {
    /// 論理ピクセルの高さ
    pub height: f64,
    /// 上限で抑えたので、パネルの中を縦にスクロールさせる
    pub scroll: bool,
}

/// 内容の高さ（論理）を、作業領域の高さ（物理）の90％で抑える
pub fn fit_height(content_logical: f64, work_area_height_phys: u32, scale: f64) -> PanelFit {
    let cap = (work_area_height_phys as f64 * HEIGHT_CAP_RATIO / scale).floor();
    if content_logical > cap {
        PanelFit { height: cap, scroll: true }
    } else {
        PanelFit { height: content_logical.ceil(), scroll: false }
    }
}

/// 画面から届いた寸法（内容の高さ、枠の目減りの幅）の上限（論理 px）
pub const MAX_MEASURE: f64 = 10_000.0;

/// 画面から届いた寸法を 0〜MAX_MEASURE に収める。数でない値は 0
pub fn sanitize_measure(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, MAX_MEASURE)
    } else {
        0.0
    }
}

/// 設定の幅を 260〜600 の整数に丸める。数でない値は 260
pub fn clamp_panel_width(w: f64) -> f64 {
    if w.is_finite() {
        w.round().clamp(MIN_PANEL_WIDTH, MAX_PANEL_WIDTH)
    } else {
        MIN_PANEL_WIDTH
    }
}

/// 作業領域の幅の90％と600のうち小さいほう。ただし300を下回らない
pub fn max_panel_width(work_area_width_phys: u32, scale: f64) -> f64 {
    (work_area_width_phys as f64 * WIDTH_CAP_RATIO / scale).floor().clamp(MIN_PANEL_WIDTH, MAX_PANEL_WIDTH)
}

/// このモニタで使う幅
pub fn panel_width_on(requested: f64, work_area_width_phys: u32, scale: f64) -> f64 {
    clamp_panel_width(requested).min(max_panel_width(work_area_width_phys, scale))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelLayout {
    /// 論理ピクセルの幅（設定の panelWidth をこのモニタで丸めたもの）
    pub width: f64,
    /// 論理ピクセルの高さ
    pub height: f64,
    /// 上限で抑えたので、パネルの中を縦にスクロールさせる
    pub scroll: bool,
}

/// 幅は設定の値（モニタの上限で抑える）、高さは内容から決める
pub fn layout_panel(content_logical: f64, requested_width: f64, work: PhysRect, scale: f64) -> PanelLayout {
    let fit = fit_height(content_logical, work.height, scale);
    PanelLayout { width: panel_width_on(requested_width, work.width, scale), height: fit.height, scroll: fit.scroll }
}

/// 窓が作業領域からはみ出さないように位置を寄せる。作業領域より大きい窓は左上をそろえる
pub fn clamp_into(pos: PhysPos, size: PhysSize, work: PhysRect) -> PhysPos {
    let max_x = (work.right() - size.width as i32).max(work.x);
    let max_y = (work.bottom() - size.height as i32).max(work.y);
    PhysPos { x: pos.x.clamp(work.x, max_x), y: pos.y.clamp(work.y, max_y) }
}

/// トレイアイコンの真上、左右中央に置き、作業領域の中に収める。
/// トレイの位置がまだ分からなければ作業領域の右下に置く
pub fn place_above_tray(tray: Option<PhysRect>, size: PhysSize, work: PhysRect) -> PhysPos {
    let pos = match tray {
        Some(t) => PhysPos {
            x: t.x + t.width as i32 / 2 - size.width as i32 / 2,
            y: t.y - size.height as i32,
        },
        None => PhysPos { x: work.right() - size.width as i32, y: work.bottom() - size.height as i32 },
    };
    clamp_into(pos, size, work)
}

/// 見出し（つかんで動かす所）の高さ（物理 px の目安）。これが作業領域の中になければ、窓を引き戻せない
pub const HEADER_PX: u32 = 40;
/// 見出しが作業領域に最低これだけ（横）かかっていれば、つかめるとみなす
const MIN_GRAB_PX: u32 = 100;

/// 利用者が動かして保存した位置を、いまのモニタ構成で使える位置にして返す。
/// 見出しの帯（窓の上端から HEADER_PX）がいずれかのモニタの作業領域の中（縦は全部、横は MIN_GRAB_PX 以上）に
/// なければ None（外部モニターを外した後など。呼び出し側はトレイの上へ出す）。
/// 使えるときは、その作業領域からはみ出さないように寄せる
pub fn restore_position(saved: PhysPos, size: PhysSize, works: &[PhysRect]) -> Option<PhysPos> {
    let header_h = HEADER_PX.min(size.height) as i32;
    let grab = MIN_GRAB_PX.min(size.width) as i32;
    works
        .iter()
        .find(|w| {
            let overlap = (saved.x + size.width as i32).min(w.right()) - saved.x.max(w.x);
            saved.y >= w.y && saved.y + header_h <= w.bottom() && overlap >= grab
        })
        .map(|w| clamp_into(saved, size, *w))
}

/// Moved の位置が、自分で set_position した位置（±1px の端数は許す）と同じか。
/// 同じなら利用者のドラッグではないので、保存しない
pub fn is_programmatic_move(last_target: Option<PhysPos>, now: PhysPos) -> bool {
    last_target.is_some_and(|t| (t.x - now.x).abs() <= 1 && (t.y - now.y).abs() <= 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelState {
    pub pinned: bool,
    pub visible: bool,
    pub focused: bool,
    /// 最後にフォーカスを失ってからの経過ミリ秒。失ったことがなければ None
    pub blurred_ms_ago: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Focus,
    Hide,
    /// 何もしない（クリックでフォーカスを失って隠れた直後）
    Nothing,
}

/// トレイの左クリックでどうするか。
/// トレイをクリックするとパネルは先にフォーカスを失うので、直前に失ったものは「フォーカスがあった」とみなす
pub fn tray_click_action(s: PanelState) -> TrayAction {
    let just_blurred = s.blurred_ms_ago.is_some_and(|ms| ms < RECENT_BLUR_MS);
    match (s.pinned, s.visible) {
        (false, true) => TrayAction::Hide,
        (false, false) if just_blurred => TrayAction::Nothing,
        (_, false) => TrayAction::Show,
        (true, true) if s.focused || just_blurred => TrayAction::Hide,
        (true, true) => TrayAction::Focus,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_from_the_ui_are_sanitized() {
        assert_eq!(sanitize_measure(512.5), 512.5);
        assert_eq!(sanitize_measure(f64::NAN), 0.0);
        assert_eq!(sanitize_measure(f64::INFINITY), 0.0);
        assert_eq!(sanitize_measure(-3.0), 0.0);
        assert_eq!(sanitize_measure(1e9), MAX_MEASURE);
    }

    const WORK: PhysRect = PhysRect { x: 0, y: 0, width: 1920, height: 1032 };

    #[test]
    fn caps_height_at_ninety_percent_of_work_area() {
        // 作業領域1032px、拡大率1.0 → 上限928
        assert_eq!(fit_height(500.4, 1032, 1.0), PanelFit { height: 501.0, scroll: false });
        assert_eq!(fit_height(1400.0, 1032, 1.0), PanelFit { height: 928.0, scroll: true });
        // 拡大率1.5では物理1548px の90％ = 論理928.8 → 928
        assert_eq!(fit_height(1000.0, 1548, 1.5), PanelFit { height: 928.0, scroll: true });
    }

    #[test]
    fn places_above_tray_and_keeps_bottom_above_taskbar() {
        // タスクバーは y=1032〜1080。トレイは y=1040 にある
        let tray = PhysRect { x: 1700, y: 1040, width: 24, height: 32 };
        let size = PhysSize { width: 300, height: 600 };
        let p = place_above_tray(Some(tray), size, WORK);
        assert_eq!(p, PhysPos { x: 1562, y: 432 });
        // 右端のトレイでは左へ寄せる
        let edge = PhysRect { x: 1900, ..tray };
        assert_eq!(place_above_tray(Some(edge), size, WORK).x, 1620);
    }

    #[test]
    fn falls_back_to_bottom_right_without_tray() {
        let size = PhysSize { width: 300, height: 600 };
        assert_eq!(place_above_tray(None, size, WORK), PhysPos { x: 1620, y: 432 });
    }

    #[test]
    fn clamps_windows_taller_than_work_area_to_top() {
        let size = PhysSize { width: 300, height: 2000 };
        assert_eq!(clamp_into(PhysPos { x: 10, y: 500 }, size, WORK), PhysPos { x: 10, y: 0 });
    }

    #[test]
    fn saved_position_needs_a_reachable_header() {
        let size = PhysSize { width: 440, height: 600 };
        let left = PhysRect { x: -1920, y: 0, width: 1920, height: 1040 };
        let main = PhysRect { x: 0, y: 0, width: 2560, height: 1400 };
        // 左のモニターの中: そのまま
        assert_eq!(restore_position(PhysPos { x: -1000, y: 50 }, size, &[left, main]), Some(PhysPos { x: -1000, y: 50 }));
        // 外部モニターを外した後: 使えない
        assert_eq!(restore_position(PhysPos { x: -1000, y: 50 }, size, &[main]), None);
        // 見出しが作業領域の下（タスクバーの上）にある: 使えない
        assert_eq!(restore_position(PhysPos { x: 100, y: 1390 }, size, &[main]), None);
        // 見出しが上にはみ出している: 使えない
        assert_eq!(restore_position(PhysPos { x: 100, y: -10 }, size, &[main]), None);
        // 横に少しはみ出すだけなら使え、作業領域に寄せる。下にはみ出す胴体も寄せる
        assert_eq!(restore_position(PhysPos { x: 2300, y: 1000 }, size, &[main]), Some(PhysPos { x: 2120, y: 800 }));
        // ほとんど横に出ていれば（つかむ所が残らない）使えない
        assert_eq!(restore_position(PhysPos { x: 2500, y: 100 }, size, &[main]), None);
    }

    #[test]
    fn programmatic_moves_are_recognized_with_one_pixel_slack() {
        let target = PhysPos { x: 100, y: 200 };
        assert!(is_programmatic_move(Some(target), PhysPos { x: 100, y: 200 }));
        assert!(is_programmatic_move(Some(target), PhysPos { x: 101, y: 199 }));
        assert!(!is_programmatic_move(Some(target), PhysPos { x: 150, y: 200 }));
        assert!(!is_programmatic_move(None, PhysPos { x: 100, y: 200 }));
    }

    fn state(pinned: bool, visible: bool, focused: bool, blurred_ms_ago: Option<u64>) -> PanelState {
        PanelState { pinned, visible, focused, blurred_ms_ago }
    }

    #[test]
    fn unpinned_click_toggles_without_reopening_after_blur() {
        assert_eq!(tray_click_action(state(false, true, true, None)), TrayAction::Hide);
        assert_eq!(tray_click_action(state(false, false, false, None)), TrayAction::Show);
        // クリックでフォーカスを失って隠れた直後は、開き直さない
        assert_eq!(tray_click_action(state(false, false, false, Some(40))), TrayAction::Nothing);
        assert_eq!(tray_click_action(state(false, false, false, Some(5_000))), TrayAction::Show);
    }

    #[test]
    fn pinned_click_shows_focuses_or_hides() {
        assert_eq!(tray_click_action(state(true, false, false, None)), TrayAction::Show);
        // 他の窓の裏にある
        assert_eq!(tray_click_action(state(true, true, false, Some(60_000))), TrayAction::Focus);
        assert_eq!(tray_click_action(state(true, true, true, None)), TrayAction::Hide);
        // フォーカスがあったがトレイのクリックで失った直後
        assert_eq!(tray_click_action(state(true, true, false, Some(40))), TrayAction::Hide);
    }

    #[test]
    fn width_is_clamped_to_260_600_and_kept_across_height_fit() {
        assert_eq!(clamp_panel_width(250.0), 260.0);
        assert_eq!(clamp_panel_width(700.0), 600.0);
        assert_eq!(layout_panel(500.0, 450.0, WORK, 1.0), PanelLayout { width: 450.0, height: 500.0, scroll: false });
        // 高さが上限で抑えられても、幅は設定の値のまま（300 に戻らない）
        assert_eq!(layout_panel(1400.0, 450.0, WORK, 1.0), PanelLayout { width: 450.0, height: 928.0, scroll: true });
        assert_eq!(layout_panel(500.0, 700.0, WORK, 1.0).width, 600.0);
    }

    #[test]
    fn width_is_capped_by_small_work_area() {
        // 作業領域の幅1000px、拡大率2.0 → 論理500の90％ = 450
        let small = PhysRect { x: 0, y: 0, width: 1000, height: 700 };
        assert_eq!(layout_panel(300.0, 600.0, small, 2.0).width, 450.0);
        assert_eq!(panel_width_on(600.0, 1000, 2.0), 450.0);
        // 90％が260を割る作業領域でも260を下回らない
        let tiny = PhysRect { x: 0, y: 0, width: 500, height: 700 };
        assert_eq!(layout_panel(300.0, 600.0, tiny, 2.0).width, 260.0);
    }
}
