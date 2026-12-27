use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub enum AppTrend {
    Rising,
    Steady,
    Falling,
    Learning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub enum AccessLevel {
    Full,
    Limited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct AppGroup {
    pub key: String,
    pub name: String,
    pub proc_count: u32,
    #[ts(type = "number")]
    pub commit_bytes: u64,
    #[ts(type = "number")]
    pub private_ws_bytes: u64,
    pub trend: AppTrend,
    pub is_foreground: bool,
    pub protected: bool,
    pub access: AccessLevel,
    #[serde(default)]
    #[ts(type = "number[]")]
    pub sparkline: Vec<u64>,
    #[serde(default)]
    #[ts(type = "number | null")]
    pub delta_1h_bytes: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct SystemMemory {
    #[ts(type = "number")]
    pub phys_total: u64,
    #[ts(type = "number")]
    pub phys_avail: u64,
    #[ts(type = "number")]
    pub commit_total: u64,
    #[ts(type = "number")]
    pub commit_limit: u64,
    #[ts(type = "number")]
    pub high_water_commit: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub enum PulseLevel {
    Ok,
    Watch,
    Attention,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct Pulse {
    pub ts: String,
    pub sentence: String,
    pub level: PulseLevel,
    pub system: SystemMemory,
    pub top: Vec<AppGroup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct LeakAlert {
    pub id: String,
    pub app_key: String,
    pub since: String,
    pub slope_bytes_per_hour: f64,
    #[ts(type = "number")]
    pub growth_bytes: u64,
    pub window_minutes: u32,
    pub confidence: Confidence,
    pub rule_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessSample {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub publisher: Option<String>,
    pub commit_bytes: u64,
    pub private_ws_bytes: u64,
    pub is_foreground: bool,
    pub access: AccessLevel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemSnapshot {
    pub ts_unix_s: i64,
    pub system: SystemMemory,
    pub processes: Vec<ProcessSample>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupedAppSnapshot {
    pub group: AppGroup,
    pub exe_path: Option<String>,
    pub publisher: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum HistoryRange {
    #[serde(rename = "1h")]
    #[ts(rename = "1h")]
    Hour1,
    #[serde(rename = "6h")]
    #[ts(rename = "6h")]
    Hours6,
    #[serde(rename = "24h")]
    #[ts(rename = "24h")]
    Hours24,
    #[serde(rename = "7d")]
    #[ts(rename = "7d")]
    Days7,
    #[serde(rename = "14d")]
    #[ts(rename = "14d")]
    Days14,
}

impl HistoryRange {
    pub fn duration_secs(self) -> i64 {
        match self {
            Self::Hour1 => 3_600,
            Self::Hours6 => 21_600,
            Self::Hours24 => 86_400,
            Self::Days7 => 604_800,
            Self::Days14 => 1_209_600,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct HistoryPoint {
    pub ts: String,
    #[ts(type = "number")]
    pub ts_unix_s: i64,
    pub procs: u32,
    #[ts(type = "number")]
    pub commit_bytes: u64,
    #[ts(type = "number")]
    pub private_ws_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct AppHistory {
    pub app_key: String,
    pub range: HistoryRange,
    pub points: Vec<HistoryPoint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct SystemHistoryPoint {
    pub ts: String,
    #[ts(type = "number")]
    pub ts_unix_s: i64,
    #[ts(type = "number")]
    pub commit_total: u64,
    #[ts(type = "number")]
    pub commit_limit: u64,
    #[ts(type = "number")]
    pub phys_total: u64,
    #[ts(type = "number")]
    pub phys_avail: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct SystemHistory {
    pub range: HistoryRange,
    pub points: Vec<SystemHistoryPoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Default)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub enum Sensitivity {
    Calm,
    #[default]
    Balanced,
    Sensitive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(rename_all = "camelCase")]
pub struct AppSettings {
    pub onboarding_completed: bool,
    pub start_with_windows: bool,
    pub reduce_transparency: bool,
    pub expert_mode: bool,
    pub sensitivity: Sensitivity,
    pub retention_days: u32,
    pub alert_sound: bool,
    pub weekly_digest: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            onboarding_completed: false,
            start_with_windows: false,
            reduce_transparency: false,
            expert_mode: false,
            sensitivity: Sensitivity::Balanced,
            retention_days: 14,
            alert_sound: false,
            weekly_digest: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct AppBaseline {
    pub app_key: String,
    #[ts(type = "number")]
    pub typical_commit_bytes: u64,
    pub sample_days: u32,
    pub sample_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct StartupEntry {
    pub name: String,
    pub exe_name: String,
    pub source: String,
    pub running: bool,
    #[ts(type = "number")]
    pub commit_bytes: u64,
    #[ts(type = "number")]
    pub private_ws_bytes: u64,
    pub app_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct StartupImpact {
    pub entries: Vec<StartupEntry>,
    pub running_count: u32,
    #[ts(type = "number")]
    pub total_commit_bytes: u64,
    #[ts(type = "number")]
    pub total_private_ws_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub enum SnoozeMode {
    Snoozed,
    Ignored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename_all = "camelCase")]
pub struct SnoozedApp {
    pub app_key: String,
    pub app_name: String,
    pub until_ts: Option<String>,
    pub mode: SnoozeMode,
}
