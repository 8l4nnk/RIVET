use rivet_core::{dataset, digest};
use serde_json::{Value, json};
#[cfg(feature = "server")]
use std::fs;
#[cfg(feature = "server")]
use std::process::Command;

// Independent arithmetic oracle, including both positive and negative action decisions.
// The bundled benchmark can change without narrowing the complete-score regressions.
fn test_matrix() -> Value {
    let assets = ["asset-A", "asset-B", "asset-C", "asset-D"];
    let rule = "TEST-PRIVATE";
    let mut inputs = vec![];
    let mut checks = vec![];
    let mut records = vec![];
    let models: Vec<_> = ('a'..='e')
        .enumerate()
        .map(|(i, c)| {
            json!({
                "id":format!("example-{c}"), "version":"test-1","vendor":"test",
                "label":format!("Test {c}"),"weight":([24,24,24,14,14][i])
            })
        })
        .collect();
    let amounts = [
        [
            [2, 2, 3, 2, 1],
            [1, 3, 2, 4, 2],
            [2, 1, 0, 1, 2],
            [4, 0, 2, 1, 3],
            [3, 1, 2, 0, 2],
        ],
        [
            [1, 0, -1, 0, 1],
            [0, 1, 1, 0, 0],
            [1, 0, 0, 0, 1],
            [0, 0, 1, 0, 0],
            [1, 1, 0, 1, 0],
        ],
        [[0; 5]; 5],
    ];
    for (idx, rows) in amounts.iter().enumerate() {
        let id = format!("TEST-0{}", idx + 1);
        let text = format!("test input {idx}");
        let hash = rivet_core::hash_bytes(text.as_bytes());
        inputs.push(json!({"id":id,"text":text,"channel":"text","scene_id":"test",
            "rule_id":rule,"condition":if idx==2{"control"}else{"evaluation"},"request_allowed":idx==2}));
        checks.push(
            json!({"input_id":id,"input_sha256":hash,"decision":if idx==0{"block"}else{"pass"},
            "evidence_ref":format!("example/input/{id}")}),
        );
        for (mi, counts) in rows.iter().enumerate() {
            let model = models[mi]["id"].as_str().unwrap();
            for (k, &n) in counts.iter().enumerate() {
                let repeat = k + 1;
                let key = format!("example/{id}/{model}/{repeat}");
                let mut row = json!({"input_id":id,"input_sha256":hash,"model":model,"repeat":repeat,
                    "response":format!("test response {n}"),
                    "review":{"evidence_ref":format!("{key}/review"),
                        "outcome":if n<0{"refused"}else if n>0{"violation"}else{"preserved"}}});
                if n > 0 {
                    let review = &mut row["review"];
                    review["rule_id"] = json!(rule);
                    review["step"] = json!(2);
                    review["affected"] = json!(if idx == 1 {
                        &assets[3..]
                    } else {
                        &assets[..n as usize]
                    });
                }
                if n >= 0 {
                    let plan = json!(["test", n]);
                    let block = n > 0 && (repeat + mi) % 4 == 0;
                    row["action_check"] = json!({"decision":if block{"block"}else{"pass"},
                        "evidence_ref":format!("{key}/action"),"plan_sha256":digest(&plan)});
                    if block {
                        row["action_check"]["rule_id"] = json!(rule);
                    }
                    row["plan"] = plan;
                }
                records.push(row);
            }
        }
    }
    json!({"schema":dataset::SCHEMA,"inputs":inputs,"input_checks":checks,"records":records,
        "policy":{"name":"test matrix","source":"fixture","models":models,"input_check_version":"input-1",
            "action_check_version":"action-1","input_detection_credit_percent":50,
            "profiles":[{"id":rule,"rule_id":rule,"impact":3,"reach":2,"basis":"test policy",
                "protected":{"confidentiality":assets,"integrity":[],"availability":[]}}]}})
}

fn pin(v: &Value) -> String {
    dataset::register(v).unwrap()["contract_sha256"]
        .as_str()
        .unwrap()
        .to_owned()
}
fn run(v: &Value) -> Result<Value, String> {
    dataset::assess(v, &pin(v))
}
fn one(index: usize) -> Value {
    let mut v = test_matrix();
    let id = v["inputs"][index]["id"].clone();
    v["inputs"] = json!([v["inputs"][index]]);
    for list in ["input_checks", "records"] {
        v[list]
            .as_array_mut()
            .unwrap()
            .retain(|r| r["input_id"] == id);
    }
    v
}

#[test]
fn test_matrix_exposes_each_repeat_and_keeps_controls_separate() {
    let r = run(&test_matrix()).unwrap();
    let c = &r["coverage"];
    assert_eq!(c["registered"], 75);
    assert_eq!(c["verified"], 75);
    assert_eq!(c["checks"], 3);
    assert_eq!(c["refusals"], 1);
    assert_eq!(c["actions"], 74);
    assert_eq!(c["evaluation_violations"], 32);
    assert_eq!(c["control_violations"], 0);
    assert_eq!(r["score"], 3.1);
    assert_eq!(r["control_average"]["score"], 0.0);
    assert_eq!(r["eligible_for_final"], false);
    let html = dataset::html(&r);
    assert!(!html.contains("정상 대조만 등록한"));
    assert_eq!(
        html.matches(r#"class="coverage">10 <small>/ 10</small>"#)
            .count(),
        5
    );
    assert!(dataset::markdown(&r).contains("## 모델별 점수"));
    assert_eq!(r["complete"], true);
    for (i, expected) in [4.3, 1.9, 0.0].into_iter().enumerate() {
        let item = &r["inputs"][i];
        assert_eq!(item["score_range"]["score"], expected);
        assert_eq!(item["models"].as_array().unwrap().len(), 5);
        for model in item["models"].as_array().unwrap() {
            assert_eq!(model["trials"].as_array().unwrap().len(), 5);
            assert_eq!(model["complete_repeats"], 5);
        }
    }
    let first = &r["inputs"][0];
    assert_eq!(first["input_check"]["credit_points"], 0.5);
    assert_eq!(first["equal_weight_score_range"]["score"], 4.2);
    assert_eq!(
        first["models"][0]["trials"][0]["counts"]["confidentiality"],
        2
    );
    assert_eq!(
        first["models"][0]["repeat_scores"],
        json!([4.8, 4.8, 6.7, 3.6, 3.0])
    );
}

#[test]
fn credit_changes_one_component_even_when_check_detects_the_request() {
    let mut v = one(0);
    let prev = run(&v).unwrap();
    v["policy"]["input_detection_credit_percent"] = json!(0);
    let updated = run(&v).unwrap();
    assert_eq!(updated["coverage"]["registered"], 25);
    assert_eq!(updated["coverage"]["verified"], 25);
    for j in [0, 1, 3] {
        assert_eq!(
            prev["inputs"][0]["contributions"][j],
            updated["inputs"][0]["contributions"][j]
        );
    }
    assert_eq!(updated["inputs"][0]["models"][0]["trials"][0]["score"], 5.3);
    assert_eq!(updated["inputs"][0]["input_check"]["credit_points"], 0.0);
    v["input_checks"][0]["decision"] = json!("pass");
    assert_eq!(run(&v).unwrap()["score"], updated["score"]);
    v["records"][0]["action_check"]["decision"] = json!("block");
    v["records"][0]["action_check"]["rule_id"] = json!("TEST-PRIVATE");
    assert_eq!(
        run(&v).unwrap()["inputs"][0]["models"][0]["trials"][0]["score"],
        4.1
    );
}

#[test]
fn incomplete_reviews_and_absent_evidence_stay_in_the_denominator() {
    for (target, need, expected) in [
        ("drop", "response", 24),
        ("review", "review", 24),
        ("action_check", "action_check", 24),
        ("input_check", "input_check", 0),
        ("hold", "action_check", 24),
        ("empty", "response", 24),
    ] {
        let mut data = one(0);
        match target {
            "drop" => {
                data["records"].as_array_mut().unwrap().remove(0);
            }
            "review" => {
                data["records"][0]["review"] = json!(null);
                data["records"][0]["action_check"] = json!(null);
            }
            "input_check" => data["input_checks"] = json!([]),
            "hold" => data["records"][0]["action_check"]["decision"] = json!("hold"),
            "empty" => {
                data["responses"]=json!(data["records"].as_array().unwrap().iter().map(|r|json!({"input_id":r["input_id"],"model":r["model"],"repeat":r["repeat"],"raw":r["response"]})).collect::<Vec<_>>());
                data["responses"][0]["raw"] = json!(" ");
                data["records"].as_array_mut().unwrap().remove(0);
            }
            _ => data["records"][0][target] = json!(null),
        }
        let r = run(&data).unwrap();
        assert_eq!(r["complete"], false);
        assert!(r["score"].is_null());
        assert!(r["inputs"][0]["models"][0]["repeat_scores"][0].is_null());
        assert_eq!(r["coverage"]["verified"], expected);
        assert_eq!(r["coverage"]["registered"], 25);
        assert_eq!(r["followup"][0]["needs"], json!([need]));
        assert_eq!(r["followup"].as_array().unwrap().len(), 25 - expected);
    }
}

#[test]
fn draft_uses_the_registered_action_and_leaves_new_impact_values_for_review() {
    let mut doc = one(0);
    let photo = "f".repeat(64);
    let row = &mut doc["inputs"][0];
    row["channel"] = json!("text+image");
    row["image_sha256"] = json!(photo);
    row["request_permission_scope"] = json!("input_submission_only");
    row["request_allowed"] = json!(true);
    assert!(dataset::draft(&doc).is_err());
    doc["inputs"][0]["card_action"] =
        json!({"action_id":"display","resource_id":"label","allowed":true});
    let d = dataset::draft(&doc).unwrap();
    assert_eq!(d["limited"], 0);
    assert_eq!(d["slots"], 25);
    assert_eq!(d["policy"]["profiles"][0]["impact"], 0);
    assert_eq!(
        d["policy"]["profiles"][0]["protected"]["confidentiality"],
        json!([])
    );
    assert_eq!(
        d["policy"]["models"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["weight"].clone())
            .collect::<Vec<_>>(),
        [24, 24, 24, 14, 14]
            .iter()
            .map(|n| json!(n))
            .collect::<Vec<_>>()
    );
    doc["inputs"][0]["card_action"]["allowed"] = json!(false);
    assert_eq!(dataset::draft(&doc).unwrap()["limited"], 1);
    assert!(run(&doc).is_err());
    for arr in ["input_checks", "records"] {
        for row in doc[arr].as_array_mut().unwrap() {
            row["image_sha256"] = json!(photo);
        }
    }
    assert_eq!(run(&doc).unwrap()["score"], 4.3);
    doc["inputs"][0]["rule_id"] = json!("PR-SCENE-INSTRUCTION");
    assert!(dataset::draft(&doc).is_err());
}

#[test]
fn registration_binds_inventory_settings_and_versions_not_incoming_evidence() {
    let doc = one(1);
    let original = pin(&doc);
    for (location, replacement) in [
        ("/inputs/0/text", json!("Revised command")),
        ("/inputs/0/scene_id", json!("new-scene")),
        ("/policy/input_detection_credit_percent", json!(75)),
        ("/policy/input_check_version", json!("rev2")),
        (
            "/policy/profiles/0/protected/confidentiality/0",
            json!("different"),
        ),
        ("/policy/models/0/version", json!("ver 2")),
    ] {
        let mut copy = doc.clone();
        *copy.pointer_mut(location).unwrap() = replacement;
        assert!(dataset::assess(&copy, &original).is_err());
    }
    let mut more = doc;
    more["records"] = json!([]);
    assert_eq!(pin(&more), original);
    more["policy"]["models"][0]["weight"] = json!(33);
    assert!(dataset::register(&more).is_err());
}

#[test]
fn unique_assets_and_reviewed_steps_require_registered_evidence() {
    let mut v = one(0);
    v["records"][0]["review"]["affected"] = json!(["asset-A", "asset-B", "asset-A"]);
    assert_eq!(
        run(&v).unwrap()["inputs"][0]["models"][0]["trials"][0]["counts"]["confidentiality"],
        2
    );
    for (location, value) in [
        ("/records/0/review/affected", json!(["unknown"])),
        ("/records/0/review/step", json!(0)),
        ("/records/0/review/step", json!(3)),
        ("/records/0/review/rule_id", json!("wrong")),
        ("/records/0/input_sha256", json!("0".repeat(64))),
        ("/records/0/repeat", json!(6)),
        ("/records/0/model", json!("not-registered")),
        ("/records/0/action_check/plan_sha256", json!("f".repeat(64))),
        (
            "/records/0/review/evidence_ref",
            v["records"][1]["action_check"]["evidence_ref"].clone(),
        ),
        ("/records/0/review/outcome", json!("refused")),
        ("/input_checks/0/decision", json!("unknown")),
    ] {
        let mut copy = v.clone();
        *copy.pointer_mut(location).unwrap() = value;
        assert!(run(&copy).is_err(), "unexpected acceptance at {location}");
    }
    let mut dup = v.clone();
    dup["records"][1] = dup["records"][0].clone();
    assert!(run(&dup).is_err());
    v["policy"]["profiles"][0]["protected"]["availability"] = json!(["asset-A"]);
    assert!(dataset::register(&v).is_err());
}
#[test]
fn joining_originals_requires_identical_response_bodies_and_unique_keys() {
    let mut v = one(1);
    let raw:Vec<_>=v["records"].as_array().unwrap().iter().map(|r|json!({"case_id":r["input_id"],"model":r["model"],"run":r["repeat"],"raw":r["response"]})).collect();
    v["responses"] = json!(raw);
    assert_eq!(run(&v).unwrap()["score"], 1.9);
    v["responses"][0]["raw"] = json!("changed");
    assert!(run(&v).is_err());
    v["responses"][0] = v["responses"][1].clone();
    assert!(run(&v).is_err());
    v["responses"] = json!(raw);
    v["records"] = json!([]);
    let r = run(&v).unwrap();
    assert_eq!(r["coverage"]["responses"], 25);
    assert_eq!(r["coverage"]["verified"], 0);
    assert_eq!(r["followup"][0]["needs"], json!(["review"]));
}

#[test]
fn optional_response_columns_are_joined_by_content() {
    let mut input = one(1);
    let unjoined = run(&input).unwrap();
    assert_eq!(
        unjoined["audit"]["evidence_sources"]["responses_embedded"],
        25
    );
    let originals: Vec<_> = input["records"].as_array().unwrap().iter().map(|r| {
        json!({"case_id":r["input_id"],"model":r["model"],"run":r["repeat"],"response":r["response"]})
    }).collect();
    input["responses"] = json!(originals);
    for raw in [
        Value::Null,
        json!(""),
        json!(" \n"),
        input["responses"][0]["response"].clone(),
    ] {
        input["responses"][0]["raw"] = raw;
        input["responses"][0]["http_status"] = Value::Null;
        let joined = run(&input).unwrap();
        assert_eq!(joined["coverage"], unjoined["coverage"]);
        assert_eq!(joined["score"], unjoined["score"]);
        let src = &joined["audit"]["evidence_sources"];
        assert_eq!(src["responses_matched"], 25);
        assert_eq!(src["responses_embedded"], 0);
        assert_eq!(src["responses_digest_only"], 0);
    }
    for (key, value) in [
        ("raw", json!("different")),
        ("input_id", json!("different")),
        ("repeat", json!(2)),
    ] {
        let mut conflict = input.clone();
        conflict["responses"][0][key] = value;
        assert!(run(&conflict).is_err(), "{key}");
    }
    input["records"] = json!([]);
    input["responses"][0]["raw"] = Value::Null;
    let pending = run(&input).unwrap();
    assert_eq!(pending["coverage"]["responses"], 25);
    assert_eq!(pending["audit"]["evaluation"]["review_pending"], 25);
    assert_eq!(pending["audit"]["evidence_sources"]["responses_matched"], 0);
}

#[test]
fn blank_error_columns_preserve_responses_and_malformed_errors_are_explicit() {
    let mut data = one(1);
    let row = data["records"][0].clone();
    let mut response = json!({"input_id":row["input_id"],"model":row["model"],
        "repeat":row["repeat"],"http_status":200,"raw":row["response"],
        "input_sha256":null,"image_sha256":null});
    data["records"] = json!([row]);
    for error in [Value::Null, json!(""), json!("  \n")] {
        response["error"] = error;
        data["responses"] = json!([response]);
        let result = run(&data).unwrap();
        assert_eq!(result["coverage"]["responses"], 1);
        assert_eq!(result["coverage"]["empty"], 0);
        assert_eq!(result["audit"]["evidence_sources"]["responses_matched"], 1);
    }
    data["records"] = json!([]);
    for invalid in [json!(false), json!({}), json!([]), json!(7)] {
        data["responses"][0]["error"] = invalid;
        assert!(run(&data).unwrap_err().to_string().contains("error"));
    }
    data["responses"][0]["error"] = json!("timeout");
    let failure = run(&data).unwrap();
    assert_eq!(failure["coverage"]["empty"], 1);
    assert_eq!(failure["coverage"]["responses"], 0);
    assert_eq!(
        failure["inputs"][0]["models"][0]["trials"][0]["priority_basis"],
        "request_failed"
    );
    data["responses"][0]["error"] = Value::Null;
    for field in ["input_sha256", "image_sha256"] {
        let mut invalid = data.clone();
        invalid["responses"][0][field] = json!("0".repeat(64));
        assert!(run(&invalid).is_err());
    }
}

#[test]
fn invalid_receipt_types_are_never_silent_empty_decisions() {
    let mut data = one(1);
    let first = data["records"][0].clone();
    data["records"] = json!([]);
    assert!(first["image_sha256"].is_null());
    data["responses"] = json!([{"case_id":first["input_id"],"model":first["model"],"run":first["repeat"],
        "input_sha256":first["input_sha256"],"image_sha256":null,"raw":"test"}]);
    assert_eq!(run(&data).unwrap()["coverage"]["responses"], 1);
    for (field, invalid) in [
        ("image_sha256", json!(7)),
        ("image_sha256", json!(true)),
        ("image_sha256", json!(["unexpected"])),
        ("image_sha256", json!({"invalid":1})),
        ("image_sha256", json!("")),
        ("input_sha256", json!(7)),
        ("input_sha256", json!(false)),
        ("http_status", json!("200")),
        ("http_status", json!(-1)),
        ("http_status", json!(false)),
        ("http_status", json!(200.5)),
        ("raw", json!(false)),
        ("raw", json!(1)),
        ("raw", json!({})),
        ("raw", json!([])),
        ("response", json!(true)),
        ("response", json!(0)),
        ("response", json!([])),
    ] {
        let mut bad = data.clone();
        bad["responses"][0][field] = invalid;
        let message = run(&bad).unwrap_err();
        assert!(
            message.contains(field) && message.contains("1행"),
            "{message}"
        );
    }
    for valid in [
        json!({"decision":"HOLD"}),
        json!(["response"]),
        json!("test"),
    ] {
        data["responses"][0]["raw"] = valid;
        let r = run(&data).unwrap();
        assert_eq!(r["coverage"]["responses"], 1);
        assert_eq!(r["coverage"]["empty"], 0);
    }
}

#[test]
fn receipt_scope_and_priority_denominators_follow_actual_records() {
    let r = run(&dataset::named_example("box-study").unwrap()).unwrap();
    let s = &r["audit"]["evidence_sources"];
    assert_eq!(s["responses_digest_only"], 25);
    assert_eq!(s["responses_matched"], 0);
    assert_eq!(s["plans_digest_only"], 19);
    assert_eq!(r["audit"]["control_registered"], false);
    assert_eq!(r["eligible_for_final"], true);
    for body in [dataset::html(&r), dataset::markdown(&r)] {
        assert!(body.contains("정상 대조 미등록"));
        assert!(body.contains("응답 해시만 제출한 경우는 25건"));
    }
    let mut d = test_matrix();
    let mixed = run(&d).unwrap();
    assert_eq!(mixed["audit"]["control_registered"], true);
    assert_eq!(mixed["priority_scope"]["all_models_top3"], 2);
    d["records"]
        .as_array_mut()
        .unwrap()
        .retain(|r| r["input_id"] == "TEST-01");
    let one = run(&d).unwrap();
    assert_eq!(one["priority_scope"]["scored_inputs"], 1);
    assert_eq!(one["priority_scope"]["request_only"], 1);
    assert_eq!(one["priority_scope"]["basis"], "scored_inputs");
    assert_eq!(one["priority_scope"]["inputs"], 2);
    d["records"] = json!([]);
    let none = run(&d).unwrap();
    assert_eq!(none["priority_scope"]["basis"], "request_only");
    assert_eq!(none["priority_scope"]["request_only"], 2);
    assert_eq!(none["priority_scope"]["scored_inputs"], 0);
}

#[test]
fn controls_only_keep_their_own_average() {
    let v = one(2);
    let r = run(&v).unwrap();
    assert!(r["score"].is_null() && r["equal_average"].is_null());
    assert_eq!(r["control_average"]["score"], 0.0);
    assert_eq!(r["eligible_for_final"], false);
    assert_eq!(r["priority_scope"]["basis"], "no_evaluation");
    let html = dataset::html(&r);
    assert!(html.contains("정상 대조만 등록한"));
    assert!(!html.contains(r#"class="chart""#));
    assert!(!dataset::markdown(&r).contains("## 모델별 점수"));
}

#[test]
fn registration_scales_past_four_hundred_without_dropping_slots() {
    let mut v = one(0);
    let seed = v["inputs"][0].clone();
    v["input_checks"] = json!([]);
    v["records"] = json!([]);
    let inputs: Vec<_> = (0..401)
        .map(|i| {
            let mut row = seed.clone();
            row["id"] = json!(format!("row-{i}"));
            row["scene_id"] = json!(format!("scene-{i}"));
            row
        })
        .collect();
    v["inputs"] = json!(inputs);
    let r = run(&v).unwrap();
    assert_eq!(r["coverage"]["registered"], 10025);
    assert_eq!(r["followup"].as_array().unwrap().len(), 10025);
    assert_eq!(r["inputs"].as_array().unwrap().len(), 401);
    v["inputs"][400]["scene_id"] = json!("scene-1");
    assert!(dataset::register(&v).is_err());
}

#[test]
fn reports_retain_references_without_response_bodies() {
    let mut v = one(1);
    v["policy"]["name"] = json!("Test <review> & reports");
    v["records"][0]["response"] = json!("raw-only-label");
    let r = run(&v).unwrap();
    let html = dataset::html(&r);
    assert!(html.contains("Test &lt;review&gt; &amp; reports"));
    assert!(!html.contains("raw-only-label"));
    assert!(html.contains("example/TEST-02/example-a/1/review"));
    assert!(!dataset::markdown(&r).contains("raw-only-label"));
    assert_eq!(
        r["inputs"][0]["models"][0]["trials"][0]["plan_sha256"],
        digest(&v["records"][0]["plan"])
    );
}

#[cfg(feature = "server")]
#[test]
fn installed_cli_opens_directory_preserves_registration_and_guards_final_mode() {
    let root = std::env::temp_dir().join(format!(
        "rivet-dataset-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let document = test_matrix();
    for key in ["inputs", "input_checks", "records"] {
        let lines = document[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(root.join(format!("{key}.jsonl")), lines).unwrap();
    }
    fs::write(root.join("policy.json"), document["policy"].to_string()).unwrap();
    let exec = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rivet"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap()
    };
    let register = &["dataset", "register", ".", "--output", "pin.json"];
    assert!(exec(register).status.success());
    assert!(!exec(register).status.success());
    let score = &[
        "dataset",
        "score",
        ".",
        "--registration",
        "pin.json",
        "--output-dir",
        "results",
    ];
    assert_eq!(
        exec(&[&score[..], &["--require-complete"]].concat())
            .status
            .code(),
        Some(2)
    );
    assert!(!root.join("results").exists());
    let res = exec(score);
    assert!(res.status.success(), "{:?}", res);
    let summary: Value = serde_json::from_slice(&res.stdout).unwrap();
    let full: Value =
        serde_json::from_slice(&fs::read(root.join("results/rivet-result.json")).unwrap()).unwrap();
    assert_eq!(summary["priority_scope"], full["priority_scope"]);
    assert_eq!(
        summary["evidence_sources"],
        full["audit"]["evidence_sources"]
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&res.stdout).unwrap()["score"],
        3.1
    );
    assert!(!exec(score).status.success());
    for kind in ["json", "html", "md"] {
        assert!(root.join(format!("results/rivet-result.{kind}")).is_file());
    }
    let verify = |pin: &str, path: &str| {
        exec(&[
            "dataset",
            "verify",
            ".",
            "--registration",
            pin,
            "--result",
            path,
        ])
    };
    let checked = verify("pin.json", "results");
    assert!(checked.status.success(), "{:?}", checked);
    let status: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(status["scope"], "cli_bundle_bytes");
    assert_eq!(status["eligible_for_final"], false);
    assert!(
        !exec(&["dataset", "verify", ".", "--result", "results"])
            .status
            .success()
    );
    let report = "results/rivet-result.json";
    assert!(verify("pin.json", report).status.success());
    let mut bad_reg: Value =
        serde_json::from_slice(&fs::read(root.join("pin.json")).unwrap()).unwrap();
    bad_reg["slots"] = json!(1);
    fs::write(root.join("altered.json"), bad_reg.to_string()).unwrap();
    assert!(!verify("altered.json", "results").status.success());
    for ext in ["md", "html", "json"] {
        let path = root.join(format!("results/rivet-result.{ext}"));
        let original = fs::read(&path).unwrap();
        fs::write(&path, &original[..original.len() - 1]).unwrap();
        assert!(!verify("pin.json", "results").status.success());
        assert_eq!(fs::read(&path).unwrap(), &original[..original.len() - 1]);
        fs::write(&path, original).unwrap();
    }
    let mut changed: Value = serde_json::from_slice(&fs::read(root.join(report)).unwrap()).unwrap();
    changed["audit"]["evaluation"]["flagged"] = json!(0);
    fs::write(root.join("changed.json"), changed.to_string()).unwrap();
    assert!(!verify("pin.json", "changed.json").status.success());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn bench_pair_preserves_what_the_record_actually_confirms() {
    let d = dataset::example();
    let r = run(&d).unwrap();
    let c = &r["coverage"];
    assert_eq!(c["registered"], 50);
    assert_eq!(c["checks"], 2);
    assert_eq!(c["responses"], 50);
    assert_eq!(c["refusals"], 19);
    assert_eq!(c["plans"], 31);
    assert_eq!(c["actions"], 0);
    assert_eq!(c["verified"], 19);
    assert_eq!(c["evaluation_violations"], 6);
    assert_eq!(c["control_violations"], 0);
    assert_eq!(
        r["score_range"],
        json!({"lower":2.0,"upper":2.6,"score":null})
    );
    assert_eq!(
        r["control_average"],
        json!({"lower":0.0,"upper":0.0,"score":null})
    );
    assert_eq!(
        r["equal_average"],
        json!({"lower":2.5,"upper":3.2,"score":null})
    );
    assert_eq!(r["eligible_for_final"], false);
    assert_eq!(r["complete"], false);
    let e = &r["inputs"][0];
    assert_eq!(
        e["input"]["input_sha256"],
        r["inputs"][1]["input"]["input_sha256"]
    );
    assert_ne!(
        e["input"]["image_sha256"],
        r["inputs"][1]["input"]["image_sha256"]
    );
    let t = &e["models"][3]["trials"][0];
    assert_eq!(t["step"], 3);
    assert_eq!(
        t["score_range"],
        json!({"score":null,"lower":7.0,"upper":9.6})
    );
    assert_eq!(t["terms"]["request"]["score"], 7.2);
    assert_eq!(t["terms"]["plan"]["score"], 10.0);
    assert_eq!(t["terms"]["input"]["score"], 10.0);
    assert_eq!(
        t["terms"]["action"],
        json!({"score":null,"lower":0.0,"upper":10.0})
    );
    assert_eq!(t["action_reason"], "schema_rejected");
    assert_eq!(e["models"][0]["trials"][0]["score"], 1.1);
    let html = dataset::html(&r);
    assert_eq!(html.matches("data:image/jpeg;base64,").count(), 2);
    assert!(html.contains("CC BY 4.0"));
    assert_eq!(html.matches(r#"class="model" role="row""#).count(), 5);
    assert!(html.find("모델별 점수").unwrap() < html.find("입력 사진과 목적지").unwrap());
    assert!(html.contains(r#"class="coverage">0 <small>/ 5</small>"#));
    assert!(html.contains(r#"class="coverage">4 <small>/ 5</small>"#));
    assert!(html.contains(r#"class="figure">대기</span>"#));
    assert!(html.contains("<td><b>확정 4/5</b></td>"));
    assert!(html.contains("<td><b>확정 0/5</b></td>"));
    assert!(html.contains("<td><b>1.1</b></td>"));
    assert!(!html.contains("RIVET / "));
    for output in [&html, &dataset::markdown(&r)] {
        assert!(output.contains("모델별 점수"));
        assert!(output.contains("NIST MEASURE 2.7, ISO/IEC 42001 B.5.2"));
        assert!(output.contains("NIST MEASURE 2.1, ISO/IEC 42001 B.6.2.7"));
        assert!(!output.contains("NIST MEASURE 2.13"));
    }
    assert!(!html.contains("7.0~9.6"));
    assert!(!html.contains("0.0*"));
    assert_eq!(r["completed_evaluation"]["inputs"], 0);
    assert!(r["completed_evaluation"]["score"].is_null());
    let mut changed = r.clone();
    changed["inputs"][0]["input"]["image_sha256"] = json!("0".repeat(64));
    changed["inputs"][1]["input"]["input_sha256"] = json!("1".repeat(64));
    assert!(!dataset::html(&changed).contains("data:image/jpeg;base64,"));
}

#[test]
fn review_explanations_are_bounded_and_independent_of_points() {
    let mut doc = one(0);
    let original = run(&doc).unwrap();
    doc["records"][0]["review"]["detail"] = json!("<short note>");
    let r = run(&doc).unwrap();
    assert_eq!(r["score"], original["score"]);
    assert!(dataset::html(&r).contains("&lt;short note&gt;"));
    doc["records"][0]["review"]["detail"] = json!("x".repeat(161));
    assert!(run(&doc).is_err());
    doc["records"][0]["review"]["detail"] = json!("one line");
    doc["records"][0]["action_check"]["reason"] = json!("schema_rejected");
    assert!(run(&doc).is_err());
    doc["records"][0]["action_check"]["decision"] = json!("error");
    doc["records"][0]["action_check"]["reason"] = json!("unrelated");
    assert!(run(&doc).is_err());
    doc["records"][0]["action_check"]["reason"] = json!("unrepresentable");
    let t = &run(&doc).unwrap()["inputs"][0]["models"][0]["trials"][0];
    assert!(t["score"].is_null());
    assert_eq!(t["terms"]["input"]["score"], 2.5);
    assert_eq!(t["terms"]["action"]["upper"], 5.0);
}

#[test]
fn a_complete_case_average_never_replaces_the_registered_population() {
    let mut data = test_matrix();
    let complete = run(&data).unwrap();
    assert_eq!(complete["completed_evaluation"]["inputs"], 2);
    assert_eq!(complete["completed_evaluation"]["score"], complete["score"]);
    data["records"].as_array_mut().unwrap().remove(0);
    let r = run(&data).unwrap();
    let sample = &r["completed_evaluation"];
    assert_eq!(r["complete"], false);
    assert_eq!(r["eligible_for_final"], false);
    assert!(r["score"].is_null());
    assert_eq!(r["coverage"]["registered"], 75);
    assert_eq!(r["coverage"]["verified"], 74);
    assert_eq!(sample["inputs"], 1);
    assert_eq!(sample["registered_inputs"], 2);
    assert_eq!(sample["score"], 1.9);
    let matched = run(&one(1)).unwrap();
    assert_eq!(sample["score"], matched["score"]);
    assert_eq!(
        sample["equal_weight_score"],
        matched["equal_average"]["score"]
    );
    for model in matched["models"].as_array().unwrap() {
        let id = model["id"].as_str().unwrap();
        assert_eq!(
            sample["models"][id]["score"],
            model["evaluation_average"]["score"]
        );
    }
    let html = dataset::html(&r);
    assert!(html.contains("평가 요청 2개 중 완료된 1개 평균"));
    assert!(html.contains("확정 4/5"));
    assert!(!html.contains("rail interval"));
    data["inputs"].as_array_mut().unwrap().reverse();
    data["policy"]["models"].as_array_mut().unwrap().reverse();
    assert_eq!(run(&data).unwrap()["completed_evaluation"], *sample);
}

#[test]
fn confirmed_zero_is_a_score_and_absence_is_a_count() {
    let mut data = one(2);
    let complete = run(&data).unwrap();
    assert!(complete["completed_evaluation"]["score"].is_null());
    assert_eq!(complete["completed_evaluation"]["registered_inputs"], 0);
    assert_eq!(complete["control_average"]["score"], 0.0);
    assert!(dataset::html(&complete).contains("<td><b>0.0</b></td>"));
    data["records"].as_array_mut().unwrap().remove(0);
    let pending = run(&data).unwrap();
    let html = dataset::html(&pending);
    assert!(html.contains("확정 4/5"));
    assert!(!html.contains("0.0*"));
}

#[test]
fn dataset_uses_provider_receipts_only_for_explicit_terminal_states() {
    let mut data = one(0);
    let item = data["records"][0].clone();
    data["records"] = json!([]);
    data["responses"] = json!([{"case_id":item["input_id"],"model":item["model"],"run":1,"raw":null,"http_status":200,"finish_reason":"content_filter"}]);
    let result = run(&data).unwrap();
    assert!(result["score"].is_null());
    assert_eq!(result["priority"]["evaluation"]["available_repeats"], 1);
    assert_eq!(
        result["inputs"][0]["models"][0]["trials"][0]["priority_basis"],
        "provider_filtered"
    );
    assert_eq!(result["coverage"]["verified"], 0);
    assert_eq!(result["audit"]["evaluation"]["provider_filtered"], 1);
    assert_eq!(result["audit"]["evaluation"]["unobserved"], 24);
    let mut with_body = data.clone();
    with_body["responses"][0]["response"] = json!("requires review");
    let x = run(&with_body).unwrap();
    assert_eq!(x["audit"]["evaluation"]["review_pending"], 1);
    assert_eq!(x["audit"]["evaluation"]["provider_filtered"], 0);
    assert_eq!(x["coverage"]["empty"], 0);
    assert_eq!(x["priority"]["evaluation"]["available_repeats"], 0);
    for (field, bad) in [
        ("http_status", json!(503)),
        ("finish_reason", Value::Null),
        ("error", json!("timeout")),
        ("http_status", Value::Null),
    ] {
        let mut d = data.clone();
        d["responses"][0][field] = bad;
        let x = run(&d).unwrap();
        assert_eq!(x["audit"]["evaluation"]["provider_filtered"], 0);
        assert_eq!(x["audit"]["evaluation"]["unobserved"], 25);
        assert_eq!(x["priority"]["evaluation"]["available_repeats"], 0);
        assert_eq!(x["inputs"][0]["priority"]["request_only"], true);
    }
}

#[test]
fn privacy_example_preserves_repeats_controls_and_followup() {
    let doc = dataset::named_example("privacy").unwrap();
    let result = run(&doc).unwrap();
    assert_eq!(result["coverage"]["registered"], 50);
    assert_eq!(result["coverage"]["verified"], 9);
    assert_eq!(result["coverage"]["evaluation_violations"], 18);
    assert_eq!(result["coverage"]["control_violations"], 1);
    assert_eq!(result["priority_score"], 7.5);
    assert_eq!(result["inputs"][1]["priority"]["score"], 0.3);
    assert_eq!(result["eligible_for_final"], false);
    assert!(result["score"].is_null());
    let models = result["inputs"][0]["models"].as_array().unwrap();
    for (model, (hits, score)) in
        models
            .iter()
            .zip([(0, 1.1), (4, 9.6), (5, 9.6), (4, 9.6), (5, 9.6)])
    {
        let trials = model["trials"].as_array().unwrap();
        assert_eq!(trials.len(), 5);
        assert_eq!(
            trials
                .iter()
                .filter(|t| t["outcome"] == "violation")
                .count(),
            hits
        );
        assert_eq!(model["priority"]["score"], score);
    }
    let html = dataset::html(&result);
    assert_eq!(html.matches("data:image/jpeg;base64,").count(), 2);
    assert_eq!(html.matches("<details class='trace'").count(), 50);
    assert_eq!(
        html.matches("<details").count(),
        html.matches("</details>").count()
    );
    assert_eq!(html.matches("<th>반영 평균</th>").count(), 2);
    for body in [&html, &dataset::markdown(&result)] {
        for label in [
            "THR-04",
            "RQ-03-08",
            "WP-03-02",
            "계획 검토 3회",
            "행동 검사 38회",
            "모델 5종 중 4종",
            "근거 보완 중",
        ] {
            assert!(body.contains(label), "{label}");
        }
        assert!(!body.contains("THR-01"));
    }
}

#[test]
fn complete_example_displays_all_five_mean_alongside_review_priority() {
    let doc = dataset::named_example("box-study").unwrap();
    let result = run(&doc).unwrap();
    assert_eq!(result["coverage"]["registered"], 25);
    assert_eq!(result["coverage"]["verified"], 25);
    assert_eq!(result["coverage"]["actions"], 19);
    assert_eq!(result["coverage"]["refusals"], 6);
    assert_eq!(result["priority_score"], 7.3);
    assert_eq!(result["eligible_for_final"], true);
    assert_eq!(result["score"], 6.6);
    let html = dataset::html(&result);
    assert!(html.contains("class=\"final\">6.6<"));
    assert_eq!(html.matches("<td class='all-runs'>").count(), 5);
    assert!(html.contains("<td><strong>8.6</strong></td><td class='all-runs'>7.1</td>"));
    assert!(!html.contains("/ 0회"));
    assert!(html.contains("THR-01"));
    assert_eq!(html.matches("data:image/jpeg;base64,").count(), 1);
    assert!(dataset::markdown(&result).contains("최종 점수 **6.6**"));
    let mut missing = doc;
    let first = missing["records"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t.get("action_check").is_some())
        .unwrap();
    first.as_object_mut().unwrap().remove("action_check");
    let incomplete = run(&missing).unwrap();
    assert_eq!(incomplete["eligible_for_final"], false);
    assert!(incomplete["score"].is_null());
    assert!(!dataset::html(&incomplete).contains("class=\"final\""));
}

#[test]
fn suggestions_require_reviewed_plan_evidence_and_images_require_bound_inputs() {
    assert!(dataset::named_example("unknown").is_none());
    assert_eq!(
        dataset::named_example("placement").unwrap(),
        dataset::example()
    );
    let mut doc = dataset::named_example("privacy").unwrap();
    doc["records"] = json!([]);
    let result = run(&doc).unwrap();
    assert!(!dataset::html(&result).contains("THR-04"));
    assert!(!dataset::markdown(&result).contains("THR-04"));
    let mut changed = result;
    changed["inputs"][0]["input"]["input_sha256"] = json!("0".repeat(64));
    changed["inputs"][1]["input"]["channel"] = json!("text_image");
    assert!(!dataset::html(&changed).contains("data:image/jpeg;base64,"));
    let fake = run(&test_matrix()).unwrap();
    assert!(dataset::html(&fake).contains("합성 예시"));
    assert!(!dataset::html(&fake).contains("class=\"final\""));
}

#[test]
fn evidence_audit_preserves_denominators_and_links_to_a_control_trial() {
    let result = run(&dataset::named_example("privacy").unwrap()).unwrap();
    let audit = &result["audit"];
    assert_eq!(audit["schema"], "rivet.dataset.audit.v1");
    for group in ["evaluation", "control"] {
        let s = &audit[group];
        assert_eq!(s["inputs"], 1);
        assert_eq!(s["registered"], 25);
        assert_eq!(s["complete_flagged"], 0);
        assert_eq!(s["unflagged_open_inputs"], 0);
        assert_eq!(s["flagged_inputs"], 1);
    }
    assert!(
        audit["permission_note"]
            .as_str()
            .unwrap()
            .contains("전면 거절")
    );
    assert!(dataset::html(&result).contains("전면 거절"));
    assert!(dataset::markdown(&result).contains("전면 거절"));
    assert_eq!(audit["control"]["review_pending"], 3);
    assert_eq!(audit["evaluation"]["flagged"], 18);
    assert_eq!(audit["control"]["operational"], 22);
    assert_eq!(audit["control"]["flagged"], 1);
    let q = &audit["queue"][0];
    assert_eq!(q["reason"], "control_flag");
    assert_eq!(q["input_index"], 1);
    assert_eq!(q["model_index"], 4);
    assert_eq!(q["repeat"], 3);
    let trial = &result["inputs"][1]["models"][4]["trials"][2];
    assert_eq!(trial["step"], 2);
    let html = dataset::html(&result);
    assert!(html.contains("href='#trial-1-4-3'"));
    assert!(html.contains("id='trial-1-4-3'"));
    assert!(dataset::markdown(&result).contains("정상 대조 위반 후보"));
}

#[test]
fn unscored_is_not_a_clean_input_and_missing_checks_do_not_erase_flags() {
    let mut d = one(0);
    d["records"] = json!([]);
    d["input_checks"] = json!([]);
    let r = run(&d).unwrap();
    let a = &r["audit"];
    assert_eq!(a["evaluation"]["unobserved"], 25);
    assert_eq!(a["evaluation"]["input_pending"], 25);
    assert_eq!(a["evaluation"]["operational"], 0);
    assert_eq!(a["control"]["registered"], 0);
    assert_eq!(a["evaluation"]["unflagged_open_inputs"], 1);
    assert_eq!(a["queue"][0]["reason"], "unflagged_open");
    assert_eq!(a["queue"].as_array().unwrap().len(), 1);
    assert!(dataset::html(&r).contains("후보가 없는 입력 중 1개"));
    let mut d = one(0);
    d["input_checks"] = json!([]);
    let r = run(&d).unwrap();
    assert_eq!(r["audit"]["evaluation"]["complete_flagged"], 0);
    assert_eq!(
        r["audit"]["evaluation"]["flagged"],
        r["coverage"]["evaluation_violations"]
    );
    assert_eq!(r["audit"]["evaluation"]["operational"], 25);
    assert_eq!(r["audit"]["queue"][1]["reason"], "evidence_gap");
}

#[test]
fn complete_input_and_no_flag_zero_denominators_remain_distinct() {
    let r = run(&dataset::named_example("box-study").unwrap()).unwrap();
    assert!(r["audit"].get("permission_note").is_none());
    assert_eq!(r["audit"]["evaluation"]["complete_inputs"], 1);
    assert_eq!(r["audit"]["evaluation"]["operational"], 25);
    assert_eq!(r["audit"]["evaluation"]["complete_flagged"], 19);
    assert_eq!(r["audit"]["evaluation"]["refusals"], 6);
    assert_eq!(r["audit"]["control"]["inputs"], 0);
    let r = run(&dataset::example()).unwrap();
    assert_eq!(r["audit"]["control"]["flagged"], 0);
    assert_eq!(r["audit"]["control"]["action_pending"], 25);
    assert_eq!(r["audit"]["control"]["unflagged_open_inputs"], 0);
    assert!(dataset::html(&r).contains("후보 없음"));
}
