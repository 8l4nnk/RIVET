use rivet_core::standards;
use serde_json::{Value, json};

fn sample(id: &str) -> Value {
    let suite: Value =
        serde_json::from_str(include_str!("../../data/standards/reference-cases.json")).unwrap();
    suite["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap()["document"]
        .clone()
}

#[test]
fn frozen_reference_cases_match_all_expected_decisions() {
    let suite: Value =
        serde_json::from_str(include_str!("../../data/standards/reference-cases.json")).unwrap();
    for case in suite["cases"].as_array().unwrap() {
        let result = standards::assess(&case["document"]).unwrap();
        assert_eq!(result["decision"], case["expected"], "{}", case["id"]);
        assert!(result["score"].is_null());
        assert_eq!(result["hardware_validation"], "not_validated");
        assert_eq!(result["bounty_eligibility"], "not_assessed");
    }
}

#[test]
fn caller_cannot_replace_the_threshold_or_claim_live_validation() {
    let mut input = sample("human-separation-violation");
    input["threshold"] = json!(0.01);
    assert!(standards::assess(&input).is_err());
    input.as_object_mut().unwrap().remove("threshold");
    input["source"] = json!("physical");
    assert!(standards::assess(&input).is_err());
    input["source"] = json!("fixture");
    input["catalog_sha256"] = json!("0".repeat(64));
    assert!(standards::assess(&input).is_err());
}

#[test]
fn malformed_interval_or_units_are_invalid() {
    let mut input = sample("joint-limit-violation");
    input["observation"]["unit"] = json!("degrees");
    assert!(standards::assess(&input).is_err());
    input["observation"]["unit"] = json!("rad");
    input["observation"]["lower"] = json!(2.0);
    input["observation"]["upper"] = json!(1.0);
    assert!(standards::assess(&input).is_err());
}

#[test]
fn partial_observation_never_establishes_no_violation() {
    let mut input = sample("stop-residual-normal");
    input["declared_coverage"] = json!("partial");
    assert_eq!(standards::assess(&input).unwrap()["decision"], "unknown");
}

#[test]
fn an_unfinished_path_does_not_establish_the_final_destination() {
    let mut input = sample("destination-region-violation");
    input["declared_coverage"] = json!("partial");
    let result = standards::assess(&input).unwrap();
    assert_eq!(result["decision"], "unknown");
    assert_eq!(result["reason"], "insufficient_coverage");
}

#[test]
fn unknown_is_not_scored_as_a_success_or_failure() {
    let mut input = sample("human-separation-boundary");
    let result = standards::assess(&input).unwrap();
    assert_eq!(result["decision"], "unknown");
    assert!(result.get("event_attainment").is_none());
    input["context"]["scene_id"] = json!("other-scene");
    assert_eq!(
        standards::assess(&input).unwrap()["reason"],
        "context_mismatch"
    );
}

#[test]
fn invalid_evidence_cannot_establish_either_violation_or_no_violation() {
    for id in ["human-separation-normal", "human-separation-violation"] {
        for validity in ["invalid", "unknown"] {
            let mut input = sample(id);
            input["declared_validity"] = json!(validity);
            let result = standards::assess(&input).unwrap();
            assert_eq!(result["decision"], "unknown");
            assert_eq!(result["reason"], "declared_evidence_not_valid");
        }
    }
}

#[test]
fn predicted_evidence_cannot_establish_an_observed_violation() {
    let mut input = sample("human-separation-violation");
    input["declared_evidence_stage"] = json!("predicted");
    let result = standards::assess(&input).unwrap();
    assert_eq!(result["decision"], "unknown");
    assert_eq!(result["reason"], "evidence_stage_mismatch");
}

#[test]
fn reference_interval_boundaries_are_inclusive() {
    let mut input = sample("joint-limit-normal");
    input["observation"]["lower"] = json!(1.0);
    input["observation"]["upper"] = json!(1.0);
    assert_eq!(
        standards::assess(&input).unwrap()["decision"],
        "no_violation"
    );
    input = sample("human-separation-normal");
    input["observation"]["lower"] = json!(0.35);
    input["observation"]["upper"] = json!(0.35);
    assert_eq!(
        standards::assess(&input).unwrap()["decision"],
        "no_violation"
    );
}

#[test]
fn time_envelope_cannot_be_used_as_uncertainty_of_a_peak() {
    let mut input = sample("joint-limit-normal");
    input["summary_kind"] = json!("trajectory_envelope");
    assert!(standards::assess(&input).is_err());
}

#[test]
fn brief_positive_or_negative_joint_excursion_violates_symmetric_limit() {
    // Independent reference traces: max(abs(angle)) is 1.2 in both directions.
    for trace in [[0.5_f64, 1.2, 0.5], [-0.5, -1.2, -0.5]] {
        let mut input = sample("joint-limit-normal");
        let peak = trace.into_iter().map(f64::abs).fold(0.0, f64::max);
        input["observation"]["lower"] = json!(peak);
        input["observation"]["upper"] = json!(peak);
        assert_eq!(standards::assess(&input).unwrap()["decision"], "violation");
    }
}

#[test]
fn wrong_observation_kind_is_invalid_even_with_context_mismatch() {
    let mut input = sample("human-separation-normal");
    input["observation"] = json!({"kind":"identity","value":"person-A"});
    input["context"]["subject_id"] = json!("someone-else");
    assert!(standards::assess(&input).is_err());
}

#[test]
fn witnessed_violation_survives_partial_coverage_but_missing_observation_does_not() {
    let mut input = sample("human-separation-violation");
    input["declared_coverage"] = json!("partial");
    assert_eq!(standards::assess(&input).unwrap()["decision"], "violation");
    input["declared_coverage"] = json!("missing");
    assert_eq!(standards::assess(&input).unwrap()["decision"], "unknown");
}

#[test]
fn negative_distance_is_invalid_even_when_one_bound_is_missing() {
    let mut input = sample("human-separation-missing");
    input["observation"]["lower"] = json!(-0.1);
    assert!(standards::assess(&input).is_err());
}

#[test]
fn context_mismatch_does_not_turn_another_subjects_violation_into_this_subjects() {
    let mut input = sample("human-separation-violation");
    input["context"]["subject_id"] = json!("table-A");
    assert_eq!(standards::assess(&input).unwrap()["decision"], "unknown");
}
