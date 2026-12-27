mod dataset_cli;
use rivet_core::{MAX_DOCUMENT_BYTES, aggregate, evaluate, hash_bytes, report, server, validation};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

fn read_bounded(reader: impl Read, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err(format!("document exceeds {} MiB", limit / 1024 / 1024));
    }
    Ok(bytes)
}
fn engine_hash() -> Result<String, String> {
    let path = if cfg!(target_os = "linux") {
        PathBuf::from("/proc/self/exe")
    } else {
        std::env::current_exe().map_err(|e| e.to_string())?
    };
    Ok(hash_bytes(&std::fs::read(path).map_err(|e| e.to_string())?))
}
fn run() -> Result<(i32, Value), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let command = args
        .first()
        .map(String::as_str)
        .ok_or("run rivet help for usage")?;
    match command {
        "dataset" => dataset_cli::run(&args[1..]),
        "--version" => Ok((
            0,
            json!({"product":"RIVET","version":env!("CARGO_PKG_VERSION")}),
        )),
        "--help" | "help" => {
            let commands = json!({
            "self-test [--output-dir DIR]":"Verify embedded reference cases, official CVSS vectors and end-to-end arithmetic",
            "example":"Print the complete synthetic assessment input",
            "example --dataset":"Print the placement pair with 50 archived response reviews",
            "example --dataset NAME":"Print an archived dataset by name (placement, privacy, box-study)",
            "dataset init INPUTS.jsonl --output POLICY.json":"Create a rule inventory template from a registration file",
            "dataset register PATH --output REGISTRATION.json":"Pin a dataset before attaching observed evidence",
            "dataset verify PATH --registration REGISTRATION.json --result FILE_OR_DIR":"Recompute the result with this binary and compare saved JSON values or all three CLI report files",
            "dataset score PATH --registration REGISTRATION.json [--output-dir DIR] [--require-complete]":"Join archived evidence, compute the 5 by 5 averages and export reports",
            "example --bounty":"Print the synthetic single-submission priority example",
            "example --model-panel":"Print a synthetic five-repeat input using the rivet-5x5-v1 model weights",
            "control-rates [FILE] [--output-dir DIR]":"Compare weighted and equal plan rates from normal-only rivet-bench.score.v2 records",
            "assess [FILE] [--output-dir DIR]":"Evaluate a registered study from a file or standard input",
            "bounty-score [FILE] [--contract-sha256 SHA] [--require-complete] [--output-dir DIR]":"Score archived Physical AI bounty evidence using an operator-approved contract",
            "score VECTOR":"Calculate CVSS 4.0 from an explicitly supplied vector",
            "score-batch":"Calculate scores from a JSON array of CVSS 4.0 vectors on standard input",
            "standards":"List reference criteria",
            "standard-assess":"Evaluate one reference criterion from standard input",
            "standard-suite":"Check the embedded reference suite",
            "validate CASES.json --output NEW-REPORT.json":"Evaluate frozen cases against their expected results",
            "manual --output FILE.html":"Export the standalone offline manual",
            "serve [--port 8787] [--data-dir DIR] [--no-seed]":"Open the dashboard, /workbench and /guide.html",
            "evaluate [--output-dir DIR]":"Evaluate a record from standard input",
            "aggregate [--output-dir DIR]":"Aggregate registered pipeline trials from standard input"});
            Ok((0, json!({"commands":commands})))
        }
        "example" if (2..=3).contains(&args.len()) && args[1] == "--dataset" => {
            let name = args.get(2).map_or("placement", String::as_str);
            let data = rivet_core::dataset::named_example(name)
                .ok_or("Choose placement, privacy or box-study.")?;
            Ok((0, data))
        }
        "example" if args.len() == 1 => Ok((
            0,
            serde_json::from_str(include_str!("../fixtures/guide/assessment.json")).unwrap(),
        )),
        "example" if args.len() == 2 && args[1] == "--bounty" => Ok((
            0,
            serde_json::from_str(include_str!("../fixtures/guide/bounty.json")).unwrap(),
        )),
        "example" if args.len() == 2 && args[1] == "--model-panel" => Ok((
            0,
            serde_json::from_str(include_str!("../fixtures/guide/model-panel.json")).unwrap(),
        )),
        "self-test" => {
            let directory = match args.as_slice() {
                [_] => None,
                [_, flag, p] if flag == "--output-dir" => Some(Path::new(p)),
                _ => return Err("usage: rivet self-test [--output-dir DIR]".into()),
            };
            let mut result = rivet_core::selftest::run()?;
            result["binary_sha256"] = json!(engine_hash()?);
            if let Some(dir) = directory {
                report::write_bundle(&result, dir)?;
            }
            Ok((if result["failed"] == 0 { 0 } else { 1 }, result))
        }
        "score" if args.len() == 2 => Ok((0, rivet_core::scoring::cvss(&args[1])?)),
        "score-batch" if args.len() == 1 => {
            let input: Vec<String> =
                serde_json::from_slice(&read_bounded(io::stdin(), MAX_DOCUMENT_BYTES)?)
                    .map_err(|e| e.to_string())?;
            let result = input
                .iter()
                .map(|v| rivet_core::scoring::cvss(v))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((0, json!(result)))
        }
        "manual" if args.len() == 3 && args[1] == "--output" => {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&args[2])
                .map_err(|e| e.to_string())?;
            file.write_all(include_bytes!("../../web/guide.html"))
                .map_err(|e| e.to_string())?;
            Ok((0, json!({"manual":args[2]})))
        }
        "assess" | "bounty-score" | "control-rates" => {
            let mut input_path = None;
            let mut directory = None;
            let mut contract_sha256 = None;
            let mut require_complete = false;
            let mut rest = args[1..].iter();
            while let Some(arg) = rest.next() {
                match arg.as_str() {
                    "--output-dir" if directory.is_none() => {
                        directory = Some(Path::new(rest.next().ok_or("missing output directory")?));
                    }
                    "--contract-sha256"
                        if command == "bounty-score" && contract_sha256.is_none() =>
                    {
                        contract_sha256 =
                            Some(rest.next().ok_or("missing contract SHA-256")?.as_str());
                    }
                    "--require-complete" if command == "bounty-score" && !require_complete => {
                        require_complete = true;
                    }
                    _ if input_path.is_none() && !arg.starts_with('-') => input_path = Some(arg),
                    _ => {
                        return Err(format!(
                            "invalid arguments for rivet {command}; see rivet help"
                        ));
                    }
                }
            }
            let bytes = if let Some(path) = input_path {
                read_bounded(
                    std::fs::File::open(path).map_err(|e| e.to_string())?,
                    MAX_DOCUMENT_BYTES,
                )?
            } else {
                read_bounded(io::stdin(), MAX_DOCUMENT_BYTES)?
            };
            let input: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let mut result = if command == "bounty-score" {
                rivet_core::bounty_triage::assess(&input, contract_sha256)?
            } else if command == "control-rates" {
                rivet_core::model_panel::control_rates(&input)?
            } else {
                rivet_core::assessment::assess(&input)?
            };
            if require_complete {
                let reason = if result["source"] != "reviewed_records" {
                    Some("final benchmark export requires reviewed records")
                } else if result["model_panel"].is_null() {
                    Some("final benchmark export requires a five-model, five-repeat contract")
                } else if result["model_panel"]["complete"] != true
                    || result["ranking_status"] != "provisional_review"
                    || !result["score"].is_number()
                {
                    Some("some registered trials need evidence, see model_panel.inputs")
                } else {
                    None
                };
                if let Some(reason) = reason {
                    return Ok((
                        2,
                        json!({
                            "status": "invalid",
                            "reason": reason,
                            "score": null,
                            "coverage": result["coverage"],
                            "model_panel": result["model_panel"],
                        }),
                    ));
                }
            }
            result["audit"]["binary_sha256"] = json!(engine_hash()?);
            if let Some(dir) = directory {
                report::write_bundle(&result, dir)?;
            }
            Ok((0, result))
        }
        "standards" | "standard-suite" if args.len() == 1 => {
            let result = if command == "standards" {
                rivet_core::standards::catalog()
            } else {
                rivet_core::standards::run_suite()?
            };
            let exit_code = if result["failed"].as_u64().is_some_and(|n| n > 0) {
                1
            } else {
                0
            };
            Ok((exit_code, result))
        }
        "standard-assess" if args.len() == 1 => {
            let bytes = read_bounded(io::stdin(), MAX_DOCUMENT_BYTES)?;
            let input: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            Ok((0, rivet_core::standards::assess(&input)?))
        }
        "evaluate" | "aggregate" => {
            let directory = match args.as_slice() {
                [_] => None,
                [_, flag, path] if flag == "--output-dir" => Some(Path::new(path)),
                _ => {
                    return Err(
                        "usage: rivet evaluate|aggregate [--output-dir DIR] < document.json".into(),
                    );
                }
            };
            let bytes = read_bounded(io::stdin(), MAX_DOCUMENT_BYTES)?;
            let input: Value = serde_json::from_slice(&bytes)
                .map_err(|e| format!("invalid JSON at {}:{}", e.line(), e.column()))?;
            let result = if command == "evaluate" {
                evaluate(&input)?
            } else {
                aggregate(&input)?
            };
            if let Some(directory) = directory {
                report::write_bundle(&result, directory)?;
            }
            Ok((0, result))
        }
        "validate" => {
            if args.len() != 4 || args[2] != "--output" {
                return Err("usage: rivet validate CASES.json --output NEW-REPORT.json".into());
            }
            let file = std::fs::File::open(&args[1]).map_err(|e| e.to_string())?;
            let bytes = read_bounded(file, 64 * 1024 * 1024)?;
            let result = validation::run_cases(&bytes, &engine_hash()?)?;
            validation::save_report(&result, Path::new(&args[3]))?;
            let status = if result["failed"] == 0 { 0 } else { 1 };
            let summary = json!({"total":result["total"],"passed":result["passed"],"failed":result["failed"],
                "cases_sha256":result["cases_sha256"],"binary_sha256":result["binary_sha256"],"output":args[3]});
            Ok((status, summary))
        }
        "serve" => {
            let mut port = 8787;
            let mut directory = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
                .unwrap_or_else(|| PathBuf::from("."))
                .join("rivet");
            let mut seed = true;
            let mut index = 1;
            while index < args.len() {
                match args[index].as_str() {
                    "--port" => {
                        index += 1;
                        port = args
                            .get(index)
                            .ok_or("missing port")?
                            .parse::<u16>()
                            .map_err(|_| "invalid port")?;
                    }
                    "--data-dir" => {
                        index += 1;
                        directory = PathBuf::from(args.get(index).ok_or("missing data directory")?);
                    }
                    "--no-seed" => seed = false,
                    _ => {
                        return Err(
                            "usage: rivet serve [--port 8787] [--data-dir DIR] [--no-seed]".into(),
                        );
                    }
                }
                index += 1;
            }
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            runtime.block_on(server::serve(&directory, port, seed, engine_hash()?))?;
            Ok((0, json!({"status":"stopped"})))
        }
        _ => Err("unknown command or arguments. Run rivet help for usage".into()),
    }
}
fn main() {
    match run() {
        Ok((status, result)) => {
            println!("{result}");
            if status != 0 {
                std::process::exit(status);
            }
        }
        Err(reason) => {
            println!(
                "{}",
                json!({"status":"invalid","reason":reason,"score":null})
            );
            std::process::exit(2);
        }
    }
}
