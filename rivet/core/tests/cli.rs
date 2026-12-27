#![cfg(feature = "server")]
use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn installable_cli_self_test_and_assessment_run_without_repository_cwd() {
    let output = Command::new(env!("CARGO_BIN_EXE_rivet"))
        .current_dir(std::env::temp_dir())
        .arg("self-test")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let r: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(r["total"], 1076);
    assert_eq!(r["failed"], 0);
    let out = invoke(
        "assess",
        include_bytes!("../fixtures/scoring/assessment.json"),
    );
    assert!(out.status.success());
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["score"], 5.3);
}

#[test]
fn documented_bounty_examples_run_from_an_installed_binary() {
    for (flag, score, slots) in [("--bounty", 7.3, 3), ("--model-panel", 2.7, 25)] {
        let example = Command::new(env!("CARGO_BIN_EXE_rivet"))
            .current_dir(std::env::temp_dir())
            .args(["example", flag])
            .output()
            .unwrap();
        assert!(example.status.success());
        let output = invoke("bounty-score", &example.stdout);
        assert!(output.status.success());
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["source"], "fixture");
        assert_eq!(result["score"], score);
        assert_eq!(result["coverage"]["registered_evaluation_slots"], slots);
        assert_eq!(result["coverage"]["registered_control_slots"], slots);
    }
}

fn invoke(command: &str, input: &[u8]) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rivet"))
        .arg(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Invalid input may close the reader early; writing is best-effort.
    let _ = child.stdin.take().unwrap().write_all(input);
    child.wait_with_output().unwrap()
}
#[test]
fn json_cli_runs_the_real_judge_and_prints_no_build_logs() {
    let out = invoke("evaluate", include_bytes!("../fixtures/normal.json"));
    assert!(out.status.success());
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["mode"], "pipeline");
    assert_eq!(r["status"], "complete");
    assert!(out.stderr.is_empty());
}
#[test]
fn cli_errors_are_machine_readable_and_never_fall_back_to_a_score() {
    for (command, data) in [
        ("evaluate", b"not json".as_slice()),
        ("unsupported", b"{}".as_slice()),
    ] {
        let out = invoke(command, data);
        assert_eq!(out.status.code(), Some(2));
        let r: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(r["status"], "invalid");
        assert!(r["score"].is_null());
    }
}
#[test]
fn cli_bounds_input_before_json_allocation() {
    let data = vec![b' '; rivet_core::MAX_DOCUMENT_BYTES + 1];
    let out = invoke("evaluate", &data);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8(out.stdout).unwrap().contains("16 MiB"));
}

#[test]
fn reference_cli_replays_fixed_cases_and_rejects_invalid_input() {
    let out = invoke("standard-suite", b"");
    assert!(out.status.success());
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["total"], 45);
    assert_eq!(result["passed"], 45);
    assert!(result["score"].is_null());
    let out = invoke("standard-assess", br#"{"source":"physical"}"#);
    assert_eq!(out.status.code(), Some(2));
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["status"], "invalid");
    assert!(result["score"].is_null());
}
