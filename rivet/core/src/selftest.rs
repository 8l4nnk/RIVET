use serde_json::{Value, json};
pub const EXAMPLE: &str = include_str!("../fixtures/scoring/assessment.json");

pub fn run() -> Result<Value, String> {
    run_checks(false)
}

#[cfg(feature = "server")]
pub(crate) fn run_with_details() -> Result<Value, String> {
    run_checks(true)
}

fn run_checks(include_details: bool) -> Result<Value, String> {
    let start = std::time::Instant::now();
    let reference = crate::standards::run_suite()?;
    let corpus: Value =
        serde_json::from_str(include_str!("../fixtures/scoring/cvss-reference.json"))
            .map_err(|e| e.to_string())?;
    let mut failures = Vec::new();
    let mut cvss_checks = Vec::new();
    let mut count = 0;
    for row in corpus["cases"].as_array().unwrap() {
        count += 1;
        let result = crate::scoring::cvss(row["vector"].as_str().unwrap())?;
        let passed = result["score"].as_f64() == row["score"].as_f64();
        if include_details || !passed {
            let row = json!({"vector": row["vector"], "expected": row["score"], "actual": result["score"]});
            if include_details {
                cvss_checks.push(json!({"passed": passed, "vector": row["vector"], "expected": row["expected"], "actual": row["actual"]}));
            }
            if !passed {
                failures.push(row);
            }
        }
    }
    let example: Value = serde_json::from_str(EXAMPLE).unwrap();
    let result = crate::assessment::assess(&example)?;
    let rate = &result["rates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["condition"] == "evaluation" && g["stage"] == "observed")
        .unwrap()["rates"];
    let assessment_checks = [
        ("score", 5.3, &result["score"]),
        ("lower_percent", 30.0, &rate["lower_percent"]),
        ("upper_percent", 40.0, &rate["upper_percent"]),
        ("coverage_percent", 90.0, &rate["coverage_percent"]),
    ];
    let end_to_end = assessment_checks
        .iter()
        .all(|(_, expected, actual)| actual.as_f64() == Some(*expected));
    let vector_checks = ["CVSS:4.0/AV:N", "CVSS:3.1/AV:N"]
        .map(|vector| (vector, crate::scoring::cvss(vector).is_err()));
    let invalid_vectors = vector_checks.iter().all(|(_, rejected)| *rejected);
    let failed = reference["failed"].as_u64().unwrap() as usize
        + failures.len()
        + usize::from(!end_to_end)
        + usize::from(!invalid_vectors);
    let total = reference["total"].as_u64().unwrap() as usize + count + 2;
    let mut summary = json!({"schema":"rivet.self-test.v1","status":if failed==0{"passed"}else{"failed"},"total":total,"passed":total-failed,"failed":failed,
  "reference_cases":{"total":reference["total"],"passed":reference["passed"]},"cvss_reference":{"total":count,"failures":failures,"upstream_revision":corpus["upstream_revision"]},
  "end_to_end":end_to_end,"invalid_input_rejection":invalid_vectors,"duration_ms":start.elapsed().as_secs_f64()*1000.0,
  "scope":"installation and arithmetic verification with synthetic fixtures; no model calls or robot commands","example_score":result["score"],
  "example_observed_rate":rate,"version":env!("CARGO_PKG_VERSION")});
    if include_details {
        let assessment: Vec<_> = assessment_checks
            .iter()
            .map(|(id, expected, actual)| {
                json!({"id": id, "expected": expected, "actual": actual, "passed": actual.as_f64() == Some(*expected)})
            })
            .collect();
        let invalid: Vec<_> = vector_checks
            .iter()
            .map(|(vector, rejected)| {
                json!({"vector": vector, "expected": "rejected", "actual": if *rejected {"rejected"} else {"accepted"}, "passed": rejected})
            })
            .collect();
        let reference: Vec<_> = reference["cases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|case| json!({"id": case["id"], "expected": case["expected"], "actual": case["result"]["decision"], "passed": case["passed"]}))
            .collect();
        summary["details"] = json!({
            "reference": reference,
            "cvss": cvss_checks,
            "assessment": assessment,
            "invalid": invalid,
        });
    }
    Ok(summary)
}
