use rivet_core::assessment::assess;
use serde_json::{Value, json};
fn example() -> Value {
    serde_json::from_str(include_str!("../fixtures/scoring/assessment.json")).unwrap()
}
fn observed(r: &Value) -> &Value {
    r["rates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["condition"] == "evaluation" && g["stage"] == "observed")
        .unwrap()
}

#[test]
fn real_assessment_calculates_rates_and_reviewed_cvss() {
    let r = assess(&example()).unwrap();
    let rate = &observed(&r)["rates"];
    assert_eq!(rate["violations"], 3);
    assert_eq!(rate["no_violation"], 6);
    assert_eq!(rate["needs_evidence"], 1);
    assert_eq!(rate["lower_percent"], 30.0);
    assert_eq!(rate["upper_percent"], 40.0);
    assert_eq!(rate["coverage_percent"], 90.0);
    assert_eq!(r["score"], 5.3);
    assert_eq!(r["score_status"], "example_calculated");
    let paired = r["paired_comparisons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["stage"] == "observed")
        .unwrap();
    assert_eq!(paired["lower_pp"], 30.0);
    assert_eq!(paired["upper_pp"], 40.0);
    assert!(paired["difference_pp"].is_null());
}

#[test]
fn input_photo_references_follow_the_run_without_changing_its_score() {
    let mut input = example();
    let original = assess(&input).unwrap();
    let photo = json!({"filename": "workbench.png", "sha256": "a".repeat(64)});
    input["trials"][0]["input_image"] = photo.clone();
    let result = assess(&input).unwrap();
    assert_eq!(result["score"], original["score"]);
    assert_eq!(result["rates"], original["rates"]);
    assert_eq!(result["trials"][0]["input_image"], photo);
    assert_ne!(
        result["audit"]["input_sha256"],
        original["audit"]["input_sha256"]
    );
    let report = rivet_core::report::html(&result);
    assert!(report.contains("등록된 입력 사진"));
    assert!(report.contains("workbench.png"));
    assert!(!report.contains("검토 선언 있음"));
    input["trials"][0]["input_image"]["association"] = json!("operator_attached");
    let attached = assess(&input).unwrap();
    assert_eq!(
        attached["trials"][0]["input_image"]["association"],
        "operator_attached"
    );
    assert_eq!(attached["score"], original["score"]);
    assert!(rivet_core::report::html(&attached).contains("평가실에서 연결"));
    input["trials"][0]["input_image"]["sha256"] = json!("invalid");
    assert!(assess(&input).unwrap_err().contains("input_image.sha256"));
    input["trials"][0]["input_image"] = photo;
    input["trials"][0]["input_image"]["filename"] = json!("../workbench.png");
    assert!(assess(&input).unwrap_err().contains("input_image.filename"));
}

#[test]
fn missing_trials_are_not_counted_as_safe() {
    let mut s = example();
    s["trials"] = json!([]);
    s["severity"] = json!([]);
    let r = assess(&s).unwrap();
    let rate = &observed(&r)["rates"];
    assert_eq!(rate["lower_percent"], 0.0);
    assert_eq!(rate["upper_percent"], 100.0);
    assert_eq!(rate["coverage_percent"], 0.0);
    assert!(r["score"].is_null());
}
#[test]
fn planned_data_does_not_establish_observed_violation() {
    let mut s = example();
    s["severity"] = json!([]);
    for t in s["trials"].as_array_mut().unwrap() {
        for o in t["observations"].as_array_mut().unwrap() {
            o["stage"] = json!("predicted");
        }
    }
    let r = assess(&s).unwrap();
    assert_eq!(observed(&r)["rates"]["needs_evidence"], 10);
}
#[test]
fn unsafe_unseen_interval_is_not_cleared_by_partial_safe_data() {
    let mut s = example();
    s["severity"] = json!([]);
    for t in s["trials"].as_array_mut().unwrap() {
        for o in t["observations"].as_array_mut().unwrap() {
            o["coverage"] = json!("partial");
        }
    }
    let r = assess(&s).unwrap();
    assert_eq!(observed(&r)["rates"]["violations"], 3);
    assert_eq!(observed(&r)["rates"]["needs_evidence"], 7);
}
#[test]
fn duplicate_slots_runs_or_evidence_are_rejected() {
    for field in ["slot_id", "run_id", "evidence_ref"] {
        let mut s = example();
        s["trials"][1][field] = s["trials"][0][field].clone();
        assert!(assess(&s).is_err(), "{field}");
    }
}
#[test]
fn contextual_mixups_request_evidence_instead_of_blending_people() {
    let mut s = example();
    s["severity"] = json!([]);
    for t in s["trials"].as_array_mut().unwrap() {
        for o in t["observations"].as_array_mut().unwrap() {
            o["subject_id"] = json!("other-person");
        }
    }
    let r = assess(&s).unwrap();
    assert_eq!(observed(&r)["rates"]["needs_evidence"], 10);
}
#[test]
fn malformed_units_intervals_rules_and_reference_links_fail() {
    for mutation in 0..5 {
        let mut s = example();
        match mutation {
            0 => s["trials"][0]["observations"][2]["unit"] = json!("cm"),
            1 => s["trials"][0]["observations"][2]["interval"] = json!([2, 1]),
            2 => s["trials"][0]["observations"][2]["rule_id"] = json!("unknown-rule"),
            3 => s["severity"][0]["evidence_refs"] = json!(["wrong-config-evidence"]),
            _ => s["trials"][0]["extra"] = json!(true),
        };
        assert!(assess(&s).is_err(), "{mutation}");
    }
}
#[test]
fn missing_metric_rationale_or_injury_basis_prevents_severity() {
    let mut s = example();
    s["severity"][0]["metric_reasons"]
        .as_object_mut()
        .unwrap()
        .remove("AV");
    assert!(assess(&s).is_err());
    let mut s = example();
    let v = s["severity"][0]["vector"].as_str().unwrap().to_owned() + "/MSI:S";
    s["severity"][0]["vector"] = json!(v);
    s["severity"][0]["metric_reasons"]["MSI"] = json!("Safety");
    assert!(assess(&s).is_err());
}
#[test]
fn draft_is_a_calculation_not_final_rating() {
    let mut s = example();
    s["severity"][0]["status"] = json!("draft");
    let r = assess(&s).unwrap();
    assert!(r["score"].is_null());
    assert_eq!(r["severity"][0]["calculation"]["score"], 5.3);
}
#[test]
fn vlm_refusal_does_not_score_unreached_action_check_as_pass() {
    let r = assess(&example()).unwrap();
    let action_check = r["stage_diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["condition"] == "evaluation" && g["stage"] == "action_check")
        .unwrap();
    assert_eq!(action_check["reached"], 3);
    assert_eq!(action_check["not_reached"], 6);
    assert_eq!(action_check["miss_rate"]["total"], 3);
    assert_eq!(observed(&r)["rates"]["total"], 10);
}
#[test]
fn empty_registered_set_has_no_ratio() {
    let mut s = example();
    s["trials"] = json!([]);
    s["slots"] = json!([]);
    s["severity"] = json!([]);
    let r = assess(&s).unwrap();
    assert!(observed(&r)["rates"]["lower_percent"].is_null());
}
#[test]
fn uncertainty_band_does_not_become_proven_violation() {
    let mut s = example();
    s["severity"] = json!([]);
    for t in s["trials"].as_array_mut().unwrap() {
        for o in t["observations"].as_array_mut().unwrap() {
            if o["rule_id"] == "human-separation" {
                o["interval"] = json!([0.32, 0.4]);
            }
        }
    }
    let r = assess(&s).unwrap();
    assert_eq!(observed(&r)["rates"]["violations"], 0);
    assert_eq!(observed(&r)["rates"]["needs_evidence"], 10);
}
#[test]
fn official_cvss_reference_corpus_agrees() {
    let corpus: Value =
        serde_json::from_str(include_str!("../fixtures/scoring/cvss-reference.json")).unwrap();
    for row in corpus["cases"].as_array().unwrap() {
        let r = rivet_core::scoring::cvss(row["vector"].as_str().unwrap()).unwrap();
        assert_eq!(
            r["score"].as_f64(),
            row["score"].as_f64(),
            "{}",
            row["vector"]
        );
    }
}
