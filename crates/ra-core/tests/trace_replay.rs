use std::fs;
use std::path::Path;

use ra_core::{replay_trace_csv, ReplayMetrics, RuleSet};

struct TraceExpectation {
    file: &'static str,
    expected_leak: bool,
}

const BASELINE_TRACES: &[TraceExpectation] = &[
    TraceExpectation {
        file: "leaking_electron.csv",
        expected_leak: true,
    },
    TraceExpectation {
        file: "leaky_tool_calibration.csv",
        expected_leak: true,
    },
    TraceExpectation {
        file: "chrome_tabs_baseline.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "vscode_workspace_baseline.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "game_session_baseline.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "idle_desktop_baseline.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "sleep_resume_baseline.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "protected_svchost.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "adv_browser_staggered_bursts.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "adv_gc_sawtooth_aliasing.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "adv_sleep_resume_refault.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "adv_ide_indexing_spike.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "adv_fg_editing_bursts.csv",
        expected_leak: false,
    },
    TraceExpectation {
        file: "adv_slow_leak_floor_gc.csv",
        expected_leak: true,
    },
    TraceExpectation {
        file: "adv_trough_recovery_bypass.csv",
        expected_leak: false,
    },
];

#[test]
fn replay_all_trace_fixtures_meets_precision_and_recall() {
    let rules = RuleSet::default_embedded().expect("embedded rules.json should parse");
    let traces_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/traces");

    let mut metrics = ReplayMetrics::default();
    let mut mismatches = Vec::new();
    println!(
        "{:<34} | {:<8} | {:<8} | {:>9} | {:>9} | {:>5} | {:>5} | reason",
        "trace", "expected", "detected", "slope_mbh", "growth_mb", "mono", "r2"
    );

    for case in BASELINE_TRACES {
        let path = traces_dir.join(case.file);
        let csv = fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("failed reading {}: {err}", path.display()));
        let outcomes = replay_trace_csv(&csv, &rules)
            .unwrap_or_else(|err| panic!("failed replaying {}: {err}", case.file));
        assert_eq!(
            outcomes.len(),
            1,
            "expected single primary app group in {}",
            case.file
        );

        let outcome = &outcomes[0];
        let detected = outcome.evaluation.alert.is_some();
        metrics.record(case.expected_leak, detected);

        let slope_mbh = outcome.evaluation.slope_bph / (1024.0 * 1024.0);
        let growth_mb = (outcome.evaluation.growth_bytes as f64) / (1024.0 * 1024.0);
        let reason = outcome.evaluation.rejected_reason.unwrap_or("alert");

        println!(
            "{:<34} | {:<8} | {:<8} | {:>9.1} | {:>9.1} | {:>5.2} | {:>5.2} | {}",
            case.file,
            case.expected_leak,
            detected,
            slope_mbh,
            growth_mb,
            outcome.evaluation.monotonicity,
            outcome.evaluation.r_squared,
            reason
        );

        if detected != case.expected_leak {
            mismatches.push(format!(
                "{} (expected={}, detected={detected}, slope={slope_mbh:.1} MB/h, growth={growth_mb:.1} MB, mono={:.2}, r2={:.2}, reason={reason})",
                case.file,
                case.expected_leak,
                outcome.evaluation.monotonicity,
                outcome.evaluation.r_squared
            ));
        }
    }

    println!(
        "SUMMARY tp={} fp={} tn={} fn={} precision={:.3} recall={:.3}",
        metrics.tp,
        metrics.fp,
        metrics.tn,
        metrics.fn_count,
        metrics.precision(),
        metrics.recall()
    );

    assert!(
        mismatches.is_empty(),
        "trace mismatches:\n{}",
        mismatches.join("\n")
    );
    assert_eq!(metrics.fp, 0, "unexpected false positives: {metrics:?}");
    assert_eq!(
        metrics.fn_count, 0,
        "unexpected false negatives: {metrics:?}"
    );
    assert!((metrics.precision() - 1.0).abs() < f64::EPSILON);
    assert!((metrics.recall() - 1.0).abs() < f64::EPSILON);
}
