//! Execute frozen expectations in the same native judge used by the dashboard.
use crate::{aggregate, evaluate, hash_bytes};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs::OpenOptions, io::Write, path::Path};

pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            if a == b {
                return true;
            }
            if a.is_f64() == b.is_f64() {
                return false;
            }
            let (float, integer) = if a.is_f64() { (a, b) } else { (b, a) };
            let float = float.as_f64().unwrap();
            let integer = integer
                .as_i64()
                .map(i128::from)
                .or_else(|| integer.as_u64().map(i128::from));
            integer.is_some_and(|n| float.fract() == 0.0 && float == n as f64 && float as i128 == n)
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| same(a, b)))
        }
        _ => a == b,
    }
}
pub fn check(result: &Value, assertion: &Value) -> Result<Value, String> {
    let pointer = assertion["pointer"]
        .as_str()
        .ok_or("assertion needs JSON pointer")?;
    let actual = result
        .pointer(pointer)
        .ok_or_else(|| format!("missing/invalid pointer: {pointer}"))?;
    let expected = assertion.get("value").ok_or("assertion needs value")?;
    let op = assertion["op"].as_str().ok_or("assertion needs operator")?;
    let passed = match op {
        "eq" => same(actual, expected),
        "ne" => !same(actual, expected),
        "contains" | "not_contains" => {
            let found = match actual {
                Value::Array(values) => values.iter().any(|v| same(v, expected)),
                Value::String(s) => {
                    s.contains(expected.as_str().ok_or("string contains needs a string")?)
                }
                _ => return Err("contains requires an array or string".into()),
            };
            found == (op == "contains")
        }
        "length" => {
            let size = match actual {
                Value::Array(a) => a.len(),
                Value::Object(a) => a.len(),
                Value::String(a) => a.chars().count(),
                _ => return Err("length needs a collection".into()),
            };
            expected.as_u64() == Some(size as u64)
        }
        "any_match" | "none_match" => {
            let items = actual.as_array().ok_or("match requires array")?;
            let fields = expected
                .as_object()
                .ok_or("match requires object expectation")?;
            let found = items.iter().any(|item| {
                item.as_object().is_some_and(|object| {
                    fields
                        .iter()
                        .all(|(key, v)| object.get(key).is_some_and(|a| same(a, v)))
                })
            });
            found == (op == "any_match")
        }
        _ => return Err(format!("unknown operator: {op}")),
    };
    let mut out = assertion.clone();
    out["actual"] = actual.clone();
    out["passed"] = json!(passed);
    Ok(out)
}
pub fn run_cases(raw: &[u8], engine_hash: &str) -> Result<Value, String> {
    let bundle: Value = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    if bundle["schema"] != "rivet.independent-cases.v1" {
        return Err("expected rivet.independent-cases.v1".into());
    }
    let cases = bundle["cases"]
        .as_array()
        .filter(|c| !c.is_empty() && c.len() <= 4096)
        .ok_or("expected 1..4096 cases")?;
    let mut ids = BTreeSet::new();
    let mut results = Vec::new();
    for case in cases {
        let id = case["id"].as_str().ok_or("case needs string id")?;
        if !ids.insert(id) {
            return Err("duplicate case id".into());
        }
        let expected_exit = case["expected_exit"]
            .as_u64()
            .filter(|v| [0, 2].contains(v))
            .ok_or("expected exit must be 0 or 2")?;
        let assertions = case["checks"].as_array().ok_or("case needs checks array")?;
        if assertions.iter().any(|a| !a.is_object()) {
            return Err("assertions must be objects".into());
        }
        if expected_exit == 0 && assertions.is_empty() {
            return Err("accepted inputs need assertions".into());
        }
        let input = case.get("document").ok_or("missing case document")?;
        let result = match case["command"].as_str() {
            Some("evaluate") => evaluate(input),
            Some("aggregate") => aggregate(input),
            _ => return Err("case command must be evaluate or aggregate".into()),
        };
        let (actual_exit, result) = match result {
            Ok(value) => (0, value),
            Err(reason) => (2, json!({"status":"invalid","reason":reason,"score":null})),
        };
        let checks: Vec<_> = assertions
            .iter()
            .map(|assertion| {
                check(&result, assertion).unwrap_or_else(|message| {
                    let mut failed = assertion.clone();
                    failed["passed"] = json!(false);
                    failed["error"] = json!(message);
                    failed
                })
            })
            .collect();
        let passed = actual_exit == expected_exit && checks.iter().all(|a| a["passed"] == true);
        results.push(json!({"id":id,"area":case["area"],"description":case["description"],"requirement":case["requirement"],
            "passed":passed,"expected_exit":expected_exit,"actual_exit":actual_exit,"checks":checks,"result":result,"error":null,
            "input_sha256":hash_bytes(serde_json::to_string(input).map_err(|e|e.to_string())?.as_bytes())}));
    }
    let passed = results.iter().filter(|r| r["passed"] == true).count();
    Ok(
        json!({"schema":"rivet.validation.v1","executor":"rust_in_process","created_at":chrono::Utc::now().to_rfc3339(),
        "author":bundle["author"],"cases_sha256":hash_bytes(raw),"binary_sha256":engine_hash,"total":results.len(),"passed":passed,"failed":results.len()-passed,"cases":results}),
    )
}
pub fn save_report(report: &Value, path: &Path) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(
        serde_json::to_string_pretty(report)
            .map_err(|e| e.to_string())?
            .as_bytes(),
    )
    .map_err(|e| e.to_string())
}
