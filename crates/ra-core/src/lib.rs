pub mod grouping;
pub mod leak;
pub mod model;
pub mod replay;
pub mod rules;
pub mod source;

pub use grouping::{
    build_pulse, build_pulse_with_analysis, format_unix_utc, group_key, group_processes,
    group_processes_detailed, is_protected_process, normalize_exe_path,
};
pub use leak::{
    evaluate_app_series, should_suppress, LeakEvaluation, LeakSample, SuppressionContext,
};
pub use model::{
    AccessLevel, AppBaseline, AppGroup, AppHistory, AppSettings, AppTrend, Confidence,
    GroupedAppSnapshot, HistoryPoint, HistoryRange, LeakAlert, ProcessSample, Pulse, PulseLevel,
    Sensitivity, SnoozeMode, SnoozedApp, StartupEntry, StartupImpact, SystemHistory,
    SystemHistoryPoint, SystemMemory, SystemSnapshot,
};
pub use replay::{
    parse_trace_csv, replay_trace_csv, AppReplayOutcome, ReplayError, ReplayMetrics, TraceRow,
};
pub use rules::{
    extract_app_name_from_key, AppProfile, EffectiveRule, LeakRuleConfig, RuleError, RuleSet,
};
pub use source::{PlatformError, ProcessSource};

pub fn healthy_pulse(ts: String, system: SystemMemory) -> Pulse {
    Pulse {
        ts,
        sentence: "Plenty of room. Nothing is climbing.".to_string(),
        level: PulseLevel::Ok,
        system,
        top: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use ts_rs::TS;

    use super::*;

    struct FakeSource {
        snapshot: SystemSnapshot,
    }

    impl ProcessSource for FakeSource {
        fn sample(&mut self) -> Result<SystemSnapshot, PlatformError> {
            Ok(self.snapshot.clone())
        }
    }

    #[test]
    fn fake_source_returns_snapshot_and_healthy_pulse() {
        let system = SystemMemory {
            phys_total: 16 * 1024 * 1024 * 1024,
            phys_avail: 8 * 1024 * 1024 * 1024,
            commit_total: 6 * 1024 * 1024 * 1024,
            commit_limit: 24 * 1024 * 1024 * 1024,
            high_water_commit: 6 * 1024 * 1024 * 1024,
        };
        let mut source = FakeSource {
            snapshot: SystemSnapshot {
                ts_unix_s: 1_760_000_000,
                system,
                processes: vec![ProcessSample {
                    pid: 4242,
                    name: "example.exe".to_string(),
                    exe_path: Some("C:\\Program Files\\Example\\example.exe".to_string()),
                    publisher: Some("Example Inc.".to_string()),
                    commit_bytes: 256 * 1024 * 1024,
                    private_ws_bytes: 192 * 1024 * 1024,
                    is_foreground: false,
                    access: AccessLevel::Full,
                }],
            },
        };

        let snapshot = source.sample().expect("fake source should succeed");
        assert_eq!(snapshot.processes.len(), 1);
        assert_eq!(snapshot.processes[0].pid, 4242);

        let pulse = healthy_pulse("2026-12-01T00:00:00Z".to_string(), snapshot.system);
        assert_eq!(pulse.level, PulseLevel::Ok);
        assert_eq!(pulse.sentence, "Plenty of room. Nothing is climbing.");
    }

    #[test]
    fn groups_multi_process_apps_and_flags_protected() {
        let samples = vec![
            ProcessSample {
                pid: 10,
                name: "chrome.exe".to_string(),
                exe_path: Some("C:\\Program Files\\Google\\Chrome\\chrome.exe".to_string()),
                publisher: Some("Google LLC".to_string()),
                commit_bytes: 400,
                private_ws_bytes: 300,
                is_foreground: false,
                access: AccessLevel::Full,
            },
            ProcessSample {
                pid: 11,
                name: "chrome.exe".to_string(),
                exe_path: Some("C:\\Program Files\\Google\\Chrome\\chrome.exe".to_string()),
                publisher: Some("Google LLC".to_string()),
                commit_bytes: 600,
                private_ws_bytes: 500,
                is_foreground: true,
                access: AccessLevel::Limited,
            },
            ProcessSample {
                pid: 4,
                name: "svchost.exe".to_string(),
                exe_path: None,
                publisher: None,
                commit_bytes: 200,
                private_ws_bytes: 150,
                is_foreground: false,
                access: AccessLevel::Limited,
            },
        ];

        let groups = group_processes(&samples);
        assert_eq!(groups.len(), 2);

        assert_eq!(groups[0].name, "chrome.exe");
        assert_eq!(groups[0].proc_count, 2);
        assert_eq!(groups[0].commit_bytes, 1_000);
        assert_eq!(groups[0].private_ws_bytes, 800);
        assert!(groups[0].is_foreground);
        assert!(!groups[0].protected);
        assert_eq!(groups[0].access, AccessLevel::Full);

        assert_eq!(groups[1].name, "svchost.exe");
        assert!(groups[1].protected);
        assert_eq!(groups[1].access, AccessLevel::Limited);
    }

    #[test]
    fn formats_utc_timestamps_and_tracks_high_water() {
        assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(1_796_083_200), "2026-12-01T00:00:00Z");

        let snapshot = SystemSnapshot {
            ts_unix_s: 1_796_083_200,
            system: SystemMemory {
                phys_total: 1000,
                phys_avail: 400,
                commit_total: 500,
                commit_limit: 2000,
                high_water_commit: 500,
            },
            processes: Vec::new(),
        };

        let (pulse, hw) = build_pulse(&snapshot, 750, 50);
        assert_eq!(hw, 750);
        assert_eq!(pulse.system.high_water_commit, 750);
        assert_eq!(pulse.ts, "2026-12-01T00:00:00Z");
        assert_eq!(
            pulse.sentence,
            "Learning your PC — check back in a few hours."
        );
    }

    #[test]
    fn normalizes_paths_and_separates_by_publisher() {
        assert_eq!(
            normalize_exe_path(r"  \\?\C:/Program Files/Example/app.exe  "),
            r"C:\Program Files\Example\app.exe"
        );

        let a = ProcessSample {
            pid: 1,
            name: "app.exe".to_string(),
            exe_path: Some(r"\\?\C:/Program Files/Example/app.exe".to_string()),
            publisher: Some("Publisher A".to_string()),
            commit_bytes: 100,
            private_ws_bytes: 80,
            is_foreground: false,
            access: AccessLevel::Full,
        };
        let b = ProcessSample {
            pid: 2,
            name: "app.exe".to_string(),
            exe_path: Some(r"C:\Program Files\Example\app.exe".to_string()),
            publisher: Some("Publisher B".to_string()),
            commit_bytes: 200,
            private_ws_bytes: 150,
            is_foreground: true,
            access: AccessLevel::Full,
        };

        assert_ne!(group_key(&a), group_key(&b));
        let detailed = group_processes_detailed(&[a, b]);
        assert_eq!(detailed.len(), 2);
        assert_eq!(
            detailed[0].exe_path.as_deref(),
            Some(r"C:\Program Files\Example\app.exe")
        );
        assert_eq!(detailed[0].publisher.as_deref(), Some("Publisher B"));
        assert_eq!(detailed[1].publisher.as_deref(), Some("Publisher A"));
        assert_eq!(HistoryRange::Hour1.duration_secs(), 3_600);
        assert_eq!(HistoryRange::Hours6.duration_secs(), 21_600);
        assert_eq!(HistoryRange::Hours24.duration_secs(), 86_400);
        assert_eq!(HistoryRange::Days7.duration_secs(), 604_800);
        assert_eq!(HistoryRange::Days14.duration_secs(), 1_209_600);
    }

    #[test]
    fn export_typescript_bindings() {
        let bindings_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/bindings");
        fs::create_dir_all(&bindings_dir).expect("bindings dir should be creatable");

        let cfg = ts_rs::Config::from_env()
            .with_out_dir(&bindings_dir)
            .with_large_int("number");
        Pulse::export_all(&cfg).expect("Pulse bindings should export");
        LeakAlert::export_all(&cfg).expect("LeakAlert bindings should export");
        AppHistory::export_all(&cfg).expect("AppHistory bindings should export");
        SystemHistory::export_all(&cfg).expect("SystemHistory bindings should export");
        AppSettings::export_all(&cfg).expect("AppSettings bindings should export");
        AppBaseline::export_all(&cfg).expect("AppBaseline bindings should export");
        StartupEntry::export_all(&cfg).expect("StartupEntry bindings should export");
        StartupImpact::export_all(&cfg).expect("StartupImpact bindings should export");
        SnoozeMode::export_all(&cfg).expect("SnoozeMode bindings should export");
        SnoozedApp::export_all(&cfg).expect("SnoozedApp bindings should export");

        let barrel = [
            "export type { AccessLevel } from \"./AccessLevel\";",
            "export type { AppBaseline } from \"./AppBaseline\";",
            "export type { AppGroup } from \"./AppGroup\";",
            "export type { AppHistory } from \"./AppHistory\";",
            "export type { AppSettings } from \"./AppSettings\";",
            "export type { AppTrend } from \"./AppTrend\";",
            "export type { Confidence } from \"./Confidence\";",
            "export type { HistoryPoint } from \"./HistoryPoint\";",
            "export type { HistoryRange } from \"./HistoryRange\";",
            "export type { LeakAlert } from \"./LeakAlert\";",
            "export type { Pulse } from \"./Pulse\";",
            "export type { PulseLevel } from \"./PulseLevel\";",
            "export type { Sensitivity } from \"./Sensitivity\";",
            "export type { SnoozeMode } from \"./SnoozeMode\";",
            "export type { SnoozedApp } from \"./SnoozedApp\";",
            "export type { StartupEntry } from \"./StartupEntry\";",
            "export type { StartupImpact } from \"./StartupImpact\";",
            "export type { SystemHistory } from \"./SystemHistory\";",
            "export type { SystemHistoryPoint } from \"./SystemHistoryPoint\";",
            "export type { SystemMemory } from \"./SystemMemory\";",
            "",
        ]
        .join("\n");

        fs::write(bindings_dir.join("index.ts"), barrel)
            .expect("bindings barrel index.ts should write");
    }

    #[test]
    fn loads_embedded_rules_and_resolves_profiles() {
        let rules = RuleSet::default_embedded().expect("embedded rules.json should parse");
        assert_eq!(rules.version, 1);

        let generic = rules.effective_rule_for(r"c:\apps\demo.exe|demo inc.", "demo.exe");
        assert_eq!(generic.rule_id, "sustained-background-leak-v1");
        assert_eq!(generic.min_growth_bytes, 157_286_400);

        let browser = rules.effective_rule_for(
            r"c:\program files\google\chrome\application\chrome.exe|google llc",
            "chrome.exe",
        );
        assert_eq!(browser.rule_id, "profile-browser");
        assert_eq!(browser.min_growth_bytes, 471_859_200);
    }

    #[test]
    fn detects_background_leak_and_rejects_trough_foreground_and_suppressed() {
        let rules = RuleSet::default_embedded().expect("embedded rules");
        let app_key = r"c:\apps\leaky\worker.exe|acme";
        let mb = 1024 * 1024_u64;

        // 1. Steady background leak: +220 MB over 120 minutes (300s step, 25 points)
        let mut leak_series = Vec::new();
        for i in 0..=24 {
            leak_series.push(LeakSample {
                ts_unix_s: 1_760_000_000 + i * 300,
                commit_bytes: (200 + (i as u64) * 9) * mb,
                private_ws_bytes: (180 + (i as u64) * 8) * mb,
                is_foreground: false,
            });
        }
        let eval = evaluate_app_series(app_key, "worker.exe", &leak_series, &rules, None);
        assert!(eval.alert.is_some(), "expected leak alert: {eval:?}");
        assert_eq!(eval.trend, AppTrend::Rising);
        assert_eq!(eval.rejected_reason, None);

        // 2. Suppression gates (snoozed / ignored / cooldown)
        let snoozed = evaluate_app_series(
            app_key,
            "worker.exe",
            &leak_series,
            &rules,
            Some(&SuppressionContext {
                now_unix_s: 1_760_007_200,
                snooze_until: Some(1_760_010_800),
                ignored: false,
                last_alert_ts: None,
                alerts_last_24h: 0,
            }),
        );
        assert!(snoozed.alert.is_none());
        assert_eq!(snoozed.rejected_reason, Some("snoozed"));

        let cooldown = evaluate_app_series(
            app_key,
            "worker.exe",
            &leak_series,
            &rules,
            Some(&SuppressionContext {
                now_unix_s: 1_760_007_200,
                snooze_until: None,
                ignored: false,
                last_alert_ts: Some(1_760_005_000),
                alerts_last_24h: 1,
            }),
        );
        assert!(cooldown.alert.is_none());
        assert_eq!(cooldown.rejected_reason, Some("cooldown"));

        // 3. Mostly foreground growth is rejected
        let fg_series: Vec<LeakSample> = leak_series
            .iter()
            .map(|s| LeakSample {
                is_foreground: true,
                ..*s
            })
            .collect();
        let fg_eval = evaluate_app_series(app_key, "worker.exe", &fg_series, &rules, None);
        assert!(fg_eval.alert.is_none());
        assert_eq!(fg_eval.rejected_reason, Some("mostly_foreground"));

        // 4. Trough recovery back to prior pre-window peak is rejected
        let mut recovery_series = vec![LeakSample {
            ts_unix_s: 1_759_996_000,
            commit_bytes: 500 * mb,
            private_ws_bytes: 450 * mb,
            is_foreground: false,
        }];
        recovery_series.extend(leak_series);
        let rec_eval = evaluate_app_series(app_key, "worker.exe", &recovery_series, &rules, None);
        assert!(rec_eval.alert.is_none());
        assert_eq!(rec_eval.rejected_reason, Some("trough_recovery"));
    }

    #[test]
    fn builds_pulse_with_analysis_sentences() {
        let mut trends = std::collections::HashMap::new();
        trends.insert("c:\\apps\\demo.exe".to_string(), AppTrend::Rising);
        let snapshot = SystemSnapshot {
            ts_unix_s: 1_760_000_000,
            system: SystemMemory {
                phys_total: 16_000,
                phys_avail: 8_000,
                commit_total: 10_000,
                commit_limit: 24_000,
                high_water_commit: 10_000,
            },
            processes: vec![ProcessSample {
                pid: 1,
                name: "demo.exe".to_string(),
                exe_path: Some("C:\\Apps\\demo.exe".to_string()),
                publisher: None,
                commit_bytes: 5_000,
                private_ws_bytes: 4_000,
                is_foreground: false,
                access: AccessLevel::Full,
            }],
        };

        let (watch_pulse, _) = build_pulse_with_analysis(&snapshot, 0, 10, &trends, &[], true);
        assert_eq!(watch_pulse.level, PulseLevel::Watch);
        assert_eq!(
            watch_pulse.sentence,
            "Keeping an eye on steady memory growth."
        );
        assert_eq!(watch_pulse.top[0].trend, AppTrend::Rising);

        let alert = LeakAlert {
            id: "alert-1".to_string(),
            app_key: "c:\\apps\\demo.exe".to_string(),
            since: "2026-12-02T00:00:00Z".to_string(),
            slope_bytes_per_hour: 100_000_000.0,
            growth_bytes: 200_000_000,
            window_minutes: 120,
            confidence: Confidence::High,
            rule_id: "sustained-background-leak-v1".to_string(),
        };
        let (attn_pulse, _) = build_pulse_with_analysis(&snapshot, 0, 10, &trends, &[alert], true);
        assert_eq!(attn_pulse.level, PulseLevel::Attention);
        assert_eq!(
            attn_pulse.sentence,
            "demo.exe has been steadily climbing in the background."
        );
    }

    #[test]
    fn handles_unc_paths_invalid_rules_clock_skew_and_post_sleep_boundary() {
        assert_eq!(
            normalize_exe_path(r"\\?\UNC\server\share\app.exe"),
            r"\\server\share\app.exe"
        );

        let invalid_json = include_str!("../rules.json")
            .replace(r#""sleepGapSeconds": 600"#, r#""sleepGapSeconds": 0"#);
        assert!(RuleSet::from_json_str(&invalid_json).is_err());

        let rules = RuleSet::default_embedded().expect("embedded rules");
        let app_key = r"c:\apps\leaky\worker.exe|acme";
        let mb = 1024 * 1024_u64;

        // Backward clock skew (`now_unix_s < last_alert_ts`) should not trap cooldown forever.
        let mut leak_series = Vec::new();
        for i in 0..=24 {
            leak_series.push(LeakSample {
                ts_unix_s: 1_760_000_000 + i * 300,
                commit_bytes: (200 + (i as u64) * 9) * mb,
                private_ws_bytes: (180 + (i as u64) * 8) * mb,
                is_foreground: false,
            });
        }
        let backward_clock = evaluate_app_series(
            app_key,
            "worker.exe",
            &leak_series,
            &rules,
            Some(&SuppressionContext {
                now_unix_s: 1_760_007_200,
                snooze_until: None,
                ignored: false,
                last_alert_ts: Some(1_760_099_999),
                alerts_last_24h: 0,
            }),
        );
        assert!(backward_clock.alert.is_some());

        // Post-sleep warmup should still trim when the pre-sleep sample sits just before window_start.
        let wake_ts = 1_760_000_000_i64;
        let window_secs = i64::from(rules.default_rule.window_minutes) * 60;
        let end_ts = wake_ts + window_secs - 10;
        let mut sleep_boundary_series = vec![LeakSample {
            ts_unix_s: wake_ts - 1_200,
            commit_bytes: 100 * mb,
            private_ws_bytes: 90 * mb,
            is_foreground: false,
        }];
        // Two huge warmup refault spikes within 600s of wake, followed by completely flat steady memory.
        sleep_boundary_series.push(LeakSample {
            ts_unix_s: wake_ts,
            commit_bytes: 100 * mb,
            private_ws_bytes: 90 * mb,
            is_foreground: false,
        });
        sleep_boundary_series.push(LeakSample {
            ts_unix_s: wake_ts + 300,
            commit_bytes: 400 * mb,
            private_ws_bytes: 380 * mb,
            is_foreground: false,
        });
        let mut t = wake_ts + 900;
        while t <= end_ts {
            sleep_boundary_series.push(LeakSample {
                ts_unix_s: t,
                commit_bytes: 400 * mb,
                private_ws_bytes: 380 * mb,
                is_foreground: false,
            });
            t += 300;
        }
        let post_sleep_eval =
            evaluate_app_series(app_key, "worker.exe", &sleep_boundary_series, &rules, None);
        assert!(post_sleep_eval.alert.is_none());
        assert_eq!(post_sleep_eval.trend, AppTrend::Steady);

        // Sparse second half (3 samples in second half of span with 1200s sleep_gap_seconds) should still detect ongoing growth.
        let mut custom_rules = rules.clone();
        custom_rules.default_rule.sleep_gap_seconds = 1_500;
        let mut sparse_tail = Vec::new();
        for i in 0..14 {
            sparse_tail.push(LeakSample {
                ts_unix_s: 1_760_000_000 + i * 200,
                commit_bytes: (200 + (i as u64) * 6) * mb,
                private_ws_bytes: (180 + (i as u64) * 5) * mb,
                is_foreground: false,
            });
        }
        sparse_tail.push(LeakSample {
            ts_unix_s: 1_760_004_000,
            commit_bytes: 340 * mb,
            private_ws_bytes: 310 * mb,
            is_foreground: false,
        });
        sparse_tail.push(LeakSample {
            ts_unix_s: 1_760_005_200,
            commit_bytes: 385 * mb,
            private_ws_bytes: 350 * mb,
            is_foreground: false,
        });
        sparse_tail.push(LeakSample {
            ts_unix_s: 1_760_006_400,
            commit_bytes: 430 * mb,
            private_ws_bytes: 390 * mb,
            is_foreground: false,
        });
        let sparse_eval =
            evaluate_app_series(app_key, "worker.exe", &sparse_tail, &custom_rules, None);
        assert!(
            sparse_eval.alert.is_some(),
            "sparse tail eval: {sparse_eval:?}"
        );
    }
}
