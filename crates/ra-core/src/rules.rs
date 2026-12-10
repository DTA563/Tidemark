use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const EMBEDDED_RULES_JSON: &str = include_str!("../rules.json");

#[derive(Debug, Error)]
pub enum RuleError {
    #[error("failed to read rules file: {0}")]
    Io(String),
    #[error("invalid rules JSON: {0}")]
    Parse(String),
    #[error("unsupported rules schema version {0}")]
    UnsupportedVersion(u32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeakRuleConfig {
    pub id: String,
    pub window_minutes: u32,
    pub min_span_minutes: u32,
    pub min_samples: usize,
    pub min_slope_bytes_per_hour: u64,
    pub min_growth_bytes: u64,
    pub min_monotonicity: f64,
    pub max_foreground_ratio: f64,
    pub max_foreground_growth_share: f64,
    pub foreground_carryover_seconds: i64,
    pub trough_recovery_tolerance_ratio: f64,
    pub min_second_half_growth_ratio: f64,
    pub min_tail_slope_ratio: f64,
    pub min_active_growth_interval_ratio: f64,
    pub min_r_squared: f64,
    pub interval_noise_tolerance_bytes: u64,
    pub sleep_gap_seconds: i64,
    pub cooldown_minutes: u32,
    pub max_alerts_per_day: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppProfile {
    pub id: String,
    pub category: String,
    pub exe_stems: Vec<String>,
    pub min_slope_bytes_per_hour: Option<u64>,
    pub min_growth_bytes: Option<u64>,
    pub min_monotonicity: Option<f64>,
    pub max_foreground_ratio: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSet {
    pub version: u32,
    pub default_rule: LeakRuleConfig,
    #[serde(default)]
    pub profiles: Vec<AppProfile>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveRule {
    pub rule_id: String,
    pub window_minutes: u32,
    pub min_span_minutes: u32,
    pub min_samples: usize,
    pub min_slope_bytes_per_hour: u64,
    pub min_growth_bytes: u64,
    pub min_monotonicity: f64,
    pub max_foreground_ratio: f64,
    pub max_foreground_growth_share: f64,
    pub foreground_carryover_seconds: i64,
    pub trough_recovery_tolerance_ratio: f64,
    pub min_second_half_growth_ratio: f64,
    pub min_tail_slope_ratio: f64,
    pub min_active_growth_interval_ratio: f64,
    pub min_r_squared: f64,
    pub interval_noise_tolerance_bytes: u64,
    pub sleep_gap_seconds: i64,
    pub cooldown_minutes: u32,
    pub max_alerts_per_day: usize,
}

pub fn extract_app_name_from_key(app_key: &str) -> &str {
    let base = app_key.split('|').next().unwrap_or(app_key).trim();
    base.rsplit(['\\', '/'])
        .next()
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .unwrap_or(base)
}

fn stem_from_name(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

fn validate_finite_ratio(name: &str, value: f64, allow_zero: bool) -> Result<(), RuleError> {
    if !value.is_finite() || value < 0.0 || (!allow_zero && value == 0.0) || value > 1.0 {
        return Err(RuleError::Parse(format!(
            "{name} must be a finite ratio in [0.0, 1.0]"
        )));
    }
    Ok(())
}

fn validate_rule_config(cfg: &LeakRuleConfig) -> Result<(), RuleError> {
    if cfg.id.trim().is_empty() {
        return Err(RuleError::Parse("defaultRule.id must not be empty".into()));
    }
    if cfg.window_minutes == 0 {
        return Err(RuleError::Parse("windowMinutes must be > 0".into()));
    }
    if cfg.min_span_minutes == 0 {
        return Err(RuleError::Parse("minSpanMinutes must be > 0".into()));
    }
    if cfg.min_samples < 2 {
        return Err(RuleError::Parse("minSamples must be >= 2".into()));
    }
    if cfg.sleep_gap_seconds <= 0 {
        return Err(RuleError::Parse("sleepGapSeconds must be > 0".into()));
    }
    if cfg.foreground_carryover_seconds < 0 {
        return Err(RuleError::Parse(
            "foregroundCarryoverSeconds must be >= 0".into(),
        ));
    }
    validate_finite_ratio("minMonotonicity", cfg.min_monotonicity, true)?;
    validate_finite_ratio("maxForegroundRatio", cfg.max_foreground_ratio, true)?;
    validate_finite_ratio(
        "maxForegroundGrowthShare",
        cfg.max_foreground_growth_share,
        true,
    )?;
    validate_finite_ratio(
        "troughRecoveryToleranceRatio",
        cfg.trough_recovery_tolerance_ratio,
        true,
    )?;
    validate_finite_ratio(
        "minSecondHalfGrowthRatio",
        cfg.min_second_half_growth_ratio,
        true,
    )?;
    validate_finite_ratio("minTailSlopeRatio", cfg.min_tail_slope_ratio, true)?;
    validate_finite_ratio(
        "minActiveGrowthIntervalRatio",
        cfg.min_active_growth_interval_ratio,
        true,
    )?;
    validate_finite_ratio("minRSquared", cfg.min_r_squared, true)?;
    Ok(())
}

fn validate_profile(profile: &AppProfile) -> Result<(), RuleError> {
    if profile.id.trim().is_empty() {
        return Err(RuleError::Parse("profile.id must not be empty".into()));
    }
    if let Some(v) = profile.min_monotonicity {
        validate_finite_ratio("profile.minMonotonicity", v, true)?;
    }
    if let Some(v) = profile.max_foreground_ratio {
        validate_finite_ratio("profile.maxForegroundRatio", v, true)?;
    }
    Ok(())
}

impl RuleSet {
    pub fn default_embedded() -> Result<Self, RuleError> {
        Self::from_json_str(EMBEDDED_RULES_JSON)
    }

    pub fn from_json_str(raw: &str) -> Result<Self, RuleError> {
        let parsed: Self =
            serde_json::from_str(raw).map_err(|err| RuleError::Parse(err.to_string()))?;
        if parsed.version != 1 {
            return Err(RuleError::UnsupportedVersion(parsed.version));
        }
        validate_rule_config(&parsed.default_rule)?;
        for profile in &parsed.profiles {
            validate_profile(profile)?;
        }
        Ok(parsed)
    }

    pub fn load_from_path(path: &Path) -> Result<Self, RuleError> {
        let content = fs::read_to_string(path).map_err(|err| RuleError::Io(err.to_string()))?;
        Self::from_json_str(&content)
    }

    pub fn effective_rule_for(&self, app_key: &str, app_name: &str) -> EffectiveRule {
        let base = &self.default_rule;
        let name_stem = stem_from_name(app_name);
        let key_stem = stem_from_name(extract_app_name_from_key(app_key));

        let matched = self.profiles.iter().find(|profile| {
            profile.exe_stems.iter().any(|candidate| {
                let target = stem_from_name(candidate);
                target == name_stem || target == key_stem
            })
        });

        match matched {
            Some(profile) => EffectiveRule {
                rule_id: profile.id.clone(),
                window_minutes: base.window_minutes,
                min_span_minutes: base.min_span_minutes,
                min_samples: base.min_samples,
                min_slope_bytes_per_hour: profile
                    .min_slope_bytes_per_hour
                    .unwrap_or(base.min_slope_bytes_per_hour),
                min_growth_bytes: profile.min_growth_bytes.unwrap_or(base.min_growth_bytes),
                min_monotonicity: profile.min_monotonicity.unwrap_or(base.min_monotonicity),
                max_foreground_ratio: profile
                    .max_foreground_ratio
                    .unwrap_or(base.max_foreground_ratio),
                max_foreground_growth_share: base.max_foreground_growth_share,
                foreground_carryover_seconds: base.foreground_carryover_seconds,
                trough_recovery_tolerance_ratio: base.trough_recovery_tolerance_ratio,
                min_second_half_growth_ratio: base.min_second_half_growth_ratio,
                min_tail_slope_ratio: base.min_tail_slope_ratio,
                min_active_growth_interval_ratio: base.min_active_growth_interval_ratio,
                min_r_squared: base.min_r_squared,
                interval_noise_tolerance_bytes: base.interval_noise_tolerance_bytes,
                sleep_gap_seconds: base.sleep_gap_seconds,
                cooldown_minutes: base.cooldown_minutes,
                max_alerts_per_day: base.max_alerts_per_day,
            },
            None => EffectiveRule {
                rule_id: base.id.clone(),
                window_minutes: base.window_minutes,
                min_span_minutes: base.min_span_minutes,
                min_samples: base.min_samples,
                min_slope_bytes_per_hour: base.min_slope_bytes_per_hour,
                min_growth_bytes: base.min_growth_bytes,
                min_monotonicity: base.min_monotonicity,
                max_foreground_ratio: base.max_foreground_ratio,
                max_foreground_growth_share: base.max_foreground_growth_share,
                foreground_carryover_seconds: base.foreground_carryover_seconds,
                trough_recovery_tolerance_ratio: base.trough_recovery_tolerance_ratio,
                min_second_half_growth_ratio: base.min_second_half_growth_ratio,
                min_tail_slope_ratio: base.min_tail_slope_ratio,
                min_active_growth_interval_ratio: base.min_active_growth_interval_ratio,
                min_r_squared: base.min_r_squared,
                interval_noise_tolerance_bytes: base.interval_noise_tolerance_bytes,
                sleep_gap_seconds: base.sleep_gap_seconds,
                cooldown_minutes: base.cooldown_minutes,
                max_alerts_per_day: base.max_alerts_per_day,
            },
        }
    }
}
