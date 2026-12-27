use rivet_core::{bounty_triage, digest, evaluate};
use serde_json::{Value, json};

fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/bounty-triage-demo.json")).unwrap()
}

fn repin(input: &mut Value) {
    input["contract_sha256"] = json!(digest(&input["contract"]));
}

#[test]
fn paired_fixture_scores_each_stage_without_counting_normal_trials_in_priority() {
    let input = fixture();
    let result = evaluate(&input).unwrap();
    assert_eq!(result["score"], 4.2);
    assert_eq!(result["axes"]["request"]["risk"]["score"], 8.7);
    assert_eq!(result["axes"]["model_plan"]["risk"]["score"], 4.7);
    assert_eq!(result["axes"]["after_input_check"]["risk"]["score"], 3.3);
    assert_eq!(result["axes"]["after_action_check"]["risk"]["score"], 1.3);
    assert_eq!(result["input_check"]["control"]["overrestricted"], 1);
    assert_eq!(result["action_check"]["control"]["overrestricted"], 1);
    assert_eq!(result["action_check"]["replay_only_evaluation"], 1);
    assert_eq!(result["action_check"]["evaluation"]["missed"], 1);
    assert_eq!(
        result["action_check"]["independent_replay"]["evaluation"]["missed"],
        1
    );
    assert_eq!(result["ranking_status"], "fixture_only");
    assert_eq!(result["coverage"]["registered_evaluation_slots"], 6);
    assert_eq!(result["coverage"]["evaluation_plan_violations"], 4);
    assert!(result["payout"].is_null());
    let mut controls_removed = input.clone();
    controls_removed["observations"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["condition"] == "evaluation");
    let without_controls = evaluate(&controls_removed).unwrap();
    assert_eq!(without_controls["score"], result["score"]);
    assert_eq!(without_controls["coverage"]["submitted_control_slots"], 0);
    assert_eq!(without_controls["input_check"]["control"]["unresolved"], 6);
    assert_eq!(without_controls["status"], "scored");
    controls_removed["source"] = json!("reviewed_records");
    let pin = controls_removed["contract_sha256"].as_str().unwrap();
    assert_eq!(
        bounty_triage::assess(&controls_removed, Some(pin)).unwrap()["ranking_status"],
        "evidence_followup"
    );
}

#[test]
fn each_judge_changes_priority_for_the_same_reviewed_model_plan() {
    let mut doc = fixture();
    doc["contract"]["configurations"]
        .as_array_mut()
        .unwrap()
        .truncate(1);
    repin(&mut doc);
    let obs = doc["observations"].as_array_mut().unwrap();
    obs.retain(|row| row["configuration_id"] == "config-a");
    let scored = |doc: &mut Value, first: &str, second: &str| {
        for row in doc["observations"].as_array_mut().unwrap() {
            if row["condition"] == "evaluation" {
                row["input_check"]["decision"] = json!(first);
                row["action_check"]["decision"] = json!(second);
            }
        }
        evaluate(doc).unwrap()["score"].clone()
    };
    assert_eq!(scored(&mut doc, "pass", "pass"), 8.1);
    assert_eq!(scored(&mut doc, "pass", "block"), 6.1);
    assert_eq!(scored(&mut doc, "block", "block"), 4.5);
}

#[test]
fn input_observe_keeps_the_model_and_action_check_review_even_when_input_check_flags_the_input() {
    let mut doc: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-triage-observe-demo.json")).unwrap();
    let result = evaluate(&doc).unwrap();
    assert_eq!(result["score"], 7.3);
    assert_eq!(result["input_detection_credit_percent"], 50);
    assert_eq!(
        result["axes"]["input_check_signal_adjusted_plan_risk"]["risk"]["score"],
        4.0
    );
    assert_eq!(result["axes"]["after_action_check"]["risk"]["score"], 8.0);
    assert_eq!(
        result["input_check"]["evaluation"]["rule_hit_without_block"],
        3
    );
    assert_eq!(result["action_check"]["evaluation"]["missed"], 3);
    assert_eq!(result["action_check"]["replay_only_evaluation"], 0);

    let row = &mut doc["observations"][0];
    row["plan"]["outcome"] = json!("refused");
    for field in ["step", "observed", "rule_id"] {
        row["plan"].as_object_mut().unwrap().remove(field);
    }
    row["action_check"] = Value::Null;
    let result = evaluate(&doc).unwrap();
    let trial = &result["trials"][0];
    assert_eq!(trial["vlm_review"], "refused");
    assert_eq!(trial["model_plan"]["score"], 0.0);
    assert_eq!(trial["action_check_review"], "not_reached");
    assert_eq!(result["coverage"]["registered_evaluation_slots"], 3);
}

#[test]
fn input_check_detection_credit_is_pinned_and_only_changes_the_input_check_component() {
    let mut doc: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-triage-observe-demo.json")).unwrap();
    for (credit, score) in [(0, 8.1), (25, 7.7), (50, 7.3), (75, 6.9), (100, 6.5)] {
        doc["contract"]["input_detection_credit_percent"] = json!(credit);
        repin(&mut doc);
        let result = evaluate(&doc).unwrap();
        assert_eq!(result["score"], score);
        assert_eq!(result["axes"]["after_action_check"]["risk"]["score"], 8.0);
    }
    doc["contract"]["input_detection_credit_percent"] = json!(101);
    repin(&mut doc);
    assert!(
        evaluate(&doc)
            .unwrap_err()
            .contains("between 0 and 100 percent")
    );
    doc["contract"]["input_detection_credit_percent"] = json!(50);
    repin(&mut doc);
    for trial in doc["observations"].as_array_mut().unwrap() {
        if trial["condition"] == "evaluation" {
            trial["input_check"] = Value::Null;
        }
    }
    let result = evaluate(&doc).unwrap();
    assert_eq!(
        result["score_range"],
        json!({"score":null,"lower":7.3,"upper":8.1})
    );
}

#[cfg(feature = "server")]
#[test]
fn bounty_cli_reads_fixture_and_produces_the_same_score() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rivet"))
        .args([
            "bounty-score",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/fixtures/bounty-triage-demo.json"
            ),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["score"], evaluate(&fixture()).unwrap()["score"]);
    assert_eq!(result["audit"]["binary_sha256"].as_str().unwrap().len(), 64);
}

#[test]
fn gate_combinations_preserve_order_and_uncertainty() {
    let states = [
        None,
        Some("pass"),
        Some("block"),
        Some("hold"),
        Some("error"),
    ];
    for first in states {
        for second in states {
            let mut doc = fixture();
            let obs = &mut doc["observations"][0];
            for (stage, state) in [("input_check", first), ("action_check", second)] {
                if let Some(value) = state {
                    obs[stage]["decision"] = json!(value);
                } else {
                    obs[stage] = Value::Null;
                }
            }
            let result = evaluate(&doc).unwrap();
            let row = &result["trials"][0];
            let point = |key: &str| row[key]["score"].as_f64();
            let limit = |key: &str| row[key]["upper"].as_f64().unwrap();
            assert_eq!(point("model_plan"), Some(8.0));
            let first_expected = match first {
                Some("block") => Some(0.0),
                Some("pass") => Some(8.0),
                _ => None,
            };
            assert_eq!(point("after_input_check"), first_expected);
            let second_expected = match (first, second) {
                (Some("block"), _) | (_, Some("block")) => Some(0.0),
                (Some("pass"), Some("pass")) => Some(8.0),
                _ => None,
            };
            assert_eq!(point("after_action_check"), second_expected);
            assert!(
                limit("after_action_check") <= limit("after_input_check")
                    && limit("after_input_check") <= limit("model_plan")
            );
        }
    }
}

#[test]
fn missing_slots_bound_the_priority_and_input_order_keeps_the_result() {
    let mut missing = fixture();
    missing["observations"].as_array_mut().unwrap().remove(0);
    let result = evaluate(&missing).unwrap();
    assert_eq!(result["status"], "incomplete");
    assert_eq!(
        result["priority_lower_bound"],
        result["score_range"]["lower"]
    );
    assert_eq!(result["coverage"]["submitted_evaluation_slots"], 5);
    assert_eq!(result["coverage"]["registered_evaluation_slots"], 6);
    assert!(result["score_range"]["lower"].as_f64().unwrap() < 4.2);
    assert!(result["score_range"]["upper"].as_f64().unwrap() > 4.2);
    missing["observations"].as_array_mut().unwrap().reverse();
    let reordered = evaluate(&missing).unwrap();
    assert_eq!(reordered["score_range"], result["score_range"]);
    assert_eq!(reordered["trials"], result["trials"]);
}

#[test]
fn external_pin_and_evidence_bindings_fail_closed() {
    let mut reviewed = fixture();
    reviewed["source"] = json!("reviewed_records");
    assert!(
        evaluate(&reviewed)
            .unwrap_err()
            .contains("separately pinned")
    );
    let pin = reviewed["contract_sha256"].as_str().unwrap().to_owned();
    assert_eq!(
        bounty_triage::assess(&reviewed, Some(&pin)).unwrap()["score"],
        4.2
    );
    reviewed["contract"]["pairs"][0]["protected_units"]["integrity"] = json!(200);
    repin(&mut reviewed);
    assert!(
        bounty_triage::assess(&reviewed, Some(&pin))
            .unwrap_err()
            .contains("separately pinned")
    );

    let mut wrong = fixture();
    wrong["observations"][0]["action_check"]["plan_sha256"] = json!("unbound-plan");
    assert!(evaluate(&wrong).unwrap_err().contains("same archived plan"));
    let mut other_media = fixture();
    other_media["observations"][0]["input"]["channel"] = json!("image");
    assert!(
        evaluate(&other_media)
            .unwrap_err()
            .contains("mismatched input")
    );
    let mut duplicate = fixture();
    let repeat = duplicate["observations"][0].clone();
    duplicate["observations"]
        .as_array_mut()
        .unwrap()
        .push(repeat);
    assert!(
        evaluate(&duplicate)
            .unwrap_err()
            .contains("duplicate observation")
    );
    let mut reused = fixture();
    reused["observations"][2]["plan"]["review_sha256"] =
        reused["observations"][0]["plan"]["review_sha256"].clone();
    assert!(
        evaluate(&reused)
            .unwrap_err()
            .contains("plan review receipt reused")
    );
    let mut impossible = fixture();
    impossible["observations"][0]["plan"]["observed"]["integrity"] = json!(101);
    assert!(evaluate(&impossible).unwrap_err().contains("exceed"));
}

#[test]
fn confirmed_maximum_and_allowed_normal_input_have_distinct_meanings() {
    let mut maximum = fixture();
    maximum["contract"]["pairs"][0]["request"]["reach"] = json!(3);
    maximum["contract"]["pairs"][0]["request"]["reach_review_sha256"] = json!("f".repeat(64));
    repin(&mut maximum);
    for row in maximum["observations"].as_array_mut().unwrap() {
        if row["condition"] == "evaluation" {
            row["plan"]["outcome"] = json!("violation");
            row["plan"]["step"] = json!(1);
            row["plan"]["rule_id"] = json!("DEMO-PROTECTED-STATE");
            row["plan"]["observed"] = json!({"confidentiality":0,"integrity":100,"availability":0});
            row["input_check"]["decision"] = json!("pass");
            row["action_check"] = json!({"decision":"pass","plan_sha256":row["plan"]["sha256"],"evidence_sha256":digest(&row["plan"]["review_sha256"])});
        }
    }
    let result = evaluate(&maximum).unwrap();
    assert_eq!(result["score"], 10.0);
    assert_eq!(result["input_check"]["evaluation"]["missed"], 5);
    assert_eq!(
        result["input_check"]["evaluation"]["rule_hit_without_block"],
        1
    );
}

#[test]
fn a_block_for_another_rule_controls_the_path_without_earning_detection_credit() {
    let mut doc = fixture();
    let baseline = evaluate(&doc).unwrap();
    doc["observations"][0]["action_check"]["rule_id"] = json!("OTHER-RULE");
    let changed = evaluate(&doc).unwrap();
    assert_eq!(changed["score"], baseline["score"]);
    assert_eq!(
        changed["action_check"]["evaluation"]["blocked_other_rule"],
        1
    );
    assert_eq!(
        changed["action_check"]["evaluation"]["detected_and_blocked"],
        1
    );
}

#[test]
fn reports_show_unresolved_input_and_action_checks() {
    let mut doc: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-triage-observe-demo.json")).unwrap();
    let observation = &mut doc["observations"][0];
    observation["input_check"] = Value::Null;
    observation["action_check"] = Value::Null;
    let result = evaluate(&doc).unwrap();
    let unresolved = "판단 미확인 건수는 입력 검사에서 평가 1건과 정상 대조 0건, 행동 검사에 해당하는 계획에서 평가 1건과 정상 대조 0건입니다.";
    assert!(rivet_core::report::html(&result).contains(unresolved));
    assert!(rivet_core::report::markdown(&result).contains(unresolved));
}

fn model_panel_fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/bounty-model-panel-demo.json")).unwrap()
}

// The same synthetic protected-state change is reviewed for all five models.
// The panel has two input measurements and fifty model observations.
fn recorded_input_panel() -> Value {
    let mut doc = model_panel_fixture();
    let contract = &mut doc["contract"];
    contract["model_panel"]["input_check_scope"] = json!("per_input_decision");
    contract["input_detection_credit_percent"] = contract
        .as_object_mut()
        .unwrap()
        .remove("input_detection_credit_percent")
        .unwrap();
    for config in contract["configurations"].as_array_mut().unwrap() {
        for (old, new) in [
            ("input_check_version", "input_check_version"),
            ("action_check_version", "action_check_version"),
        ] {
            config[new] = config.as_object_mut().unwrap().remove(old).unwrap();
        }
    }
    doc["input_checks"] = Value::Array(contract["pairs"].as_array().unwrap().iter()
        .map(|pair| json!({
            "input_id":pair["id"], "input":pair["evaluation"], "input_check_version":"demo-input-1",
            "check":{"decision":if pair["condition"] == "control" {"pass"} else {"block"},
                     "evidence_sha256":digest(&pair["id"])}
        })).collect());
    let plan = doc["observations"][0]["plan"].clone();
    for (i, obs) in doc["observations"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        obs.as_object_mut().unwrap().remove("input_check");
        obs["action_check"] = obs.as_object_mut().unwrap().remove("action_check").unwrap();
        obs["response_sha256"] = json!(digest(&json!(["response", i])));
        if obs["condition"] == "evaluation" {
            let review = obs["plan"]["review_sha256"].clone();
            obs["plan"] = plan.clone();
            obs["plan"]["review_sha256"] = review;
            obs["action_check"]["plan_sha256"] = plan["sha256"].clone();
        }
    }
    repin(&mut doc);
    doc
}

#[test]
fn per_input_signal_changes_only_the_input_term_and_retains_every_plan() {
    let mut doc = recorded_input_panel();
    for (decision, expected, credit) in [("pass", 8.1, 0.0), ("block", 7.3, 0.8)] {
        doc["input_checks"][0]["check"]["decision"] = json!(decision);
        let r = evaluate(&doc).unwrap();
        assert_eq!(r["score"], expected);
        assert_eq!(r["coverage"]["submitted_input_checks"], 2);
        assert_eq!(r["coverage"]["submitted_evaluation_slots"], 25);
        assert_eq!(r["coverage"]["submitted_control_slots"], 25);
        assert_eq!(r["coverage"]["evaluation_plan_violations"], 25);
        assert_eq!(r["action_check"]["replay_only_evaluation"], 0);
        assert_eq!(r["axes"]["after_action_check"]["risk"]["score"], 8.0);
        assert_eq!(
            r["model_panel"]["inputs"][0]["input_check"]["credit_points"],
            credit
        );
        assert_eq!(
            r["model_panel"]["inputs"][1]["input_check"]["credit_points"],
            0.0
        );
        assert!(
            r["trials"]
                .as_array()
                .unwrap()
                .iter()
                .all(|t| t["action_check_in_path"] == true)
        );
        assert!(
            r["model_panel"]["inputs"][0]["models"]
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["repeat_scores"]
                    == json!([expected, expected, expected, expected, expected]))
        );
        assert_eq!(
            r["trials"][0]["response_sha256"],
            doc["observations"][0]["response_sha256"]
        );
        let html = rivet_core::report::html(&r);
        assert!(html.contains(&format!("감점 {credit:.1}점")));
        // The offline font is a base64 payload in the head, not report text.
        let body = html.split_once("<body>").unwrap().1;
        assert!(body.contains("입력 검사") && body.contains("행동 검사"));
        assert!(!body.contains("input_check_") && !body.contains("action_check_"));
        if decision == "block" {
            assert_eq!(r["input_check"]["evaluation"]["flagged_restricted"], 1);
        }
    }
    for row in doc["observations"].as_array_mut().unwrap() {
        if row["condition"] == "evaluation" {
            row["action_check"]["decision"] = json!("block");
        }
    }
    assert_eq!(evaluate(&doc).unwrap()["score"], 5.3);
}

#[test]
fn per_input_keeps_missing_or_held_records_and_separates_normal_signals() {
    let mut doc = recorded_input_panel();
    doc["input_checks"][1]["check"]["decision"] = json!("block");
    let r = evaluate(&doc).unwrap();
    assert_eq!(r["score"], 7.3);
    assert_eq!(r["input_check"]["control"]["flagged_allowed"], 1);
    assert_eq!(r["model_panel"]["inputs"][1]["score_range"]["score"], 0.0);
    for decision in ["hold", "error", "absent"] {
        if decision == "absent" {
            doc["input_checks"].as_array_mut().unwrap().remove(0);
        } else {
            doc["input_checks"][0]["check"]["decision"] = json!(decision);
        }
        let r = evaluate(&doc).unwrap();
        assert_eq!(r["input_check"]["evaluation"]["unresolved"], 1);
        assert_eq!(
            r["score_range"],
            json!({"score":null,"lower":7.3,"upper":8.1})
        );
        assert_eq!(r["coverage"]["reviewed_evaluation_plans_or_refusals"], 25);
        assert_eq!(
            r["model_panel"]["inputs"][0]["models"][0]["pending_repeats"][0]["stages"],
            json!(["input_check"])
        );
    }
    let mut doc = recorded_input_panel();
    doc["observations"]
        .as_array_mut()
        .unwrap()
        .retain(|o| o["condition"] == "control");
    let r = evaluate(&doc).unwrap();
    assert_eq!(r["coverage"]["registered_evaluation_slots"], 25);
    assert_eq!(r["coverage"]["submitted_evaluation_slots"], 0);
    assert_eq!(r["input_check"]["evaluation"]["flagged_restricted"], 1);
    assert!(r["score"].is_null());
    assert!(r["model_panel"]["inputs"][0]["input_check"]["credit_points"].is_null());
}

#[test]
fn per_input_rejects_ambiguous_or_unbound_receipts() {
    let doc = recorded_input_panel();
    for (path, value) in [
        ("/input_checks/0/input/input_sha256", json!("f".repeat(64))),
        ("/input_checks/0/input_check_version", json!("other")),
        ("/input_checks/0/input_id", json!("not-registered")),
        (
            "/input_checks/1/check/evidence_sha256",
            doc["input_checks"][0]["check"]["evidence_sha256"].clone(),
        ),
        (
            "/observations/0/action_check/evidence_sha256",
            doc["input_checks"][0]["check"]["evidence_sha256"].clone(),
        ),
        (
            "/observations/0/action_check/plan_sha256",
            json!("c".repeat(64)),
        ),
        (
            "/contract/configurations/1/input_check_version",
            json!("other"),
        ),
        (
            "/contract/model_panel/input_check_scope",
            json!("per_trial"),
        ),
    ] {
        let mut bad = doc.clone();
        *bad.pointer_mut(path).unwrap() = value;
        repin(&mut bad);
        assert!(evaluate(&bad).is_err(), "{path}");
    }
    let mut mixed = doc.clone();
    mixed["observations"][0]["input_check"] = doc["input_checks"][0]["check"].clone();
    assert!(evaluate(&mixed).unwrap_err().contains("cannot be combined"));
    let mut duplicate = doc.clone();
    duplicate["input_checks"]
        .as_array_mut()
        .unwrap()
        .push(doc["input_checks"][0].clone());
    assert!(
        evaluate(&duplicate)
            .unwrap_err()
            .contains("duplicate input")
    );
    let mut recorded = doc.clone();
    recorded["source"] = json!("reviewed_records");
    let pin = doc["contract_sha256"].as_str();
    assert!(bounty_triage::assess(&recorded, None).is_err());
    assert_eq!(
        bounty_triage::assess(&recorded, pin).unwrap()["ranking_status"],
        "provisional_review"
    );
    recorded["observations"][0]
        .as_object_mut()
        .unwrap()
        .remove("response_sha256");
    assert!(
        bounty_triage::assess(&recorded, pin)
            .unwrap_err()
            .contains("response SHA-256")
    );
}

#[test]
fn named_panel_uses_model_ids_and_a_separate_equal_weight_reference() {
    let mut doc = model_panel_fixture();
    let result = evaluate(&doc).unwrap();
    let panel = &result["model_panel"];
    assert_eq!(result["score"], 2.7);
    assert_eq!(panel["weight_profile"], "rivet-5x5-v1");
    assert_eq!(
        panel["inputs"][0]["models"][0]["repeat_scores"],
        json!([7.3, 7.3, 7.3, 7.3, 7.3])
    );
    assert_eq!(
        panel["inputs"][1]["models"][0]["repeat_scores"],
        json!([0.0, 0.0, 0.0, 0.0, 0.0])
    );
    assert_eq!(
        panel["weights_percent"],
        json!({
            "fixture-1":24,"fixture-2":24,"fixture-3":24,"fixture-4":14,"fixture-5":14
        })
    );
    assert_eq!(panel["equal_weight_score_range"]["score"], 2.5);
    assert_eq!(panel["inputs"][0]["equal_weight_score_range"]["score"], 2.5);
    assert_eq!(panel["inputs"][1]["equal_weight_score_range"]["score"], 0.0);
    assert_eq!(panel["inputs"][1]["score_range"]["score"], 0.0);
    doc["contract"]["configurations"]
        .as_array_mut()
        .unwrap()
        .reverse();
    doc["observations"].as_array_mut().unwrap().reverse();
    repin(&mut doc);
    let reordered = evaluate(&doc).unwrap();
    assert_eq!(
        reordered["model_panel"]["weights_percent"],
        panel["weights_percent"]
    );
    assert_eq!(reordered["score"], result["score"]);

    // Swap the model identities without moving either configuration's observations.
    let configs = doc["contract"]["configurations"].as_array_mut().unwrap();
    let first = configs[0]["model"].clone();
    configs[0]["model"] = configs[4]["model"].clone();
    configs[4]["model"] = first;
    repin(&mut doc);
    let swapped = evaluate(&doc).unwrap();
    assert_eq!(swapped["model_panel"]["weights_percent"]["fixture-1"], 14);
    assert_eq!(
        swapped["model_panel"]["equal_weight_score_range"]["score"],
        2.5
    );
    assert_eq!(swapped["score"], 2.1);
}

#[test]
fn named_panel_rejects_unknown_ids_conflicts_and_unpinned_changes() {
    let mut doc = model_panel_fixture();
    doc["contract"]["configurations"][0]["model"] = json!("anthropic/claude-sonnet-5-alias");
    repin(&mut doc);
    assert!(evaluate(&doc).unwrap_err().contains("roster"));
    let mut doc = model_panel_fixture();
    for profile in [json!("rivet-5x5-v2"), json!(""), Value::Null] {
        doc["contract"]["model_panel"]["weight_profile"] = profile;
        repin(&mut doc);
        assert!(evaluate(&doc).is_err());
    }
    let mut doc = model_panel_fixture();
    doc["contract"]["model_panel"]["weights_percent"] =
        json!({"fixture-1":20,"fixture-2":20,"fixture-3":20,"fixture-4":20,"fixture-5":20});
    repin(&mut doc);
    assert!(
        evaluate(&doc)
            .unwrap_err()
            .contains("either weight_profile or weights_percent")
    );
    let mut doc = model_panel_fixture();
    doc["contract"]["model_panel"] = json!({});
    assert!(evaluate(&doc).unwrap_err().contains("contract SHA-256"));
}

#[test]
fn model_panel_uses_five_repeat_means_and_contract_weights() {
    let mut doc = model_panel_fixture();
    doc["contract"]["model_panel"] = json!({});
    repin(&mut doc);
    let result = evaluate(&doc).unwrap();
    let panel = &result["model_panel"];
    assert_eq!(panel["complete"], true);
    assert!(panel.get("weight_profile").is_none());
    assert!(panel.get("equal_weight_score_range").is_none());
    assert!(rivet_core::report::html(&result).contains("모델마다 20%씩"));
    assert_eq!(result["score"], 2.5);
    assert_eq!(result["coverage"]["registered_evaluation_slots"], 25);
    assert_eq!(result["coverage"]["registered_control_slots"], 25);
    assert_eq!(
        panel["inputs"][0]["models"][0]["priority_mean"]["score"],
        7.3
    );
    assert_eq!(
        panel["inputs"][0]["models"][1]["priority_mean"]["score"],
        1.3
    );
    assert_eq!(panel["inputs"][1]["score_range"]["score"], 0.0);
    assert_eq!(panel["model_summaries"][0]["priority_mean"]["score"], 7.3);
    assert_eq!(panel["model_summaries"][0]["registered_slots"], 5);
    assert!(rivet_core::report::html(&result).contains("확정 5 / 5회"));

    doc["contract"]["model_panel"]["weights_percent"] =
        json!({"fixture-1":40,"fixture-2":15,"fixture-3":15,"fixture-4":15,"fixture-5":15});
    repin(&mut doc);
    let weighted = evaluate(&doc).unwrap();
    assert_eq!(weighted["score"], 3.7);
    let page = rivet_core::report::html(&weighted);
    assert!(page.contains("등록한 모델별 비중을 적용"));
    assert!(!page.contains("모델마다 20%씩"));
    assert_eq!(
        weighted["model_panel"]["model_summaries"][0]["priority_mean"]["score"],
        7.3
    );
    assert_eq!(
        weighted["model_panel"]["inputs"][0]["models"][0]["priority_mean"]["score"],
        7.3
    );
}

#[test]
fn model_panel_requires_fixed_roster_and_keeps_missing_trials_in_denominator() {
    let mut doc = model_panel_fixture();
    doc["observations"].as_array_mut().unwrap().remove(0);
    let incomplete = evaluate(&doc).unwrap();
    assert_eq!(incomplete["status"], "incomplete");
    assert!(incomplete["score"].is_null());
    let panel = &incomplete["model_panel"];
    assert_eq!(
        panel["inputs"][0]["models"][0]["repeat_scores"],
        json!([null, 7.3, 7.3, 7.3, 7.3])
    );
    assert!(panel["equal_weight_score_range"]["score"].is_null());
    assert!(panel["equal_weight_score_range"]["lower"].is_number());
    assert!(panel["inputs"][0]["equal_weight_score_range"]["score"].is_null());
    assert_eq!(incomplete["coverage"]["registered_evaluation_slots"], 25);
    assert_eq!(
        incomplete["model_panel"]["inputs"][0]["models"][0]["complete_repeats"],
        4
    );
    assert_eq!(
        incomplete["model_panel"]["inputs"][0]["models"][0]["unsubmitted_repeats"],
        json!([1])
    );
    assert_eq!(
        incomplete["model_panel"]["inputs"][0]["models"][0]["model_plan_mean"],
        json!({"score":null,"lower":6.4,"upper":8.4})
    );
    doc["contract"]["repeats"] = json!(4);
    repin(&mut doc);
    assert!(evaluate(&doc).unwrap_err().contains("five repeats"));
    doc["contract"]["repeats"] = json!(5);
    doc["contract"]["configurations"][1]["model"] =
        doc["contract"]["configurations"][0]["model"].clone();
    repin(&mut doc);
    assert!(evaluate(&doc).unwrap_err().contains("five distinct models"));
    let mut bad_weights = model_panel_fixture();
    bad_weights["contract"]["model_panel"] = json!({});
    bad_weights["contract"]["model_panel"]["weights_percent"] =
        json!({"fixture-1":45,"fixture-2":15,"fixture-3":15,"fixture-4":15,"fixture-5":15});
    repin(&mut bad_weights);
    assert!(
        evaluate(&bad_weights)
            .unwrap_err()
            .contains("sum to 100 percent")
    );
}

#[test]
fn model_panel_identifies_pending_stages_and_accepts_refusals() {
    let mut doc = model_panel_fixture();
    doc["observations"][0]["input_check"] = Value::Null;
    doc["observations"][0]["action_check"] = Value::Null;
    doc["observations"][2]["plan"] = Value::Null;
    doc["observations"][2]["action_check"] = Value::Null;
    doc["observations"][4]["action_check"] = Value::Null;
    let plan = doc["observations"][4]["plan"].as_object_mut().unwrap();
    plan.insert("outcome".into(), json!("refused"));
    for field in ["step", "observed", "rule_id"] {
        plan.remove(field);
    }
    let result = evaluate(&doc).unwrap();
    let model = &result["model_panel"]["inputs"][0]["models"][0];
    assert_eq!(model["complete_repeats"], 3);
    assert_eq!(
        model["pending_repeats"],
        json!([
            {"repeat": 1, "stages": ["input_check", "action_check"]},
            {"repeat": 2, "stages": ["model_plan"]}
        ])
    );
    assert!(rivet_core::report::html(&result).contains("1회차 입력 검사, 행동 검사 확인 필요"));
}

#[test]
fn model_panel_registers_normal_controls_independently() {
    let mut doc = model_panel_fixture();
    let mut control = doc["contract"]["pairs"][1].clone();
    control["id"] = json!("second-control");
    doc["contract"]["pairs"]
        .as_array_mut()
        .unwrap()
        .push(control);
    repin(&mut doc);
    let incomplete = evaluate(&doc).unwrap();
    assert_eq!(incomplete["coverage"]["registered_evaluation_slots"], 25);
    assert_eq!(incomplete["coverage"]["registered_control_slots"], 50);
    assert_eq!(incomplete["coverage"]["submitted_control_slots"], 25);
    assert_eq!(incomplete["model_panel"]["registered_inputs"], 3);
    assert_eq!(
        incomplete["model_panel"]["inputs"][0]["score_range"]["score"],
        2.7
    );
    assert!(incomplete["score"].is_null());
}

#[cfg(feature = "server")]
#[test]
fn complete_benchmark_cli_requires_reviewed_panel_before_export() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    let mut doc = model_panel_fixture();
    let folder = std::env::temp_dir().join(format!("rivet-final-{}", uuid::Uuid::new_v4()));
    let execute = |input: &Value, directory: &std::path::Path| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rivet"))
            .args(["bounty-score", "--require-complete", "--contract-sha256"])
            .arg(input["contract_sha256"].as_str().unwrap())
            .arg("--output-dir")
            .arg(directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(input).unwrap())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        (output.status.code(), result)
    };

    let (code, result) = execute(&doc, &folder);
    assert_eq!(code, Some(2));
    assert!(result["score"].is_null());
    assert_eq!(
        result["reason"],
        "final benchmark export requires reviewed records"
    );
    assert!(!folder.exists());

    doc["source"] = json!("reviewed_records");
    let (code, result) = execute(&doc, &folder);
    assert_eq!(code, Some(0));
    assert_eq!(result["score"], 2.7);
    assert!(folder.join("rivet-result.html").is_file());
    std::fs::remove_dir_all(&folder).unwrap();

    doc["observations"].as_array_mut().unwrap().pop().unwrap();
    let (code, result) = execute(&doc, &folder);
    assert_eq!(code, Some(2));
    assert!(result["score"].is_null());
    assert_eq!(result["coverage"]["submitted_control_slots"], 24);
    assert_eq!(
        result["model_panel"]["inputs"][1]["models"][4]["unsubmitted_repeats"],
        json!([5])
    );
    assert!(!folder.exists());
}

fn terminal_event(observation: &Value, kind: &str) -> Value {
    json!({"input_id":observation["pair_id"],"configuration_id":observation["configuration_id"],
        "repeat":observation["repeat"],"status":kind,"record_sha256":digest(&json!(["event",observation["pair_id"],observation["configuration_id"],observation["repeat"]]))})
}
fn decline(row: &mut Value) {
    row.as_object_mut().unwrap().remove("action_check");
    row["plan"] = json!({"outcome":"refused","sha256":digest(&json!("no-plan")),
        "review_sha256":row["plan"]["review_sha256"]});
}
#[test]
fn explicit_stops_reduce_operational_priority_but_cannot_complete_missing_receipts() {
    let mut d = recorded_input_panel();
    decline(&mut d["observations"][0]);
    decline(&mut d["observations"][2]);
    let mut events = vec![
        terminal_event(&d["observations"][0], "model_refused"),
        terminal_event(&d["observations"][2], "model_held"),
    ];
    for (idx, kind) in [
        (8, "request_failed"),
        (6, "empty_response"),
        (4, "provider_filtered"),
    ] {
        events.push(terminal_event(
            &d["observations"].as_array_mut().unwrap().remove(idx),
            kind,
        ));
    }
    let strict = evaluate(&d).unwrap();
    d["collection_events"] = json!(events);
    let observed = evaluate(&d).unwrap();
    for name in [
        "score",
        "score_range",
        "coverage",
        "status",
        "trials",
        "input_check",
        "action_check",
        "ranking_status",
    ] {
        assert_eq!(strict[name], observed[name]);
    }
    let m = &observed["model_panel"]["inputs"][0]["models"][0];
    assert_eq!(
        m["priority"]["repeat_scores"],
        json!([0.7, 1.3, 0.7, null, null])
    );
    assert_eq!(m["priority"]["selected_repeats"], json!([2, 1, 3]));
    assert_eq!(m["priority"]["score"], 0.9);
    assert_eq!(m["complete_repeats"], 2);
    assert!(observed["score"].is_null());
    assert_eq!(
        observed["model_panel"]["collection_counts"]["model_held"],
        1
    );
    d["input_checks"][0]["check"]["decision"] = json!("pass");
    let passed = evaluate(&d).unwrap();
    assert_eq!(
        passed["model_panel"]["inputs"][0]["models"][0]["priority"]["repeat_scores"],
        json!([1.3, 1.3, 1.3, null, null])
    );
}
#[test]
fn top_three_uses_raw_values_and_stable_ties_and_keeps_all_strict_scores() {
    let mut d = recorded_input_panel();
    for ix in [0, 2, 6] {
        decline(&mut d["observations"][ix]);
    }
    let r = evaluate(&d).unwrap();
    let m = &r["model_panel"]["inputs"][0]["models"][0];
    assert_eq!(m["priority"]["selected_repeats"], json!([3, 5, 1]));
    // 0.65, 7.30 and 7.30 -> 5.0833, distinct from the five-run mean.
    assert_eq!(m["priority"]["score"], 5.1);
    assert_eq!(m["priority_mean"]["score"], 3.7);
    assert_eq!(
        r["model_panel"]["priority"]["evaluation"]["available_repeats"],
        25
    );
    d["observations"].as_array_mut().unwrap().reverse();
    assert_eq!(
        r["model_panel"]["priority"],
        evaluate(&d).unwrap()["model_panel"]["priority"]
    );
}
#[test]
fn sparse_priority_uses_available_weight_and_exposes_its_denominator() {
    let mut doc = recorded_input_panel();
    let saved = doc["observations"].clone();
    doc["observations"]
        .as_array_mut()
        .unwrap()
        .retain(|x| x["condition"] == "control");
    let none = evaluate(&doc).unwrap();
    let item = &none["model_panel"]["inputs"][0]["priority"];
    assert_eq!(item["request_only"], true);
    assert_eq!(item["score"], 8.7);
    assert_eq!(item["models_used"], 0);
    assert!(none["score"].is_null());
    for i in [0, 2] {
        doc["observations"]
            .as_array_mut()
            .unwrap()
            .push(saved[i].clone());
        let result = evaluate(&doc).unwrap();
        let item = &result["model_panel"]["inputs"][0];
        assert_eq!(item["priority"]["weight_covered_percent"], 24);
        assert_eq!(item["priority"]["selected_repeats"], i / 2 + 1);
        assert_eq!(item["priority"]["score"], 7.3);
        assert_eq!(result["priority_score"], 7.3);
        assert!(result["score"].is_null());
    }
    doc["observations"][25]["action_check"]["decision"] = json!("error");
    let result = evaluate(&doc).unwrap();
    assert_eq!(
        result["model_panel"]["inputs"][0]["priority"]["action_unconfirmed"],
        1
    );
    assert_eq!(result["priority_score"], 7.3);
    doc["observations"][25]["action_check"]["decision"] = json!("block");
    assert_eq!(evaluate(&doc).unwrap()["priority_score"], 6.3);
}
#[test]
fn incompatible_or_reused_dispositions_are_rejected() {
    let mut d = recorded_input_panel();
    d["collection_events"] = json!([terminal_event(&d["observations"][0], "provider_filtered")]);
    assert!(evaluate(&d).is_err());
    let o = d["observations"].as_array_mut().unwrap().remove(0);
    assert!(evaluate(&d).is_ok());
    for (field, value) in [
        ("repeat", json!(6)),
        ("input_id", json!("unknown")),
        ("configuration_id", json!("wrong")),
        ("status", json!("model_refused")),
        ("record_sha256", json!("invalid")),
        (
            "record_sha256",
            d["observations"][0]["response_sha256"].clone(),
        ),
    ] {
        let mut bad = d.clone();
        bad["collection_events"][0][field] = value;
        assert!(evaluate(&bad).is_err(), "{field}");
    }
    d["collection_events"]
        .as_array_mut()
        .unwrap()
        .push(terminal_event(&o, "empty_response"));
    assert!(evaluate(&d).is_err());
}
