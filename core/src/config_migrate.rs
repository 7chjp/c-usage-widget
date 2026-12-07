//! 古い config.json の読み替え。第3版までの sections を第4版の欄に、第5版までのテーマを配色と半透明に

use serde_json::{Map, Value};

/// 第4版の欄と、その表示を決める元のキー（第4版のキー自身を含む）
const GROUPS: [(&str, &[&str]); 4] = [
    ("activity", &["activity", "tokens", "calendar", "heatmap"]),
    ("breakdown", &["breakdown", "projects", "models", "sessions"]),
    ("cache", &["cache"]),
    ("money", &["money", "month"]),
];

/// 書かれている元のキーの論理和で新しい表を作る。書かれていない欄は入れない（既定値で補う）。
/// 真偽値でない値か、どの欄の元でもないキーがあれば None（読み替えない）
fn migrated(old: &Map<String, Value>) -> Option<Map<String, Value>> {
    if old.keys().any(|k| !GROUPS.iter().any(|(_, sources)| sources.contains(&k.as_str()))) {
        return None;
    }
    let mut new = Map::new();
    for (key, sources) in GROUPS {
        let mut seen: Option<bool> = None;
        for s in sources {
            match old.get(*s) {
                None => {}
                Some(Value::Bool(b)) => seen = Some(seen.unwrap_or(false) || *b),
                Some(_) => return None,
            }
        }
        if let Some(v) = seen {
            new.insert(key.to_string(), Value::Bool(v));
        }
    }
    Some(new)
}

/// config.json を型なしで読んだ値の sections を、第4版の欄（activity、breakdown、money）に読み替える。
/// sections がないか表でないとき、読み替えられない値があるときは手を付けない（後の Config の読み込みで失敗させる）
pub fn migrate_sections(mut root: Value) -> Value {
    let new = match root.get("sections") {
        Some(Value::Object(old)) => migrated(old),
        _ => None,
    };
    if let Some(n) = new {
        root["sections"] = Value::Object(n);
    }
    root
}

/// 第5版までのテーマの名前と、それに当たる配色と半透明。
/// 第5版までの "vaporwave"（今の neon）は、今の amethyst（旧 vaporwave）と名前が同じで見分けられないので読み替えない
const OLD_THEMES: [(&str, &str, bool); 5] = [
    ("warm", "terracotta", false),
    ("fluent", "system", false),
    ("acrylic", "graphite", true),
    ("acrylicWarm", "terracotta", true),
    ("vaporwaveSunset", "amethyst", true),
];

/// theme が第5版までの名前なら、配色の名前と translucent に読み替える。
/// translucent がすでに書かれているとき（新しい版が書いたファイル）は手を付けない
pub fn migrate_theme(mut root: Value) -> Value {
    if root.get("translucent").is_some() {
        return root;
    }
    let old = root.get("theme").and_then(Value::as_str).map(str::to_string);
    if let Some((_, palette, translucent)) = OLD_THEMES.iter().find(|(name, _, _)| Some(*name) == old.as_deref()) {
        root["theme"] = Value::String(palette.to_string());
        root["translucent"] = Value::Bool(*translucent);
    }
    root
}

/// 半透明の既定の不透明度。以前の半透明のテーマに近い見た目になる
const TRANSLUCENT_OPACITY: f64 = 0.6;

/// 第6版の途中にあった translucent を不透明度に読み替える。半透明で不透明度が 1.0 のままなら 0.6 にし、
/// translucent は消す（不透明度が 1.0 未満なら半透明とみなすので、別の項目は要らない）
pub fn migrate_translucent(mut root: Value) -> Value {
    let Some(obj) = root.as_object_mut() else { return root };
    if let Some(Value::Bool(true)) = obj.remove("translucent") {
        let opaque = obj.get("opacity").and_then(Value::as_f64).is_none_or(|o| o >= 1.0);
        if opaque {
            obj.insert("opacity".into(), TRANSLUCENT_OPACITY.into());
        }
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{load_config, save_json, Config, Currency, Language, LoadOutcome, SectionKey, Theme};
    use crate::panel_rules::PhysPos;
    use crate::view_prefs::{ActivityTab, BreakdownTab, ModelSort, PeriodKey, Periods, SortKey, Tabs};
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::fs;

    /// 書いた内容を読み、結果と、読んだ後のファイルの中身を返す
    fn load(text: &str) -> (LoadOutcome, String) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, text).unwrap();
        let out = load_config(&p);
        (out, fs::read_to_string(&p).unwrap())
    }

    fn visible(c: &Config) -> (bool, bool, bool) {
        let get = |k: SectionKey| *c.sections.get(&k).unwrap();
        (get(SectionKey::Activity), get(SectionKey::Breakdown), get(SectionKey::Money))
    }

    const V3: &str = r#"{"theme":"warm","pinned":true,"panelPosition":{"x":-1500,"y":200},"panelWidth":450,
        "language":"en","currency":"jpy","alwaysOnTop":false,"usdJpy":155,
        "sections":{"tokens":false,"calendar":true,"breakdown":false,"projects":false,"models":false,
                    "sessions":false,"month":false,"heatmap":false}}"#;

    #[test]
    fn v3_file_keeps_settings_and_maps_calendar_to_activity() {
        let (out, _) = load(V3);
        assert!(matches!(out, LoadOutcome::Loaded(_)));
        let c = out.config();
        assert_eq!((c.theme, c.opacity), (Theme::Terracotta, 1.0));
        assert!(c.pinned);
        assert_eq!(c.panel_position, Some(PhysPos { x: -1500, y: 200 }));
        assert_eq!(c.panel_width, 450.0);
        assert_eq!((c.language, c.currency), (Language::En, Currency::Jpy));
        assert!(!c.always_on_top);
        assert_eq!(c.usd_jpy, 155.0);
        assert_eq!(visible(c), (true, false, false));
        // 古い版にない cache は既定（表示）で補う
        assert_eq!(c.sections.len(), 4);
        assert_eq!(c.sections.get(&SectionKey::Cache), Some(&true));
        assert_eq!((c.tabs, c.periods, c.model_sort), (Tabs::default(), Periods::default(), ModelSort::default()));
        // 保存し直すと新しいキーだけになる
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        save_json(&p, c).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"activity\": true"));
        assert!(!text.contains("\"calendar\""));
        assert!(text.contains("\"modelSort\""));
    }

    #[test]
    fn models_alone_turns_on_breakdown() {
        let (out, _) = load(
            r#"{"sections":{"tokens":false,"calendar":false,"heatmap":false,"breakdown":false,
                "projects":false,"models":true,"sessions":false,"month":false}}"#,
        );
        assert!(matches!(out, LoadOutcome::Loaded(_)));
        assert_eq!(visible(out.config()), (false, true, false));
    }

    #[test]
    fn missing_old_keys_fall_back_to_defaults() {
        let (out, _) = load(r#"{"sections":{"heatmap":true}}"#);
        assert_eq!(visible(out.config()), (true, true, true));
        let (out, _) = load(r#"{"sections":{"tokens":false,"month":false}}"#);
        assert_eq!(visible(out.config()), (false, true, false));
    }

    #[test]
    fn v4_config_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        let c = Config {
            sections: BTreeMap::from([(SectionKey::Activity, false), (SectionKey::Breakdown, true), (SectionKey::Cache, false), (SectionKey::Money, true)]),
            tabs: Tabs { activity: ActivityTab::Hourly, breakdown: BreakdownTab::Sessions },
            periods: Periods { daily: PeriodKey::D90, hourly: PeriodKey::D90, breakdown: PeriodKey::D30, cache: PeriodKey::D365 },
            model_sort: ModelSort { key: SortKey::Turns, desc: false },
            ..Config::default()
        };
        save_json(&p, &c).unwrap();
        let out = load_config(&p);
        assert!(matches!(out, LoadOutcome::Loaded(_)));
        assert_eq!(out.config(), &c);
    }

    #[test]
    fn hourly_seven_days_reads_as_thirty() {
        let (out, _) = load(r#"{"periods":{"hourly":"7d"}}"#);
        assert_eq!(out.config().periods, Periods { daily: PeriodKey::D7, hourly: PeriodKey::D30, breakdown: PeriodKey::D7, cache: PeriodKey::D30 });
    }

    #[test]
    fn cache_key_is_kept_when_old_keys_are_migrated_alongside() {
        // 古い欄のキーと cache が混ざっていても、cache の指定は捨てない。古い欄は論理和で読み替える
        let (out, _) = load(r#"{"sections":{"tokens":false,"calendar":true,"cache":false}}"#);
        let c = out.config();
        assert_eq!(c.sections.get(&SectionKey::Cache), Some(&false));
        assert_eq!(c.sections.get(&SectionKey::Activity), Some(&true));
    }

    #[test]
    fn unknown_values_are_invalid_and_file_is_kept() {
        for text in [
            r#"{"theme":"warm","periods":{"daily":"14d"}}"#,
            r#"{"theme":"warm","sections":{"tokens":"yes"}}"#,
            r#"{"theme":"warm","sections":{"weather":true}}"#,
            r#"{"theme":"warm","modelSort":{"key":"price"}}"#,
            r#"{"theme":"warm","sections":3}"#,
            r#"[1,2]"#,
        ] {
            let (out, after) = load(text);
            assert!(matches!(out, LoadOutcome::Invalid(_)), "{text}");
            assert_eq!(after, text, "{text}");
        }
    }

    #[test]
    fn migrate_leaves_other_shapes_alone() {
        assert_eq!(migrate_sections(json!({ "sections": 3 })), json!({ "sections": 3 }));
        assert_eq!(migrate_sections(json!({ "theme": "warm" })), json!({ "theme": "warm" }));
        assert_eq!(
            migrate_sections(json!({ "sections": { "activity": false, "month": true } })),
            json!({ "sections": { "activity": false, "money": true } })
        );
    }

    #[test]
    fn old_themes_become_palette_and_translucency() {
        let cases = [
            ("warm", Theme::Terracotta, 1.0),
            ("fluent", Theme::System, 1.0),
            ("acrylic", Theme::Graphite, 0.6),
            ("acrylicWarm", Theme::Terracotta, 0.6),
            ("vaporwaveSunset", Theme::Amethyst, 0.6),
        ];
        for (old, theme, opacity) in cases {
            let (out, text) = load(&format!(r#"{{"theme":"{old}"}}"#));
            assert!(matches!(out, LoadOutcome::Loaded(_)), "{old}");
            assert_eq!((out.config().theme, out.config().opacity), (theme, opacity), "{old}");
            // 読むだけではファイルを書き換えない
            assert_eq!(text, format!(r#"{{"theme":"{old}"}}"#));
        }
    }

    #[test]
    fn translucent_flag_becomes_opacity() {
        let (out, _) = load(r#"{"theme":"claude","translucent":true}"#);
        assert_eq!((out.config().theme, out.config().opacity), (Theme::Terracotta, 0.6));
        // 不透明度を下げてあればそのまま
        let (out, _) = load(r#"{"theme":"neon","translucent":true,"opacity":0.8}"#);
        assert_eq!(out.config().opacity, 0.8);
        let (out, _) = load(r#"{"theme":"neon","translucent":false}"#);
        assert_eq!(out.config().opacity, 1.0);
    }
}
