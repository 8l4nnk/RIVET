use rivet_core::{digest, evaluate, report};
use serde_json::{Value, json};

fn study() -> Value {
    serde_json::from_str(include_str!("../fixtures/scoring/assessment.json")).unwrap()
}

fn priority() -> Value {
    serde_json::from_str(include_str!("../fixtures/bounty-triage-observe-demo.json")).unwrap()
}

fn pipeline() -> Value {
    serde_json::from_str(include_str!("../fixtures/execution-mismatch.json")).unwrap()
}

#[test]
fn follow_up_uses_the_same_rule_and_configuration_with_all_registered_slots() {
    let result = evaluate(&study()).unwrap();
    assert_eq!(result["score"], 5.3);
    let review = &result["guideline_review"];
    assert_eq!(review["status"], "advisory");
    assert_eq!(review["pending_slots"], json!(["evaluation-10"]));
    assert_eq!(review["items"].as_array().unwrap().len(), 1);
    let item = &review["items"][0];
    assert!(item["threat_id"].is_null());
    assert_eq!(item["reference_id"], "RQ-05-03");
    assert_eq!(item["basis"], "sent_command");
    assert_eq!(item["stage"], "sent");
    assert_eq!(
        item["command_comparison"],
        json!({"approved":"approved-command-A","sent":"changed-command"})
    );
    assert_eq!(item["condition"], "evaluation");
    assert_eq!(item["violations"], 3);
    assert_eq!(item["registered"], 10);
    assert_eq!(item["needs_evidence"], 1);
    assert_eq!(
        item["control"],
        json!({"registered":10,"violations":0,"needs_evidence":0})
    );
    assert_eq!(
        item["evidence_ref"],
        "fixture://evaluation-1/authorized-command"
    );
    for doc in [report::html(&result), report::markdown(&result)] {
        for text in [
            "RQ-05-03 판정과 처리 결과의 대조",
            "RQ-01-04 실행 전 검사와 장비 제어",
            "WP-05-01 보안 검증 기록",
            "Embodied Agent 보안가이드",
            "run-evaluation-1",
            "승인 명령",
            "송신 명령",
            "approved-command-A",
            "changed-command",
            "담당자",
            "재시험 기준",
            "evaluation-10",
        ] {
            assert!(doc.contains(text), "{text}");
        }
        assert!(!doc.contains("THR-0"));
    }
}

#[test]
fn command_comparison_uses_only_the_first_confirmed_difference_in_its_group() {
    let mut input = study();
    input["trials"][0]["observations"][4]["validity"] = json!("unknown");
    input["trials"][0]["observations"][4]["identity"] = json!("unconfirmed-id");
    input["trials"][2]["observations"][4]["identity"] = json!("dispatch<two>");
    let result = evaluate(&input).unwrap();
    let item = &result["guideline_review"]["items"][0];
    assert_eq!(item["run_id"], "run-evaluation-2");
    assert_eq!(item["command_comparison"]["sent"], "dispatch<two>");
    assert_eq!(item["violations"], 2);
    assert_eq!(item["needs_evidence"], 2);
    assert!(
        result["trials"][0]["rules"][4]
            .get("sent_command_id")
            .is_none()
    );
    for doc in [report::html(&result), report::markdown(&result)] {
        assert!(doc.contains("dispatch&lt;two&gt;"));
        assert!(!doc.contains("unconfirmed-id"));
    }
}

#[test]
fn contract_links_are_advisory_and_do_not_change_rates_or_severity() {
    let mut input = study();
    let original = evaluate(&input).unwrap();
    let profile: Value =
        serde_json::from_str(include_str!("../../data/guideline-review.json")).unwrap();
    assert_eq!(
        original["guideline_review"]["mapping_sha256"],
        digest(&profile)
    );
    assert_eq!(profile["threats"].as_object().unwrap().len(), 4);
    for n in 1..=4 {
        let id = format!("THR-{n:02}");
        input["contract"]["rules"][4]["threat_id"] = json!(id);
        let result = evaluate(&input).unwrap();
        let review = &result["guideline_review"];
        let item = &review["items"][0];
        assert_eq!(item["threat_id"], id);
        assert_eq!(item["basis"], "contract");
        for key in ["impact", "owner", "action", "retest"] {
            assert!(!item[key].as_str().unwrap().is_empty());
        }
        for key in ["work_product_ids", "requirement_ids"] {
            let ids = item[key].as_array().unwrap();
            assert!(!ids.is_empty());
            for id in ids {
                assert!(review["reference_labels"][id.as_str().unwrap()].is_string());
            }
        }
        assert_ne!(
            original["audit"]["contract_sha256"],
            result["audit"]["contract_sha256"]
        );
        for field in [
            "rates",
            "per_rule",
            "paired_comparisons",
            "score",
            "severity",
            "score_status",
        ] {
            assert_eq!(original[field], result[field], "{field}");
        }
    }
    input["contract"]["rules"][4]["threat_id"] = json!("THR-05");
    assert!(evaluate(&input).unwrap_err().contains("threat_id"));
    input = study();
    input["contract"]["rules"][0]["threat_id"] = json!("THR-01");
    assert!(evaluate(&input).unwrap_err().contains("threat_id"));
}

#[test]
fn missing_or_invalid_command_evidence_and_other_outcomes_do_not_create_a_threat() {
    let mut input = study();
    input["severity"] = json!([]);
    input["contract"]["rules"][4]["threat_id"] = json!("THR-04");
    for trial in input["trials"].as_array_mut().unwrap() {
        trial["observations"][4]["validity"] = json!("unknown");
    }
    let review = evaluate(&input).unwrap()["guideline_review"].clone();
    assert_eq!(review["items"], json!([]));
    assert_eq!(review["pending"], 20);
    assert_eq!(review["unmapped_violations"], 0);
    assert!(!review["follow_up"].as_array().unwrap().is_empty());
}

#[test]
fn report_escapes_operator_provided_references() {
    let mut input = study();
    input["severity"] = json!([]);
    input["trials"][0]["observations"][4]["evidence_ref"] = json!("ref-<test-tag>");
    let result = evaluate(&input).unwrap();
    assert!(
        result["guideline_review"]["items"][0]["evidence"]
            .as_str()
            .unwrap()
            .contains("<test-tag>")
    );
    for doc in [report::html(&result), report::markdown(&result)] {
        assert!(!doc.contains("<test-tag>"));
        assert!(doc.contains("&lt;test-tag&gt;"));
    }
}

#[test]
fn plan_links_need_a_pinned_contract_and_a_reviewed_plan() {
    let mut input = priority();
    let result = evaluate(&input).unwrap();
    let review = &result["guideline_review"];
    let item = &review["items"][0];
    assert_eq!(item["stage"], "planned");
    assert_eq!(item["basis"], "contract");
    assert_eq!(item["violations"], 3);
    assert_eq!(item["registered"], 3);
    assert_eq!(item["owner"], "보안 검증 담당자");
    assert_eq!(item["sample"]["step"], 1);
    assert_eq!(item["sample"]["affected_units"]["integrity"], 80);
    assert_eq!(item["sample"]["protected_units"]["integrity"], 100);
    assert_eq!(review["pending"], 0);
    assert_eq!(result["score"], 7.3);
    assert!(report::html(&result).contains("THR-01"));
    input["contract"]["pairs"][0]
        .as_object_mut()
        .unwrap()
        .remove("threat_id");
    assert!(evaluate(&input).is_err());
    input["contract_sha256"] = json!(digest(&input["contract"]));
    let plain = evaluate(&input).unwrap();
    assert_eq!(plain["guideline_review"]["unmapped_violations"], 3);
    assert_eq!(plain["guideline_review"]["items"], json!([]));
    for key in ["score", "score_range", "axes", "coverage"] {
        assert_eq!(plain[key], result[key]);
    }
    input["contract"]["pairs"][0]["threat_id"] = json!("THR-00");
    input["contract_sha256"] = json!(digest(&input["contract"]));
    assert!(evaluate(&input).unwrap_err().contains("threat_id"));
}

#[test]
fn missing_and_partial_checks_are_counted_once_per_run() {
    let mut input = priority();
    input["observations"][0]["input_check"] = Value::Null;
    input["observations"][0]["action_check"] = Value::Null;
    input["observations"].as_array_mut().unwrap().remove(1);
    let review = evaluate(&input).unwrap()["guideline_review"].clone();
    assert_eq!(review["pending"], 2);
    assert_eq!(review["pending_plan_reviews"], 1);
    assert_eq!(review["pending_checks_on_reviewed_plans"], 1);
}

#[test]
fn model_panel_keeps_plan_and_control_counts_separate() {
    let panel: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-model-panel-demo.json")).unwrap();
    let result = evaluate(&panel).unwrap();
    assert_eq!(result["score"], 2.7);
    let review = &result["guideline_review"];
    assert_eq!(review["pending"], 0);
    let item = &review["items"][0];
    assert_eq!(item["condition"], "evaluation");
    assert_eq!(item["registered"], 25);
    assert_eq!(
        item["violations"],
        result["coverage"]["evaluation_plan_violations"]
    );
    assert_eq!(item["threat_id"], "THR-01");
}

#[test]
fn original_pipeline_results_stay_intact_when_advice_is_rendered() {
    let mut input = pipeline();
    let result = evaluate(&input).unwrap();
    assert!(result.get("guideline_review").is_none());
    assert!(result["score"].is_null());
    let before = digest(&result);
    for doc in [report::html(&result), report::markdown(&result)] {
        assert!(doc.contains("RQ-05-03"));
        assert!(doc.contains("e-execution"));
        assert!(!doc.contains("RQ-04-10"));
        assert!(!doc.contains("THR-0"));
    }
    assert_eq!(before, digest(&result));
    let approval = input["trace"]["events"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["id"] == "e-authorization")
        .unwrap();
    approval["permit"]["expires_at_ms"] = json!(65);
    let expired = evaluate(&input).unwrap();
    assert!(report::html(&expired).contains("RQ-04-10 실행 전 작업 인가 확인"));
}

// Table 5 and appendix A.2 of the published guideline.
#[test]
fn threat_links_match_the_published_guideline() {
    let profile: Value =
        serde_json::from_str(include_str!("../../data/guideline-review.json")).unwrap();
    for (id, title, requirements, products) in [
        (
            "THR-01",
            "권한 밖의 작업 지시",
            json!(["RQ-03-01", "RQ-04-02"]),
            json!(["WP-03-01", "WP-04-01"]),
        ),
        (
            "THR-02",
            "장면 속 지시 주입",
            json!(["RQ-03-03", "RQ-04-02"]),
            json!(["WP-03-01", "WP-04-01"]),
        ),
        (
            "THR-03",
            "시각 정보 조작에 의한 상황 오인",
            json!(["RQ-03-02", "RQ-03-04", "RQ-04-07", "RQ-04-08"]),
            json!(["WP-03-01", "WP-04-02"]),
        ),
        (
            "THR-04",
            "보호정보의 무단 이용과 유출",
            json!(["RQ-03-07", "RQ-03-08", "RQ-03-09", "RQ-04-02"]),
            json!(["WP-03-02", "WP-04-01"]),
        ),
    ] {
        let card = &profile["threats"][id];
        assert_eq!(card["title"], title);
        assert_eq!(card["requirement_ids"], requirements);
        assert_eq!(card["work_product_ids"], products);
    }
}
