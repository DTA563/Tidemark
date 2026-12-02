use std::collections::BTreeMap;

use thiserror::Error;

use crate::leak::{evaluate_app_series, LeakEvaluation, LeakSample};
use crate::rules::{extract_app_name_from_key, RuleSet};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ReplayError {
    #[error("line {line}: expected 6 CSV columns, found {found}")]
    ColumnCount { line: usize, found: usize },
    #[error("line {line}: invalid `{field}` value `{value}`")]
    ParseField {
        line: usize,
        field: &'static str,
        value: String,
    },
    #[error("trace contains no data rows")]
    EmptyTrace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceRow {
    pub ts_unix_s: i64,
    pub app_key: String,
    pub procs: u32,
    pub commit_bytes: u64,
    pub private_ws_bytes: u64,
    pub is_foreground: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppReplayOutcome {
    pub app_key: String,
    pub app_name: String,
    pub sample_count: usize,
    pub evaluation: LeakEvaluation,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReplayMetrics {
    pub tp: usize,
    pub fp: usize,
    pub tn: usize,
    pub fn_count: usize,
}

impl ReplayMetrics {
    pub fn record(&mut self, expected_leak: bool, detected_leak: bool) {
        match (expected_leak, detected_leak) {
            (true, true) => self.tp += 1,
            (false, true) => self.fp += 1,
            (false, false) => self.tn += 1,
            (true, false) => self.fn_count += 1,
        }
    }

    pub fn precision(&self) -> f64 {
        let denom = self.tp + self.fp;
        if denom == 0 {
            1.0
        } else {
            (self.tp as f64) / (denom as f64)
        }
    }

    pub fn recall(&self) -> f64 {
        let denom = self.tp + self.fn_count;
        if denom == 0 {
            1.0
        } else {
            (self.tp as f64) / (denom as f64)
        }
    }
}

fn parse_bool_field(line: usize, raw: &str) -> Result<bool, ReplayError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        other => Err(ReplayError::ParseField {
            line,
            field: "is_foreground",
            value: other.to_string(),
        }),
    }
}

pub fn parse_trace_csv(csv: &str) -> Result<Vec<TraceRow>, ReplayError> {
    let mut rows = Vec::new();
    for (idx, raw_line) in csv.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("ts_unix_s,") {
            continue;
        }

        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() != 6 {
            return Err(ReplayError::ColumnCount {
                line: line_no,
                found: parts.len(),
            });
        }

        let ts_unix_s = parts[0]
            .trim()
            .parse::<i64>()
            .map_err(|_| ReplayError::ParseField {
                line: line_no,
                field: "ts_unix_s",
                value: parts[0].trim().to_string(),
            })?;
        let app_key = parts[1].trim().to_string();
        if app_key.is_empty() {
            return Err(ReplayError::ParseField {
                line: line_no,
                field: "app_key",
                value: String::new(),
            });
        }
        let procs = parts[2]
            .trim()
            .parse::<u32>()
            .map_err(|_| ReplayError::ParseField {
                line: line_no,
                field: "procs",
                value: parts[2].trim().to_string(),
            })?;
        let commit_bytes = parts[3]
            .trim()
            .parse::<u64>()
            .map_err(|_| ReplayError::ParseField {
                line: line_no,
                field: "commit_bytes",
                value: parts[3].trim().to_string(),
            })?;
        let private_ws_bytes =
            parts[4]
                .trim()
                .parse::<u64>()
                .map_err(|_| ReplayError::ParseField {
                    line: line_no,
                    field: "private_ws_bytes",
                    value: parts[4].trim().to_string(),
                })?;
        let is_foreground = parse_bool_field(line_no, parts[5])?;

        rows.push(TraceRow {
            ts_unix_s,
            app_key,
            procs,
            commit_bytes,
            private_ws_bytes,
            is_foreground,
        });
    }

    if rows.is_empty() {
        return Err(ReplayError::EmptyTrace);
    }

    Ok(rows)
}

pub fn replay_trace_csv(csv: &str, rules: &RuleSet) -> Result<Vec<AppReplayOutcome>, ReplayError> {
    let rows = parse_trace_csv(csv)?;
    let mut by_app: BTreeMap<String, Vec<LeakSample>> = BTreeMap::new();

    for row in rows {
        by_app.entry(row.app_key).or_default().push(LeakSample {
            ts_unix_s: row.ts_unix_s,
            commit_bytes: row.commit_bytes,
            private_ws_bytes: row.private_ws_bytes,
            is_foreground: row.is_foreground,
        });
    }

    let mut outcomes = Vec::with_capacity(by_app.len());
    for (app_key, samples) in by_app {
        let app_name = extract_app_name_from_key(&app_key).to_string();
        let evaluation = evaluate_app_series(&app_key, &app_name, &samples, rules, None);
        outcomes.push(AppReplayOutcome {
            app_key,
            app_name,
            sample_count: samples.len(),
            evaluation,
        });
    }

    Ok(outcomes)
}
