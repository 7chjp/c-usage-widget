use crate::quota::QuotaWindow;
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Pace {
    TooEarly,
    OnTrack { projected_percent: f64 },
    WillExhaust { projected_percent: f64, exhaust_at: DateTime<Utc> },
}

/// 今の勢いが続くと仮定して、リセット時点の利用率と枯渇時刻を予測する。
/// 経過率が10％未満、利用が0、リセット時刻を過ぎている、リセット時刻が分からない場合は予測しない。
pub fn predict(w: &QuotaWindow, now: DateTime<Utc>) -> Pace {
    let Some(resets_at) = w.resets_at else { return Pace::TooEarly };
    let len = w.kind.length().num_seconds() as f64;
    let remaining = (resets_at - now).num_seconds() as f64;
    let elapsed = len - remaining;
    if remaining <= 0.0 || elapsed < len * 0.1 || w.used_percent <= 0.0 {
        return Pace::TooEarly;
    }
    let projected_percent = w.used_percent * len / elapsed;
    if projected_percent <= 100.0 {
        return Pace::OnTrack { projected_percent };
    }
    let start = resets_at - w.kind.length();
    let exhaust_after_secs = elapsed * 100.0 / w.used_percent;
    Pace::WillExhaust {
        projected_percent,
        exhaust_at: start + Duration::milliseconds((exhaust_after_secs * 1000.0).round() as i64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quota::{QuotaWindow, WindowKind};
    use chrono::{Duration, TimeZone, Utc, DateTime};

    fn reset() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 10, 0, 0).unwrap()
    }

    fn five_hour(used: f64) -> QuotaWindow {
        QuotaWindow { kind: WindowKind::FiveHour, used_percent: used, resets_at: Some(reset()) }
    }

    #[test]
    fn too_early_below_ten_percent_elapsed() {
        // 経過15分 = 5%
        let now = reset() - Duration::minutes(285);
        assert_eq!(predict(&five_hour(30.0), now), Pace::TooEarly);
    }

    #[test]
    fn predicts_from_exactly_ten_percent_elapsed() {
        // 経過30分 = 10%、利用5% → 予測50%
        let now = reset() - Duration::minutes(270);
        assert_eq!(predict(&five_hour(5.0), now), Pace::OnTrack { projected_percent: 50.0 });
    }

    #[test]
    fn computes_exhaustion_time() {
        // 経過2.5時間 = 50%、利用60% → 予測120%、開始から 2.5h × 100/60 = 4h10m で尽きる
        let now = reset() - Duration::minutes(150);
        let start = reset() - Duration::hours(5);
        match predict(&five_hour(60.0), now) {
            Pace::WillExhaust { projected_percent, exhaust_at } => {
                assert!((projected_percent - 120.0).abs() < 1e-9);
                assert_eq!(exhaust_at, start + Duration::minutes(250));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn no_prediction_without_usage_or_after_reset() {
        let mid = reset() - Duration::minutes(150);
        assert_eq!(predict(&five_hour(0.0), mid), Pace::TooEarly);
        assert_eq!(predict(&five_hour(50.0), reset() + Duration::minutes(1)), Pace::TooEarly);
    }

    #[test]
    fn no_prediction_without_reset_time() {
        let w = QuotaWindow { resets_at: None, ..five_hour(60.0) };
        assert_eq!(predict(&w, reset() - Duration::minutes(150)), Pace::TooEarly);
    }

    #[test]
    fn serializes_for_ui() {
        let json = serde_json::to_string(&Pace::OnTrack { projected_percent: 80.0 }).unwrap();
        assert_eq!(json, r#"{"status":"onTrack","projectedPercent":80.0}"#);
    }
}
