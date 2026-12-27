use rivet_core::{dataset, report};
use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

fn read(path: &Path) -> Result<Value, String> {
    let input = File::open(path).map_err(|e| format!("{} {e}", path.display()))?;
    let mut reader = BufReader::new(input);
    if reader
        .fill_buf()
        .map_err(|e| format!("{} {e}", path.display()))?
        .starts_with(b"\xef\xbb\xbf")
    {
        reader.consume(3);
    }
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("jsonl"))
    {
        let mut entries = Vec::new();
        for (i, line) in reader.lines().enumerate() {
            let line = line.map_err(|e| e.to_string())?;
            if line.trim().is_empty() {
                continue;
            }
            let row = serde_json::from_str(line.trim_start_matches('\u{feff}'))
                .map_err(|e| format!("{} {}행 {e}", path.display(), i + 1))?;
            entries.push(row);
        }
        Ok(Value::Array(entries))
    } else {
        serde_json::from_reader(reader).map_err(|e| format!("{} {e}", path.display()))
    }
}
fn document(path: &Path, score: bool) -> Result<Value, String> {
    if path.is_file() {
        return read(path);
    }
    let registration = path.join("registration.jsonl");
    let inputs = path.join("inputs.jsonl");
    if inputs.exists() && registration.exists() {
        return Err("Choose inputs.jsonl or registration.jsonl.".into());
    }
    let mut data = json!({"schema":dataset::SCHEMA,"inputs":read(if registration.exists(){&registration}else{&inputs})?,
        "policy":read(&path.join("policy.json"))?});
    if score {
        for key in ["input_checks", "records", "responses"] {
            let file = path.join(format!("{key}.jsonl"));
            if file.try_exists().map_err(|e| e.to_string())? {
                data[key] = read(&file)?;
            }
        }
    }
    Ok(data)
}
pub fn run(args: &[String]) -> Result<(i32, Value), String> {
    let usage = "rivet dataset init INPUTS.jsonl --output policy.json | register PATH --output registration.json | score PATH --registration registration.json [--output-dir DIR] [--require-complete] | verify PATH --registration registration.json --result FILE_OR_DIR";
    if args.len() < 2 {
        return Err(usage.into());
    }
    let mode = args[0].as_str();
    let path = Path::new(&args[1]);
    let mut args = args[2..].iter();
    let mut output = None;
    let mut registration = None;
    let mut saved = None;
    let mut require = false;
    while let Some(k) = args.next() {
        let slot = match k.as_str() {
            "--output" if matches!(mode, "init" | "register") && output.is_none() => &mut output,
            "--output-dir" if mode == "score" && output.is_none() => &mut output,
            "--result" if mode == "verify" && saved.is_none() => &mut saved,
            "--registration" if matches!(mode, "score" | "verify") && registration.is_none() => {
                &mut registration
            }
            "--require-complete" if mode == "score" && !require => {
                require = true;
                continue;
            }
            _ => return Err(usage.into()),
        };
        *slot = Some(Path::new(args.next().ok_or(usage)?));
    }
    if matches!(mode, "score" | "verify") {
        if mode == "verify" && (registration.is_none() || saved.is_none()) {
            return Err(usage.into());
        }
        let input = document(path, true)?;
        let pin = match registration {
            Some(file) => {
                let reg = read(file)?;
                if reg["schema"] != "rivet.dataset.registration.v1" {
                    return Err("Expected a RIVET dataset registration.".into());
                }
                if !same_json(&dataset::register(&input)?, &reg) {
                    return Err("Saved registration differs from the supplied dataset.".into());
                }
                reg["contract_sha256"].as_str().ok_or(usage)?.to_string()
            }
            None if input["policy"]["source"] == "fixture" => {
                dataset::register(&input)?["contract_sha256"]
                    .as_str()
                    .unwrap()
                    .to_string()
            }
            None => return Err("Use --registration with the saved registration.".into()),
        };
        let mut result = dataset::assess(&input, &pin)?;
        if require && result["eligible_for_final"] != true {
            return Ok((
                2,
                json!({"status":"incomplete","reason":"Final export requires reviewed evidence for all registered trials and an evaluation input.",
                "coverage":result["coverage"],"priority_scope":result["priority_scope"],
                "evidence_sources":result["audit"]["evidence_sources"],"control_registered":result["audit"]["control_registered"],
                "followup":result["followup"],"score":null}),
            ));
        }
        result["binary_sha256"] = json!(super::engine_hash()?);
        if let Some(path) = saved {
            return verify(&result, path);
        }
        if let Some(dir) = output {
            let files = report::write_bundle(&result, dir)?;
            return Ok((
                0,
                json!({"files":files,"source":result["source"],"priority_score":result["priority_score"],"priority_policy":result["priority"]["policy"],"score":result["score"],"coverage":result["coverage"],
                "priority_scope":result["priority_scope"],"control_registered":result["audit"]["control_registered"],
                "evidence_sources":result["audit"]["evidence_sources"],
                "contract_sha256":pin,"complete":result["complete"],"eligible_for_final":result["eligible_for_final"]}),
            ));
        }
        return Ok((0, result));
    }
    let result = match mode {
        "init" => {
            let rows = read(path)?;
            let data = if rows.is_array() {
                json!({"inputs":rows})
            } else {
                rows
            };
            dataset::draft(&data)?["policy"].take()
        }
        "register" => dataset::register(&document(path, false)?)?,
        _ => return Err(usage.into()),
    };
    if let Some(dest) = output {
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(dest)
            .map_err(|e| format!("{} {e}", dest.display()))?;
        writeln!(
            f,
            "{}",
            serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
        )
        .map_err(|e| e.to_string())?;
        return Ok((
            0,
            json!({"output":dest,"contract_sha256":result["contract_sha256"],"inputs":result["inputs"].as_array().map(Vec::len),
        "profiles":result["profiles"].as_array().map(Vec::len),"slots":result["slots"]}),
        ));
    }
    Ok((0, result))
}

/// The CLI directory export is deterministic. A JSON-only check also accepts
/// browser exports with different indentation and object key order.
fn verify(result: &Value, path: &Path) -> Result<(i32, Value), String> {
    let bundle = path.is_dir();
    if bundle {
        let check = |name: &str, expected: &[u8]| -> Result<(), String> {
            let p = path.join(name);
            let mut f = BufReader::new(File::open(&p).map_err(|e| format!("{} {e}", p.display()))?);
            let mut offset = 0;
            loop {
                let bytes = f.fill_buf().map_err(|e| e.to_string())?;
                if bytes.is_empty() && offset == expected.len() {
                    return Ok(());
                }
                if bytes.is_empty() || !expected[offset..].starts_with(bytes) {
                    return Err(format!(
                        "Replay mismatch in {name}. Use the original binary, registration and evidence."
                    ));
                }
                offset += bytes.len();
                let size = bytes.len();
                f.consume(size);
            }
        };
        check(
            "rivet-result.json",
            &serde_json::to_vec_pretty(result).map_err(|e| e.to_string())?,
        )?;
        check("rivet-result.md", report::markdown(result).as_bytes())?;
        check("rivet-result.html", report::html(result).as_bytes())?;
    } else {
        let saved = read(path)?;
        if saved["binary_sha256"] != result["binary_sha256"] {
            return Err("Binary fingerprint mismatch. Use the original RIVET executable.".into());
        }
        // Round-trip both sides with the same JSON number parser.
        let expected: Value =
            serde_json::from_slice(&serde_json::to_vec(result).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if !same_json(&saved, &expected) {
            return Err("Replay mismatch in the saved JSON. Check the evidence and report.".into());
        }
    }
    Ok((
        0,
        json!({"schema":"rivet.dataset.replay.v1","status":"matched",
        "scope":if bundle {"cli_bundle_bytes"}else{"json_values"},
        "binary_sha256":result["binary_sha256"],"contract_sha256":result["contract_sha256"],
        "evidence_sha256":result["evidence_sha256"],"version":result["version"],
        "complete":result["complete"],"eligible_for_final":result["eligible_for_final"],
        "priority_scope":result["priority_scope"],"control_registered":result["audit"]["control_registered"],
        "evidence_sources":result["audit"]["evidence_sources"],
        "coverage":result["coverage"]}),
    ))
}

/// Browser JSON.stringify emits 7 for 7.0. Compare those spellings exactly
/// without rounding fractional values or converting large IDs through f64.
fn same_json(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| same_json(v, w)))
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(v, w)| same_json(v, w))
        }
        (Value::Number(a), Value::Number(b)) if a.is_f64() != b.is_f64() => {
            let (float, integer) = if a.is_f64() { (a, b) } else { (b, a) };
            integer.as_i64().is_some_and(|n| {
                n.unsigned_abs() < (1_u64 << 53) && float.as_f64() == Some(n as f64)
            })
        }
        _ => left == right,
    }
}

#[test]
fn browser_number_spelling_does_not_mask_an_edit() {
    assert!(same_json(&json!({"a":[0.0, 7.0]}), &json!({"a":[0,7]})));
    for changed in [
        json!({"a":[0,7.01]}),
        json!({"a":[0,7,0]}),
        json!({"a":[0,"7"]}),
        json!({"a":[0,7],"b":null}),
    ] {
        assert!(!same_json(&json!({"a":[0.0,7.0]}), &changed));
    }
    assert!(!same_json(
        &json!(9007199254740992.0),
        &json!(9007199254740993u64)
    ));
}
