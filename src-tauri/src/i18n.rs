//! トレイのメニュー、ツールチップ、通知の文言。言語は Snapshot と同じ判定済みの値で引く
use chrono::{DateTime, Datelike, Local};
use usage_core::locale::Lang;
use usage_core::quota::WindowKind;

pub struct MenuTexts {
    pub theme_system: &'static str,
    pub theme_terracotta: &'static str,
    pub theme_graphite: &'static str,
    pub theme_neon: &'static str,
    pub theme_amethyst: &'static str,
    pub pinned: &'static str,
    pub always_on_top: &'static str,
    pub autostart: &'static str,
    pub use_login_token: &'static str,
    pub refresh: &'static str,
    pub quit: &'static str,
}

static JA_MENU: MenuTexts = MenuTexts {
    theme_system: "配色: システム",
    theme_terracotta: "配色: テラコッタ",
    theme_graphite: "配色: グラファイト",
    theme_neon: "配色: ネオン",
    theme_amethyst: "配色: アメジスト",
    pinned: "開いたままにする",
    always_on_top: "最前面に表示",
    autostart: "ログオン時に起動",
    use_login_token: "ログイン情報で枠を取得",
    refresh: "今すぐ更新",
    quit: "終了",
};

static EN_MENU: MenuTexts = MenuTexts {
    theme_system: "Colors: System",
    theme_terracotta: "Colors: Terracotta",
    theme_graphite: "Colors: Graphite",
    theme_neon: "Colors: Neon",
    theme_amethyst: "Colors: Amethyst",
    pinned: "Keep open",
    always_on_top: "Always on top",
    autostart: "Start at sign-in",
    use_login_token: "Use login token for limits",
    refresh: "Refresh now",
    quit: "Quit",
};

pub fn menu(lang: Lang) -> &'static MenuTexts {
    match lang {
        Lang::Ja => &JA_MENU,
        Lang::En => &EN_MENU,
    }
}

/// 初めて起動したときの通知。トレイのどこにいるかと、アイコンを常に出しておく方法を伝える
pub fn welcome_body(lang: Lang) -> &'static str {
    match lang {
        Lang::Ja => "タスクトレイに常駐しました。アイコンをクリックするとパネルが開きます。見当たらなければ、タスクバーの右の「^」の中にあります（ドラッグでタスクバーに出しておけます）",
        Lang::En => "Running in the notification area. Click the icon to open the panel. If you can't see it, look under the \"^\" on the taskbar (drag it out to keep it visible)",
    }
}

pub fn app_title(lang: Lang) -> &'static str {
    match lang {
        Lang::Ja => "c-usage-widget",
        Lang::En => "c-usage-widget",
    }
}

pub fn kind_label(lang: Lang, k: WindowKind) -> &'static str {
    match (lang, k) {
        (Lang::Ja, WindowKind::FiveHour) => "5時間枠",
        (Lang::Ja, WindowKind::SevenDay) => "週次枠",
        (Lang::Ja, WindowKind::SevenDayOpus) => "週次枠（Opus）",
        (Lang::Ja, WindowKind::SevenDaySonnet) => "週次枠（Sonnet）",
        (Lang::En, WindowKind::FiveHour) => "5-hour",
        (Lang::En, WindowKind::SevenDay) => "Weekly",
        (Lang::En, WindowKind::SevenDayOpus) => "Weekly (Opus)",
        (Lang::En, WindowKind::SevenDaySonnet) => "Weekly (Sonnet)",
    }
}

/// ツールチップの1枠分（1行）。「5時間枠 75%（14:30 にリセット）」「Weekly 59% (resets Oct 2 (Fri) 21:58)」。
/// used は表示用の使用率。リセットが今日なら時刻だけ、別の日なら日付と曜日も出す。リセット時刻が分からなければ出さない
pub fn tooltip_window(lang: Lang, k: WindowKind, used: f64, resets_at: Option<DateTime<Local>>, now: DateTime<Local>) -> String {
    let when = resets_at.map(|r| {
        let time = r.format("%H:%M");
        if r.date_naive() == now.date_naive() {
            time.to_string()
        } else {
            let wd = r.weekday().num_days_from_sunday() as usize;
            match lang {
                Lang::Ja => format!("{}/{}（{}） {time}", r.month(), r.day(), ["日", "月", "火", "水", "木", "金", "土"][wd]),
                Lang::En => format!(
                    "{} {} ({}) {time}",
                    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][r.month0() as usize],
                    r.day(),
                    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][wd]
                ),
            }
        }
    });
    match (lang, when) {
        (Lang::Ja, Some(w)) => format!("{} {:.0}%（{w} にリセット）", kind_label(lang, k), used),
        (Lang::Ja, None) => format!("{} {:.0}%", kind_label(lang, k), used),
        (Lang::En, Some(w)) => format!("{} {:.0}% (resets {w})", kind_label(lang, k), used),
        (Lang::En, None) => format!("{} {:.0}%", kind_label(lang, k), used),
    }
}

/// 通知の本文。「5時間枠を 80% 使いました」「80% of the 5-hour limit used」
pub fn alert_body(lang: Lang, k: WindowKind, used: f64) -> String {
    match lang {
        Lang::Ja => format!("{}を {:.0}% 使いました", kind_label(lang, k), used),
        Lang::En => format!("{:.0}% of the {} limit used", used, kind_label(lang, k)),
    }
}
