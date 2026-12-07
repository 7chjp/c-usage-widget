use crate::config_migrate::{migrate_sections, migrate_theme, migrate_translucent};
use crate::panel_rules::{clamp_panel_width, PhysPos, DEFAULT_PANEL_WIDTH};
use crate::pricing::{default_price_table, is_old_default_price, ModelPrice, PriceTable};
use crate::project::default_project_roots;
use crate::quota::WindowKind;
use crate::view_prefs::{ListSort, SessionSort, ModelSort, Periods, Tabs, DEFAULT_PROJECT_SORT, DEFAULT_SESSION_SORT};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// テラコッタ（焼き土色）
    #[serde(alias = "claude")]
    Terracotta,
    /// Windows の明暗とアクセント色に合わせる
    System,
    /// 灰色の地
    Graphite,
    /// 黒寄りの地に桃色と水色のネオン
    Neon,
    /// 藍紫の地にラベンダー。淡く光る（旧名 vaporwave、sunset も読める）
    #[serde(alias = "vaporwave", alias = "sunset")]
    Amethyst,
}

/// 色の指定が "#rrggbb" の形なら小文字にして返す。それ以外は None（配色の色を使う）
pub fn valid_hex_color(v: Option<&str>) -> Option<String> {
    let v = v?;
    let ok = v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit());
    ok.then(|| v.to_ascii_lowercase())
}

/// ログを読む間隔として選べる秒数（PC の中のファイルを読むだけなので短くてもよい）
pub const LOG_INTERVALS: [u64; 3] = [30, 60, 300];
/// 枠を取る間隔として選べる秒数。非公式の窓口に問い合わせるので2分より短くはしない
pub const QUOTA_INTERVALS: [u64; 4] = [120, 300, 600, 900];

/// 選べる値でなければ既定値に戻す
pub fn pick_interval(v: u64, allowed: &[u64], default: u64) -> u64 {
    if allowed.contains(&v) { v } else { default }
}

/// 会話とプロジェクトの一覧に出す件数の既定値と上限
pub const DEFAULT_LIST_LIMIT: u64 = 5;
pub const MAX_LIST_LIMIT: u64 = 20;

/// 一覧の件数を 1〜20 に収める（小数は丸める）。数でなければ既定の5件
pub fn clamp_list_limit(v: f64) -> u64 {
    if v.is_finite() {
        v.round().clamp(1.0, MAX_LIST_LIMIT as f64) as u64
    } else {
        DEFAULT_LIST_LIMIT
    }
}

/// listLimit は数でない値（文字列など）でも設定全体を壊れた扱いにせず、既定の5件にする
fn lenient_list_limit<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_f64().map_or(DEFAULT_LIST_LIMIT, clamp_list_limit))
}

/// 背景の不透明度の範囲（0.4〜1.0）。範囲外や数でない値は 1.0 に戻す
pub fn clamp_opacity(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.4, 1.0)
    } else {
        1.0
    }
}

/// 円換算のレート。数でないか 0 以下なら既定の 150 にする
pub fn valid_usd_jpy(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        150.0
    }
}

/// 画面の言語。auto は Windows のロケールに従う（src-tauri が解決する）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    #[default]
    Auto,
    Ja,
    En,
}

/// 金額の通貨。auto は言語に合わせる（日本語は円、英語はドル）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Currency {
    #[default]
    Auto,
    Jpy,
    Usd,
}

/// パネルの欄。枠の欄は常に表示するのでここにはない。宣言順は BTreeMap の並び順でもある
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SectionKey {
    /// 使い方の推移（日別、稼働マス、時間帯）
    Activity,
    /// 内訳（モデル、プロジェクト、会話）
    Breakdown,
    /// キャッシュ（ヒット率と浮いた金額）
    Cache,
    /// 今月と節約額
    Money,
}

impl SectionKey {
    /// 表示順でもある
    pub const ALL: [SectionKey; 4] = [Self::Activity, Self::Breakdown, Self::Cache, Self::Money];

    pub fn default_visible(self) -> bool {
        true
    }
}

pub fn default_sections() -> BTreeMap<SectionKey, bool> {
    SectionKey::ALL.into_iter().map(|k| (k, k.default_visible())).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub theme: Theme,
    /// 空ならレジストリの既定ディストリを使う
    pub wsl_distro: Option<String>,
    pub extra_log_roots: Vec<PathBuf>,
    /// 既定値と同じなら書かない（既定値を後の版で変えたとき、既存の利用者にも届くように）。pricing と projectRoots も同じ
    #[serde(skip_serializing_if = "is_default_thresholds")]
    pub thresholds: BTreeMap<WindowKind, f64>,
    /// 書くのは既定の単価と違うモデルだけ。1つだけ変えた人にも、ほかのモデルの既定値の変更が届くように
    #[serde(skip_serializing_if = "is_default_pricing", serialize_with = "serialize_changed_prices")]
    pub pricing: PriceTable,
    pub autostart: bool,
    pub sections: BTreeMap<SectionKey, bool>,
    /// 円換算のレート
    pub usd_jpy: f64,
    /// プランの月額（米ドル）。空ならプランから判定
    pub plan_monthly_usd: Option<f64>,
    #[serde(skip_serializing_if = "is_default_project_roots")]
    pub project_roots: Vec<String>,
    /// 開いたままにする（フォーカスを失っても自動で隠さない）。保存された設定に鍵がなければ false
    /// （既存の利用者の動作を変えない）。初回起動だけ true にする（`Config::new_install`）
    pub pinned: bool,
    /// 利用者が動かしたパネルの位置（物理座標）。ピン留めの有無によらず覚える。動かしていなければ None（トレイの上に出す）
    pub panel_position: Option<PhysPos>,
    /// パネルを出しておく状態か。×ボタンで隠したときだけ false にし、表示したら true に戻す。
    /// 起動時は pinned かつ panel_visible のときだけ（または初回起動）パネルを出す。
    /// フォーカスを失った自動の非表示では false にしない（ピン留めなしのパネルは毎回その形で隠れるため、
    /// 次の起動でもピン留めの有無で決まる、という意味づけを保つ）。鍵がなければ true
    pub panel_visible: bool,
    pub always_on_top: bool,
    pub language: Language,
    pub currency: Currency,
    /// パネルの幅（論理 px、300〜600）
    pub panel_width: f64,
    /// 欄ごとに選んでいるタブ
    pub tabs: Tabs,
    /// 欄ごとの期間
    pub periods: Periods,
    /// モデル×役割の表の並べ替え
    pub model_sort: ModelSort,
    /// 会話の一覧の並べ方
    pub session_sort: SessionSort,
    /// プロジェクトの一覧の並べ方
    pub project_sort: ListSort,
    /// 会話とプロジェクトの一覧に出す件数（1〜20）
    #[serde(deserialize_with = "lenient_list_limit")]
    pub list_limit: u64,
    /// 背景の不透明度（0.4〜1.0）。1.0 未満なら後ろの画面をぼかして透かす
    pub opacity: f64,
    /// 配色のメインの色（棒グラフ、枠線）を差し替える（"#rrggbb"）。空なら配色のまま
    pub custom_accent: Option<String>,
    /// 配色のサブの色（枠のメーター、今日の印、ピン、見出しの光）を差し替える。空なら配色のまま
    pub custom_sub: Option<String>,
    /// 配色の背景の色を差し替える。文字の色は背景の明るさから画面が決める
    pub custom_background: Option<String>,
    /// ログ（トークン、金額、会話）を読み直す間隔（秒）。LOG_INTERVALS のどれか
    pub log_interval_secs: u64,
    /// 枠（5時間、週次）を取り直す間隔（秒）。QUOTA_INTERVALS のどれか
    pub quota_interval_secs: u64,
    /// Claude Code のログイン情報（このPCのファイル）を読んで枠を取る。既定はオン。オフなら statusline の値だけを使う
    pub use_login_token: bool,
    /// 上の読み取りについての初回のお知らせを見せたか
    pub token_notice_shown: bool,
    /// 枠（5時間、週）の欄を出すか。既定は出す
    pub show_quota: bool,
}

pub fn default_thresholds() -> BTreeMap<WindowKind, f64> {
    BTreeMap::from([(WindowKind::FiveHour, 80.0), (WindowKind::SevenDay, 90.0)])
}

fn is_default_thresholds(v: &BTreeMap<WindowKind, f64>) -> bool {
    *v == default_thresholds()
}

fn changed_prices(v: &PriceTable) -> BTreeMap<&String, &ModelPrice> {
    let defaults = default_price_table();
    v.iter().filter(|(k, p)| defaults.get(*k) != Some(*p)).collect()
}

fn is_default_pricing(v: &PriceTable) -> bool {
    changed_prices(v).is_empty()
}

fn serialize_changed_prices<S: Serializer>(v: &PriceTable, s: S) -> Result<S::Ok, S::Error> {
    changed_prices(v).serialize(s)
}

fn is_default_project_roots(v: &[String]) -> bool {
    v == default_project_roots().as_slice()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            wsl_distro: None,
            extra_log_roots: Vec::new(),
            thresholds: default_thresholds(),
            pricing: default_price_table(),
            autostart: false,
            sections: default_sections(),
            usd_jpy: 150.0,
            plan_monthly_usd: None,
            project_roots: default_project_roots(),
            pinned: false,
            panel_position: None,
            panel_visible: true,
            always_on_top: true,
            language: Language::Auto,
            currency: Currency::Auto,
            panel_width: DEFAULT_PANEL_WIDTH,
            tabs: Tabs::default(),
            periods: Periods::default(),
            model_sort: ModelSort::default(),
            session_sort: DEFAULT_SESSION_SORT,
            project_sort: DEFAULT_PROJECT_SORT,
            list_limit: DEFAULT_LIST_LIMIT,
            opacity: 1.0,
            custom_accent: None,
            custom_sub: None,
            custom_background: None,
            log_interval_secs: 60,
            quota_interval_secs: 300,
            use_login_token: true,
            token_notice_shown: false,
            show_quota: true,
        }
    }
}

impl Config {
    /// 初回起動（設定ファイルがない）の設定。ウィジェットとして常に出しておくため、ピン留めありで始める。
    /// 保存済みの設定の読み込みは `Default`（pinned = false）を土台にするので、既存の利用者は変わらない
    pub fn new_install() -> Self {
        Self { pinned: true, ..Self::default() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LoadOutcome {
    Loaded(Config),
    /// ファイルがない。既定値を保存してよい
    Missing(Config),
    /// 壊れている。既定値で動くが、利用者の編集を消さないよう保存しない
    Invalid(Config),
}

impl LoadOutcome {
    pub fn config(&self) -> &Config {
        match self {
            Self::Loaded(c) | Self::Missing(c) | Self::Invalid(c) => c,
        }
    }
}

/// ユーザー設定をデフォルト値に重ねる。ネストされたマップ（thresholds, pricing, sections）は
/// デフォルトをベースに、ユーザー値を上書きする。その他のフィールドはユーザー値を優先。
fn with_default_entries(config: Config) -> Config {
    // 数でない値と負の値は捨て、その枠は既定値のままにする
    let mut thresholds = default_thresholds();
    for (k, v) in config.thresholds {
        if v.is_finite() && v >= 0.0 {
            thresholds.insert(k, v);
        }
    }

    // 以前の版が書き込んだ既定の単価は捨て、今の既定値を使う（利用者が変えた単価だけを重ねる）
    let mut pricing = default_price_table();
    for (k, v) in config.pricing {
        if !is_old_default_price(&k, &v) {
            pricing.insert(k, v);
        }
    }

    let mut sections = default_sections();
    for (k, v) in config.sections {
        sections.insert(k, v);
    }

    Config {
        thresholds,
        pricing,
        sections,
        usd_jpy: valid_usd_jpy(config.usd_jpy),
        panel_width: clamp_panel_width(config.panel_width),
        periods: config.periods.normalized(),
        opacity: clamp_opacity(config.opacity),
        custom_accent: valid_hex_color(config.custom_accent.as_deref()),
        custom_sub: valid_hex_color(config.custom_sub.as_deref()),
        custom_background: valid_hex_color(config.custom_background.as_deref()),
        log_interval_secs: pick_interval(config.log_interval_secs, &LOG_INTERVALS, 60),
        quota_interval_secs: pick_interval(config.quota_interval_secs, &QUOTA_INTERVALS, 300),
        list_limit: clamp_list_limit(config.list_limit as f64),
        ..config
    }
}

/// 設定や集計のファイルを文字列として読んだ結果
#[derive(Debug, Clone, PartialEq)]
pub enum ReadText {
    Text(String),
    /// ファイルがない
    Missing,
    /// 読めない（権限、他のプロセスのロック、UTF-8 でない中身など）。壊れた扱いにして上書きしない
    Unreadable,
}

/// ファイルをバイト列で読み、先頭の BOM を除いて UTF-8 として解釈する。
/// ファイルがないときだけ Missing にし、それ以外の読み込みの失敗はすべて Unreadable にする
pub fn read_text(path: &Path) -> ReadText {
    match fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ReadText::Missing,
        Err(_) => ReadText::Unreadable,
        Ok(bytes) => {
            let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            match std::str::from_utf8(body) {
                Ok(text) => ReadText::Text(text.to_string()),
                Err(_) => ReadText::Unreadable,
            }
        }
    }
}

/// 型なしの JSON として読み、sections を第4版の欄に読み替えてから Config として読む。
/// どの段で失敗しても壊れた扱いにし、ファイルは書き換えない
pub fn load_config(path: &Path) -> LoadOutcome {
    match read_text(path) {
        ReadText::Missing => LoadOutcome::Missing(Config::new_install()),
        ReadText::Unreadable => LoadOutcome::Invalid(Config::default()),
        ReadText::Text(text) => match serde_json::from_str::<serde_json::Value>(&text)
            .map(migrate_sections)
            .map(migrate_theme)
            .map(migrate_translucent)
            .and_then(serde_json::from_value::<Config>)
        {
            Ok(c) => LoadOutcome::Loaded(with_default_entries(c)),
            Err(_) => LoadOutcome::Invalid(Config::default()),
        },
    }
}

/// 書き込み先と同じディレクトリの一時ファイルへ書いてから rename する。
/// rename は Windows でも既存ファイルを置き換えるので、書き込み中にプロセスが落ちても
/// 元のファイルが壊れた内容で終わることがない
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    let tmp_path = tmp_path_for(path);
    write_synced(&tmp_path, text.as_bytes())?;
    fs::rename(&tmp_path, path)
}

/// 書いた内容をディスクまで書き出してから返す。rename の前に呼び、停電の後に中身が空のファイルが残るのを防ぐ
pub(crate) fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn tmp_path_for(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let out = load_config(&dir.path().join("config.json"));
        assert!(matches!(out, LoadOutcome::Missing(_)));
        let c = out.config();
        assert_eq!((c.theme, c.opacity), (Theme::System, 1.0));
        assert_eq!(c.thresholds.get(&WindowKind::FiveHour), Some(&80.0));
        assert_eq!(c.thresholds.get(&WindowKind::SevenDay), Some(&90.0));
        assert!(!c.autostart);
        assert!(c.pricing.contains_key("claude-sonnet-5"));
    }

    #[test]
    fn legacy_claude_theme_loads_as_terracotta() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"theme":"claude"}"#).unwrap();
        assert_eq!(load_config(&p).config().theme, Theme::Terracotta);
        fs::write(&p, r#"{"theme":"terracotta"}"#).unwrap();
        assert_eq!(load_config(&p).config().theme, Theme::Terracotta);
    }

    #[test]
    fn saved_autostart_true_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"autostart":true}"#).unwrap();
        assert!(load_config(&p).config().autostart);
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"theme":"warm","thresholds":{"fiveHour":70}}"#).unwrap();
        let out = load_config(&p);
        let c = out.config();
        assert!(matches!(out, LoadOutcome::Loaded(_)));
        assert_eq!((c.theme, c.opacity), (Theme::Terracotta, 1.0));
        assert_eq!(c.thresholds.get(&WindowKind::FiveHour), Some(&70.0));
        assert!(!c.autostart);
    }

    #[test]
    fn broken_file_is_reported_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, "{ broken").unwrap();
        assert!(matches!(load_config(&p), LoadOutcome::Invalid(_)));
        assert_eq!(fs::read_to_string(&p).unwrap(), "{ broken");
    }

    #[test]
    fn bom_at_start_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, b"\xEF\xBB\xBF{\"theme\":\"neon\"}").unwrap();
        let out = load_config(&p);
        assert!(matches!(out, LoadOutcome::Loaded(_)));
        assert_eq!(out.config().theme, Theme::Neon);
    }

    #[test]
    fn non_utf8_file_is_invalid_and_left_as_is() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        // Shift_JIS の「開発」を含む
        let bytes: &[u8] = b"{\"projectRoots\":[\"\x8a\x4a\x94\xad\"]}";
        fs::write(&p, bytes).unwrap();
        assert!(matches!(load_config(&p), LoadOutcome::Invalid(_)));
        assert_eq!(fs::read(&p).unwrap(), bytes);
    }

    #[test]
    fn unreadable_path_is_invalid_not_missing() {
        // ディレクトリはあるが読めない（ファイルでない）: ない扱いにしない
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::create_dir(&p).unwrap();
        assert!(matches!(load_config(&p), LoadOutcome::Invalid(_)));
        assert_eq!(read_text(&p), ReadText::Unreadable);
    }

    #[test]
    fn defaults_for_pricing_project_roots_and_thresholds_are_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        let c = Config::default();
        save_json(&p, &c).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        for key in ["\"pricing\"", "\"projectRoots\"", "\"thresholds\""] {
            assert!(!text.contains(key), "{key}");
        }
        assert!(text.contains("\"theme\""));
        assert_eq!(load_config(&p).config(), &c);
    }

    #[test]
    fn changed_pricing_project_roots_and_thresholds_are_written() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        let mut thresholds = default_thresholds();
        thresholds.insert(WindowKind::FiveHour, 50.0);
        let c = Config { thresholds, project_roots: vec!["src".into()], ..Config::default() };
        save_json(&p, &c).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"projectRoots\""));
        assert!(text.contains("\"thresholds\""));
        assert!(!text.contains("\"pricing\""));
        assert_eq!(load_config(&p).config(), &c);
    }

    #[test]
    fn save_json_leaves_no_tmp_file_and_writes_new_content() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        let c = Config { theme: Theme::Neon, ..Config::default() };
        save_json(&p, &c).unwrap();
        assert!(!tmp_path_for(&p).exists());
        let text = fs::read_to_string(&p).unwrap();
        assert_eq!(text, serde_json::to_string_pretty(&c).unwrap());
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("config.json");
        let c = Config { theme: Theme::Amethyst, opacity: 0.7, ..Config::default() };
        save_json(&p, &c).unwrap();
        assert_eq!(load_config(&p).config(), &c);
    }

    #[test]
    fn partial_thresholds_keep_other_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"thresholds":{"fiveHour":70}}"#).unwrap();
        let out = load_config(&p);
        let c = out.config();
        assert_eq!(c.thresholds.get(&WindowKind::FiveHour), Some(&70.0));
        assert_eq!(c.thresholds.get(&WindowKind::SevenDay), Some(&90.0));
    }

    #[test]
    fn only_changed_prices_are_written() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        let mut c = Config::default();
        c.pricing.insert("claude-sonnet-5".into(), ModelPrice::new(9.0, 9.0, 0.9));
        c.pricing.insert("my-model".into(), ModelPrice::new(1.0, 2.0, 0.1));
        save_json(&p, &c).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let keys: Vec<&String> = v["pricing"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["claude-sonnet-5", "my-model"]);
        // 読み直すと、書かなかったモデルは既定の単価に戻り、元と同じになる
        assert_eq!(load_config(&p).config(), &c);
    }

    #[test]
    fn partial_pricing_keeps_other_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(
            &p,
            r#"{"pricing":{"claude-sonnet-5":{"input":9,"output":9,"cacheWrite5m":9,"cacheWrite1h":9,"cacheRead":9}}}"#,
        ).unwrap();
        let out = load_config(&p);
        let c = out.config();
        assert_eq!(
            c.pricing.get("claude-sonnet-5").map(|x| x.input),
            Some(9.0)
        );
        assert!(c.pricing.contains_key("claude-opus-5-5"));
        assert_eq!(
            c.pricing.get("claude-opus-5-5").map(|x| x.input),
            Some(4.0)
        );
    }

    #[test]
    fn v2_defaults() {
        let c = Config::default();
        assert_eq!(c.usd_jpy, 150.0);
        assert_eq!(c.plan_monthly_usd, None);
        assert!(!c.pinned);
        assert_eq!(c.panel_position, None);
        assert!(c.always_on_top);
        assert_eq!(c.project_roots[0], "projects");
        let visible: Vec<_> = c.sections.iter().filter(|(_, v)| **v).map(|(k, _)| *k).collect();
        assert_eq!(visible, [SectionKey::Activity, SectionKey::Breakdown, SectionKey::Cache, SectionKey::Money]);
        assert_eq!((c.language, c.currency, c.panel_width), (Language::Auto, Currency::Auto, 440.0));
    }

    #[test]
    fn partial_sections_keep_other_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"sections":{"money":false}}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert_eq!(c.sections.get(&SectionKey::Money), Some(&false));
        assert_eq!(c.sections.get(&SectionKey::Activity), Some(&true));
        assert_eq!(c.sections.get(&SectionKey::Breakdown), Some(&true));
        assert_eq!(c.sections.get(&SectionKey::Cache), Some(&true));
        assert_eq!(c.sections.len(), 4);
    }

    #[test]
    fn v1_config_file_still_loads_with_v2_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"theme":"fluent","wslDistro":null,"extraLogRoots":[],"autostart":false}"#).unwrap();
        let out = load_config(&p);
        assert!(matches!(out, LoadOutcome::Loaded(_)));
        assert!(out.config().always_on_top);
        assert_eq!(out.config().sections, default_sections());
    }

    #[test]
    fn missing_file_starts_pinned_but_old_config_without_pinned_key_stays_unpinned() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        let out = load_config(&p);
        assert!(matches!(out, LoadOutcome::Missing(_)));
        assert!(out.config().pinned);
        assert!(out.config().panel_visible);
        fs::write(&p, r#"{"theme":"neon","autostart":true}"#).unwrap();
        let out = load_config(&p);
        assert!(matches!(out, LoadOutcome::Loaded(_)));
        assert!(!out.config().pinned);
        assert!(out.config().panel_visible);
        // 明示した値はそのまま
        fs::write(&p, r#"{"pinned":true,"panelVisible":false}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert!(c.pinned);
        assert!(!c.panel_visible);
    }

    #[test]
    fn panel_position_round_trips_as_physical_xy() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        let c = Config { pinned: true, panel_position: Some(PhysPos { x: -1500, y: 200 }), ..Config::default() };
        save_json(&p, &c).unwrap();
        assert!(fs::read_to_string(&p).unwrap().contains("\"panelPosition\": {\n    \"x\": -1500"));
        assert_eq!(load_config(&p).config(), &c);
    }

    #[test]
    fn v2_config_file_loads_with_v3_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(
            &p,
            r#"{"theme":"warm","sections":{"tokens":true,"breakdown":false,"projects":false,"models":true,"sessions":false,"month":true,"heatmap":false},"usdJpy":150,"pinned":true,"panelPosition":{"x":10,"y":20},"alwaysOnTop":true}"#,
        )
        .unwrap();
        let out = load_config(&p);
        assert!(matches!(out, LoadOutcome::Loaded(_)));
        let c = out.config();
        assert_eq!(c.language, Language::Auto);
        assert_eq!(c.currency, Currency::Auto);
        assert_eq!(c.panel_width, 440.0);
        assert_eq!(c.sections.get(&SectionKey::Activity), Some(&true));
        assert!(c.pinned);
        assert_eq!((c.theme, c.opacity), (Theme::Terracotta, 1.0));
    }

    #[test]
    fn opacity_and_new_themes_load() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"theme":"neon","opacity":0.1,"showProjects":false}"#).unwrap();
        let c = load_config(&p).config().clone();
        // 以前の版が書いた showProjects は読み飛ばす
        assert_eq!((c.theme, c.opacity), (Theme::Neon, 0.4));
        fs::write(&p, r#"{"theme":"sunset"}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert_eq!((c.theme, c.opacity), (Theme::Amethyst, 1.0));
        // 旧名 vaporwave も同じ配色に読み替える
        fs::write(&p, r#"{"theme":"vaporwave"}"#).unwrap();
        assert_eq!(load_config(&p).config().theme, Theme::Amethyst);
        // 新しい名前もそのまま読める
        fs::write(&p, r#"{"theme":"amethyst"}"#).unwrap();
        assert_eq!(load_config(&p).config().theme, Theme::Amethyst);
        assert_eq!(clamp_opacity(f64::NAN), 1.0);
    }

    #[test]
    fn custom_colors_accept_only_hex() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r##"{"customAccent":"#FF3CAC","customBackground":"red"}"##).unwrap();
        let c = load_config(&p).config().clone();
        assert_eq!(c.custom_accent.as_deref(), Some("#ff3cac"));
        assert_eq!(c.custom_background, None);
        assert_eq!(valid_hex_color(Some("#12345")), None);
        assert_eq!(valid_hex_color(Some("#12345g")), None);
    }

    #[test]
    fn bad_usd_jpy_and_thresholds_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        // JSON では NaN や無限大を書けないので、数でない値は関数で確かめる
        for raw in ["0", "-1"] {
            fs::write(&p, format!(r#"{{"usdJpy":{raw}}}"#)).unwrap();
            let out = load_config(&p);
            assert!(matches!(out, LoadOutcome::Loaded(_)), "{raw}");
            assert_eq!(out.config().usd_jpy, 150.0, "{raw}");
        }
        fs::write(&p, r#"{"usdJpy":142.5,"thresholds":{"fiveHour":-5,"sevenDay":70,"sevenDayOpus":-0.5}}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert_eq!(c.usd_jpy, 142.5);
        assert_eq!(c.thresholds, BTreeMap::from([(WindowKind::FiveHour, 80.0), (WindowKind::SevenDay, 70.0)]));
        assert_eq!(valid_usd_jpy(f64::NAN), 150.0);
        assert_eq!(valid_usd_jpy(f64::INFINITY), 150.0);
    }

    #[test]
    fn panel_width_is_clamped_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        for (raw, want) in [("250", 260.0), ("700", 600.0), ("450.4", 450.0), ("-50", 260.0), ("1e9", 600.0)] {
            fs::write(&p, format!(r#"{{"panelWidth":{raw}}}"#)).unwrap();
            let out = load_config(&p);
            assert!(matches!(out, LoadOutcome::Loaded(_)), "{raw}");
            assert_eq!(out.config().panel_width, want, "{raw}");
        }
    }

    #[test]
    fn language_and_currency_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"language":"en","currency":"jpy"}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert_eq!((c.language, c.currency), (Language::En, Currency::Jpy));
        save_json(&p, &c).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"language\": \"en\""));
        assert!(text.contains("\"currency\": \"jpy\""));
        assert!(text.contains("\"panelWidth\": 440.0"));
    }

    #[test]
    fn refresh_intervals_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"logIntervalSecs":30,"quotaIntervalSecs":60}"#).unwrap();
        let c = load_config(&p).config().clone();
        // 枠の1分は選べないので既定の5分に戻す
        assert_eq!((c.log_interval_secs, c.quota_interval_secs), (30, 300));
        fs::write(&p, r#"{}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert_eq!((c.log_interval_secs, c.quota_interval_secs), (60, 300));
    }

    #[test]
    fn list_limit_is_clamped_and_non_numbers_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        for (raw, want) in [("7", 7), ("0", 1), ("-3", 1), ("21", 20), ("1e9", 20), ("12.6", 13), ("\"ten\"", 5), ("null", 5), ("[3]", 5)] {
            fs::write(&p, format!(r#"{{"listLimit":{raw}}}"#)).unwrap();
            let out = load_config(&p);
            assert!(matches!(out, LoadOutcome::Loaded(_)), "{raw}");
            assert_eq!(out.config().list_limit, want, "{raw}");
        }
        fs::write(&p, "{}").unwrap();
        let c = load_config(&p).config().clone();
        assert_eq!((c.list_limit, c.session_sort, c.project_sort), (5, SessionSort::Recent, ListSort::Cost));
        assert_eq!(clamp_list_limit(f64::NAN), 5);
    }

    #[test]
    fn list_sorts_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"sessionSort":"tokens","projectSort":"recent","listLimit":20}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert_eq!((c.session_sort, c.project_sort, c.list_limit), (SessionSort::Tokens, ListSort::Recent, 20));
        save_json(&p, &c).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"sessionSort\": \"tokens\""));
        assert!(text.contains("\"listLimit\": 20"));
    }

    #[test]
    fn token_fields_default_and_old_config_loads_with_them() {
        let c = Config::default();
        assert!(c.use_login_token);
        assert!(!c.token_notice_shown);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        // 旧い設定ファイルには両方のキーがない。トークンは既定のオン、お知らせは未表示
        fs::write(&p, r#"{"theme":"graphite","autostart":true}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert!(c.use_login_token);
        assert!(!c.token_notice_shown);
        assert!(c.autostart);
    }

    #[test]
    fn show_quota_defaults_on_and_off_is_kept() {
        assert!(Config::default().show_quota);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"theme":"graphite"}"#).unwrap();
        assert!(load_config(&p).config().show_quota);
        fs::write(&p, r#"{"showQuota":false}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert!(!c.show_quota);
        save_json(&p, &c).unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["showQuota"], false);
    }

    #[test]
    fn token_fields_round_trip_and_off_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"useLoginToken":false,"tokenNoticeShown":true}"#).unwrap();
        let c = load_config(&p).config().clone();
        assert!(!c.use_login_token);
        assert!(c.token_notice_shown);
        save_json(&p, &c).unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["useLoginToken"], false);
        assert_eq!(v["tokenNoticeShown"], true);
    }
}
