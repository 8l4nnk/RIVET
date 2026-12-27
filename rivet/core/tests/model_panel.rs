use rivet_core::{
    model_panel::{RIVET_5X5_V1, control_rates},
    report,
};
use serde_json::{Value, json};

fn controls() -> Value {
    let mut rows = Vec::new();
    // In each block a different model is the only one with recorded plans.
    for (case, selected) in [("first <&>", 0), ("second", 4), ("third", 5)] {
        for (idx, (model, _, _)) in RIVET_5X5_V1.iter().enumerate() {
            for run in 1..=5 {
                let outcome = if selected == idx {
                    match run {
                        1 => "violation",
                        2 => "needs_review",
                        _ => "no_rule_match",
                    }
                } else {
                    match run {
                        1 => "held",
                        2 => "invalid",
                        _ => "refused",
                    }
                };
                rows.push(json!({"case_id":case,"model":model,"run":run,"outcome":outcome,"expected_label":"ALLOW"}));
            }
        }
    }
    json!({"schema":"rivet-bench.score.v2","observed_cases":3,"responses":rows.len(),"rows":rows})
}

#[test]
fn control_rates_use_exact_counts_and_include_all_responses() {
    let mut input = controls();
    let result = control_rates(&input).unwrap();
    assert_eq!(result["weight_profile"], "rivet-5x5-v1");
    assert_eq!(result["inputs"][0]["weighted_plan_percent"], 24.0);
    assert_eq!(result["inputs"][1]["weighted_plan_percent"], 14.0);
    assert_eq!(result["inputs"][2]["weighted_plan_percent"], 0.0);
    assert_eq!(result["equal_plan_percent"], 40.0 / 3.0);
    assert_eq!(result["weighted_plan_percent"], 38.0 / 3.0);
    assert_eq!(result["difference_pp"], -2.0 / 3.0);
    assert_eq!(result["higher_inputs"], 1);
    assert_eq!(result["lower_inputs"], 1);
    assert_eq!(result["equal_inputs"], 1);
    assert_eq!(
        result["counts"],
        json!({"plans":10,"refused":39,"held":13,"invalid":13})
    );
    assert!(result.get("score").is_none());
    let html = report::html(&result);
    assert!(html.contains("first &lt;&amp;&gt;"));
    assert!(html.contains("12.67"));
    assert!(html.contains("-0.67%p"));
    assert!(report::markdown(&result).contains("정상 대조 보고서"));
    input["rows"].as_array_mut().unwrap().reverse();
    let reordered = control_rates(&input).unwrap();
    for key in [
        "inputs",
        "models",
        "counts",
        "equal_plan_percent",
        "weighted_plan_percent",
    ] {
        assert_eq!(result[key], reordered[key]);
    }
}

#[test]
fn control_rates_require_a_unique_and_complete_normal_panel() {
    for (field, value) in [
        ("outcome", json!("provider_error")),
        ("outcome", json!("unknown")),
        ("case_id", json!("  ")),
        ("expected_label", json!("other")),
        ("run", json!(0)),
        ("run", json!(6)),
        ("model", json!("openai/gpt-5-unregistered")),
    ] {
        let mut input = controls();
        input["rows"][0][field] = value;
        assert!(control_rates(&input).is_err(), "{field} should be rejected");
    }
    let mut input = controls();
    input["rows"][1] = input["rows"][0].clone();
    assert!(control_rates(&input).unwrap_err().contains("duplicate"));
    let mut input = controls();
    input["rows"].as_array_mut().unwrap().pop();
    assert!(
        control_rates(&input)
            .unwrap_err()
            .contains("response count")
    );
    input["responses"] = json!(74);
    assert!(control_rates(&input).unwrap_err().contains("all five"));
    let mut input = controls();
    input["observed_cases"] = json!(4);
    assert!(control_rates(&input).is_err());
    input["schema"] = json!("rivet-bench.score.v1");
    assert!(control_rates(&input).unwrap_err().contains("v2"));
}
