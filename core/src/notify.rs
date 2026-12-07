use crate::quota::{QuotaWindow, WindowKind};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 枠ごとに、通知済みの周期の resets_at を覚える
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct NotifiedState {
    pub notified: BTreeMap<WindowKind, DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    pub kind: WindowKind,
    pub used_percent: f64,
    pub resets_at: DateTime<Utc>,
}

/// API 呼び出しごとに resets_at が数秒ずれても同じ周期とみなす幅
const SAME_PERIOD_TOLERANCE_MINUTES: i64 = 10;

fn same_period(a: DateTime<Utc>, b: DateTime<Utc>) -> bool {
    (a - b).num_seconds().abs() < Duration::minutes(SAME_PERIOD_TOLERANCE_MINUTES).num_seconds()
}

/// リセットの時刻が分からない枠は通知しない（周期を見分けられず、取得のたびに通知してしまうため）
pub fn due_alerts(
    windows: &[QuotaWindow],
    thresholds: &BTreeMap<WindowKind, f64>,
    state: &NotifiedState,
) -> Vec<Alert> {
    windows
        .iter()
        .filter(|w| thresholds.get(&w.kind).is_some_and(|t| w.used_percent >= *t))
        .filter_map(|w| w.resets_at.map(|r| (w, r)))
        .filter(|(w, r)| !state.notified.get(&w.kind).is_some_and(|prev| same_period(*prev, *r)))
        .map(|(w, r)| Alert { kind: w.kind, used_percent: w.used_percent, resets_at: r })
        .collect()
}

pub fn mark_notified(state: &NotifiedState, alerts: &[Alert]) -> NotifiedState {
    let mut notified = state.notified.clone();
    for a in alerts {
        notified.insert(a.kind, a.resets_at);
    }
    NotifiedState { notified }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quota::{QuotaWindow, WindowKind};
    use chrono::{Duration, TimeZone, Utc, DateTime};
    use std::collections::BTreeMap;

    fn thresholds() -> BTreeMap<WindowKind, f64> {
        BTreeMap::from([(WindowKind::FiveHour, 80.0), (WindowKind::SevenDay, 90.0)])
    }

    fn reset() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 10, 0, 0).unwrap()
    }

    fn w(kind: WindowKind, used: f64, resets_at: DateTime<Utc>) -> QuotaWindow {
        QuotaWindow { kind, used_percent: used, resets_at: Some(resets_at) }
    }

    #[test]
    fn alerts_only_windows_over_threshold() {
        let ws = [w(WindowKind::FiveHour, 81.0, reset()), w(WindowKind::SevenDay, 89.0, reset()),
                  w(WindowKind::SevenDaySonnet, 99.0, reset())];
        let alerts = due_alerts(&ws, &thresholds(), &NotifiedState::default());
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, WindowKind::FiveHour);
    }

    #[test]
    fn window_without_reset_time_is_not_notified() {
        let ws = [QuotaWindow { resets_at: None, ..w(WindowKind::FiveHour, 95.0, reset()) }];
        assert!(due_alerts(&ws, &thresholds(), &NotifiedState::default()).is_empty());
    }

    #[test]
    fn notifies_once_per_period_even_if_reset_time_jitters() {
        let first = [w(WindowKind::FiveHour, 81.0, reset())];
        let state = mark_notified(&NotifiedState::default(), &due_alerts(&first, &thresholds(), &NotifiedState::default()));
        let jittered = [w(WindowKind::FiveHour, 95.0, reset() + Duration::seconds(7))];
        assert!(due_alerts(&jittered, &thresholds(), &state).is_empty());
    }

    #[test]
    fn notifies_again_in_next_period() {
        let state = mark_notified(&NotifiedState::default(), &[Alert {
            kind: WindowKind::FiveHour, used_percent: 81.0, resets_at: reset() }]);
        let next = [w(WindowKind::FiveHour, 81.0, reset() + Duration::hours(5))];
        assert_eq!(due_alerts(&next, &thresholds(), &state).len(), 1);
    }

    #[test]
    fn mark_notified_does_not_mutate_input() {
        let before = NotifiedState::default();
        let after = mark_notified(&before, &[Alert { kind: WindowKind::SevenDay, used_percent: 95.0, resets_at: reset() }]);
        assert!(before.notified.is_empty());
        assert_eq!(after.notified.get(&WindowKind::SevenDay), Some(&reset()));
    }

    #[test]
    fn state_round_trips_through_json() {
        let s = mark_notified(&NotifiedState::default(), &[Alert { kind: WindowKind::FiveHour, used_percent: 90.0, resets_at: reset() }]);
        let back: NotifiedState = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
