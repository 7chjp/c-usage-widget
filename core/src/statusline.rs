//! Claude Code の statusLine が渡す JSON（標準入力）から枠の数字を取り出し、ファイルに残す。
//! ログイン情報を使わない取得元。書くのは `<exe> --statusline`、読むのはウィジェット本体。
use crate::quota::{QuotaWindow, WindowKind};
use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 枠1つ分。resets_at が分からなければ None
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatuslineWindow {
    pub used_percentage: f64,
    pub resets_at: Option<DateTime<Utc>>,
}

/// ファイルに残す内容。届いていない枠は None（前に届いた値は取り込むときに残す）
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatuslineStore {
    pub received_at: Option<DateTime<Utc>>,
    pub five_hour: Option<StatuslineWindow>,
    pub seven_day: Option<StatuslineWindow>,
}

/// resets_at は UNIX 秒が正式。ミリ秒（1e11 以上）と RFC 3339 の文字列も受ける
fn parse_reset(v: &serde_json::Value) -> Option<DateTime<Utc>> {
    if let Some(n) = v.as_f64().filter(|n| n.is_finite() && *n > 0.0) {
        let ms = if n >= 1e11 { n as i64 } else { (n * 1000.0) as i64 };
        return Utc.timestamp_millis_opt(ms).single();
    }
    DateTime::parse_from_rfc3339(v.as_str()?).ok().map(|d| d.with_timezone(&Utc))
}

fn parse_window(v: Option<&serde_json::Value>) -> Option<StatuslineWindow> {
    let w = v?;
    let used_percentage = w.get("used_percentage")?.as_f64().filter(|p| p.is_finite())?;
    Some(StatuslineWindow { used_percentage, resets_at: w.get("resets_at").and_then(parse_reset) })
}

/// 入力の rate_limits だけを読む。rate_limits がない、または 5 時間も週も読めなければ None
pub fn parse_rate_limits(json: &str, now: DateTime<Utc>) -> Option<StatuslineStore> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let rl = v.get("rate_limits")?;
    let five_hour = parse_window(rl.get("five_hour"));
    let seven_day = parse_window(rl.get("seven_day"));
    if five_hour.is_none() && seven_day.is_none() {
        return None;
    }
    Some(StatuslineStore { received_at: Some(now), five_hour, seven_day })
}

/// 新しく届いた値を前の保存に重ねる。届かなかった枠は前の値を残す（リセット後は枠ごと消えるので、
/// 残した値は読むときに「リセット済みなら 0%」で扱う）
pub fn merge(prev: Option<StatuslineStore>, new: StatuslineStore) -> StatuslineStore {
    let prev = prev.unwrap_or_default();
    StatuslineStore {
        received_at: new.received_at,
        five_hour: new.five_hour.or(prev.five_hour),
        seven_day: new.seven_day.or(prev.seven_day),
    }
}

/// 保存ファイルを読む。なければ、壊れていれば None
pub fn read_store(path: &Path) -> Option<StatuslineStore> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// リセット時刻を過ぎた枠は 0% にして、次のリセットは分からないものとして返す
pub fn windows_from_store(store: &StatuslineStore, now: DateTime<Utc>) -> Vec<QuotaWindow> {
    [(WindowKind::FiveHour, &store.five_hour), (WindowKind::SevenDay, &store.seven_day)]
        .into_iter()
        .filter_map(|(kind, w)| {
            let w = w.as_ref()?;
            let passed = w.resets_at.is_some_and(|r| r <= now);
            Some(QuotaWindow {
                kind,
                used_percent: if passed { 0.0 } else { w.used_percentage },
                resets_at: if passed { None } else { w.resets_at },
            })
        })
        .collect()
}

/// statusLine として標準出力に出す短い文。例: `Opus 5.5 | 5h 38% | 7d 59%`
pub fn status_text(json: &str, now: DateTime<Utc>, store: Option<&StatuslineStore>) -> String {
    let model = serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|v| v.get("model")?.get("display_name")?.as_str().map(str::to_string));
    let mut parts: Vec<String> = model.into_iter().collect();
    if let Some(store) = store {
        for w in windows_from_store(store, now) {
            let label = if w.kind == WindowKind::FiveHour { "5h" } else { "7d" };
            parts.push(format!("{label} {}%", w.used_percent.clamp(0.0, 100.0).round()));
        }
    }
    if parts.is_empty() { "c-usage-widget".to_string() } else { parts.join(" | ") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 6, 12, 0, 0).unwrap()
    }

    fn input(five_reset: i64, seven_reset: i64) -> String {
        format!(
            r#"{{"model":{{"display_name":"Opus 5.5"}},"rate_limits":{{
              "five_hour":{{"used_percentage":38.4,"resets_at":{five_reset}}},
              "seven_day":{{"used_percentage":59,"resets_at":{seven_reset}}}}}}}"#
        )
    }

    #[test]
    fn parses_both_windows_with_unix_seconds() {
        let r = (now() + Duration::hours(2)).timestamp();
        let s = parse_rate_limits(&input(r, r + 86_400), now()).unwrap();
        assert_eq!(s.received_at, Some(now()));
        assert_eq!(s.five_hour.as_ref().unwrap().used_percentage, 38.4);
        assert_eq!(s.five_hour.as_ref().unwrap().resets_at, Some(now() + Duration::hours(2)));
        assert_eq!(s.seven_day.as_ref().unwrap().resets_at, Some(now() + Duration::hours(2) + Duration::days(1)));
    }

    #[test]
    fn without_rate_limits_returns_none() {
        assert_eq!(parse_rate_limits(r#"{"model":{"display_name":"x"}}"#, now()), None);
        assert_eq!(parse_rate_limits(r#"{"rate_limits":{}}"#, now()), None);
        assert_eq!(parse_rate_limits("not json", now()), None);
    }

    #[test]
    fn only_one_window_is_enough_and_bad_window_is_skipped() {
        let s = parse_rate_limits(r#"{"rate_limits":{"five_hour":{"used_percentage":10},"seven_day":{"used":1}}}"#, now()).unwrap();
        assert_eq!(s.five_hour.unwrap().resets_at, None);
        assert_eq!(s.seven_day, None);
    }

    #[test]
    fn merge_keeps_previous_window_that_did_not_arrive() {
        let prev = parse_rate_limits(&input(1_900_000_000, 1_900_100_000), now()).unwrap();
        let later = now() + Duration::minutes(5);
        let new = parse_rate_limits(r#"{"rate_limits":{"seven_day":{"used_percentage":61,"resets_at":1900100000}}}"#, later).unwrap();
        let m = merge(Some(prev.clone()), new);
        assert_eq!(m.received_at, Some(later));
        assert_eq!(m.five_hour, prev.five_hour);
        assert_eq!(m.seven_day.unwrap().used_percentage, 61.0);
    }

    #[test]
    fn passed_reset_shows_zero_and_future_reset_keeps_value() {
        let store = parse_rate_limits(
            &input((now() - Duration::minutes(1)).timestamp(), (now() + Duration::days(1)).timestamp()),
            now() - Duration::hours(1),
        )
        .unwrap();
        let ws = windows_from_store(&store, now());
        assert_eq!((ws[0].kind, ws[0].used_percent, ws[0].resets_at), (WindowKind::FiveHour, 0.0, None));
        assert_eq!((ws[1].kind, ws[1].used_percent), (WindowKind::SevenDay, 59.0));
        assert!(ws[1].resets_at.is_some());
    }

    #[test]
    fn never_yields_per_model_windows() {
        let store = parse_rate_limits(&input(1_900_000_000, 1_900_100_000), now()).unwrap();
        let kinds: Vec<_> = windows_from_store(&store, now()).iter().map(|w| w.kind).collect();
        assert_eq!(kinds, [WindowKind::FiveHour, WindowKind::SevenDay]);
    }

    #[test]
    fn store_round_trips_through_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("statusline.json");
        assert_eq!(read_store(&p), None);
        let s = parse_rate_limits(&input(1_900_000_000, 1_900_100_000), now()).unwrap();
        crate::config::save_json(&p, &s).unwrap();
        assert_eq!(read_store(&p), Some(s));
        std::fs::write(&p, "broken").unwrap();
        assert_eq!(read_store(&p), None);
    }

    #[test]
    fn status_text_shows_model_and_percentages() {
        let j = input((now() + Duration::hours(1)).timestamp(), (now() + Duration::days(1)).timestamp());
        let store = parse_rate_limits(&j, now()).unwrap();
        assert_eq!(status_text(&j, now(), Some(&store)), "Opus 5.5 | 5h 38% | 7d 59%");
        assert_eq!(status_text("{}", now(), None), "c-usage-widget");
    }
}
