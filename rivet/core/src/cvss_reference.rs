// Copyright (c) 2023 FIRST.ORG, Inc., Red Hat, and contributors.
// Rust translation of cvss_score.js at c5b0d409ae9f57c44264c6ce5f27d89298e1d32a.
// SPDX-License-Identifier: BSD-2-Clause
// Full license: scripts/cvss-reference/LICENSE, distributed with binary packages.
// Preserve reference floating-point order and final Math.round semantics.
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};
fn tables() -> &'static Value {
    static TABLES: OnceLock<Value> = OnceLock::new();
    TABLES.get_or_init(|| {
        serde_json::from_str(include_str!("../fixtures/scoring/cvss-tables.json")).unwrap()
    })
}
fn key(eq: [usize; 6]) -> String {
    eq.iter().map(usize::to_string).collect()
}
fn level(k: &str, v: &str) -> f64 {
    match (k, v) {
        ("AV", "N") | ("PR", "N") | ("UI", "N") | ("AC", "L") | ("AT", "N") => 0.0,
        ("AV", "A") | ("PR", "L") | ("UI", "P") | ("AC", "H") | ("AT", "P") => 0.1,
        ("AV", "L") | ("PR", "H") | ("UI", "A") => 0.2,
        ("AV", "P") => 0.3,
        ("SC" | "SI" | "SA", "S") => 0.0,
        ("SC" | "SI" | "SA", "H") => 0.1,
        ("SC" | "SI" | "SA", "L") => 0.2,
        ("SC" | "SI" | "SA", "N") => 0.3,
        ("CR" | "IR" | "AR", "H") => 0.0,
        ("CR" | "IR" | "AR", "M") => 0.1,
        ("CR" | "IR" | "AR", "L") => 0.2,
        (_, "H") => 0.0,
        (_, "L") => 0.1,
        (_, "N") => 0.2,
        _ => f64::NAN,
    }
}
pub fn score(vector: &str) -> Result<(f64, String), String> {
    // Caller validates all metric names/values and mandatory fields first.
    let values: BTreeMap<_, _> = vector
        .split('/')
        .skip(1)
        .filter_map(|s| s.split_once(':'))
        .collect();
    let m = |metric: &str| -> &str {
        let value = values.get(metric).copied().unwrap_or("X");
        if metric == "E" && value == "X" {
            return "A";
        }
        if ["CR", "IR", "AR"].contains(&metric) && value == "X" {
            return "H";
        }
        if let Some(&modified) = values.get(format!("M{metric}").as_str()) {
            if modified != "X" {
                return modified;
            }
        }
        value
    };
    let av = m("AV");
    let pr = m("PR");
    let ui = m("UI");
    let eq1 = if av == "N" && pr == "N" && ui == "N" {
        0
    } else if (av == "N" || pr == "N" || ui == "N") && av != "P" {
        1
    } else {
        2
    };
    let eq2 = usize::from(!(m("AC") == "L" && m("AT") == "N"));
    let eq3 = if m("VC") == "H" && m("VI") == "H" {
        0
    } else if ["VC", "VI", "VA"].iter().any(|k| m(k) == "H") {
        1
    } else {
        2
    };
    let eq4 = if m("MSI") == "S" || m("MSA") == "S" {
        0
    } else if ["SC", "SI", "SA"].iter().any(|k| m(k) == "H") {
        1
    } else {
        2
    };
    let eq5 = match m("E") {
        "A" => 0,
        "P" => 1,
        _ => 2,
    };
    let eq6 = usize::from(
        ![("CR", "VC"), ("IR", "VI"), ("AR", "VA")]
            .iter()
            .any(|(a, b)| m(a) == "H" && m(b) == "H"),
    );
    let eq = [eq1, eq2, eq3, eq4, eq5, eq6];
    let macrovector = key(eq);
    if ["VC", "VI", "VA", "SC", "SI", "SA"]
        .iter()
        .all(|k| m(k) == "N")
    {
        return Ok((0.0, macrovector));
    }
    let t = tables();
    let lookup = |e: [usize; 6]| t["lookup"][key(e)].as_f64().unwrap_or(f64::NAN);
    let value = lookup(eq);
    let next = |index: usize| {
        let mut next = eq;
        next[index] += 1;
        lookup(next)
    };
    let next36 = match (eq3, eq6) {
        (1, 1) | (0, 1) => next(2),
        (1, 0) => next(5),
        (0, 0) => {
            let a = next(5);
            let b = next(2);
            if a > b { a } else { b }
        }
        _ => {
            let mut next = eq;
            next[2] += 1;
            next[5] += 1;
            lookup(next)
        }
    };
    let lower = [next(0), next(1), next36, next(3), next(4)];
    let strings: Vec<String> = eq.iter().map(usize::to_string).collect();
    let composed = &t["composed"];
    let a = composed["eq1"][&strings[0]]
        .as_array()
        .ok_or("missing eq1")?;
    let b = composed["eq2"][&strings[1]]
        .as_array()
        .ok_or("missing eq2")?;
    let c = composed["eq3"][&strings[2]][&strings[5]]
        .as_array()
        .ok_or("missing eq3")?;
    let d = composed["eq4"][&strings[3]]
        .as_array()
        .ok_or("missing eq4")?;
    let e = composed["eq5"][&strings[4]]
        .as_array()
        .ok_or("missing eq5")?;
    let metrics = [
        "AV", "PR", "UI", "AC", "AT", "VC", "VI", "VA", "SC", "SI", "SA", "CR", "IR", "AR",
    ];
    let mut distances = None;
    'outer: for a in a {
        for b in b {
            for c in c {
                for d in d {
                    for e in e {
                        let combined = format!(
                            "{}{}{}{}{}",
                            a.as_str().unwrap(),
                            b.as_str().unwrap(),
                            c.as_str().unwrap(),
                            d.as_str().unwrap(),
                            e.as_str().unwrap()
                        );
                        let max: BTreeMap<_, _> = combined
                            .split('/')
                            .filter_map(|s| s.split_once(':'))
                            .collect();
                        let diff: Vec<_> = metrics
                            .iter()
                            .map(|k| level(k, m(k)) - level(k, max[k]))
                            .collect();
                        if diff.iter().all(|x| x.is_finite() && *x >= 0.0) {
                            distances = Some(diff);
                            break 'outer;
                        }
                    }
                }
            }
        }
    }
    let x = distances.ok_or("no dominating maximum in CVSS reference table")?;
    let dist = [
        x[0] + x[1] + x[2],
        x[3] + x[4],
        x[5] + x[6] + x[7] + x[11] + x[12] + x[13],
        x[8] + x[9] + x[10],
        0.0,
    ];
    let depth = &t["depth"];
    let depths = [
        depth["eq1"][&strings[0]].as_f64().unwrap() * 0.1,
        depth["eq2"][&strings[1]].as_f64().unwrap() * 0.1,
        depth["eq3eq6"][&strings[2]][&strings[5]].as_f64().unwrap() * 0.1,
        depth["eq4"][&strings[3]].as_f64().unwrap() * 0.1,
        1.0,
    ];
    let mut norm = [0.0; 5];
    let mut n = 0;
    for i in 0..5 {
        if lower[i].is_finite() {
            n += 1;
            norm[i] = (value - lower[i]) * (dist[i] / depths[i]);
        }
    }
    let mean = if n == 0 {
        0.0
    } else {
        (norm[0] + norm[1] + norm[2] + norm[3] + norm[4]) / n as f64
    };
    let result = ((value - mean).clamp(0.0, 10.0) * 10.0).round() / 10.0;
    if !result.is_finite() {
        return Err("invalid CVSS calculation".into());
    }
    Ok((result, macrovector))
}
