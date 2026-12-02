use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use thiserror::Error;

const DEFAULT_BASE_TS_UNIX_S: i64 = 1_760_000_000;
const BASE_COMMIT_BYTES: u64 = 48 * 1024 * 1024;
const BASE_WS_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Config {
    mb_per_min: u64,
    minutes: u64,
    interval_secs: u64,
    emit_trace: Option<PathBuf>,
    run: bool,
}

#[derive(Debug, Error, PartialEq, Eq)]
enum ArgError {
    #[error("missing value for {0}")]
    MissingValue(String),
    #[error("invalid positive integer for {flag}: {value}")]
    InvalidInt { flag: String, value: String },
    #[error("unknown argument: {0}")]
    Unknown(String),
}

fn parse_positive_u64(flag: &str, value: String) -> Result<u64, ArgError> {
    let parsed: u64 = value.parse().map_err(|_| ArgError::InvalidInt {
        flag: flag.to_string(),
        value: value.clone(),
    })?;
    if parsed == 0 {
        return Err(ArgError::InvalidInt {
            flag: flag.to_string(),
            value,
        });
    }
    Ok(parsed)
}

fn parse_args<I>(args: I) -> Result<Config, ArgError>
where
    I: IntoIterator<Item = String>,
{
    let mut cfg = Config {
        mb_per_min: 10,
        minutes: 1,
        interval_secs: 60,
        emit_trace: None,
        run: false,
    };

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--mb-per-min" => {
                let value = iter
                    .next()
                    .ok_or_else(|| ArgError::MissingValue("--mb-per-min".to_string()))?;
                cfg.mb_per_min = parse_positive_u64("--mb-per-min", value)?;
            }
            "--minutes" => {
                let value = iter
                    .next()
                    .ok_or_else(|| ArgError::MissingValue("--minutes".to_string()))?;
                cfg.minutes = parse_positive_u64("--minutes", value)?;
            }
            "--interval-secs" => {
                let value = iter
                    .next()
                    .ok_or_else(|| ArgError::MissingValue("--interval-secs".to_string()))?;
                cfg.interval_secs = parse_positive_u64("--interval-secs", value)?;
            }
            "--emit-trace" => {
                let value = iter
                    .next()
                    .ok_or_else(|| ArgError::MissingValue("--emit-trace".to_string()))?;
                if value.trim().is_empty() {
                    return Err(ArgError::MissingValue("--emit-trace".to_string()));
                }
                cfg.emit_trace = Some(PathBuf::from(value));
            }
            "--run" => {
                cfg.run = true;
            }
            other => return Err(ArgError::Unknown(other.to_string())),
        }
    }

    Ok(cfg)
}

fn build_synthetic_csv(cfg: &Config) -> String {
    let total_secs = cfg.minutes.saturating_mul(60);
    let interval = cfg.interval_secs.max(1);
    let steps = (total_secs / interval).max(1);
    let bytes_per_sec = cfg.mb_per_min.saturating_mul(1024 * 1024) / 60;

    let mut out =
        String::from("ts_unix_s,app_key,procs,commit_bytes,private_ws_bytes,is_foreground\n");
    for step in 0..=steps {
        let elapsed_s = step.saturating_mul(interval);
        let ts =
            DEFAULT_BASE_TS_UNIX_S.saturating_add(i64::try_from(elapsed_s).unwrap_or(i64::MAX));
        let delta = elapsed_s.saturating_mul(bytes_per_sec);
        let commit = BASE_COMMIT_BYTES.saturating_add(delta);
        let ws = BASE_WS_BYTES.saturating_add((delta * 9) / 10);
        out.push_str(&format!(
            "{ts},c:\\tools\\leaky.exe|tidemark,1,{commit},{ws},false\n"
        ));
    }
    out
}

fn run_leak(cfg: &Config) {
    let total_secs = cfg.minutes.saturating_mul(60);
    let interval = cfg.interval_secs.max(1);
    let steps = (total_secs / interval).max(1);
    let bytes_per_tick = usize::try_from(
        (cfg.mb_per_min
            .saturating_mul(1024 * 1024)
            .saturating_mul(interval))
            / 60,
    )
    .unwrap_or(1024 * 1024)
    .max(4096);

    let mut retained: Vec<Vec<u8>> = Vec::new();
    for tick in 1..=steps {
        let mut block = vec![0x5A_u8; bytes_per_tick];
        // Touch pages so commit & working set are backed by OS memory.
        for byte in block.iter_mut().step_by(4096) {
            *byte = (tick & 0xFF) as u8;
        }
        retained.push(block);
        println!(
            "leaky: tick {tick}/{steps} (+{} KB retained, total {} MB)",
            bytes_per_tick / 1024,
            (retained.len().saturating_mul(bytes_per_tick)) / (1024 * 1024)
        );
        if tick < steps {
            thread::sleep(Duration::from_secs(interval));
        }
    }
    drop(retained);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(args) {
        Ok(cfg) => {
            if let Some(ref trace_path) = cfg.emit_trace {
                if let Some(parent) = trace_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        if let Err(err) = fs::create_dir_all(parent) {
                            eprintln!("leaky error creating trace directory: {err}");
                            std::process::exit(1);
                        }
                    }
                }
                let csv = build_synthetic_csv(&cfg);
                if let Err(err) = fs::write(trace_path, csv) {
                    eprintln!("leaky error writing trace {}: {err}", trace_path.display());
                    std::process::exit(1);
                }
                println!("leaky wrote calibration trace to {}", trace_path.display());
            }

            if cfg.run {
                run_leak(&cfg);
            } else if cfg.emit_trace.is_none() {
                println!(
                    "leaky dry-run: would allocate {} MB/min for {} min(s) (interval {} s). Pass --run to allocate.",
                    cfg.mb_per_min, cfg.minutes, cfg.interval_secs
                );
            }
        }
        Err(err) => {
            eprintln!("leaky error: {err}");
            eprintln!(
                "usage: leaky [--mb-per-min <N>] [--minutes <M>] [--interval-secs <S>] [--emit-trace <PATH>] [--run]"
            );
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_and_flags() {
        let default_cfg = parse_args(Vec::<String>::new()).expect("defaults should parse");
        assert_eq!(
            default_cfg,
            Config {
                mb_per_min: 10,
                minutes: 1,
                interval_secs: 60,
                emit_trace: None,
                run: false,
            }
        );

        let custom = parse_args(
            [
                "--mb-per-min",
                "25",
                "--minutes",
                "5",
                "--interval-secs",
                "10",
                "--emit-trace",
                "trace.csv",
                "--run",
            ]
            .into_iter()
            .map(String::from),
        )
        .expect("custom flags should parse");
        assert_eq!(
            custom,
            Config {
                mb_per_min: 25,
                minutes: 5,
                interval_secs: 10,
                emit_trace: Some(PathBuf::from("trace.csv")),
                run: true,
            }
        );
    }

    #[test]
    fn rejects_missing_or_unknown_args() {
        assert_eq!(
            parse_args(["--mb-per-min".to_string()]),
            Err(ArgError::MissingValue("--mb-per-min".to_string()))
        );
        assert_eq!(
            parse_args(["--interval-secs".to_string(), "0".to_string()]),
            Err(ArgError::InvalidInt {
                flag: "--interval-secs".to_string(),
                value: "0".to_string(),
            })
        );
        assert_eq!(
            parse_args(["--bogus".to_string()]),
            Err(ArgError::Unknown("--bogus".to_string()))
        );
    }

    #[test]
    fn emits_monotonic_synthetic_csv_trace() {
        let cfg = Config {
            mb_per_min: 4,
            minutes: 90,
            interval_secs: 300,
            emit_trace: None,
            run: false,
        };
        let csv = build_synthetic_csv(&cfg);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "ts_unix_s,app_key,procs,commit_bytes,private_ws_bytes,is_foreground"
        );
        assert_eq!(lines.len(), 20);
        assert!(lines[19].contains(",c:\\tools\\leaky.exe|tidemark,1,"));
    }
}
