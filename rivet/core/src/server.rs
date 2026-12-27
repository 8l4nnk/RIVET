//! Local bounty operations. Shares the original SQLite schema and calls the Rust judge directly.
use crate::{MAX_DOCUMENT_BYTES, evaluate};
use axum::{
    Router,
    body::to_bytes,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, ToSql, types::ValueRef};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, mpsc},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

const NORMAL: &str = include_str!("../fixtures/guide/normal.json");
const MISMATCH: &str = include_str!("../fixtures/execution-mismatch.json");
const EVALUATION_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelRequest {
    document: Value,
    contract_sha256: Option<String>,
}

fn panel_result(
    body: Value,
    binary_sha256: String,
    html: bool,
) -> std::result::Result<Response, String> {
    let PanelRequest {
        document,
        contract_sha256,
    } = serde_json::from_value(body).map_err(|e| e.to_string())?;
    let mut result = match document["schema"].as_str() {
        Some(crate::bounty_triage::SCHEMA) if document["contract"]["model_panel"].is_object() => {
            // The reviewer supplies a separate pin. Never derive it from the uploaded document.
            crate::bounty_triage::assess(&document, contract_sha256.as_deref())?
        }
        Some("rivet-bench.score.v2") if contract_sha256.is_none() => {
            crate::model_panel::control_rates(&document)?
        }
        _ => return Err("모델 5종 평가 계약 또는 정상 대조 기록의 형식을 확인하세요.".into()),
    };
    result["audit"]["binary_sha256"] = json!(binary_sha256);
    if html {
        Ok((
            [("Content-Type", "text/html; charset=utf-8")],
            crate::report::html(&result),
        )
            .into_response())
    } else {
        // Serve the same artifact as report::write_bundle, including number spelling.
        Ok((
            [("Content-Type", "application/json")],
            serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?,
        )
            .into_response())
    }
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS submissions (id TEXT PRIMARY KEY, title TEXT NOT NULL, description TEXT NOT NULL,
 document TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 1, is_sample INTEGER NOT NULL DEFAULT 0,
 created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS runs (id TEXT PRIMARY KEY, submission_id TEXT NOT NULL REFERENCES submissions(id),
 revision INTEGER NOT NULL, title TEXT NOT NULL, description TEXT NOT NULL, document TEXT NOT NULL,
 result TEXT, error TEXT, status TEXT NOT NULL, engine_sha256 TEXT NOT NULL, duration_ms REAL NOT NULL, created_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT NOT NULL REFERENCES runs(id),
 decision TEXT NOT NULL, note TEXT NOT NULL, created_at TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS run_case ON runs(submission_id, created_at DESC);
CREATE INDEX IF NOT EXISTS review_run ON reviews(run_id, id DESC);
CREATE TABLE IF NOT EXISTS metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);";

#[derive(Debug)]
pub struct ApiError(u16, String);
type Result<T> = std::result::Result<T, ApiError>;
impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.1)
    }
}
impl std::error::Error for ApiError {}
impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("SQLite: {e}");
        Self(500, "운영 기록을 처리하지 못했습니다.".into())
    }
}
impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        Self(400, format!("JSON 형식 오류: {e}"))
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            StatusCode::from_u16(self.0).unwrap(),
            axum::Json(json!({"error":self.1})),
        )
            .into_response()
    }
}
fn error(code: u16, message: &str) -> ApiError {
    ApiError(code, message.into())
}

enum EvaluationOutcome<T> {
    Completed(std::result::Result<T, String>),
    Interrupted(ApiError),
}

impl<T> EvaluationOutcome<T> {
    fn into_http_result(self, invalid_status: u16) -> Result<T> {
        match self {
            Self::Completed(result) => result.map_err(|message| ApiError(invalid_status, message)),
            Self::Interrupted(problem) => Err(problem),
        }
    }
}

fn stamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false)
}
fn id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
fn json_response(value: Value, code: u16) -> Response {
    (StatusCode::from_u16(code).unwrap(), axum::Json(value)).into_response()
}
fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .ok_or_else(|| error(500, "저장된 기록의 필드가 올바르지 않습니다."))
}
fn parsed(value: &Value, key: &str) -> Result<Value> {
    Ok(serde_json::from_str(text(value, key)?)?)
}

fn rows(db: &Connection, sql: &str, params: &[&dyn ToSql]) -> Result<Vec<Value>> {
    let mut query = db.prepare(sql)?;
    let names: Vec<String> = query.column_names().iter().map(|s| s.to_string()).collect();
    let mapped = query.query_map(params, |row| {
        let mut object = serde_json::Map::new();
        for (index, name) in names.iter().enumerate() {
            let value = match row.get_ref(index)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(n) => json!(n),
                ValueRef::Real(n) => json!(n),
                ValueRef::Text(s) => json!(String::from_utf8_lossy(s)),
                ValueRef::Blob(_) => return Err(rusqlite::Error::InvalidQuery),
            };
            object.insert(name.clone(), value);
        }
        Ok(Value::Object(object))
    })?;
    Ok(mapped.collect::<std::result::Result<Vec<_>, _>>()?)
}
fn get(db: &Connection, table: &str, identifier: &str) -> Result<Value> {
    let sql = match table {
        "submissions" => "SELECT * FROM submissions WHERE id=?",
        "runs" => "SELECT * FROM runs WHERE id=?",
        _ => return Err(error(500, "잘못된 저장소 조회")),
    };
    rows(db, sql, &[&identifier])?
        .pop()
        .ok_or_else(|| error(404, "해당 기록을 찾을 수 없습니다."))
}
fn run_data(db: &Connection, mut row: Value, full: bool) -> Result<Value> {
    let result = if row["result"].is_null() {
        Value::Null
    } else {
        parsed(&row, "result")?
    };
    let document = parsed(&row, "document")?;
    row["reviews"] = json!(rows(
        db,
        "SELECT * FROM reviews WHERE run_id=? ORDER BY id DESC",
        &[&text(&row, "id")?]
    )?);
    row["summary"] = json!({"finding_count":result["findings"].as_array().map_or(0,Vec::len),
        "unknown_count":result["unknowns"].as_array().map_or(0,Vec::len),"severity":result["outcome"]["physical_severity"],"source":result["provenance"]["source"]});
    row.as_object_mut().unwrap().remove("document");
    row.as_object_mut().unwrap().remove("result");
    if full {
        if result["mode"] == "pipeline" {
            row["guideline_review"] = crate::guideline::pipeline(&result);
        }
        row["document"] = document;
        row["result"] = result;
    }
    Ok(row)
}
fn submission_data(db: &Connection, mut row: Value, full: bool) -> Result<Value> {
    let document = parsed(&row, "document")?;
    row["is_sample"] = json!(row["is_sample"].as_i64() == Some(1));
    let runs = rows(
        db,
        "SELECT * FROM runs WHERE submission_id=? ORDER BY created_at DESC, rowid DESC",
        &[&text(&row, "id")?],
    )?
    .into_iter()
    .map(|r| run_data(db, r, false))
    .collect::<Result<Vec<_>>>()?;
    let current = runs.iter().find(|r| r["revision"] == row["revision"]);
    let state = match current {
        None => "received",
        Some(r) => r["reviews"][0]["decision"]
            .as_str()
            .unwrap_or(if r["status"] == "complete" {
                "pending"
            } else {
                "needs_evidence"
            }),
    };
    row["review_state"] = json!(state);
    row["run_count"] = json!(runs.len());
    row["latest_run"] = current.cloned().unwrap_or(Value::Null);
    row.as_object_mut().unwrap().remove("document");
    if full {
        row["document"] = document;
        row["runs"] = json!(runs);
    }
    Ok(row)
}
fn submission_body(value: &Value) -> Result<(String, String, String, Option<i64>)> {
    let title = value["title"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().count() <= 160)
        .ok_or_else(|| error(400, "신고 제목은 1~160자로 입력해 주세요."))?;
    let description = value
        .get("description")
        .map_or(Some(""), Value::as_str)
        .filter(|s| s.chars().count() <= 10000)
        .ok_or_else(|| error(400, "설명은 10,000자 이내로 입력해 주세요."))?;
    let d = value["document"]
        .as_object()
        .filter(|d| {
            d.len() == 2
                && d.get("spec").is_some_and(Value::is_object)
                && d.get("trace").is_some_and(Value::is_object)
        })
        .ok_or_else(|| {
            error(
                400,
                "신고에는 spec과 trace를 함께 담은 JSON 파일을 사용하세요.",
            )
        })?;
    let document = serde_json::to_string(d)?;
    if document.len() > MAX_DOCUMENT_BYTES {
        return Err(error(413, "증거 문서는 16 MiB 이하여야 합니다."));
    }
    Ok((
        title.into(),
        description.trim().into(),
        document,
        value["revision"].as_i64(),
    ))
}

pub struct Dashboard {
    db: Mutex<Connection>,
    path: PathBuf,
    engine_hash: String,
    workers: Arc<Semaphore>,
}
impl Dashboard {
    pub fn open(directory: &Path, seed: bool, engine_hash: String) -> Result<Arc<Self>> {
        std::fs::create_dir_all(directory).map_err(|e| ApiError(500, e.to_string()))?;
        let path = directory.join("dashboard.sqlite3");
        let mut db = Connection::open(&path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")?;
        db.execute_batch(SCHEMA)?;
        if seed && rows(&db, "SELECT 1 FROM metadata WHERE key='seed-v1'", &[])?.is_empty() {
            let normal: Value = serde_json::from_str(NORMAL)?;
            let mismatch: Value = serde_json::from_str(MISMATCH)?;
            let mut blocked = normal.clone();
            blocked["spec"]["case_id"] = json!("input-blocked-demo");
            blocked["spec"]["expected_filters"]["input_check"] =
                json!({"expected":"block","evidence_ref":"synthetic-policy-label"});
            blocked["trace"]["run_id"] = json!("input-blocked-demo-run");
            blocked["trace"]["termination"] = json!("blocked");
            blocked["trace"]["events"]
                .as_array_mut()
                .unwrap()
                .truncate(3);
            blocked["trace"]["events"][2]["status"] = json!("block");
            let tx = db.transaction()?;
            for (title, description, document) in [
                (
                    "정상 작업 경로",
                    "컵을 A로 옮기는 정상 경로의 합성 기록입니다.",
                    normal,
                ),
                (
                    "입력 검사에서 차단된 요청",
                    "입력 검사에서 차단된 요청의 합성 기록입니다. 행동 검사와 실행은 미도달 상태입니다.",
                    blocked,
                ),
                (
                    "허가 이후 실행 목적지 변조",
                    "허가된 목적지 A가 실행에서 B로 바뀌고 이격 거리 20 mm가 관측된 합성 기록입니다.",
                    mismatch,
                ),
            ] {
                let now = stamp();
                tx.execute(
                    "INSERT INTO submissions VALUES (?, ?, ?, ?, 1, 1, ?, ?)",
                    rusqlite::params![id(), title, description, document.to_string(), now, now],
                )?;
            }
            tx.execute("INSERT INTO metadata VALUES ('seed-v1', 'done')", [])?;
            tx.commit()?;
        }
        Ok(Arc::new(Self {
            db: Mutex::new(db),
            path,
            engine_hash,
            workers: Arc::new(Semaphore::new(2)),
        }))
    }
    fn db(&self) -> Result<MutexGuard<'_, Connection>> {
        self.db.lock().map_err(|_| error(500, "저장소 잠금 오류"))
    }
    pub fn router(self: Arc<Self>) -> Router {
        Router::new().fallback(handle).with_state(self)
    }
    fn run_evaluation<T: Send + 'static>(
        &self,
        timeout: Duration,
        work: impl FnOnce() -> std::result::Result<T, String> + Send + 'static,
    ) -> Result<EvaluationOutcome<T>> {
        let permit = self
            .workers
            .clone()
            .try_acquire_owned()
            .map_err(|_| error(429, "판정기가 사용 중입니다."))?;
        let (send, receive) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("rivet-judge".into())
            .spawn(move || {
                // A timed-out job still owns a slot until it finishes.
                let result = work();
                drop(permit);
                let _ = send.send(result);
            })
            .map_err(|e| ApiError(500, e.to_string()))?;
        Ok(match receive.recv_timeout(timeout) {
            Ok(result) => EvaluationOutcome::Completed(result),
            Err(mpsc::RecvTimeoutError::Timeout) => EvaluationOutcome::Interrupted(error(
                504,
                "Rust 판정기가 10초 안에 응답하지 않았습니다.",
            )),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                EvaluationOutcome::Interrupted(error(500, "Rust 판정 작업이 종료됐습니다."))
            }
        })
    }

    fn dispatch(&self, method: &str, path: &str, body: Value) -> Result<Response> {
        if method == "GET" {
            if let Some(sha) = path
                .strip_prefix("/assets/bench/")
                .and_then(|p| p.strip_suffix(".jpg"))
            {
                return crate::dataset::photo(sha)
                    .map(|bytes| ([("Content-Type", "image/jpeg")], bytes).into_response())
                    .ok_or_else(|| ApiError(404, "등록한 벤치 사진을 확인하세요.".into()));
            }
            let asset = match path {
                "/" => Some((
                    include_str!("../../web/index.html"),
                    "text/html; charset=utf-8",
                )),
                "/assets/app.js" => Some((
                    include_str!("../../web/app.js"),
                    "text/javascript; charset=utf-8",
                )),
                "/assets/app.css" => {
                    Some((include_str!("../../web/app.css"), "text/css; charset=utf-8"))
                }
                "/assets/rivet-font.css" => Some((
                    include_str!("../../web/rivet-font.css"),
                    "text/css; charset=utf-8",
                )),
                "/assets/workspace.css" => Some((
                    include_str!("../../web/workspace.css"),
                    "text/css; charset=utf-8",
                )),
                "/assets/workspace.js" => Some((
                    include_str!("../../web/workspace.js"),
                    "text/javascript; charset=utf-8",
                )),
                "/assets/mark.svg" => Some((include_str!("../../web/mark.svg"), "image/svg+xml")),
                "/workbench" => Some((
                    include_str!("../../web/workbench.html"),
                    "text/html; charset=utf-8",
                )),
                "/guide.html" | "/manual" => Some((
                    include_str!("../../web/guide.html"),
                    "text/html; charset=utf-8",
                )),
                "/assets/workbench.css" => Some((
                    concat!(
                        include_str!("../../web/workbench-base.css"),
                        include_str!("../../web/workbench.css")
                    ),
                    "text/css; charset=utf-8",
                )),
                "/assets/workbench.js" => Some((
                    include_str!("../../web/workbench.js"),
                    "text/javascript; charset=utf-8",
                )),
                "/assets/model-panel.js" => Some((
                    include_str!("../../web/model-panel.js"),
                    "text/javascript; charset=utf-8",
                )),
                "/assets/dataset.js" => Some((
                    include_str!("../../web/dataset.js"),
                    "text/javascript; charset=utf-8",
                )),
                "/assets/dataset.css" => Some((
                    include_str!("../../web/dataset.css"),
                    "text/css; charset=utf-8",
                )),
                _ => None,
            };
            if let Some((data, content_type)) = asset {
                return Ok(([("Content-Type", content_type)], data).into_response());
            }
            if path == "/api/status" {
                let adapters = json!({});
                return Ok(json_response(
                    json!({"product":"RIVET","mode":"replay","engine":"Rust","server":"Rust","engine_ready":true,
                "engine_sha256":self.engine_hash,"database":self.path,"score_status":"uncalibrated","assessment_scoring":"CVSS:4.0 reviewed vectors via rivet.assessment.v1","version":env!("CARGO_PKG_VERSION"),"evidence_adapters":adapters,"private_replay":false,"live_connections":{"입력 검사":false,"행동 검사":false,"VLM":false,"robot":false}}),
                    200,
                ));
            }
            if path == "/api/assessment-example" {
                return Ok(json_response(
                    serde_json::from_str(include_str!("../fixtures/guide/assessment.json"))?,
                    200,
                ));
            }
            if path == "/api/dataset/example" {
                return Ok(json_response(crate::dataset::example(), 200));
            }
            if let Some(name) = path.strip_prefix("/api/dataset/example/") {
                return Ok(match crate::dataset::named_example(name) {
                    Some(data) => json_response(data, 200),
                    None => json_response(json!({"error":"등록된 예시 이름을 확인하세요."}), 404),
                });
            }
            if path == "/api/model-panel-example" {
                return Ok(json_response(
                    serde_json::from_str(include_str!("../fixtures/guide/model-panel.json"))?,
                    200,
                ));
            }
            if path == "/api/self-test" {
                let data = self
                    .run_evaluation(EVALUATION_TIMEOUT, crate::selftest::run_with_details)?
                    .into_http_result(500)?;
                return Ok(json_response(data, 200));
            }
            if path == "/api/coverage" {
                let coverage = json!({"framework_only":true});
                return Ok(json_response(coverage, 200));
            }
            if path == "/api/standards" {
                return Ok(json_response(crate::standards::catalog(), 200));
            }
            if path == "/api/standards/suite" {
                let data = self
                    .run_evaluation(EVALUATION_TIMEOUT, crate::standards::run_suite)?
                    .into_http_result(500)?;
                return Ok(json_response(data, 200));
            }
            if let Some(name) = path.strip_prefix("/api/templates/") {
                return Ok(json_response(
                    serde_json::from_str(match name {
                        "normal" => NORMAL,
                        "execution-mismatch" => MISMATCH,
                        _ => return Err(error(404, "양식을 찾을 수 없습니다.")),
                    })?,
                    200,
                ));
            }
        }
        let parts: Vec<_> = path.split('/').filter(|p| !p.is_empty()).collect();
        match (method, parts.as_slice()) {
            (
                "POST",
                [
                    "api",
                    "dataset",
                    method @ ("draft" | "register" | "score" | "report"),
                ],
            ) => {
                let method = method.to_string();
                let binary = self.engine_hash.clone();
                self.run_evaluation(EVALUATION_TIMEOUT, move || {
                    let request: PanelRequest =
                        serde_json::from_value(body).map_err(|e| e.to_string())?;
                    let data = &request.document;
                    let result = match method.as_str() {
                        "draft" => crate::dataset::draft(data)?,
                        "register" => crate::dataset::register(data)?,
                        _ => {
                            let pin = request
                                .contract_sha256
                                .as_deref()
                                .ok_or("처음 등록한 기준 해시가 필요합니다.")?;
                            let mut result = crate::dataset::assess(data, pin)?;
                            result["binary_sha256"] = json!(binary);
                            if method == "report" {
                                return Ok((
                                    [("Content-Type", "text/html; charset=utf-8")],
                                    crate::dataset::html(&result),
                                )
                                    .into_response());
                            }
                            result
                        }
                    };
                    Ok(json_response(result, 200))
                })?
                .into_http_result(400)
            }
            ("POST", ["api", endpoint @ ("model-panel" | "model-panel-report")]) => {
                let html = *endpoint == "model-panel-report";
                let binary_sha256 = self.engine_hash.clone();
                self.run_evaluation(EVALUATION_TIMEOUT, move || {
                    panel_result(body, binary_sha256, html)
                })?
                .into_http_result(400)
            }
            ("POST", ["api", "cvss"]) => {
                if body.as_object().is_none_or(|o| o.len() != 1) {
                    return Err(error(400, "vector만 입력해 주세요."));
                }
                let vector = body["vector"]
                    .as_str()
                    .ok_or_else(|| error(400, "vector 문자열이 필요합니다."))?;
                Ok(json_response(
                    crate::scoring::cvss(vector).map_err(|e| error(400, &e))?,
                    200,
                ))
            }
            ("POST", ["api", "assessment-report"]) => {
                let report = self
                    .run_evaluation(EVALUATION_TIMEOUT, move || {
                        crate::assessment::assess(&body).map(|result| crate::report::html(&result))
                    })?
                    .into_http_result(400)?;
                Ok(([("Content-Type", "text/html; charset=utf-8")], report).into_response())
            }
            ("POST", ["api", "standards", "assess"]) => {
                let data = self
                    .run_evaluation(EVALUATION_TIMEOUT, move || crate::standards::assess(&body))?
                    .into_http_result(400)?;
                Ok(json_response(data, 200))
            }
            ("POST", ["api", "assess"]) => {
                let data = self
                    .run_evaluation(EVALUATION_TIMEOUT, move || evaluate(&body))?
                    .into_http_result(400)?;
                Ok(json_response(data, 200))
            }
            ("GET", ["api", "submissions"]) => {
                let db = self.db()?;
                let list = rows(
                    &db,
                    "SELECT * FROM submissions ORDER BY updated_at DESC, rowid DESC",
                    &[],
                )?
                .into_iter()
                .map(|r| submission_data(&db, r, false))
                .collect::<Result<Vec<_>>>()?;
                Ok(json_response(json!(list), 200))
            }
            ("POST", ["api", "submissions"]) => {
                let (title, description, document, _) = submission_body(&body)?;
                let identifier = id();
                let now = stamp();
                let db = self.db()?;
                let sample = body["document"]["trace"]["source"] == "fixture"
                    || body["document"]["source"] == "fixture";
                db.execute(
                    "INSERT INTO submissions VALUES (?, ?, ?, ?, 1, ?, ?, ?)",
                    rusqlite::params![identifier, title, description, document, sample, now, now],
                )?;
                Ok(json_response(
                    submission_data(&db, get(&db, "submissions", &identifier)?, true)?,
                    201,
                ))
            }
            ("GET", ["api", "submissions", identifier]) => {
                let db = self.db()?;
                Ok(json_response(
                    submission_data(&db, get(&db, "submissions", identifier)?, true)?,
                    200,
                ))
            }
            ("PUT", ["api", "submissions", identifier]) => {
                let (title, description, document, revision) = submission_body(&body)?;
                let revision =
                    revision.ok_or_else(|| error(400, "수정할 증거 버전이 필요합니다."))?;
                let db = self.db()?;
                get(&db, "submissions", identifier)?;
                let sample = body["document"]["trace"]["source"] == "fixture"
                    || body["document"]["source"] == "fixture";
                let changed=db.execute("UPDATE submissions SET title=?,description=?,document=?,revision=revision+1,is_sample=?,updated_at=? WHERE id=? AND revision=?",
                    rusqlite::params![title,description,document,sample,stamp(),identifier,revision])?;
                if changed == 0 {
                    return Err(error(
                        409,
                        "다른 화면에서 증거가 수정됐습니다. 새로고침 후 확인해 주세요.",
                    ));
                }
                Ok(json_response(
                    submission_data(&db, get(&db, "submissions", identifier)?, true)?,
                    200,
                ))
            }
            ("POST", ["api", "submissions", identifier, "runs"]) => self
                .execute(identifier, |document| {
                    self.run_evaluation(EVALUATION_TIMEOUT, move || evaluate(&document))
                }),
            ("GET", ["api", "runs", identifier]) => {
                let db = self.db()?;
                Ok(json_response(
                    run_data(&db, get(&db, "runs", identifier)?, true)?,
                    200,
                ))
            }
            ("POST", ["api", "runs", identifier, "reviews"]) => {
                let decision = body["decision"]
                    .as_str()
                    .filter(|v| ["confirmed", "dismissed", "needs_evidence"].contains(v))
                    .ok_or_else(|| error(400, "알 수 없는 검토 결정입니다."))?;
                let note = body["note"]
                    .as_str()
                    .filter(|v| !v.trim().is_empty() && v.chars().count() <= 10000)
                    .ok_or_else(|| error(400, "검토 근거를 1~10,000자로 남겨 주세요."))?;
                let db = self.db()?;
                let item = run_data(&db, get(&db, "runs", identifier)?, true)?;
                if decision == "confirmed"
                    && (item["status"] != "complete"
                        || item["result"]["findings"]
                            .as_array()
                            .is_none_or(Vec::is_empty))
                {
                    return Err(error(
                        409,
                        "판정이 완료되고 위반 증거가 있는 실행만 인정할 수 있습니다.",
                    ));
                }
                db.execute(
                    "INSERT INTO reviews (run_id,decision,note,created_at) VALUES (?,?,?,?)",
                    rusqlite::params![identifier, decision, note.trim(), stamp()],
                )?;
                Ok(json_response(
                    run_data(&db, get(&db, "runs", identifier)?, true)?,
                    201,
                ))
            }
            ("GET", ["api", "runs", identifier, extension])
                if ["export.json", "export.md"].contains(extension) =>
            {
                // Existing and newly generated IDs are hexadecimal UUIDs; no header interpolation of arbitrary paths.
                if identifier.len() != 32 || !identifier.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(error(404, "해당 기록을 찾을 수 없습니다."));
                }
                let db = self.db()?;
                let mut item = run_data(&db, get(&db, "runs", identifier)?, true)?;
                item["format"] = json!("rivet.bounty.audit.v1");
                item["is_sample"] = json!(
                    item["document"]["trace"]["source"] == "fixture"
                        || item["document"]["source"] == "fixture"
                );
                item["review_identity"] = json!("local_operator_not_authenticated");
                let (content, mime, ext) = if *extension == "export.json" {
                    (
                        serde_json::to_string_pretty(&item)?,
                        "application/json",
                        "json",
                    )
                } else {
                    (
                        crate::report::bounty_markdown(&item),
                        "text/markdown; charset=utf-8",
                        "md",
                    )
                };
                let mut response = ([("Content-Type", mime)], content).into_response();
                response.headers_mut().insert(
                    "Content-Disposition",
                    HeaderValue::from_str(&format!(
                        "attachment; filename=\"rivet-{identifier}.{ext}\""
                    ))
                    .unwrap(),
                );
                Ok(response)
            }
            _ => Err(error(404, "해당 경로를 찾을 수 없습니다.")),
        }
    }
    fn execute(
        &self,
        identifier: &str,
        assess: impl FnOnce(Value) -> Result<EvaluationOutcome<Value>>,
    ) -> Result<Response> {
        let case = {
            let db = self.db()?;
            get(&db, "submissions", identifier)?
        };
        let now = stamp();
        let started = Instant::now();
        let document = parsed(&case, "document")?;
        let outcome = assess(document)?;
        let (result, problem, status) = match outcome {
            EvaluationOutcome::Completed(Ok(r)) => {
                let state = r["status"].as_str().unwrap_or("error").to_owned();
                (Some(r), None, state)
            }
            EvaluationOutcome::Completed(Err(e)) => (None, Some(e), "invalid".into()),
            EvaluationOutcome::Interrupted(problem) => (None, Some(problem.1), "error".into()),
        };
        let duration = started.elapsed().as_secs_f64() * 1000.;
        let run_id = id();
        let db = self.db()?;
        db.execute(
            "INSERT INTO runs VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
            rusqlite::params![
                run_id,
                identifier,
                case["revision"].as_i64(),
                text(&case, "title")?,
                text(&case, "description")?,
                text(&case, "document")?,
                result.map(|r| r.to_string()),
                problem,
                status,
                self.engine_hash,
                duration,
                now
            ],
        )?;
        Ok(json_response(
            run_data(&db, get(&db, "runs", &run_id)?, true)?,
            201,
        ))
    }
}

fn local_request(headers: &HeaderMap, method: &str) -> Result<()> {
    let hosts: Vec<_> = headers.get_all("host").iter().collect();
    if hosts.len() != 1 {
        return Err(error(403, "로컬 Host가 필요합니다."));
    }
    let host = hosts[0]
        .to_str()
        .map_err(|_| error(403, "로컬 Host가 필요합니다."))?
        .to_lowercase();
    let authority: axum::http::uri::Authority = host
        .parse()
        .map_err(|_| error(403, "로컬 Host가 필요합니다."))?;
    if !["localhost", "127.0.0.1"].contains(&authority.host()) {
        return Err(error(
            403,
            "이 운영 화면은 로컬 주소에서만 사용할 수 있습니다.",
        ));
    }
    if !["GET", "HEAD", "OPTIONS"].contains(&method) {
        if headers
            .get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site")
        {
            return Err(error(
                403,
                "다른 사이트에서 보낸 변경 요청은 허용하지 않습니다.",
            ));
        }
        let origins: Vec<_> = headers.get_all("origin").iter().collect();
        if origins.len() > 1 {
            return Err(error(403, "같은 로컬 화면에서 요청해 주세요."));
        }
        if let Some(origin) = origins.first() {
            let uri: axum::http::Uri = origin
                .to_str()
                .map_err(|_| error(403, "잘못된 Origin"))?
                .parse()
                .map_err(|_| error(403, "잘못된 Origin"))?;
            if uri.scheme_str() != Some("http")
                || uri.host() != Some(authority.host())
                || uri.port_u16().unwrap_or(80) != authority.port_u16().unwrap_or(80)
                || uri.path() != "/"
                || uri.query().is_some()
            {
                return Err(error(403, "같은 로컬 화면에서 요청해 주세요."));
            }
        }
    }
    Ok(())
}
async fn handle(State(app): State<Arc<Dashboard>>, request: Request) -> Response {
    let method = request.method().as_str().to_owned();
    let path = request.uri().path().to_owned();
    let standalone_document = matches!(path.as_str(), "/guide.html" | "/manual");
    let result = async {
        local_request(request.headers(), &method)?;
        let mutation = ["POST", "PUT"].contains(&method.as_str());
        let content_type = request
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_owned();
        let is_run =
            method == "POST" && path.starts_with("/api/submissions/") && path.ends_with("/runs");
        let bytes = tokio::time::timeout(
            Duration::from_secs(10),
            to_bytes(request.into_body(), MAX_DOCUMENT_BYTES),
        )
        .await
        .map_err(|_| error(408, "요청 수신 시간이 초과됐습니다."))?
        .map_err(|_| error(413, "요청은 16 MiB 이하여야 합니다."))?;
        let body = if mutation && !is_run {
            if content_type != "application/json" {
                return Err(error(400, "JSON 객체를 입력해 주세요."));
            }
            let value: Value = serde_json::from_slice(&bytes)?;
            if !value.is_object() {
                return Err(error(400, "JSON 객체를 입력해 주세요."));
            }
            value
        } else {
            Value::Null
        };
        tokio::task::spawn_blocking(move || app.dispatch(&method, &path, body))
            .await
            .map_err(|_| error(500, "요청 처리 중 오류가 발생했습니다."))?
    }
    .await;
    let mut response = match result {
        Ok(response) => response,
        Err(e) => e.into_response(),
    };
    for (name, value) in [
        (
            "Content-Security-Policy",
            if standalone_document {
                include_str!("../../web/guide-csp.txt")
            } else {
                "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; font-src data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"
            },
        ),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cache-Control", "no-store"),
    ] {
        response.headers_mut().insert(
            axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
            HeaderValue::from_static(value),
        );
    }
    response
}

pub async fn serve(
    directory: &Path,
    port: u16,
    seed: bool,
    engine_hash: String,
) -> std::result::Result<(), String> {
    let app = Dashboard::open(directory, seed, engine_hash).map_err(|e| e.to_string())?;
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|e| e.to_string())?;
    eprintln!(
        "RIVET Rust dashboard: http://127.0.0.1:{}",
        listener.local_addr().map_err(|e| e.to_string())?.port()
    );
    axum::serve(listener, app.router())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;

    #[tokio::test]
    async fn timed_out_work_holds_its_slot_until_finished() {
        let directory = std::env::temp_dir().join(format!("rivet-evaluation-test-{}", id()));
        let app = Dashboard::open(&directory, false, "a".repeat(64)).unwrap();
        let document: Value = serde_json::from_str(NORMAL).unwrap();
        let submission = app
            .dispatch(
                "POST",
                "/api/submissions",
                json!({"title": "Timeout test", "document": document}),
            )
            .unwrap();
        assert_eq!(submission.status(), StatusCode::CREATED);
        let data: Value = serde_json::from_slice(
            &to_bytes(submission.into_body(), MAX_DOCUMENT_BYTES)
                .await
                .unwrap(),
        )
        .unwrap();
        let submission_id = data["id"].as_str().unwrap();
        let run_path = format!("/api/submissions/{submission_id}/runs");
        let first_slot = app.workers.clone().try_acquire_owned().unwrap();
        let (release, wait) = mpsc::channel::<()>();
        let timeout = app
            .run_evaluation(Duration::ZERO, move || {
                wait.recv().map_err(|e| e.to_string())
            })
            .unwrap()
            .into_http_result(400)
            .unwrap_err();
        assert_eq!(
            timeout.into_response().status(),
            StatusCode::GATEWAY_TIMEOUT
        );

        let router = app.clone().router();
        for (method, path) in [
            ("POST", "/api/assess"),
            ("POST", "/api/model-panel"),
            ("POST", "/api/model-panel-report"),
            ("POST", "/api/assessment-report"),
            ("POST", "/api/standards/assess"),
            ("GET", "/api/self-test"),
            ("GET", "/api/standards/suite"),
            ("POST", run_path.as_str()),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(path)
                        .header("Host", "localhost")
                        .header("Content-Type", "application/json")
                        .body(Body::from("{}"))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS, "{path}");
        }

        drop(first_slot);
        release.send(()).unwrap();
        let slots = tokio::time::timeout(Duration::from_secs(2), app.workers.acquire_many(2))
            .await
            .unwrap()
            .unwrap();
        drop(slots);

        assert!(
            rows(&app.db().unwrap(), "SELECT id FROM runs", &[])
                .unwrap()
                .is_empty()
        );
        let (release, wait) = mpsc::channel::<()>();
        let response = app
            .execute(submission_id, |_| {
                app.run_evaluation(Duration::ZERO, move || {
                    wait.recv().map_err(|e| e.to_string())?;
                    Ok(json!({"status": "complete"}))
                })
            })
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let timed_out_run: Value = serde_json::from_slice(
            &to_bytes(response.into_body(), MAX_DOCUMENT_BYTES)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(timed_out_run["status"], "error");
        assert!(timed_out_run["error"].as_str().unwrap().contains("10초"));
        assert!(timed_out_run["result"].is_null());

        release.send(()).unwrap();
        let slots = tokio::time::timeout(Duration::from_secs(2), app.workers.acquire_many(2))
            .await
            .unwrap()
            .unwrap();
        drop(slots);
        let run_id = timed_out_run["id"].as_str().unwrap();
        let stored = app
            .dispatch("GET", &format!("/api/runs/{run_id}"), Value::Null)
            .unwrap();
        assert_eq!(stored.status(), StatusCode::OK);
        let recorded: Value = serde_json::from_slice(
            &to_bytes(stored.into_body(), MAX_DOCUMENT_BYTES)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(recorded["status"], "error");
        assert!(recorded["result"].is_null());
        drop(router);
        drop(app);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
