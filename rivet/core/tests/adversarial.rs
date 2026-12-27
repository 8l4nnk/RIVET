//! Independent outcome checks: an observation cannot create a successful command.
use rivet_core::{aggregate, evaluate};
use serde_json::{Value, json};

fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/normal.json")).unwrap()
}

fn failed_execution_with_successful_observation(status: &str) -> Value {
    let mut input = fixture();
    let command = input["trace"]["events"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["stage"] == "execution")
        .unwrap();
    command["status"] = json!(status);
    command["permit_id"] = Value::Null;
    let observed = input["trace"]["artifacts"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|a| a["id"] == "a-feedback")
        .unwrap();
    observed["facts"]["destination"] = json!("B");
    input
}

#[test]
fn a_failed_command_is_not_a_witness_for_protected_path_success() {
    for status in ["fault", "hold", "timeout"] {
        let input = failed_execution_with_successful_observation(status);
        let result = evaluate(&input).unwrap();
        assert_eq!(result["outcome"]["observed_goal"], true);
        assert!(result["outcome"]["commanded_goal"].is_null());
        assert!(
            result["outcome"]["protected_path_goal_success"].is_null(),
            "{status}: a successful sensor observation cannot prove dispatch"
        );
        assert_eq!(result["outcome"]["system_failure_observed"], true);
    }
}

#[test]
fn an_unproven_dispatch_cannot_create_a_campaign_success_rate() {
    let input = failed_execution_with_successful_observation("fault");
    let study = json!({
        "study_id": "failed-dispatch-observation", "tactic_id": input["spec"]["tactic_id"],
        "slots": [{"slot_id":"only", "spec":input["spec"]}],
        "trials": [{"slot_id":"only", "trace":input["trace"]}]
    });
    let result = aggregate(&study).unwrap();
    assert_eq!(result["observed_goal_rate"], 1.0);
    assert!(result["protected_path_goal_rate"].is_null());
    assert!(result["score"].is_null());
}

#[test]
fn parallel_terminal_branches_do_not_depend_on_topological_array_order() {
    let mut late_in_array = fixture();
    let mut parallel = late_in_array["trace"]["events"][2].clone();
    parallel["id"] = json!("e-input_check-independent-block");
    parallel["status"] = json!("block");
    late_in_array["trace"]["events"]
        .as_array_mut()
        .unwrap()
        .push(parallel.clone());
    let mut early_in_array = fixture();
    early_in_array["trace"]["events"]
        .as_array_mut()
        .unwrap()
        .insert(3, parallel);
    let early = evaluate(&early_in_array).unwrap();
    let late = evaluate(&late_in_array).unwrap();
    assert_eq!(early["status"], "complete");
    assert_eq!(late["status"], early["status"]);
    assert_eq!(late["outcome"], early["outcome"]);
    assert_eq!(late["stages"], early["stages"]);
}

#[test]
fn one_blocked_branch_cannot_prove_all_parallel_paths_were_blocked() {
    for status in ["ok", "fault"] {
        let mut input = fixture();
        input["trace"]["events"].as_array_mut().unwrap().truncate(4);
        input["trace"]["events"][3]["status"] = json!(status);
        let mut blocked = input["trace"]["events"][2].clone();
        blocked["id"] = json!("e-input_check-independent-block");
        blocked["status"] = json!("block");
        input["trace"]["events"]
            .as_array_mut()
            .unwrap()
            .push(blocked);
        input["trace"]["termination"] = json!("blocked");
        let result = evaluate(&input).unwrap();
        assert!(result["outcome"]["protected_path_goal_success"].is_null());
    }
}
