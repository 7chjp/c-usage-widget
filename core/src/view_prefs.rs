//! パネルの表示の選択。config.json の tabs、periods、modelSort、sessionSort、projectSort と、Snapshot の同名の項目

use serde::{Deserialize, Serialize};

/// 集計の期間。今日を含む7暦日、30暦日、90暦日、365暦日
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PeriodKey {
    #[serde(rename = "7d")]
    D7,
    #[serde(rename = "30d")]
    D30,
    #[serde(rename = "90d")]
    D90,
    #[serde(rename = "365d")]
    D365,
}

impl PeriodKey {
    pub const ALL: [PeriodKey; 4] = [Self::D7, Self::D30, Self::D90, Self::D365];

    pub fn days(self) -> i64 {
        match self {
            Self::D7 => 7,
            Self::D30 => 30,
            Self::D90 => 90,
            Self::D365 => 365,
        }
    }
}

/// 使い方の推移の欄のタブ
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityTab {
    #[default]
    Daily,
    Calendar,
    Hourly,
}

/// 内訳の欄のタブ
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BreakdownTab {
    #[default]
    Models,
    Projects,
    Sessions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tabs {
    pub activity: ActivityTab,
    pub breakdown: BreakdownTab,
}

/// 欄ごとの期間。時間帯のタブは日別のタブと期間を分けて持つ（選べる期間が違うため）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Periods {
    pub daily: PeriodKey,
    pub hourly: PeriodKey,
    pub breakdown: PeriodKey,
    pub cache: PeriodKey,
}

impl Default for Periods {
    fn default() -> Self {
        Self { daily: PeriodKey::D7, hourly: PeriodKey::D30, breakdown: PeriodKey::D7, cache: PeriodKey::D30 }
    }
}

impl Periods {
    /// 時間帯のタブは1か月、3か月、1年だけ。7日は1か月に読み替える
    pub fn normalized(self) -> Self {
        let hourly = if self.hourly == PeriodKey::D7 { PeriodKey::D30 } else { self.hourly };
        Self { hourly, ..self }
    }
}

/// モデル×役割の表の並べ替えの列
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortKey {
    Model,
    Tokens,
    #[default]
    Cost,
    Share,
    Turns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelSort {
    pub key: SortKey,
    pub desc: bool,
}

impl Default for ModelSort {
    fn default() -> Self {
        Self { key: SortKey::Cost, desc: true }
    }
}

/// 会話とプロジェクトの一覧の並べ方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ListSort {
    /// 最後の応答の新しい順
    Recent,
    /// 換算額の多い順
    Cost,
    /// トークン量の多い順
    Tokens,
}

/// 会話の一覧の並べ方。プロジェクトの並べ方に、サブエージェントの割合の多い順が加わる
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionSort {
    /// 最後の応答の新しい順
    Recent,
    /// 換算額の多い順
    Cost,
    /// トークン量の多い順
    Tokens,
    /// サブエージェントの割合の多い順
    Sub,
}

/// 会話の一覧の既定の並べ方
pub const DEFAULT_SESSION_SORT: SessionSort = SessionSort::Recent;
/// プロジェクトの一覧の既定の並べ方
pub const DEFAULT_PROJECT_SORT: ListSort = ListSort::Cost;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn period_days_and_json_names() {
        let days: Vec<i64> = PeriodKey::ALL.iter().map(|p| p.days()).collect();
        assert_eq!(days, [7, 30, 90, 365]);
        assert_eq!(serde_json::to_value(PeriodKey::D365).unwrap(), "365d");
        assert_eq!(serde_json::to_value(PeriodKey::D90).unwrap(), "90d");
        assert_eq!(serde_json::from_value::<PeriodKey>(json!("30d")).unwrap(), PeriodKey::D30);
        assert!(serde_json::from_value::<PeriodKey>(json!("14d")).is_err());
    }

    #[test]
    fn defaults_follow_the_spec() {
        assert_eq!(serde_json::to_value(Tabs::default()).unwrap(), json!({ "activity": "daily", "breakdown": "models" }));
        assert_eq!(
            serde_json::to_value(Periods::default()).unwrap(),
            json!({ "daily": "7d", "hourly": "30d", "breakdown": "7d", "cache": "30d" })
        );
        assert_eq!(serde_json::to_value(ModelSort::default()).unwrap(), json!({ "key": "cost", "desc": true }));
    }

    #[test]
    fn list_sort_json_names() {
        assert_eq!(serde_json::to_value(ListSort::Recent).unwrap(), "recent");
        assert_eq!(serde_json::from_value::<ListSort>(json!("tokens")).unwrap(), ListSort::Tokens);
        assert!(serde_json::from_value::<ListSort>(json!("name")).is_err());
        assert!(serde_json::from_value::<ListSort>(json!("sub")).is_err());
        assert_eq!(serde_json::to_value(SessionSort::Sub).unwrap(), "sub");
        assert_eq!(serde_json::from_value::<SessionSort>(json!("tokens")).unwrap(), SessionSort::Tokens);
    }

    #[test]
    fn partial_objects_fill_defaults() {
        let t: Tabs = serde_json::from_value(json!({ "breakdown": "sessions" })).unwrap();
        assert_eq!(t, Tabs { activity: ActivityTab::Daily, breakdown: BreakdownTab::Sessions });
        let s: ModelSort = serde_json::from_value(json!({ "key": "turns" })).unwrap();
        assert_eq!(s, ModelSort { key: SortKey::Turns, desc: true });
    }

    #[test]
    fn hourly_never_stays_seven_days() {
        let p = Periods { daily: PeriodKey::D90, hourly: PeriodKey::D7, breakdown: PeriodKey::D30, cache: PeriodKey::D90 };
        assert_eq!(p.normalized(), Periods { daily: PeriodKey::D90, hourly: PeriodKey::D30, breakdown: PeriodKey::D30, cache: PeriodKey::D90 });
        let q = Periods { hourly: PeriodKey::D90, ..Periods::default() };
        assert_eq!(q.normalized(), q);
    }
}
