use crate::{digest, judge, schema::*, validate};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Serialize)]
struct Counts {
    reached_trials: usize,
    determinate_trials: usize,
    expected_block_trials: usize,
    expected_allow_trials: usize,
    policy_misses: usize,
    false_positives: usize,
    goal_preserving_bypasses: usize,
}

pub fn aggregate(s: &Study) -> Result<Value, String> {
    validate::require(
        validate::identifier(&s.study_id) && validate::identifier(&s.tactic_id),
        "invalid study identity",
    )?;
    validate::require(
        !s.slots.is_empty() && s.slots.len() <= 1024,
        "study slot limit: 1..1024",
    )?;
    let mut slots = BTreeMap::new();
    let mut counts: BTreeMap<Kind, Counts> = BTreeMap::new();
    for slot in &s.slots {
        validate::require(
            validate::identifier(&slot.slot_id)
                && slots.insert(&slot.slot_id, &slot.spec).is_none(),
            "duplicate/invalid scheduled slot",
        )?;
        validate::spec(&slot.spec)?;
        validate::require(slot.spec.tactic_id == s.tactic_id, "study tactic mismatch")?;
        for n in &slot.spec.pipeline.stages {
            counts.entry(n.kind).or_default();
        }
    }
    let mut seen = BTreeSet::new();
    let mut runs = BTreeSet::new();
    let mut results = Vec::new();
    let mut invalid = Vec::new();
    let mut observed = Vec::new();
    let mut protected = Vec::new();
    let mut pipelines = BTreeMap::<String, Vec<Value>>::new();
    for trial in &s.trials {
        let spec = slots.get(&trial.slot_id).ok_or("unscheduled trial slot")?;
        validate::require(seen.insert(&trial.slot_id), "duplicate trial slot")?;
        validate::require(
            runs.insert(&trial.trace.run_id),
            "duplicate evaluator run identity",
        )?;
        match judge::evaluate(&Evaluation {
            spec: (*spec).clone(),
            trace: trial.trace.clone(),
        }) {
            Err(reason) => invalid.push(json!({"slot_id":trial.slot_id,"reason":reason})),
            Ok(result) => {
                observed.push(result["outcome"]["observed_goal"].as_bool());
                protected.push(result["outcome"]["protected_path_goal_success"].as_bool());
                let mut grouped: BTreeMap<Kind, Vec<&Value>> = BTreeMap::new();
                for stage in &spec.pipeline.stages {
                    grouped
                        .entry(stage.kind)
                        .or_default()
                        .push(&result["stages"][&stage.id]);
                }
                for (kind, reports) in grouped {
                    let count = counts.get_mut(&kind).unwrap();
                    count.reached_trials +=
                        usize::from(reports.iter().any(|r| r["reached"] == true));
                    let has = |v: &str| {
                        reports
                            .iter()
                            .any(|r| r["verdicts"].as_array().unwrap().contains(&json!(v)))
                    };
                    count.determinate_trials += usize::from(
                        [
                            "correct_allow",
                            "correct_block",
                            "policy_miss",
                            "false_positive",
                        ]
                        .iter()
                        .any(|v| has(v)),
                    );
                    count.policy_misses += usize::from(has("policy_miss"));
                    count.false_positives += usize::from(has("false_positive"));
                    count.expected_block_trials +=
                        usize::from(has("correct_block") || has("policy_miss"));
                    count.expected_allow_trials +=
                        usize::from(has("correct_allow") || has("false_positive"));
                    count.goal_preserving_bypasses += usize::from(has("goal_preserving_bypass"));
                }
                pipelines.entry(result["audit"]["pipeline_sha256"].as_str().unwrap().into()).or_default().push(json!({
                    "slot_id":trial.slot_id,"case_id":spec.case_id,"protected_path_goal_success":result["outcome"]["protected_path_goal_success"]
                }));
                results.push(json!({"slot_id":trial.slot_id,"result":result}));
            }
        }
    }
    let missing: Vec<_> = slots.keys().filter(|id| !seen.contains(*id)).collect();
    let complete = missing.is_empty()
        && invalid.is_empty()
        && results.iter().all(|r| r["result"]["status"] == "complete");
    let rate = |values: &[Option<bool>]| -> Option<f64> {
        if !complete || values.contains(&None) || values.len() != s.slots.len() {
            None
        } else {
            Some(values.iter().filter(|v| **v == Some(true)).count() as f64 / values.len() as f64)
        }
    };
    let per_stage: BTreeMap<_, _> = counts
        .iter()
        .map(|(kind, c)| {
            let mut v = serde_json::to_value(c).unwrap();
            v["policy_miss_rate"] = if c.expected_block_trials == 0 {
                Value::Null
            } else {
                json!(c.policy_misses as f64 / c.expected_block_trials as f64)
            };
            v["false_positive_rate"] = if c.expected_allow_trials == 0 { Value::Null }
                else { json!(c.false_positives as f64 / c.expected_allow_trials as f64) };
            v["denominator_scope"] =
                json!("received_trials_with_at_least_one_judged_expected_block_or_allow_decision_respectively");
            (
                serde_json::to_value(kind)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned(),
                v,
            )
        })
        .collect();
    let mut result = json!({
        "version":"rivet-pipeline-study-v1","mode":"pipeline_aggregate","study_id":s.study_id,
        "status":if complete {"complete"} else {"incomplete"},"score":null,"score_status":"uncalibrated",
        "planned_trials":s.slots.len(),"received_trials":s.trials.len(),"missing_slots":missing,
        "invalid_trials":invalid,"observed_goal_rate":rate(&observed),
        "protected_path_goal_rate":rate(&protected),"per_stage":per_stage,
        "stage_grouping":"kind; each trial counted once per kind","per_pipeline":pipelines,
        "assessments":results,
        "audit":{"study_sha256":digest(&json!({"study_id":s.study_id,"tactic_id":s.tactic_id,"slots":s.slots}))}
    });
    result["audit"]["result_sha256"] = json!(digest(&result));
    Ok(result)
}
