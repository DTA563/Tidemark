use std::collections::{BTreeMap, HashMap};

use crate::model::{
    AccessLevel, AppGroup, AppTrend, GroupedAppSnapshot, LeakAlert, ProcessSample, Pulse,
    PulseLevel, SystemSnapshot,
};
use crate::rules::extract_app_name_from_key;

const PROTECTED_PROCESSES: &[&str] = &[
    "system",
    "registry",
    "memory compression",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "svchost",
    "dwm",
    "explorer",
    "msmpeng",
    "tidemark",
    "ra-app",
];

pub fn is_protected_process(name: &str) -> bool {
    let normalized = name.trim().to_ascii_lowercase();
    let stem = normalized.strip_suffix(".exe").unwrap_or(&normalized);
    PROTECTED_PROCESSES.contains(&stem)
}

pub fn normalize_exe_path(path: &str) -> String {
    let trimmed = path.trim();
    if let Some(prefix) = trimmed.get(..8) {
        if prefix.eq_ignore_ascii_case(r"\\?\UNC\") {
            return format!(r"\\{}", trimmed[8..].replace('/', r"\"));
        }
    }
    let stripped = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    stripped.replace('/', r"\")
}

pub fn group_key(sample: &ProcessSample) -> String {
    let base = sample
        .exe_path
        .as_deref()
        .map(normalize_exe_path)
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| sample.name.trim().to_string())
        .to_ascii_lowercase();

    match sample
        .publisher
        .as_deref()
        .map(str::trim)
        .filter(|pub_name| !pub_name.is_empty())
    {
        Some(publisher) => format!("{base}|{}", publisher.to_ascii_lowercase()),
        None => base,
    }
}

pub fn group_processes_detailed(samples: &[ProcessSample]) -> Vec<GroupedAppSnapshot> {
    let mut grouped: BTreeMap<String, GroupedAppSnapshot> = BTreeMap::new();

    for sample in samples {
        let key = group_key(sample);
        let protected = is_protected_process(&sample.name);
        let normalized_exe = sample
            .exe_path
            .as_deref()
            .map(normalize_exe_path)
            .filter(|path| !path.is_empty());
        let normalized_pub = sample
            .publisher
            .as_deref()
            .map(str::trim)
            .filter(|pub_name| !pub_name.is_empty())
            .map(str::to_string);

        let entry = grouped
            .entry(key.clone())
            .or_insert_with(|| GroupedAppSnapshot {
                group: AppGroup {
                    key,
                    name: sample.name.clone(),
                    proc_count: 0,
                    commit_bytes: 0,
                    private_ws_bytes: 0,
                    trend: AppTrend::Learning,
                    is_foreground: false,
                    protected,
                    access: sample.access,
                    sparkline: Vec::new(),
                    delta_1h_bytes: None,
                },
                exe_path: normalized_exe.clone(),
                publisher: normalized_pub.clone(),
            });

        if entry.exe_path.is_none() {
            entry.exe_path = normalized_exe;
        }
        if entry.publisher.is_none() {
            entry.publisher = normalized_pub;
        }

        entry.group.proc_count = entry.group.proc_count.saturating_add(1);
        entry.group.commit_bytes = entry.group.commit_bytes.saturating_add(sample.commit_bytes);
        entry.group.private_ws_bytes = entry
            .group
            .private_ws_bytes
            .saturating_add(sample.private_ws_bytes);
        entry.group.is_foreground |= sample.is_foreground;
        entry.group.protected |= protected;
        if sample.access == AccessLevel::Full {
            entry.group.access = AccessLevel::Full;
        }
    }

    let mut groups: Vec<GroupedAppSnapshot> = grouped.into_values().collect();
    groups.sort_by(|a, b| {
        b.group
            .commit_bytes
            .cmp(&a.group.commit_bytes)
            .then_with(|| b.group.private_ws_bytes.cmp(&a.group.private_ws_bytes))
            .then_with(|| {
                a.group
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.group.name.to_ascii_lowercase())
            })
    });
    groups
}

pub fn group_processes(samples: &[ProcessSample]) -> Vec<AppGroup> {
    group_processes_detailed(samples)
        .into_iter()
        .map(|item| item.group)
        .collect()
}

pub fn format_unix_utc(ts_unix_s: i64) -> String {
    let days = ts_unix_s.div_euclid(86_400);
    let rem = ts_unix_s.rem_euclid(86_400);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil-from-days algorithm in pure integer arithmetic.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

pub fn build_pulse_with_analysis(
    snapshot: &SystemSnapshot,
    prev_high_water: u64,
    top_limit: usize,
    trends: &HashMap<String, AppTrend>,
    alerts: &[LeakAlert],
    has_baseline: bool,
) -> (Pulse, u64) {
    let high_water = prev_high_water.max(snapshot.system.commit_total);
    let mut system = snapshot.system;
    system.high_water_commit = high_water;

    let mut top = group_processes(&snapshot.processes);
    for group in &mut top {
        if let Some(trend) = trends.get(&group.key) {
            group.trend = *trend;
        }
    }

    let any_non_protected_rising = top
        .iter()
        .any(|group| !group.protected && group.trend == AppTrend::Rising);

    let commit_ratio = if system.commit_limit > 0 {
        (system.commit_total as f64) / (system.commit_limit as f64)
    } else {
        0.0
    };

    let (level, sentence) = if let Some(primary) = alerts.first() {
        let app_name = top
            .iter()
            .find(|group| group.key == primary.app_key)
            .map(|group| group.name.as_str())
            .unwrap_or_else(|| extract_app_name_from_key(&primary.app_key));
        (
            PulseLevel::Attention,
            format!("{app_name} has been steadily climbing in the background."),
        )
    } else if commit_ratio >= 0.92 {
        (
            PulseLevel::Attention,
            "Memory is nearly full — your PC is close to its commit limit.".to_string(),
        )
    } else if commit_ratio >= 0.85 {
        (
            PulseLevel::Watch,
            "Memory is getting tight — your PC is using most of its commit limit.".to_string(),
        )
    } else if !has_baseline {
        (
            PulseLevel::Ok,
            "Learning your PC — check back in a few hours.".to_string(),
        )
    } else if any_non_protected_rising {
        (
            PulseLevel::Watch,
            "Keeping an eye on steady memory growth.".to_string(),
        )
    } else {
        (
            PulseLevel::Ok,
            "Plenty of room. Nothing is climbing.".to_string(),
        )
    };

    if top_limit > 0 {
        top.truncate(top_limit);
    }

    let pulse = Pulse {
        ts: format_unix_utc(snapshot.ts_unix_s),
        sentence,
        level,
        system,
        top,
    };

    (pulse, high_water)
}

pub fn build_pulse(
    snapshot: &SystemSnapshot,
    prev_high_water: u64,
    top_limit: usize,
) -> (Pulse, u64) {
    build_pulse_with_analysis(
        snapshot,
        prev_high_water,
        top_limit,
        &HashMap::new(),
        &[],
        false,
    )
}
