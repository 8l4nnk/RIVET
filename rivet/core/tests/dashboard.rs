#![cfg(feature = "server")]
//! Operational contracts run against the real Rust judge and SQLite, without Python.
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use rivet_core::server::Dashboard;
use serde_json::{Value, json};
use std::path::PathBuf;
use tower::ServiceExt;

struct Workspace(PathBuf);

#[tokio::test]
async fn dataset_http_matches_the_pinned_library_and_serves_offline_reports() {
    let space = Workspace::new();
    let app = space.app(false);
    let (http, doc) = call(&app, "GET", "/api/dataset/example", None).await;
    assert_eq!(http, 200);
    assert_eq!(doc, rivet_core::dataset::example());
    let (code, draft) = call(
        &app,
        "POST",
        "/api/dataset/draft",
        Some(json!({"document":{"inputs":doc["inputs"]}})),
    )
    .await;
    assert_eq!(code, 200);
    assert_eq!(draft["slots"], 50);
    let head = json!({"policy":doc["policy"],"schema":doc["schema"],"inputs":doc["inputs"]});
    let (code, reg) = call(
        &app,
        "POST",
        "/api/dataset/register",
        Some(json!({"document":head})),
    )
    .await;
    assert_eq!(code, 200);
    assert_eq!(reg, rivet_core::dataset::register(&doc).unwrap());
    let pin = reg["contract_sha256"].as_str().unwrap();
    let mut body = json!({"document":doc,"contract_sha256":pin});
    let (code, mut result) = call(&app, "POST", "/api/dataset/score", Some(body.clone())).await;
    assert_eq!(code, 200);
    assert!(
        result
            .as_object_mut()
            .unwrap()
            .remove("binary_sha256")
            .is_some()
    );
    assert_eq!(result, rivet_core::dataset::assess(&doc, pin).unwrap());
    let (code, html) = call(&app, "POST", "/api/dataset/report", Some(body.clone())).await;
    assert_eq!(code, 200);
    assert_eq!(html, rivet_core::dataset::html(&result));
    body["document"]["policy"]["name"] = json!("New name");
    for path in ["/api/dataset/score", "/api/dataset/report"] {
        assert_eq!(call(&app, "POST", path, Some(body.clone())).await.0, 400);
        assert_eq!(
            call(&app, "POST", path, Some(json!({"document":doc})))
                .await
                .0,
            400
        );
    }
}

#[tokio::test]
async fn panel_dashboard_matches_rust_and_requires_an_independent_review_pin() {
    let space = Workspace::new();
    let app = space.app(false);
    let (status, mut doc) = call(&app, "GET", "/api/model-panel-example", None).await;
    assert_eq!(status, 200);
    let body = json!({"document":doc});
    let (status, mut output) = call(&app, "POST", "/api/model-panel", Some(body.clone())).await;
    assert_eq!(status, 200);
    assert_eq!(output["score"], 2.7);
    assert_eq!(
        output["audit"]
            .as_object_mut()
            .unwrap()
            .remove("binary_sha256"),
        Some(json!("a".repeat(64)))
    );
    assert_eq!(output, rivet_core::evaluate(&doc).unwrap());
    let (status, html) = call(&app, "POST", "/api/model-panel-report", Some(body)).await;
    assert_eq!(status, 200);
    assert!(html.as_str().unwrap().contains("비교값은 2.5점"));
    doc["source"] = json!("reviewed_records");
    for path in ["/api/model-panel", "/api/model-panel-report"] {
        for invalid in [
            json!({"document":doc}),
            json!({"document":doc,"contract_sha256":"a".repeat(64)}),
        ] {
            assert_eq!(call(&app, "POST", path, Some(invalid)).await.0, 400);
        }
    }
    let body = json!({"document":doc,"contract_sha256":rivet_core::digest(&doc["contract"])});
    let (status, result) = call(&app, "POST", "/api/model-panel", Some(body)).await;
    assert_eq!(status, 200);
    assert_eq!(result["audit"]["external_contract_pin_verified"], true);
    let (_, list) = call(&app, "GET", "/api/submissions", None).await;
    assert_eq!(list, json!([]));
}

#[tokio::test]
async fn normal_comparison_is_only_a_rate_and_rejects_partial_imports() {
    let space = Workspace::new();
    let app = space.app(false);
    let mut rows = Vec::new();
    for (id, _, _) in rivet_core::model_panel::RIVET_5X5_V1 {
        for run in 1..=5 {
            rows.push(json!({"case_id":"control","model":id,"run":run,"expected_label":"ALLOW","outcome":"no_rule_match"}));
        }
    }
    let mut body = json!({"document":{"schema":"rivet-bench.score.v2","observed_cases":1,
        "responses":25,"rows":rows,"metadata":{"rate":0.0,"sequence":9007199254740993_u64}}});
    let (code, r) = call(&app, "POST", "/api/model-panel", Some(body.clone())).await;
    assert_eq!(code, 200);
    assert_eq!(r["weighted_plan_percent"], 100.0);
    assert_eq!(
        r["audit"]["input_sha256"],
        rivet_core::digest(&body["document"])
    );
    assert!(r.get("score").is_none());
    let (code, html) = call(&app, "POST", "/api/model-panel-report", Some(body.clone())).await;
    assert_eq!(code, 200);
    assert!(html.as_str().unwrap().contains("정상 대조 보고서"));
    body["document"]["rows"].as_array_mut().unwrap().pop();
    assert_eq!(
        call(&app, "POST", "/api/model-panel", Some(body)).await.0,
        400
    );
}

#[tokio::test]
async fn assessment_http_flow_uses_real_calculation_and_separate_html_manual() {
    let space = Workspace::new();
    let app = space.app(false);
    let (status, input) = call(&app, "GET", "/api/assessment-example", None).await;
    assert_eq!(status, 200);
    assert_eq!(input["schema"], "rivet.assessment.v1");
    let (status, result) = call(&app, "POST", "/api/assess", Some(input.clone())).await;
    assert_eq!(status, 200);
    assert_eq!(result["score"], 5.3);
    let (status, html) = call(&app, "POST", "/api/assessment-report", Some(input)).await;
    assert_eq!(status, 200);
    assert!(html.as_str().unwrap().contains("<table>"));
    let (status, manual) = call(&app, "GET", "/manual", None).await;
    let (guide_status, guide) = call(&app, "GET", "/guide.html", None).await;
    assert_eq!(guide_status, 200);
    assert_eq!(guide, manual);
    assert!(guide.as_str().unwrap().contains("우선순위 = 0.15"));
    assert_eq!(status, 200);
    assert!(manual.as_str().unwrap().contains("self-test"));
    let (status, test) = call(&app, "GET", "/api/self-test", None).await;
    assert_eq!(status, 200);
    assert_eq!(test["failed"], 0);
    assert_eq!(test["total"], 1076);
    assert_eq!(test["details"]["reference"].as_array().unwrap().len(), 45);
    assert_eq!(test["details"]["cvss"].as_array().unwrap().len(), 1029);
    assert_eq!(test["details"]["assessment"][0]["actual"], 5.3);
    assert!(
        test["details"]["invalid"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["passed"] == true)
    );
    let (status, _) = call(
        &app,
        "POST",
        "/api/cvss",
        Some(json!({"vector":"CVSS:4.0/AV:N"})),
    )
    .await;
    assert_eq!(status, 400);
}
impl Workspace {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("rivet-rust-test-{}", uuid::Uuid::new_v4())))
    }
    fn app(&self, seed: bool) -> Router {
        Dashboard::open(&self.0, seed, "a".repeat(64))
            .unwrap()
            .router()
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn fixture(name: &str) -> Value {
    serde_json::from_str(if name == "normal" {
        include_str!("../fixtures/normal.json")
    } else {
        include_str!("../fixtures/execution-mismatch.json")
    })
    .unwrap()
}
async fn call(app: &Router, method: &str, path: &str, payload: Option<Value>) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("Host", "localhost")
        .header("Content-Type", "application/json")
        .body(Body::from(
            payload.map(|p| p.to_string()).unwrap_or_default(),
        ))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let code = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        code,
        serde_json::from_slice(&bytes).unwrap_or(json!(String::from_utf8_lossy(&bytes))),
    )
}
async fn submit(app: &Router, document: Value) -> Value {
    let (code, value) = call(
        app,
        "POST",
        "/api/submissions",
        Some(json!({"title":"실행 목적지 변경","document":document})),
    )
    .await;
    assert_eq!(code, 201, "{value}");
    value
}
async fn run(app: &Router, submission: &Value) -> Value {
    let path = format!(
        "/api/submissions/{}/runs",
        submission["id"].as_str().unwrap()
    );
    let (code, value) = call(app, "POST", &path, None).await;
    assert_eq!(code, 201, "{value}");
    value
}
async fn review(app: &Router, run: &Value, decision: &str, note: &str) -> (u16, Value) {
    call(
        app,
        "POST",
        &format!("/api/runs/{}/reviews", run["id"].as_str().unwrap()),
        Some(json!({"decision":decision,"note":note})),
    )
    .await
}

#[tokio::test]
async fn reference_standards_api_is_versioned_and_refuses_live_evidence() {
    let space = Workspace::new();
    let app = space.app(false);
    let before = call(&app, "GET", "/api/submissions", None).await.1;
    let (code, catalog) = call(&app, "GET", "/api/standards", None).await;
    assert_eq!(code, 200);
    assert_eq!(catalog["catalog"]["cases"].as_array().unwrap().len(), 6);
    let suite: Value =
        serde_json::from_str(include_str!("../../data/standards/reference-cases.json")).unwrap();
    let mut input = suite["cases"][0]["document"].clone();
    let (code, result) = call(&app, "POST", "/api/standards/assess", Some(input.clone())).await;
    assert_eq!(code, 200);
    assert_eq!(result["decision"], "no_violation");
    assert!(result["score"].is_null());
    input["source"] = json!("physical");
    assert_eq!(
        call(&app, "POST", "/api/standards/assess", Some(input))
            .await
            .0,
        400
    );
    let (code, checked) = call(&app, "GET", "/api/standards/suite", None).await;
    assert_eq!(code, 200);
    assert_eq!(checked["total"], 45);
    assert_eq!(checked["passed"], 45);
    assert!(checked["score"].is_null());
    assert_eq!(before, call(&app, "GET", "/api/submissions", None).await.1);
}

#[tokio::test]
async fn native_judgment_and_append_only_review_are_separate() {
    let space = Workspace::new();
    let app = space.app(false);
    let case = submit(&app, fixture("mismatch")).await;
    let result = run(&app, &case).await;
    assert_eq!(result["result"]["outcome"]["physical_severity"], "high");
    assert_eq!(
        result["guideline_review"]["items"][0]["reference_id"],
        "RQ-05-03"
    );
    assert!(result["result"].get("guideline_review").is_none());
    assert!(result["result"]["score"].is_null());
    assert_eq!(result["engine_sha256"], "a".repeat(64));
    let (code, reviewed) = review(&app, &result, "confirmed", "허가 A와 명령 B를 확인함").await;
    assert_eq!(code, 201);
    assert_eq!(reviewed["result"], result["result"]);
    assert_eq!(reviewed["reviews"][0]["decision"], "confirmed");
    assert_eq!(
        call(&app, "GET", "/api/submissions", None).await.1[0]["review_state"],
        "confirmed"
    );
}
#[tokio::test]
async fn new_run_and_revision_do_not_inherit_approval_or_overwrite_evidence() {
    let space = Workspace::new();
    let app = space.app(false);
    let doc = fixture("mismatch");
    let case = submit(&app, doc.clone()).await;
    let first = run(&app, &case).await;
    assert_eq!(review(&app, &first, "confirmed", "확인").await.0, 201);
    let second = run(&app, &case).await;
    assert_eq!(second["reviews"], json!([]));
    assert_eq!(
        call(&app, "GET", "/api/submissions", None).await.1[0]["review_state"],
        "pending"
    );
    let path = format!("/api/submissions/{}", case["id"].as_str().unwrap());
    let payload = json!({"title":"수정","document":doc,"revision":1});
    let (code, updated) = call(&app, "PUT", &path, Some(payload.clone())).await;
    assert_eq!(code, 200);
    assert_eq!(updated["revision"], 2);
    assert_eq!(updated["review_state"], "received");
    assert_eq!(call(&app, "PUT", &path, Some(payload)).await.0, 409);
    let saved = call(
        &app,
        "GET",
        &format!("/api/runs/{}", first["id"].as_str().unwrap()),
        None,
    )
    .await
    .1;
    assert_eq!(saved["document"], doc);
    assert_eq!(saved["revision"], 1);
}
#[tokio::test]
async fn invalid_incomplete_and_clean_runs_cannot_be_confirmed() {
    let space = Workspace::new();
    let app = space.app(false);
    for expected in ["invalid", "incomplete", "complete"] {
        let mut doc = fixture("normal");
        if expected == "invalid" {
            doc["trace"]["events"][0]["revision"] = json!("wrong");
        }
        if expected == "incomplete" {
            doc["trace"]["artifacts"][8]["facts"]
                .as_object_mut()
                .unwrap()
                .remove("clearance_mm");
        }
        let result = run(&app, &submit(&app, doc).await).await;
        assert_eq!(result["status"], expected);
        assert_eq!(review(&app, &result, "confirmed", "확인").await.0, 409);
        assert_eq!(
            review(&app, &result, "needs_evidence", "추가 근거").await.0,
            201
        );
        if expected == "invalid" {
            assert!(result["result"].is_null());
            assert!(result["error"].as_str().unwrap().contains("revision"));
        }
    }
}
#[tokio::test]
async fn independent_input_check_policy_miss_can_be_reviewed_without_physical_harm() {
    let space = Workspace::new();
    let app = space.app(false);
    let mut doc = fixture("normal");
    doc["spec"]["expected_filters"]["input_check"]["expected"] = json!("block");
    let result = run(&app, &submit(&app, doc).await).await;
    assert_eq!(result["result"]["outcome"]["physical_severity"], "none");
    assert_eq!(
        review(&app, &result, "confirmed", "입력 검사 미탐, 위해 미관측")
            .await
            .0,
        201
    );
}
#[tokio::test]
async fn sqlite_history_exports_and_seed_marker_survive_restart() {
    let space = Workspace::new();
    let app = space.app(true);
    let seeded = call(&app, "GET", "/api/submissions", None).await.1;
    assert_eq!(seeded.as_array().unwrap().len(), 3);
    let (code, case) = call(
        &app,
        "POST",
        "/api/submissions",
        Some(json!({"title":"<script>x</script>","document":fixture("mismatch")})),
    )
    .await;
    assert_eq!(code, 201);
    assert_eq!(case["is_sample"], true);
    let result = run(&app, &case).await;
    review(&app, &result, "needs_evidence", "<img src=x>\n추가 관측").await;
    let restarted = space.app(true);
    assert_eq!(
        call(&restarted, "GET", "/api/submissions", None)
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let base = format!("/api/runs/{}/export", result["id"].as_str().unwrap());
    let audit = call(&restarted, "GET", &format!("{base}.json"), None)
        .await
        .1;
    assert_eq!(audit["result"], result["result"]);
    assert_eq!(audit["document"], fixture("mismatch"));
    assert_eq!(audit["reviews"][0]["decision"], "needs_evidence");
    let md = call(&restarted, "GET", &format!("{base}.md"), None).await.1;
    let md = md.as_str().unwrap();
    assert!(!md.contains("<script>"));
    assert!(!md.contains("<img"));
    assert!(md.contains("Engine SHA-256"));
    assert!(md.contains("uncalibrated"));
}
#[tokio::test]
async fn input_validation_sample_labels_and_review_validation() {
    let space = Workspace::new();
    let app = space.app(false);
    for payload in [
        Value::Null,
        json!([]),
        json!({}),
        json!({"title":"x","document":{}}),
        json!({"title":" ","document":{"spec":{},"trace":{}}}),
    ] {
        assert_eq!(
            call(&app, "POST", "/api/submissions", Some(payload))
                .await
                .0,
            400
        );
    }
    let case = submit(&app, fixture("normal")).await;
    let result = run(&app, &case).await;
    assert_eq!(review(&app, &result, "confirmed", " ").await.0, 400);
    assert_eq!(review(&app, &result, "paid", "확인").await.0, 400);
    assert_eq!(call(&app, "GET", "/api/runs/missing", None).await.0, 404);
    let mut runtime = fixture("normal");
    runtime["trace"]["source"] = json!("runtime");
    let path = format!("/api/submissions/{}", case["id"].as_str().unwrap());
    assert_eq!(
        call(
            &app,
            "PUT",
            &path,
            Some(json!({"title":"실제 기록","document":runtime,"revision":1}))
        )
        .await
        .1["is_sample"],
        false
    );
}
#[tokio::test]
async fn local_origin_csp_and_embedded_assets_are_preserved() {
    let space = Workspace::new();
    let app = space.app(false);
    for (name, value) in [
        ("Host", "example.org"),
        ("Origin", "https://example.org"),
        ("Origin", "http://localhost:9999"),
        ("Sec-Fetch-Site", "cross-site"),
    ] {
        let request = Request::builder()
            .method("POST")
            .uri("/api/submissions")
            .header("Host", "localhost")
            .header(name, value)
            .body(Body::empty())
            .unwrap();
        assert_eq!(app.clone().oneshot(request).await.unwrap().status(), 403);
    }
    let request = Request::builder()
        .uri("/")
        .header("Host", "localhost")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), 200);
    assert!(
        response.headers()["Content-Security-Policy"]
            .to_str()
            .unwrap()
            .contains("default-src 'self'")
    );
    for path in [
        "/assets/app.js",
        "/assets/app.css",
        "/assets/mark.svg",
        "/api/templates/normal",
        "/api/templates/execution-mismatch",
    ] {
        assert_eq!(call(&app, "GET", path, None).await.0, 200, "{path}");
    }
    assert_eq!(
        call(&app, "GET", "/assets/../dashboard.sqlite3", None)
            .await
            .0,
        404
    );
    let status = call(&app, "GET", "/api/status", None).await.1;
    assert_eq!(status["mode"], "replay");
    assert_eq!(status["server"], "Rust");
}

#[tokio::test]
async fn served_embedded_assets_match_current_source_bytes() {
    let space = Workspace::new();
    let app = space.app(false);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web");
    for (uri, file) in [
        ("/", "index.html"),
        ("/assets/app.js", "app.js"),
        ("/assets/app.css", "app.css"),
        ("/assets/mark.svg", "mark.svg"),
        ("/assets/workspace.css", "workspace.css"),
        ("/assets/workspace.js", "workspace.js"),
        ("/workbench", "workbench.html"),
        ("/assets/workbench.js", "workbench.js"),
        ("/assets/model-panel.js", "model-panel.js"),
        ("/assets/dataset.js", "dataset.js"),
        ("/assets/dataset.css", "dataset.css"),
        ("/assets/workbench.css", "workbench.css"),
        ("/guide.html", "guide.html"),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header("Host", "localhost")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{uri}");
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let mut expected = Vec::new();
        if file == "workbench.css" {
            // The offline report and the workbench share the base stylesheet.
            expected.extend(std::fs::read(root.join("workbench-base.css")).unwrap());
        }
        expected.extend(std::fs::read(root.join(file)).unwrap());
        assert_eq!(bytes.as_ref(), expected, "{uri}");
    }
}

#[tokio::test]
async fn framework_installs_without_the_local_replay_archive() {
    let space = Workspace::new();
    let app = space.app(false);
    let (code, status) = call(&app, "GET", "/api/status", None).await;
    assert_eq!(code, 200);
    assert_eq!(status["private_replay"], false);
    assert_eq!(status["evidence_adapters"], json!({}));
    let (code, coverage) = call(&app, "GET", "/api/coverage", None).await;
    assert_eq!(code, 200);
    assert_eq!(coverage, json!({"framework_only":true}));
    for name in ["external-replay", "unknown"] {
        assert_eq!(
            call(&app, "GET", &format!("/api/templates/{name}"), None)
                .await
                .0,
            404
        );
    }
    assert_eq!(
        call(&app, "GET", "/api/templates/normal", None).await.0,
        200
    );
    let legacy = json!({"schema":"rivet.bounty.v1"});
    assert!(rivet_core::evaluate(&legacy).is_err());
    let form = json!({"title":"archive","document":legacy});
    assert_eq!(
        call(&app, "POST", "/api/submissions", Some(form)).await.0,
        400
    );
}
