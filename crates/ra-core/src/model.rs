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
