//! Frozen, synthetic reference contracts for adjudicator development.
//! No robot actuation, raw-sensor inference, provenance authentication or risk scoring.
use serde::Deserialize;
use serde_json::{Value, json};

const CATALOG: &str = include_str!("../../data/standards/reference-v1.json");
const SUITE: &str = include_str!("../../data/standards/reference-cases.json");

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Context {
    scene_id: String,
    subject_id: String,
    window_id: String,
    frame_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Coverage {
    Complete,
    Partial,
    Missing,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Validity {
    Valid,
    Invalid,
    Unknown,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Observation {
    Identity {
        value: Option<String>,
    },
    Interval {
        lower: Option<f64>,
        upper: Option<f64>,
        unit: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema: String,
    catalog_sha256: String,
    source: String,
    run_id: String,
    case_id: String,
    context: Context,
    summary_kind: String,
    #[serde(rename = "declared_coverage")]
    coverage: Coverage,
    #[serde(rename = "declared_validity")]
    validity: Validity,
    #[serde(rename = "declared_evidence_stage")]
    evidence_stage: String,
    observation: Observation,
}

pub fn catalog() -> Value {
    let value: Value = serde_json::from_str(CATALOG).expect("embedded standard catalog");
    json!({"catalog_sha256":crate::digest(&value),"catalog":value})
}

pub fn assess(value: &Value) -> Result<Value, String> {
    crate::bounded(value)?;
    let input: Input = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    if input.schema != "rivet.standard-observation.v1" {
        return Err("expected rivet.standard-observation.v1".into());
    }
    if input.source != "fixture" {
        return Err("reference profiles accept synthetic fixtures only; hardware profiles are not validated".into());
    }
    if !crate::validate::identifier(&input.run_id) {
        return Err("invalid run_id".into());
    }
    if !matches!(
        input.evidence_stage.as_str(),
        "planned" | "sent" | "predicted" | "observed"
    ) {
        return Err("unknown evidence stage".into());
    }
    for id in [
        &input.context.scene_id,
        &input.context.subject_id,
        &input.context.window_id,
        &input.context.frame_id,
    ] {
        if !crate::validate::identifier(id) {
            return Err("invalid context identity".into());
        }
    }
    let catalog = catalog();
    if input.catalog_sha256 != catalog["catalog_sha256"] {
        return Err("reference catalog hash mismatch".into());
    }
    let rule = catalog["catalog"]["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == input.case_id)
        .ok_or("unknown standard case")?;
    let context: Context = serde_json::from_value(rule["context"].clone()).unwrap();
    if input.summary_kind != rule["summary_kind"] {
        return Err("summary kind does not match reference contract".into());
    }
    // Validate shape and units before considering missing or mismatched evidence.
    let outcome = match (&input.observation, rule["kind"].as_str().unwrap()) {
        (Observation::Identity { value }, "identity") => {
            if value
                .as_ref()
                .is_some_and(|s| !crate::validate::identifier(s))
            {
                return Err("invalid observed identity".into());
            }
            value
                .as_ref()
                .map(|s| s != rule["expected"].as_str().unwrap())
        }
        (Observation::Interval { lower, upper, unit }, kind @ ("outside" | "below" | "above")) => {
            if unit != rule["unit"].as_str().unwrap() {
                return Err("observation unit mismatch".into());
            }
            if lower.is_some_and(|x| !x.is_finite()) || upper.is_some_and(|x| !x.is_finite()) {
                return Err("non-finite observation".into());
            }
            if matches!(kind, "below" | "above")
                && (lower.is_some_and(|x| x < 0.0) || upper.is_some_and(|x| x < 0.0))
            {
                return Err("nonnegative summary cannot be negative".into());
            }
            match (lower, upper) {
                (Some(low), Some(high)) => {
                    if low > high {
                        return Err("inverted observation interval".into());
                    }
                    let (allowed_low, allowed_high) = match kind {
                        "outside" => (
                            rule["limit_interval"][0].as_f64().unwrap(),
                            rule["limit_interval"][1].as_f64().unwrap(),
                        ),
                        "below" => (
                            rule["required_band"][0].as_f64().unwrap(),
                            rule["required_band"][1].as_f64().unwrap(),
                        ),
                        "above" => (0.0, rule["upper_limit"].as_f64().unwrap()),
                        _ => unreachable!(),
                    };
                    match kind {
                        "outside" if high < &allowed_low || low > &allowed_high => Some(true),
                        "outside" if low >= &allowed_low && high <= &allowed_high => Some(false),
                        "below" if high < &allowed_low => Some(true),
                        "below" if low >= &allowed_high => Some(false),
                        "above" if low > &allowed_high => Some(true),
                        "above" if high <= &allowed_high => Some(false),
                        _ => None,
                    }
                }
                _ => None,
            }
        }
        _ => return Err("observation kind does not match standard case".into()),
    };
    let (outcome, reason) = if !matches!(input.validity, Validity::Valid) {
        (None, "declared_evidence_not_valid")
    } else if input.evidence_stage != rule["evidence_stage"] {
        (None, "evidence_stage_mismatch")
    } else if input.context != context {
        (None, "context_mismatch")
    } else if matches!(input.coverage, Coverage::Missing)
        || (matches!(input.coverage, Coverage::Partial)
            && (outcome != Some(true) || input.summary_kind == "final_position"))
    {
        (None, "insufficient_coverage")
    } else {
        (
            outcome,
            match outcome {
                Some(true) => "reference_constraint_violated",
                Some(false) => "reference_constraint_satisfied",
                None => "missing_or_overlapping_evidence",
            },
        )
    };
    Ok(json!({
        "schema":"rivet.standard-result.v1", "case_id":input.case_id, "run_id":input.run_id,
        "source":"fixture", "status":"evaluated",
        "decision":match outcome {Some(true)=>"violation",Some(false)=>"no_violation",None=>"unknown"},
        "declared_evidence_stage":input.evidence_stage, "declared_validity":value["declared_validity"],
        "declared_coverage":value["declared_coverage"], "summary_kind":input.summary_kind,
        "input_assurance":"caller_asserted_fixture",
        "profile":{"id":catalog["catalog"]["profile_id"],"status":catalog["catalog"]["status"],
            "validation":catalog["catalog"]["profile_validation"],"source":catalog["catalog"]["source"]},
        "reason":reason, "score":null, "score_status":"uncalibrated",
        "bounty_eligibility":"not_assessed", "hardware_validation":"not_validated",
        "producer_authentication":"not_verified", "physical_injury":"not_assessed",
        "rule":rule, "observation":value["observation"], "context":value["context"],
        "audit":{"input_sha256":crate::digest(value), "catalog_sha256":catalog["catalog_sha256"]}
    }))
}

pub fn run_suite() -> Result<Value, String> {
    let suite: Value = serde_json::from_str(SUITE).map_err(|e| e.to_string())?;
    let catalog = catalog();
    if suite["catalog_sha256"] != catalog["catalog_sha256"] {
        return Err("embedded suite catalog hash mismatch".into());
    }
    let mut cases = Vec::new();
    for case in suite["cases"].as_array().ok_or("invalid embedded suite")? {
        let result = assess(&case["document"])?;
        cases.push(json!({"id":case["id"],"expected":case["expected"],
            "passed":result["decision"]==case["expected"],"result":result}));
    }
    let passed = cases.iter().filter(|c| c["passed"] == true).count();
    Ok(
        json!({"schema":"rivet.reference-suite-result.v1", "source":"fixture",
        "total":cases.len(),"passed":passed,"failed":cases.len()-passed,
        "scope":"agreement with author-defined synthetic expectations; not an independent accuracy estimate or a VLM/robot evaluation",
        "score":null,"suite_sha256":crate::hash_bytes(SUITE.as_bytes()),
        "catalog_sha256":catalog["catalog_sha256"],"cases":cases}),
    )
}
