use std::thread;
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Config {
    mb_per_min: u64,
    minutes: u64,
    run: bool,
}

#[derive(Debug, Error, PartialEq, Eq)]
enum ArgError {
    #[error("missing value for {0}")]
    MissingValue(String),
    #[error("invalid integer for {flag}: {value}")]
    InvalidInt { flag: String, value: String },
    #[error("unknown argument: {0}")]
    Unknown(String),
}

fn parse_args<I>(args: I) -> Result<Config, ArgError>
where
    I: IntoIterator<Item = String>,
{
    let mut cfg = Config {
        mb_per_min: 10,
        minutes: 1,
        run: false,
    };

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--mb-per-min" => {
                let value = iter
                    .next()
                    .ok_or_else(|| ArgError::MissingValue("--mb-per-min".to_string()))?;
                cfg.mb_per_min = value.parse().map_err(|_| ArgError::InvalidInt {
                    flag: "--mb-per-min".to_string(),
                    value,
                })?;
            }
            "--minutes" => {
                let value = iter
                    .next()
                    .ok_or_else(|| ArgError::MissingValue("--minutes".to_string()))?;
                cfg.minutes = value.parse().map_err(|_| ArgError::InvalidInt {
                    flag: "--minutes".to_string(),
                    value,
                })?;
            }
            "--run" => {
                cfg.run = true;
            }
            other => return Err(ArgError::Unknown(other.to_string())),
        }
    }

    Ok(cfg)
}

fn run_leak(cfg: Config) {
    let bytes_per_tick = (cfg.mb_per_min as usize) * 1024 * 1024;
    let mut retained: Vec<Vec<u8>> = Vec::new();
    for minute in 1..=cfg.minutes {
        let mut block = vec![0x5A_u8; bytes_per_tick];
        // Touch pages so commit & working set are backed by OS memory.
        for byte in block.iter_mut().step_by(4096) {
            *byte = (minute & 0xFF) as u8;
        }
        retained.push(block);
        println!(
            "leaky: tick {minute}/{} (+{} MB retained)",
            cfg.minutes, cfg.mb_per_min
        );
        if minute < cfg.minutes {
            thread::sleep(Duration::from_secs(60));
        }
    }
    drop(retained);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(args) {
        Ok(cfg) if cfg.run => run_leak(cfg),
        Ok(cfg) => {
            println!(
                "leaky dry-run: would allocate {} MB/min for {} min(s). Pass --run to allocate.",
                cfg.mb_per_min, cfg.minutes
            );
        }
        Err(err) => {
            eprintln!("leaky error: {err}");
            eprintln!("usage: leaky [--mb-per-min <N>] [--minutes <M>] [--run]");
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
                run: false,
            }
        );

        let custom = parse_args(
            ["--mb-per-min", "25", "--minutes", "5", "--run"]
                .into_iter()
                .map(String::from),
        )
        .expect("custom flags should parse");
        assert_eq!(
            custom,
            Config {
                mb_per_min: 25,
                minutes: 5,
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
            parse_args(["--bogus".to_string()]),
            Err(ArgError::Unknown("--bogus".to_string()))
        );
    }
}
