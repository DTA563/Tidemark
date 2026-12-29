use std::collections::BTreeMap;

use crate::grouping::{format_unix_utc, is_protected_process};
use crate::model::{AppTrend, Confidence, LeakAlert};
use crate::rules::{extract_app_name_from_key, EffectiveRule, RuleSet};

const LEARNING_MIN_SAMPLES: usize = 6;
const LEARNING_MIN_SPAN_SECS: i64 = 900;
const TREND_MIN_SLOPE_BPH: f64 = 10_485_760.0;
const TREND_MIN_GROWTH_BYTES: i128 = 20_971_520;
const TREND_MIN_MONOTONICITY: f64 = 0.70;
const MAX_THEIL_SEN_POINTS: usize = 120;
const COARSE_BUCKET_SECS: i64 = 900;
const COARSE_MIN_SPAN_SECS: i64 = 2_700;
const COARSE_MIN_BUCKETS: usize = 4;
const RESUME_WARMUP_SECS: i64 = 600;
const RESUME_MIN_DROP_SAMPLES: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeakSample {
    pub ts_unix_s: i64,
    pub commit_bytes: u64,
    pub private_ws_bytes: u64,
    pub is_foreground: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LeakEvaluation {
    pub alert: Option<LeakAlert>,
    pub trend: AppTrend,
    pub slope_bph: f64,
    pub growth_bytes: u64,
    pub monotonicity: f64,
    pub r_squared: f64,
    pub foreground_ratio: f64,
    pub rejected_reason: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuppressionContext {
    pub now_unix_s: i64,
    pub snooze_until: Option<i64>,
    pub ignored: bool,
    pub last_alert_ts: Option<i64>,
    pub alerts_last_24h: usize,
}

pub fn should_suppress(rule: &EffectiveRule, ctx: &SuppressionContext) -> Option<&'static str> {
    if ctx.ignored {
        return Some("ignored");
    }
    if let Some(until) = ctx.snooze_until {
        if ctx.now_unix_s < until {
            return Some("snoozed");
        }
    }
    if let Some(last) = ctx.last_alert_ts {
        let cooldown_secs = i64::from(rule.cooldown_minutes).saturating_mul(60);
        // Ignore stale future `last_alert_ts` after backward wall-clock skew.
        if ctx.now_unix_s >= last && ctx.now_unix_s.saturating_sub(last) < cooldown_secs {
            return Some("cooldown");
        }
    }
    if ctx.alerts_last_24h >= rule.max_alerts_per_day {
        return Some("daily_cap");
    }
    None
}

fn stable_hash_hex(input: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn median_f64(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        0.5 * (sorted[mid - 1] + sorted[mid])
    }
}

fn median_u64(values: &[u64]) -> u64 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        sorted[mid - 1] / 2 + sorted[mid] / 2 + ((sorted[mid - 1] & 1) & (sorted[mid] & 1))
    }
}

fn edge_medians(samples: &[LeakSample]) -> (u64, u64) {
    let k = samples.len().min(3);
    let start: Vec<u64> = samples[..k].iter().map(|s| s.commit_bytes).collect();
    let end: Vec<u64> = samples[samples.len() - k..]
        .iter()
        .map(|s| s.commit_bytes)
        .collect();
    (median_u64(&start), median_u64(&end))
}

fn split_awake_segments(window: &[LeakSample], sleep_gap_seconds: i64) -> Vec<Vec<LeakSample>> {
    if window.is_empty() {
        return Vec::new();
    }

    let mut segments: Vec<Vec<LeakSample>> = Vec::new();
    let mut current: Vec<LeakSample> = Vec::new();

    for sample in window {
        if let Some(prev) = current.last() {
            if sample.ts_unix_s.saturating_sub(prev.ts_unix_s) >= sleep_gap_seconds {
                segments.push(std::mem::take(&mut current));
            }
        }
        current.push(*sample);
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

fn trim_post_resume_warmup(segment: &[LeakSample], resumed_from_sleep: bool) -> Vec<LeakSample> {
    if !resumed_from_sleep {
        return segment.to_vec();
    }
    let Some(first) = segment.first() else {
        return Vec::new();
    };

    let mut drop_count = 0usize;
    for (idx, sample) in segment.iter().enumerate() {
        if idx < RESUME_MIN_DROP_SAMPLES
            || sample.ts_unix_s.saturating_sub(first.ts_unix_s) <= RESUME_WARMUP_SECS
        {
            drop_count = idx + 1;
        } else {
            break;
        }
    }

    if drop_count >= segment.len() {
        Vec::new()
    } else {
        segment[drop_count..].to_vec()
    }
}

fn subsample_uniform(samples: &[LeakSample], max_points: usize) -> Vec<LeakSample> {
    if samples.len() <= max_points || max_points < 2 {
        return samples.to_vec();
    }
    let last_idx = samples.len() - 1;
    let mut out = Vec::with_capacity(max_points);
    for i in 0..max_points {
        let idx = (i * last_idx) / (max_points - 1);
        out.push(samples[idx]);
    }
    out
}

fn theil_sen_and_r2(samples: &[LeakSample]) -> (f64, f64) {
    let sub = subsample_uniform(samples, MAX_THEIL_SEN_POINTS);
    if sub.len() < 2 {
        return (0.0, 0.0);
    }

    let t0 = i128::from(sub[0].ts_unix_s);
    let mut slopes_bph = Vec::with_capacity((sub.len() * (sub.len() - 1)) / 2);
    for i in 0..sub.len() {
        for j in (i + 1)..sub.len() {
            let dt = i128::from(sub[j].ts_unix_s) - i128::from(sub[i].ts_unix_s);
            if dt <= 0 {
                continue;
            }
            let dy = (sub[j].commit_bytes as f64) - (sub[i].commit_bytes as f64);
            let hours = (dt as f64) / 3_600.0;
            slopes_bph.push(dy / hours);
        }
    }

    if slopes_bph.is_empty() {
        return (0.0, 0.0);
    }

    let slope_bph = median_f64(&slopes_bph);
    let slope_bps = slope_bph / 3_600.0;

    let residuals: Vec<f64> = sub
        .iter()
        .map(|s| (s.commit_bytes as f64) - slope_bps * ((i128::from(s.ts_unix_s) - t0) as f64))
        .collect();
    let intercept = median_f64(&residuals);

    let mean_y = sub.iter().map(|s| s.commit_bytes as f64).sum::<f64>() / (sub.len() as f64);
    let mut ss_tot = 0.0;
    let mut ss_res = 0.0;
    for s in &sub {
        let y = s.commit_bytes as f64;
        let y_hat = intercept + slope_bps * ((i128::from(s.ts_unix_s) - t0) as f64);
        ss_tot += (y - mean_y).powi(2);
        ss_res += (y - y_hat).powi(2);
    }

    let r_squared = if ss_tot <= f64::EPSILON {
        0.0
    } else {
        (1.0 - (ss_res / ss_tot)).clamp(0.0, 1.0)
    };

    (slope_bph, r_squared)
}

struct IntervalMetrics {
    monotonicity: f64,
    active_growth_ratio: f64,
    fg_growth_share: f64,
    pair_count: usize,
}

fn compute_segment_interval_stats(
    segment: &[LeakSample],
    noise_tol_bytes: u64,
    fg_carryover_secs: i64,
) -> IntervalMetrics {
    if segment.len() < 2 {
        return IntervalMetrics {
            monotonicity: 0.0,
            active_growth_ratio: 0.0,
            fg_growth_share: 0.0,
            pair_count: 0,
        };
    }

    let mut total_pairs: usize = 0;
    let mut non_decreasing: usize = 0;
    let mut active_positive: usize = 0;
    let mut total_pos_dy: i128 = 0;
    let mut fg_pos_dy: i128 = 0;
    let tol = i128::from(noise_tol_bytes);
    let mut last_fg_ts: Option<i64> = segment[0].is_foreground.then_some(segment[0].ts_unix_s);

    for pair in segment.windows(2) {
        let a = pair[0];
        let b = pair[1];
        if a.is_foreground {
            last_fg_ts = Some(a.ts_unix_s);
        }
        if b.is_foreground {
            last_fg_ts = Some(b.ts_unix_s);
        }

        total_pairs += 1;
        let dy = i128::from(b.commit_bytes) - i128::from(a.commit_bytes);
        if dy >= -tol {
            non_decreasing += 1;
        }
        if dy > 0 {
            active_positive += 1;
            total_pos_dy += dy;
            let in_carryover = last_fg_ts
                .map(|fg_ts| b.ts_unix_s.saturating_sub(fg_ts) <= fg_carryover_secs)
                .unwrap_or(false);
            if a.is_foreground || b.is_foreground || in_carryover {
                fg_pos_dy += dy;
            }
        }
    }

    let monotonicity = (non_decreasing as f64) / (total_pairs as f64);
    let active_growth_ratio = (active_positive as f64) / (total_pairs as f64);
    let fg_growth_share = if total_pos_dy > 0 {
        (fg_pos_dy as f64) / (total_pos_dy as f64)
    } else {
        0.0
    };

    IntervalMetrics {
        monotonicity,
        active_growth_ratio,
        fg_growth_share,
        pair_count: total_pairs,
    }
}

fn coarse_bucket_monotonicity(segment: &[LeakSample], noise_tol_bytes: u64) -> Option<f64> {
    let tol = i128::from(noise_tol_bytes);
    let mut buckets: BTreeMap<i64, Vec<u64>> = BTreeMap::new();
    for s in segment {
        buckets
            .entry(s.ts_unix_s.div_euclid(COARSE_BUCKET_SECS))
            .or_default()
            .push(s.commit_bytes);
    }

    let medians: Vec<u64> = buckets.values().map(|vals| median_u64(vals)).collect();
    if medians.len() < COARSE_MIN_BUCKETS {
        return None;
    }

    let mut total_pairs: usize = 0;
    let mut non_decreasing: usize = 0;
    for pair in medians.windows(2) {
        total_pairs += 1;
        let dy = i128::from(pair[1]) - i128::from(pair[0]);
        if dy >= -tol {
            non_decreasing += 1;
        }
    }

    (total_pairs > 0).then_some((non_decreasing as f64) / (total_pairs as f64))
}

fn tail_slope_bph(segment: &[LeakSample]) -> f64 {
    if segment.len() < 4 {
        return 0.0;
    }
    let first_ts = segment[0].ts_unix_s;
    let last_ts = segment[segment.len() - 1].ts_unix_s;
    let span = last_ts.saturating_sub(first_ts);
    let tail_span = (span / 3).max(1_800).min(span);
    let tail_start_ts = last_ts.saturating_sub(tail_span);

    let idx = segment
        .partition_point(|s| s.ts_unix_s < tail_start_ts)
        .min(segment.len().saturating_sub(4));
    let (slope, _) = theil_sen_and_r2(&segment[idx..]);
    slope
}

fn second_half_growth(cleaned: &[LeakSample]) -> i128 {
    if cleaned.len() < 4 {
        return 0;
    }
    let first_ts = cleaned[0].ts_unix_s;
    let last_ts = cleaned[cleaned.len() - 1].ts_unix_s;
    let half_span = i64::try_from((i128::from(last_ts) - i128::from(first_ts)) / 2).unwrap_or(0);
    let mid_ts = first_ts.saturating_add(half_span);
    let split_idx = cleaned
        .partition_point(|s| s.ts_unix_s < mid_ts)
        .clamp(1, cleaned.len() - 1);

    let tail = &cleaned[split_idx..];
    if tail.len() >= 4 {
        let (_, end_med) = edge_medians(cleaned);
        let (mid_med, _) = edge_medians(tail);
        i128::from(end_med) - i128::from(mid_med)
    } else if tail.len() >= 2 {
        let half = tail.len() / 2;
        let mid_vals: Vec<u64> = tail[..half].iter().map(|s| s.commit_bytes).collect();
        let end_vals: Vec<u64> = tail[half..].iter().map(|s| s.commit_bytes).collect();
        i128::from(median_u64(&end_vals)) - i128::from(median_u64(&mid_vals))
    } else {
        let prev = cleaned[split_idx - 1].commit_bytes;
        let last = tail[tail.len() - 1].commit_bytes;
        i128::from(last) - i128::from(prev)
    }
}

fn is_trough_recovery(
    baseline: &[LeakSample],
    cleaned: &[LeakSample],
    end_median: u64,
    effective: &EffectiveRule,
) -> bool {
    if cleaned.is_empty() {
        return false;
    }

    let mut running_peak = baseline.iter().map(|s| s.commit_bytes).max().unwrap_or(0);
    let mut deepest_drop: u64 = 0;
    let mut peak_for_deepest: u64 = 0;

    for sample in cleaned {
        if sample.commit_bytes > running_peak {
            running_peak = sample.commit_bytes;
        }
        let drop = running_peak.saturating_sub(sample.commit_bytes);
        if drop > deepest_drop {
            deepest_drop = drop;
            peak_for_deepest = running_peak;
        }
    }

    if deepest_drop <= effective.min_growth_bytes / 2 {
        return false;
    }

    // After a material trough below a previous peak, net new memory growth must exceed
    // `min_growth_bytes` (relaxed only by `trough_recovery_tolerance_ratio`) beyond that peak.
    let excess_ratio = (1.0 - effective.trough_recovery_tolerance_ratio).clamp(0.5, 1.0);
    let required_excess = ((effective.min_growth_bytes as f64) * excess_ratio).round();
    let required_excess_bytes = if required_excess.is_finite() && required_excess >= 0.0 {
        required_excess as u64
    } else {
        effective.min_growth_bytes
    };
    end_median < peak_for_deepest.saturating_add(required_excess_bytes)
}

fn compute_confidence(monotonicity: f64, r_squared: f64, span_secs: i64) -> Confidence {
    let span_minutes = span_secs / 60;
    if monotonicity >= 0.90 && r_squared >= 0.85 && span_minutes >= 90 {
        Confidence::High
    } else if monotonicity >= 0.85 && r_squared >= 0.70 && span_minutes >= 60 {
        Confidence::Medium
    } else {
        Confidence::Low
    }
}

pub fn evaluate_app_series(
    app_key: &str,
    app_name: &str,
    samples: &[LeakSample],
    rules: &RuleSet,
    suppression: Option<&SuppressionContext>,
) -> LeakEvaluation {
    if samples.is_empty() {
        return LeakEvaluation {
            alert: None,
            trend: AppTrend::Learning,
            slope_bph: 0.0,
            growth_bytes: 0,
            monotonicity: 0.0,
            r_squared: 0.0,
            foreground_ratio: 0.0,
            rejected_reason: Some("no_samples"),
        };
    }

    let mut deduped: BTreeMap<i64, LeakSample> = BTreeMap::new();
    for sample in samples {
        deduped.insert(sample.ts_unix_s, *sample);
    }
    let sorted: Vec<LeakSample> = deduped.into_values().collect();
    let latest_ts = sorted[sorted.len() - 1].ts_unix_s;

    let effective = rules.effective_rule_for(app_key, app_name);
    let window_secs = i64::from(effective.window_minutes).saturating_mul(60);
    let window_start = latest_ts.saturating_sub(window_secs);
    let pre_start = window_start.saturating_sub(window_secs);

    let mut baseline: Vec<LeakSample> = sorted
        .iter()
        .copied()
        .filter(|s| s.ts_unix_s >= pre_start && s.ts_unix_s < window_start)
        .collect();
    let window: Vec<LeakSample> = sorted
        .iter()
        .copied()
        .filter(|s| s.ts_unix_s >= window_start)
        .collect();

    let win_start_idx = sorted.partition_point(|s| s.ts_unix_s < window_start);
    let gap_before_window = win_start_idx > 0
        && win_start_idx < sorted.len()
        && (i128::from(sorted[win_start_idx].ts_unix_s)
            - i128::from(sorted[win_start_idx - 1].ts_unix_s))
            >= i128::from(effective.sleep_gap_seconds);

    let mut segments = split_awake_segments(&window, effective.sleep_gap_seconds);
    let resumed_from_sleep = segments.len() > 1 || gap_before_window;
    let active_raw = segments.pop().unwrap_or_default();
    for prior_seg in segments {
        baseline.extend(prior_seg);
    }

    let cleaned = trim_post_resume_warmup(&active_raw, resumed_from_sleep);
    let fg_count = cleaned.iter().filter(|s| s.is_foreground).count();
    let foreground_ratio = if cleaned.is_empty() {
        0.0
    } else {
        (fg_count as f64) / (cleaned.len() as f64)
    };

    let cleaned_span_secs = cleaned
        .last()
        .and_then(|end| {
            cleaned.first().map(|start| {
                i64::try_from(i128::from(end.ts_unix_s) - i128::from(start.ts_unix_s))
                    .unwrap_or(i64::MAX)
            })
        })
        .unwrap_or(0);

    if cleaned.len() < LEARNING_MIN_SAMPLES || cleaned_span_secs < LEARNING_MIN_SPAN_SECS {
        return LeakEvaluation {
            alert: None,
            trend: AppTrend::Learning,
            slope_bph: 0.0,
            growth_bytes: 0,
            monotonicity: 0.0,
            r_squared: 0.0,
            foreground_ratio,
            rejected_reason: Some("learning_window"),
        };
    }

    let (start_med, end_med) = edge_medians(&cleaned);
    let signed_growth = i128::from(end_med) - i128::from(start_med);
    let growth_bytes = u64::try_from(signed_growth.max(0)).unwrap_or(u64::MAX);

    let (slope_bph, r_squared) = theil_sen_and_r2(&cleaned);
    let metrics = compute_segment_interval_stats(
        &cleaned,
        effective.interval_noise_tolerance_bytes,
        effective.foreground_carryover_seconds,
    );
    let effective_mono = if cleaned_span_secs >= COARSE_MIN_SPAN_SECS {
        match coarse_bucket_monotonicity(&cleaned, effective.interval_noise_tolerance_bytes) {
            Some(coarse) => metrics.monotonicity.min(coarse),
            None => metrics.monotonicity,
        }
    } else {
        metrics.monotonicity
    };

    let trend = if slope_bph >= TREND_MIN_SLOPE_BPH
        && signed_growth >= TREND_MIN_GROWTH_BYTES
        && effective_mono >= TREND_MIN_MONOTONICITY
    {
        AppTrend::Rising
    } else if slope_bph <= -TREND_MIN_SLOPE_BPH && signed_growth <= -TREND_MIN_GROWTH_BYTES {
        AppTrend::Falling
    } else {
        AppTrend::Steady
    };

    let is_protected =
        is_protected_process(app_name) || is_protected_process(extract_app_name_from_key(app_key));

    let mut reject = None;
    let min_span_secs = i64::from(effective.min_span_minutes).saturating_mul(60);
    if is_protected {
        reject = Some("protected");
    } else if let Some(ctx) = suppression {
        if let Some(reason) = should_suppress(&effective, ctx) {
            reject = Some(reason);
        }
    }

    if reject.is_none() {
        if cleaned.len() < effective.min_samples
            || cleaned_span_secs < min_span_secs
            || metrics.pair_count == 0
        {
            reject = Some("insufficient_history");
        } else if slope_bph < (effective.min_slope_bytes_per_hour as f64) {
            reject = Some("slope_below_threshold");
        } else if effective_mono < effective.min_monotonicity {
            reject = Some("not_monotonic");
        } else if growth_bytes < effective.min_growth_bytes {
            reject = Some("below_growth_floor");
        } else if r_squared < effective.min_r_squared {
            reject = Some("low_r_squared");
        } else if metrics.active_growth_ratio < effective.min_active_growth_interval_ratio {
            reject = Some("discrete_burst_plateau");
        } else {
            let late_growth = second_half_growth(&cleaned);
            let min_late =
                (effective.min_growth_bytes as f64) * effective.min_second_half_growth_ratio;
            let tail_slope = tail_slope_bph(&cleaned);
            let min_tail_slope =
                (effective.min_slope_bytes_per_hour as f64) * effective.min_tail_slope_ratio;

            if (late_growth as f64) < min_late || tail_slope < min_tail_slope {
                reject = Some("tail_plateau_or_decay");
            } else if is_trough_recovery(&baseline, &cleaned, end_med, &effective) {
                reject = Some("trough_recovery");
            } else if foreground_ratio > effective.max_foreground_ratio
                || metrics.fg_growth_share > effective.max_foreground_growth_share
            {
                reject = Some("mostly_foreground");
            }
        }
    }

    let alert = if reject.is_none() {
        let since_ts = cleaned[0].ts_unix_s;
        let window_minutes = u32::try_from((cleaned_span_secs / 60).max(1)).unwrap_or(u32::MAX);
        Some(LeakAlert {
            id: format!(
                "alert-{:016x}-{}",
                stable_hash_hex(app_key),
                effective.rule_id
            ),
            app_key: app_key.to_string(),
            since: format_unix_utc(since_ts),
            slope_bytes_per_hour: slope_bph,
            growth_bytes,
            window_minutes,
            confidence: compute_confidence(effective_mono, r_squared, cleaned_span_secs),
            rule_id: effective.rule_id,
        })
    } else {
        None
    };

    LeakEvaluation {
        alert,
        trend,
        slope_bph,
        growth_bytes,
        monotonicity: effective_mono,
        r_squared,
        foreground_ratio,
        rejected_reason: reject,
    }
}
