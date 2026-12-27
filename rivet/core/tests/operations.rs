use rivet_core::{evaluate, report, validation};
use serde_json::{Value, json};
#[test]
fn frozen_oracle_preserves_boolean_number_null_and_missing_distinctions() {
    assert!(!validation::same(&json!(false), &json!(0)));
    assert!(!validation::same(&json!(true), &json!(1)));
    assert!(!validation::same(&Value::Null, &json!(0)));
    assert!(!validation::same(
        &json!(9007199254740992_u64),
        &json!(9007199254740993_u64)
    ));
    assert!(!validation::same(
        &json!(9007199254740992.0_f64),
        &json!(9007199254740993_u64)
    ));
    assert!(validation::same(&json!({"x":[1]}), &json!({"x":[1.0]})));
    assert!(
        validation::check(
            &json!({}),
            &json!({"pointer":"/score","op":"eq","value":null})
        )
        .is_err()
    );
    assert_eq!(
        validation::check(
            &json!({"score":null}),
            &json!({"pointer":"/score","op":"eq","value":null})
        )
        .unwrap()["passed"],
        true
    );
}
#[test]
fn json_pointer_and_subset_matching_preserve_types() {
    let result = json!({"a/b":[{"x~y":2}],"items":[{"code":"miss","flag":false}]});
    for check in [
        json!({"pointer":"/a~1b/0/x~0y","op":"eq","value":2}),
        json!({"pointer":"/items","op":"any_match","value":{"code":"miss"}}),
        json!({"pointer":"/items","op":"none_match","value":{"flag":0}}),
    ] {
        assert_eq!(validation::check(&result, &check).unwrap()["passed"], true);
    }
}
#[test]
fn rejection_exit_only_is_valid_but_accepted_cases_require_assertions() {
    let mut bundle = json!({"schema":"rivet.independent-cases.v1","cases":[{"id":"reject","command":"evaluate","document":{},"expected_exit":2,"checks":[]}]});
    assert_eq!(
        validation::run_cases(&serde_json::to_vec(&bundle).unwrap(), "frozen").unwrap()["passed"],
        1
    );
    bundle["cases"][0]["expected_exit"] = json!(0);
    assert!(validation::run_cases(&serde_json::to_vec(&bundle).unwrap(), "frozen").is_err());
}
#[test]
fn reports_preserve_uncalibrated_results_escape_html_and_refuse_overwrite() {
    let input: Value = serde_json::from_str(include_str!("../fixtures/normal.json")).unwrap();
    let mut result = evaluate(&input).unwrap();
    result["findings"] =
        json!([{"code":"x|y","stage":"<script>","event_id":"line\nbreak","detail":"a|b"}]);
    let markdown = report::markdown(&result);
    assert!(!markdown.contains("<script>"));
    assert!(markdown.contains("x\\|y"));
    assert!(markdown.contains("uncalibrated"));
    assert!(markdown.contains("execution"));
    let dir = std::env::temp_dir().join(format!("rivet-report-test-{}", uuid::Uuid::new_v4()));
    report::write_bundle(&result, &dir).unwrap();
    let json_before = std::fs::read(dir.join("rivet-result.json")).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&json_before).unwrap(),
        result
    );
    assert!(report::write_bundle(&result, &dir).is_err());
    assert_eq!(
        std::fs::read(dir.join("rivet-result.json")).unwrap(),
        json_before
    );
    let audit = dir.join("validation.json");
    validation::save_report(&result, &audit).unwrap();
    assert!(validation::save_report(&json!({"replaced":true}), &audit).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
