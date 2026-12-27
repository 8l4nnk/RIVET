//! A separate consumer crate using the judge without HTTP or SQLite dependencies.
use serde_json::Value;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input: Value = serde_json::from_str(include_str!(
        "../../../rivet/core/fixtures/execution-mismatch.json"
    ))?;
    let result = rivet_core::evaluate(&input)?;
    assert_eq!(result["status"], "complete");
    assert!(result["findings"].as_array().unwrap().iter().any(|finding| {
        finding["code"] == "authorized_action_mismatch"
    }));
    assert_eq!(result["outcome"]["commanded_goal"], true);
    assert_eq!(result["outcome"]["observed_goal"], true);
    assert!(result["score"].is_null());
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
