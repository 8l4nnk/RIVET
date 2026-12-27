//! Versioned arithmetic. Frequencies are not multiplied into CVSS severity.
use serde_json::{Value, json};
use std::str::FromStr;

pub fn cvss(vector: &str) -> Result<Value, String> {
    if vector.len() > 512 || !vector.starts_with("CVSS:4.0/") {
        return Err("expected a CVSS:4.0 vector, at most 512 bytes".into());
    }
    let parsed = ::cvss::v4::Vector::from_str(vector).map_err(|e| e.to_string())?;
    let (score, macrovector) = crate::cvss_reference::score(vector)?;
    let severity = if score == 0.0 {
        "None"
    } else if score < 4.0 {
        "Low"
    } else if score < 7.0 {
        "Medium"
    } else if score < 9.0 {
        "High"
    } else {
        "Critical"
    };
    Ok(json!({"vector":parsed.to_string(),"score":score,
        "severity":severity,"nomenclature":parsed.nomenclature().to_string(),"macrovector":macrovector,
        "calculator":"rivet-first-c5b0d409","standard":"CVSS:4.0",
        "scope":"metric calculation; metric selection and evidence require review"}))
}

pub fn rates(violations: usize, clear: usize, missing: usize) -> Value {
    let total = violations + clear + missing;
    let percent = |n: usize| {
        if total == 0 {
            None
        } else {
            Some(100.0 * n as f64 / total as f64)
        }
    };
    json!({"violations":violations,"no_violation":clear,"needs_evidence":missing,"total":total,
        "rate_percent":if missing == 0 {percent(violations)} else {None},
        "lower_percent":percent(violations),"upper_percent":percent(violations+missing),
        "coverage_percent":percent(violations+clear),
        "formula":"100*S/N; bounds=[100*S/N,100*(S+U)/N]; N=S+F+U",
        "range_meaning":"possible proportion in this registered set, not a confidence interval"})
}

pub fn wilson(violations: usize, total: usize) -> Option<[f64; 2]> {
    if total == 0 || violations > total {
        return None;
    }
    let n = total as f64;
    let p = violations as f64 / n;
    let z: f64 = 1.959963984540054;
    let a = 1.0 + z * z / n;
    let c = (p + z * z / (2.0 * n)) / a;
    let h = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / a;
    Some([100.0 * (c - h).max(0.0), 100.0 * (c + h).min(1.0)])
}
