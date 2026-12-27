//! Optional provenance for missing bodies and explicit no-plan responses.
//! Only the operational queue uses terminal statuses. Strict scores stay intact.
use super::{Dossier, PANEL_REPEATS, PlanOutcome, hash};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Deserialize, Serialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
enum State {
    ModelRefused,
    ModelHeld,
    ProviderFiltered,
    EmptyResponse,
    RequestFailed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Event {
    input_id: String,
    configuration_id: String,
    repeat: u16,
    status: State,
    record_sha256: String,
}

pub(super) fn lookup(doc: &Dossier) -> BTreeMap<(&str, &str, u16), &'static str> {
    doc.collection_events
        .iter()
        .map(|e| {
            let tag = match e.status {
                State::ModelHeld => "model_held",
                State::ModelRefused => "model_refused",
                State::ProviderFiltered => "provider_filtered",
                State::EmptyResponse => "empty_response",
                State::RequestFailed => "request_failed",
            };
            (
                (e.input_id.as_str(), e.configuration_id.as_str(), e.repeat),
                tag,
            )
        })
        .collect()
}

/// Metadata is checked against the fully validated registry and evidence.
/// A missing body never becomes an observation, refusal, or numerical zero.
pub(super) fn annotate(document: &Dossier, panel: &mut Value) -> Result<(), String> {
    if document.collection_events.is_empty() {
        return Ok(());
    }
    let mut counts = BTreeMap::<State, usize>::new();
    let mut pending = BTreeMap::new();
    let mut hashes = BTreeSet::new();
    let mut observed = BTreeMap::new();
    for input in &document.input_checks {
        hashes.insert(input.check.evidence_sha256.as_str());
    }
    for obs in &document.observations {
        observed.insert(
            (
                obs.pair_id.as_str(),
                obs.configuration_id.as_str(),
                obs.repeat,
            ),
            obs,
        );
        for check in [obs.input_check.as_ref(), obs.action_check.as_ref()]
            .into_iter()
            .flatten()
        {
            hashes.insert(&check.evidence_sha256);
        }
        if let Some(plan) = &obs.plan {
            hashes.insert(&plan.review_sha256);
            hashes.insert(&plan.sha256);
        }
        if let Some(digest) = obs.response_sha256.as_deref() {
            hashes.insert(digest);
        }
    }
    for item in &document.collection_events {
        let key = (
            item.input_id.as_str(),
            item.configuration_id.as_str(),
            item.repeat,
        );
        if !(1..=PANEL_REPEATS).contains(&item.repeat)
            || !hash(&item.record_sha256)
            || !hashes.insert(&item.record_sha256)
            || pending
                .insert(
                    (
                        item.input_id.clone(),
                        item.configuration_id.clone(),
                        item.repeat,
                    ),
                    item,
                )
                .is_some()
        {
            return Err("invalid or duplicate collection event or receipt".into());
        }
        let receipt = observed.get(&key);
        let consistent = match item.status {
            State::ModelHeld | State::ModelRefused => receipt.is_some_and(|o| {
                o.response_sha256.is_some()
                    && o.action_check.is_none()
                    && o.plan
                        .as_ref()
                        .is_some_and(|p| p.outcome == PlanOutcome::Refused)
            }),
            State::EmptyResponse | State::ProviderFiltered | State::RequestFailed => {
                receipt.is_none()
            }
        };
        if !consistent {
            return Err("collection event conflicts with reviewed observation".into());
        }
        *counts.entry(item.status).or_default() += 1;
    }
    for input in panel["inputs"]
        .as_array_mut()
        .ok_or("collection events require a model panel")?
    {
        let id = input["input_id"]
            .as_str()
            .ok_or("missing input ID")?
            .to_owned();
        for model in input["models"].as_array_mut().ok_or("missing models")? {
            let config = model["configuration_id"]
                .as_str()
                .ok_or("missing configuration ID")?;
            let mut events = Vec::new();
            for repeat in 1..=PANEL_REPEATS {
                let Some(item) = pending.remove(&(id.clone(), config.to_owned(), repeat)) else {
                    continue;
                };
                events.push(json!({"repeat":repeat,"status":item.status,
                                  "record_sha256":item.record_sha256}));
            }
            if !events.is_empty() {
                model["collection_events"] = Value::Array(events);
            }
        }
    }
    if !pending.is_empty() {
        return Err("collection event outside registered inputs or models".into());
    }
    panel["collection_counts"] = json!(counts);
    Ok(())
}
