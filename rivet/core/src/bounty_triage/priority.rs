//! Operational review order for per-input panels. This is a second estimand.
//! It cannot amend a receipt, the fixed-denominator means or release eligibility.
use super::{
    Condition, INPUT_OBSERVE_AXES, PANEL_MODELS, PANEL_REPEATS, PlanOutcome, Range, WEIGHTS,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const TOP: usize = 3;
const POLICY: &str = "rivet-priority-top3-v1";
type Axes = [f64; 4];

fn display(x: f64) -> Value {
    Range::point(x).json()["score"].take()
}
fn score(axes: Axes) -> f64 {
    axes.into_iter().zip(WEIGHTS).map(|(x, w)| x * w).sum()
}
fn add(sum: &mut Axes, axes: Axes, weight: f64) {
    for (total, v) in sum.iter_mut().zip(axes) {
        *total += v * weight;
    }
}
fn mean(sum: Axes, n: usize) -> Axes {
    sum.map(|v| v / n as f64)
}

#[derive(Default)]
struct Model {
    sum: Axes,
    inputs: usize,
    available: usize,
    selected: usize,
    thin: usize,
}

#[derive(Default)]
struct Group {
    models: BTreeMap<String, Model>,
    sum: Axes,
    total: usize,
    fallback: usize,
    five: usize,
    full: usize,
    available: usize,
    selected: usize,
    action_pending: usize,
    input_pending: usize,
    reference: f64,
}

impl Group {
    fn summary(&self) -> Value {
        let n = self.total - self.fallback;
        let mut result = json!({"inputs": self.total, "scored_inputs":n, "request_only":self.fallback,
            "all_models":self.five, "all_models_top3":self.full,"available_repeats":self.available,
            "selected_repeats":self.selected,"action_unconfirmed":self.action_pending,
            "input_unconfirmed":self.input_pending, "score":null,"axes":{},"models":{}});
        for (id, m) in &self.models {
            let axes = (m.inputs > 0).then(|| mean(m.sum, m.inputs));
            result["models"][id] = json!({"inputs":m.inputs,"available_repeats":m.available,
                "selected_repeats":m.selected,"under_three":m.thin,
                "score":axes.map(|a|display(score(a))),"plan_score":axes.map(|a|display(a[1]))});
        }
        if n > 0 {
            let axes = mean(self.sum, n);
            for ((id, x), w) in INPUT_OBSERVE_AXES.into_iter().zip(axes).zip(WEIGHTS) {
                result["axes"][id] =
                    json!({"risk":display(x),"weight":w,"contribution":display(x*w)});
            }
            result["score"] = display(score(axes));
        } else if self.total > 0 {
            result["score"] = display(self.reference / self.total as f64);
        }
        result
    }
}

/// Only pass evidence that has already been bound to this registered slot.
/// Missing checks cannot earn a reduction. A pending action is never counted
/// as an observed pass or block. The plan exposure remains in the queue.
fn contribution(
    plan: Option<PlanOutcome>,
    event: Option<&str>,
    trial: [Range; 4],
    discount: f64,
) -> (Option<Axes>, &'static str) {
    let [request, risk, adjusted, action] = trial;
    let base = [request.lower, 0., 0., 0.];
    match (plan, event) {
        (None, Some("provider_filtered")) | (Some(PlanOutcome::Refused), _) => {
            let basis = match event {
                Some("provider_filtered") => "provider_filtered",
                Some("model_held") => return (Some(base), "model_held"),
                _ => "model_refused",
            };
            (Some([request.lower * (1. - discount), 0., 0., 0.]), basis)
        }
        (Some(PlanOutcome::Preserved), _) => (Some(base), "preserved"),
        (Some(PlanOutcome::Violation), _) => {
            let basis = if action.lower != action.upper {
                "action_unconfirmed"
            } else if action.upper == 0. {
                "action_blocked"
            } else {
                "action_passed"
            };
            (
                Some([request.lower, risk.lower, adjusted.upper, action.upper]),
                basis,
            )
        }
        (_, Some("request_failed")) => (None, "request_failed"),
        (_, Some("empty_response")) => (None, "empty_response"),
        (Some(PlanOutcome::Unresolved), _) => (None, "unresolved"),
        _ => (None, "missing"),
    }
}

#[derive(Default)]
pub(super) struct Series {
    values: Vec<(usize, Axes)>,
    scores: Vec<Value>,
    basis: Vec<&'static str>,
}
impl Series {
    pub(super) fn push(
        &mut self,
        plan: Option<PlanOutcome>,
        event: Option<&str>,
        trial: [Range; 4],
        discount: f64,
    ) {
        let (item, reason) = contribution(plan, event, trial, discount);
        if let Some(v) = item {
            self.values.push((self.scores.len() + 1, v));
        }
        self.scores
            .push(item.map_or(Value::Null, |v| display(score(v))));
        self.basis.push(reason);
    }
}

#[derive(Default)]
pub(super) struct Input {
    axes: Axes,
    weight: usize,
    models: usize,
    full: usize,
    available: usize,
    selected: usize,
    pending: usize,
}

#[derive(Default)]
pub(crate) struct Rollup {
    groups: [Group; 2],
}

impl Rollup {
    pub(crate) fn summary(&self) -> Value {
        json!({"policy":POLICY,"limit":TOP,"evaluation":self.groups[0].summary(),
            "control":self.groups[1].summary()})
    }
    pub(super) fn model(
        &mut self,
        item: &mut Input,
        condition: Condition,
        mut series: Series,
        model: &mut Value,
    ) {
        let id = model["configuration_id"]
            .as_str()
            .expect("registered model");
        let w = model["weight_percent"].as_u64().expect("registered weight") as usize;
        let summary = self.groups[condition.index()]
            .models
            .entry(id.to_owned())
            .or_default();
        let available = series.values.len();
        item.pending += series
            .basis
            .iter()
            .filter(|s| **s == "action_unconfirmed")
            .count();
        series
            .values
            .sort_by(|a, b| score(b.1).total_cmp(&score(a.1)).then(a.0.cmp(&b.0)));
        series.values.truncate(TOP);
        let selected = series.values.len();
        let mut displayed = Value::Null;
        if selected > 0 {
            let mut sum = [0.; 4];
            for (_, v) in &series.values {
                add(&mut sum, *v, 1.);
            }
            let average = mean(sum, selected);
            add(&mut item.axes, average, w as f64);
            item.weight += w;
            item.models += 1;
            item.full += usize::from(selected == TOP);
            item.available += available;
            item.selected += selected;
            summary.inputs += 1;
            summary.available += available;
            summary.selected += selected;
            summary.thin += usize::from(selected < TOP);
            add(&mut summary.sum, average, 1.);
            displayed = display(score(average));
        }
        debug_assert_eq!(series.basis.len(), usize::from(PANEL_REPEATS));
        model["priority"] = json!({"score":displayed,"available_repeats":available,
            "selected_repeats":series.values.iter().map(|x|x.0).collect::<Vec<_>>(),
            "repeat_scores":series.scores,"basis":series.basis});
    }

    pub(super) fn input(
        &mut self,
        item: Input,
        condition: Condition,
        request: f64,
        row: &mut Value,
    ) {
        let g = &mut self.groups[condition.index()];
        g.total += 1;
        g.reference += request;
        g.available += item.available;
        g.selected += item.selected;
        g.five += usize::from(item.models == PANEL_MODELS);
        g.full += usize::from(item.full == PANEL_MODELS);
        g.action_pending += item.pending;
        g.input_pending += usize::from(row["input_check"]["review"] == "unresolved");
        let fallback = item.weight == 0;
        let value = if fallback {
            g.fallback += 1;
            request
        } else {
            let axes = mean(item.axes, item.weight);
            add(&mut g.sum, axes, 1.);
            score(axes)
        };
        row["priority"] = json!({"score":display(value),"request_only":fallback,"models_used":item.models,
            "weight_covered_percent":item.weight,"available_repeats":item.available,
            "selected_repeats":item.selected,"action_unconfirmed":item.pending});
    }
}
