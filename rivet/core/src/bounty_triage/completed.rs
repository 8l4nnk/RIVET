//! Descriptive means for the same fully scored evaluation inputs across all
//! five models. Keep the registered population, its bounds and eligibility
//! unchanged even when the comparison sample is much smaller.
use super::{INPUT_OBSERVE_AXES, Range, WEIGHTS, accumulate, panel_score};
use crate::model_panel::MODEL_COUNT;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct CompletedEvaluations {
    inputs: usize,
    axes: [Range; 4],
    by_model: BTreeMap<String, [Range; 4]>,
}

impl CompletedEvaluations {
    pub(super) fn add(&mut self, weighted: [Range; 4], models: &[(&str, [Range; 4])]) {
        debug_assert_eq!(models.len(), MODEL_COUNT);
        self.inputs += 1;
        accumulate(&mut self.axes, weighted, 1.);
        for &(id, axes) in models {
            accumulate(self.by_model.entry(id.into()).or_default(), axes, 1.);
        }
    }

    pub(crate) fn summary(&self, registered: usize) -> Value {
        let mut result = json!({
            "registered_inputs":registered, "inputs":self.inputs,
            "score":null, "equal_weight_score":null, "models":{}, "axes":{}
        });
        if self.inputs == 0 {
            return result;
        }
        let average = |axes: [Range; 4]| axes.map(|a| a.scaled(1. / self.inputs as f64));
        let weighted = average(self.axes);
        let mut equal = [Range::default(); 4];
        for (id, axes) in &self.by_model {
            let model = average(*axes);
            accumulate(&mut equal, model, 1. / MODEL_COUNT as f64);
            result["models"][id] = json!({
                "score":panel_score(model, true)["score"],
                "plan_score":model[1].json()["score"]
            });
        }
        for ((key, value), weight) in INPUT_OBSERVE_AXES.into_iter().zip(weighted).zip(WEIGHTS) {
            result["axes"][key] = json!({"risk":value.json()["score"], "weight":weight,
                "contribution":value.scaled(weight).json()["score"]});
        }
        result["score"] = panel_score(weighted, true)["score"].take();
        result["equal_weight_score"] = panel_score(equal, true)["score"].take();
        result
    }
}
