//! Pure, deterministic judge of evaluator-owned pipeline specifications and traces.
//! No model calls, robot control, producer authentication, or calibrated risk score.
pub mod assessment;
pub mod bounty_triage;
mod cvss_reference;
pub mod dataset;
mod guideline;
mod judge;
pub mod model_panel;
pub mod report;
mod schema;
pub mod scoring;
pub mod selftest;
#[cfg(feature = "server")]
pub mod server;
pub mod standards;
mod study;
mod validate;
pub mod validation;
use serde_json::Value;
use sha2_const_stable::Sha256;

pub const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;

pub fn hash_bytes(bytes: &[u8]) -> String {
    Sha256::new()
        .update(bytes)
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn digest(value: &Value) -> String {
    // An embedding crate can enable serde_json's preserve_order feature.
    let mut canonical = value.clone();
    canonical.sort_all_objects();
    let bytes = serde_json::to_vec(&canonical).expect("JSON Value is serializable");
    Sha256::new()
        .update(&bytes)
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn bounded(input: &Value) -> Result<(), String> {
    validate::require(
        serde_json::to_vec(input).map_err(|e| e.to_string())?.len() <= MAX_DOCUMENT_BYTES,
        "document exceeds 16 MiB",
    )
}
/// Evaluate a pipeline trace, a registered assessment or a bounty evidence document.
/// Reviewed triage records require the operator's pin through [`bounty_triage::assess`].
///
/// The function does not call models or control robots. An `Ok` result means the
/// document was evaluated; inspect `status`, `findings` and `unknowns` for its
/// conclusions. It does not mean an action is safe or a submission is accepted.
pub fn evaluate(input: &Value) -> Result<Value, String> {
    bounded(input)?;
    if input["schema"] == "rivet.assessment.v1" {
        return assessment::assess(input);
    }
    if input["schema"] == bounty_triage::SCHEMA {
        return bounty_triage::assess(input, None);
    }
    let evaluation: schema::Evaluation =
        serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    judge::evaluate(&evaluation)
}
/// Aggregate a predeclared study's slots and submitted pipeline traces.
/// Missing or incomplete evidence keeps whole-study outcome rates unset.
pub fn aggregate(input: &Value) -> Result<Value, String> {
    bounded(input)?;
    let study: schema::Study = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    study::aggregate(&study)
}
