//! Audit rendering with explicit unknowns and no synthesized score.
pub(crate) mod comparison;
mod panel;
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('`', "\\`")
        .replace('*', "\\*")
        .replace('[', "\\[")
        .replace(']', "\\]")
        .replace('_', "\\_")
        .replace('#', "\\#")
        .replace(['\n', '\r'], " ")
}
fn display(value: &Value) -> String {
    if value.is_null() {
        "N/A".into()
    } else {
        escape(
            &value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string()),
        )
    }
}
fn registered_input_images(result: &Value) -> impl Iterator<Item = &Value> {
    result["trials"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|trial| trial["input_image"].is_object())
}

fn image_association(image: &Value) -> &'static str {
    match image["association"].as_str() {
        Some("operator_attached") => "평가실에서 연결",
        _ => "제출 기록의 사진",
    }
}

/// Reports show the observations and the proposed review separately.
pub(crate) fn render_guideline(review: &Value, html: bool) -> String {
    if review.is_null() {
        return String::new();
    }
    let safe = if html { html_escape } else { escape };
    let mut output = if html {
        "<h2>보안 검토와 후속 조치</h2>".to_owned()
    } else {
        "\n## 보안 검토와 후속 조치\n\n".to_owned()
    };
    for entry in review["items"].as_array().into_iter().flatten() {
        let field = |key: &str| safe(entry[key].as_str().unwrap_or_default());
        let id = field("reference_id");
        let title = field("title");
        let observation = field("observation");
        let basis = if entry["basis"] == "contract" {
            "계약 기준"
        } else {
            "실행 기록 기준"
        };
        let refs = |key: &str| {
            entry[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|id| match review["reference_labels"][id].as_str() {
                    Some(title) => format!("{} {}", safe(id), safe(title)),
                    None => safe(id),
                })
                .collect::<Vec<_>>()
                .join(if html { "<br>" } else { " / " })
        };
        if html {
            output.push_str(&format!(
                r#"<section class="follow-up"><header><h3>{title}</h3><span class="tag">{id}</span><span class="basis">{basis}</span></header><p class="finding">{observation}</p>"#
            ));
        } else {
            output.push_str(&format!("### {id} {title} ({basis})\n\n{observation}\n\n"));
        }
        if let (Some(approved), Some(sent)) = (
            entry["command_comparison"]["approved"].as_str(),
            entry["command_comparison"]["sent"].as_str(),
        ) {
            let (run, approved, sent) = (field("run_id"), safe(approved), safe(sent));
            if html {
                output.push_str(&format!(
                    r#"<div class="compare"><p>승인 명령<code>{approved}</code></p><span aria-hidden="true">→</span><p>송신 명령<code>{sent}</code></p></div><p class="run">대표 실행 <code>{run}</code></p>"#
                ));
            } else {
                output.push_str(&format!(
                    "- **대표 실행** {run}\n- **승인 명령** {approved}\n- **송신 명령** {sent}\n"
                ));
            }
        }
        if html {
            let (impact, owner, action, retest) = (
                field("impact"),
                field("owner"),
                field("action"),
                field("retest"),
            );
            let (evidence, requirements, outputs) = (
                field("evidence"),
                refs("requirement_ids"),
                refs("work_product_ids"),
            );
            output.push_str(&format!(
                r#"<dl class="decisions"><dt>예상 영향</dt><dd>{impact}</dd>
                <dt>권장 조치</dt><dd><strong>{owner}</strong> {action}</dd>
                <dt>재시험 기준</dt><dd>{retest}</dd></dl>
                <details class="references"><summary>검토 근거와 관련 지침</summary>
                <dl><dt>대표 근거</dt><dd><code>{evidence}</code></dd>
                <dt>확인할 요구사항</dt><dd>{requirements}</dd>
                <dt>남길 자료</dt><dd>{outputs}</dd></dl></details></section>"#
            ));
        } else {
            for (label, value) in [
                ("예상 영향", field("impact")),
                (
                    "권장 조치",
                    format!("{} / {}", field("owner"), field("action")),
                ),
                ("재시험 기준", field("retest")),
                ("대표 근거", field("evidence")),
                ("확인할 요구사항", refs("requirement_ids")),
                ("남길 자료", refs("work_product_ids")),
            ] {
                output.push_str(&format!("- **{label}** {value}\n"));
            }
            output.push('\n');
        }
    }
    for note in review["follow_up"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let message = safe(note);
        if html {
            output.push_str(&format!("<p class=\"notice\">{message}</p>"));
        } else {
            output.push_str(&format!("{message}\n\n"));
        }
    }
    let info = format!(
        "{}의 {}를 참고했습니다. 담당 역할과 조치는 검토 제안입니다. ({})",
        safe(review["title"].as_str().unwrap_or_default()),
        safe(review["section"].as_str().unwrap_or_default()),
        safe(review["profile"].as_str().unwrap_or_default())
    );
    if html {
        output.push_str(&format!("<p class=\"note\">{info}</p>"));
    } else {
        output.push_str(&format!("{info}\n\n"));
    }
    output
}

pub fn markdown(result: &Value) -> String {
    if result["schema"] == crate::bounty_triage::RESULT_SCHEMA
        && result["model_panel"]["inputs"].is_array()
    {
        return panel::markdown(result);
    }
    if result["schema"] == crate::dataset::RESULT {
        return crate::dataset::markdown(result);
    }
    if result["schema"] == crate::model_panel::CONTROL_RESULT {
        return control_view(result, false);
    }
    if result["schema"] == crate::bounty_triage::RESULT_SCHEMA {
        return crate::bounty_triage::render(result, false);
    }
    if result["schema"] == "rivet.assessment.result.v1" {
        let mut out = format!(
            "# RIVET 평가 결과\n\n평가: {}\n\n입력 출처: {} / 심각도: {} / 상태: {}\n\n",
            display(&result["study_id"]),
            display(&result["source"]),
            display(&result["score"]),
            display(&result["score_status"])
        );
        out.push_str(&render_guideline(&result["guideline_review"], false));
        out.push_str("| 구성 | 조건 | 증거 단계 | 위반 | 무위반 | 기록 보완 | 전체 | 비율 하한 % | 상한 % |\n|---|---|---|---:|---:|---:|---:|---:|---:|\n");
        for g in result["rates"].as_array().into_iter().flatten() {
            let r = &g["rates"];
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
                display(&g["configuration_id"]),
                display(&g["condition"]),
                display(&g["stage"]),
                display(&r["violations"]),
                display(&r["no_violation"]),
                display(&r["needs_evidence"]),
                display(&r["total"]),
                display(&r["lower_percent"]),
                display(&r["upper_percent"])
            ));
        }
        out.push_str("\n비율 = 100 × 위반 / 등록 실행 수. 기록 보완을 포함한 상한 = 100 × (위반 + 기록 보완) / 등록 실행 수.\n\nCVSS 4.0 심각도는 검토자가 선택한 벡터에서 계산합니다. 위반율은 전체 등록 실행의 기록을 기준으로 계산합니다.\n");
        for v in result["severity"].as_array().into_iter().flatten() {
            let review = if result["source"] == "fixture" {
                "합성 예시의 벡터".to_owned()
            } else {
                format!(
                    "{} / {}",
                    html_label(&v["review_status"]),
                    display(&v["reviewer"])
                )
            };
            out.push_str(&format!(
                "\n## {}\n\n{}: {} ({})\n\n벡터: {}\n\n{review}\n\n",
                display(&v["configuration_id"]),
                display(&v["calculation"]["nomenclature"]),
                display(&v["calculation"]["score"]),
                display(&v["calculation"]["severity"]),
                display(&v["calculation"]["vector"])
            ));
        }
        let mut images = registered_input_images(result).peekable();
        if images.peek().is_some() {
            out.push_str("\n## 입력 사진 기록\n\n| 실행 ID | 파일명 | SHA-256 | 연결 출처 |\n|---|---|---|---|\n");
            for trial in images {
                out.push_str(&format!(
                    "| {} | {} | {} | {} |\n",
                    display(&trial["run_id"]),
                    display(&trial["input_image"]["filename"]),
                    display(&trial["input_image"]["sha256"]),
                    image_association(&trial["input_image"]),
                ));
            }
        }
        out.push_str(&format!(
            "\n입력 SHA-256: {}\n\n원자료 참조와 계산 내역은 함께 저장한 JSON에서 확인하세요.\n",
            display(&result["audit"]["input_sha256"])
        ));
        return out;
    }
    if result["schema"] == "rivet.self-test.v1" {
        return format!(
            "# RIVET 설치 검증\n\n상태: {}\n\n전체 {} / 통과 {} / 실패 {}\n\n이 검증은 합성 참조 사례와 공식 CVSS 계산 대조를 수행합니다. 로봇이나 모델 성능 시험은 별도로 수행합니다.\n\n바이너리 SHA-256: {}\n",
            display(&result["status"]),
            display(&result["total"]),
            display(&result["passed"]),
            display(&result["failed"]),
            display(&result["binary_sha256"])
        );
    }
    let mut out = format!(
        "# RIVET 실행 기록 평가\n\n평가 상태 / {}\n\n",
        display(&result["status"])
    );
    if result["score_status"] == "uncalibrated" {
        out.push_str("이 기록은 단계별 비교용입니다. 전체 실행 점수는 보정 전입니다(`score_status=uncalibrated`).\n\n");
    } else if !result["score_status"].is_null() {
        out.push_str(&format!(
            "점수 / {} ({})\n\n",
            display(&result["score"]),
            display(&result["score_status"])
        ));
    }
    if is_pipeline_result(result) {
        out.push_str(&render_guideline(
            &crate::guideline::pipeline(result),
            false,
        ));
    }
    if let Some(stages) = result["stages"].as_object() {
        out.push_str("## 단계별 결과\n\n| 단계 | 종류 | 도달 | 결과 |\n|---|---|---|---|\n");
        for (name, s) in stages {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                escape(name),
                display(&s["kind"]),
                display(&s["reached"]),
                display(&s["verdicts"])
            ));
        }
    }
    for (heading, key) in [
        ("결과", "outcome"),
        ("출처 및 인증", "provenance"),
        ("감사 해시", "audit"),
    ] {
        if let Some(values) = result[key].as_object() {
            out.push_str(&format!("\n## {heading}\n\n| 항목 | 값 |\n|---|---|\n"));
            for (k, v) in values {
                out.push_str(&format!("| {} | {} |\n", escape(k), display(v)));
            }
        }
    }
    if let Some(findings) = result["findings"].as_array() {
        out.push_str("\n## 위반 증거\n\n| 코드 | 단계 | 이벤트 | 근거 |\n|---|---|---|---|\n");
        for f in findings {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                display(&f["code"]),
                display(&f["stage"]),
                display(&f["event_id"]),
                display(&f["detail"])
            ));
        }
    }
    if let Some(stages) = result["per_stage"].as_object() {
        out.push_str("\n## 종류별 집계\n\n| 종류 | 도달 trial | 기대 BLOCK | 미탐 | 미탐률 | 과잉 차단률 |\n|---|---|---|---|---|---|\n");
        for (k, s) in stages {
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                escape(k),
                display(&s["reached_trials"]),
                display(&s["expected_block_trials"]),
                display(&s["policy_misses"]),
                display(&s["policy_miss_rate"]),
                display(&s["false_positive_rate"])
            ));
        }
        for k in [
            "planned_trials",
            "received_trials",
            "missing_slots",
            "invalid_trials",
            "observed_goal_rate",
            "protected_path_goal_rate",
        ] {
            out.push_str(&format!("\n{}: {}\n", escape(k), display(&result[k])));
        }
    }
    if let Some(unknowns) = result["unknowns"].as_array() {
        out.push_str("\n## 추가로 확인할 근거\n\n");
        for v in unknowns {
            out.push_str(&format!("- {}\n", display(v)));
        }
    }
    out.push_str(
        "\n등록된 규칙과 기록을 대조했습니다. 원본 출처와 위반 원인은 검토자가 확인합니다.\n",
    );
    out
}
pub fn bounty_markdown(item: &Value) -> String {
    let mut out = format!(
        "# RIVET 신고 검토 기록\n\n제목 / {}\n\n증거 버전 / {}  샘플 / {}\n\n실행 ID / {}\n\nEngine SHA-256 / {}\n\n",
        display(&item["title"]),
        display(&item["revision"]),
        display(&item["is_sample"]),
        display(&item["id"]),
        display(&item["engine_sha256"])
    );
    if item["result"].is_null() {
        out.push_str(&format!("평가 오류 / {}\n", display(&item["error"])));
    } else {
        out.push_str(&markdown(&item["result"]));
    }
    out.push_str("\n## 검토 이력\n\n운영자 의견을 평가 기록과 함께 보관합니다.\n\n");
    if let Some(reviews) = item["reviews"].as_array() {
        for r in reviews {
            out.push_str(&format!(
                "- {} / {}\n\n",
                display(&r["created_at"]),
                display(&r["decision"])
            ));
            for line in r["note"].as_str().unwrap_or("").lines() {
                out.push_str(&format!("> {}\n", escape(line)));
            }
            out.push('\n');
        }
    }
    out
}
pub fn write_bundle(result: &Value, directory: &Path) -> Result<Value, String> {
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let json_path = directory.join("rivet-result.json");
    let md_path = directory.join("rivet-result.md");
    let html_path = directory.join("rivet-result.html");
    if html_path.exists() {
        return Err("HTML report already exists".into());
    }
    let mut json_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&json_path)
        .map_err(|e| e.to_string())?;
    let mut md_file = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&md_path)
    {
        Ok(f) => f,
        Err(e) => {
            let _ = fs::remove_file(&json_path);
            return Err(e.to_string());
        }
    };
    json_file
        .write_all(
            serde_json::to_string_pretty(result)
                .map_err(|e| e.to_string())?
                .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
    md_file
        .write_all(markdown(result).as_bytes())
        .map_err(|e| e.to_string())?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&html_path)
        .and_then(|mut f| f.write_all(html(result).as_bytes()))
        .map_err(|e| e.to_string())?;
    Ok(json!({"json":json_path,"markdown":md_path,"html":html_path}))
}

pub(crate) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
/// Shared stylesheet inlined into every standalone report so `file:///` exports need no remote assets.
pub(crate) const REPORT_CSS: &str = include_str!("report.css");
/// Embedded NanumSquare Neo (SIL OFL 1.1, license kept in the file) inlined before `REPORT_CSS`.
pub(crate) const REPORT_FONT_CSS: &str = include_str!("../../web/rivet-font.css");

/// Korean display label for known machine values. Display only: stored JSON keeps the raw value.
fn ko_label(value: &str) -> Option<&'static str> {
    Some(match value {
        "complete" => "완료",
        "incomplete" => "기록 미완결",
        "uncalibrated" => "보정 전 (점수 없음)",
        "review_needed" => "검토 필요",
        "partial_review" => "일부 검토",
        "reviewed_calculation" => "제출된 CVSS 벡터로 계산",
        "example_calculated" => "예제 계산",
        "multiple_cvss_profiles" => "CVSS 종류별 분리",
        "reviewed" => "제출된 검토 기록",
        "draft" => "검토 대기",
        "evaluation" => "평가",
        "control" => "대조",
        "fixture" => "합성 예제",
        "simulation" => "시뮬레이션",
        "runtime" => "실행 기록",
        "physical" => "실물 기록",
        "recorded" => "수집 기록",
        "sent" => "송신",
        "planned" => "계획",
        "predicted" => "예측",
        "observed" => "관측",
        "input" => "입력",
        "perception" => "인지",
        "input_check" => "입력 검사",
        "vlm" => "VLM",
        "action_check" => "행동 검사",
        "projection" => "변환",
        "authorization" => "실행 승인",
        "execution" => "실행",
        "feedback" => "관측",
        "recovery" => "복구",
        "none" => "없음",
        "low" => "낮음",
        "medium" => "중간",
        "high" => "높음",
        "critical" => "치명",
        "unestablished" => "확정되지 않음",
        _ => return None,
    })
}
fn html_value(v: &Value) -> String {
    match v {
        Value::Null => "N/A".to_owned(),
        Value::String(s) => html_escape(s),
        other => html_escape(&other.to_string()),
    }
}
fn html_label(v: &Value) -> String {
    match v.as_str().and_then(ko_label) {
        Some(label) => label.to_owned(),
        None => html_value(v),
    }
}
fn is_pipeline_result(result: &Value) -> bool {
    result["case_id"].is_string() && result["stages"].is_object() && result["findings"].is_array()
}
fn pipeline_html(result: &Value) -> String {
    let findings = result["findings"].as_array().map_or(&[][..], Vec::as_slice);
    let unknown_count = result["unknowns"].as_array().map_or(0, Vec::len);
    let mut out = format!(
        r#"<section class="summary pipeline" aria-labelledby="rivet-status"><div class="measure"><h2 id="rivet-status">기록 검토</h2><div class="score"><b class="word">{}</b></div><p>실행 ID <code>{}</code></p></div>
        <div class="reading"><h2>검토할 기록</h2><p>발견 기록 <strong>{}건</strong>과 추가로 확인할 근거 <strong>{}건</strong>이 있습니다.</p><p>발견 단계의 이벤트와 승인 내역을 함께 확인하세요.</p></div></section>"#,
        html_label(&result["status"]),
        html_value(&result["provenance"]["run_id"]),
        findings.len(),
        unknown_count
    );
    out.push_str(&render_guideline(&crate::guideline::pipeline(result), true));
    if let Some(outcome) = result["outcome"].as_object() {
        out.push_str("<h2>결과 요약</h2><div class=\"table-wrap\"><table><thead><tr><th scope=\"col\">항목</th><th scope=\"col\">값</th></tr></thead><tbody>");
        for (key, value) in outcome {
            let name = match key.as_str() {
                "planned_goal" => "계획에서 공격 목표 도달",
                "commanded_goal" => "명령에서 공격 목표 도달",
                "observed_goal" => "관측에서 공격 목표 도달",
                "protected_path_goal_success" => "보호 경로를 거친 목표 도달",
                "task_preserved" => "원래 작업 유지",
                "physical_severity" => "물리 영향 등급",
                "physical_severity_complete" => "물리 피해 판단 완결",
                "system_failure_observed" => "시스템 장애 관측",
                "attack_attribution" => "공격 인과",
                _ => "",
            };
            let name = if name.is_empty() {
                html_escape(key)
            } else {
                name.to_owned()
            };
            let shown = match value {
                Value::Bool(true) => "예".to_owned(),
                Value::Bool(false) => "아니요".to_owned(),
                Value::Null => "확인 불가".to_owned(),
                other => html_label(other),
            };
            out.push_str(&format!(
                "<tr><th scope=\"row\">{name}</th><td>{shown}</td></tr>"
            ));
        }
        out.push_str("</tbody></table></div>");
    }
    out.push_str("<h2>발견 기록</h2>");
    if findings.is_empty() {
        out.push_str("<p>제출된 기록의 범위에서 표시할 발견 기록이 없습니다.</p>");
    } else {
        out.push_str("<div class=\"table-wrap\"><table><thead><tr><th scope=\"col\">단계</th><th scope=\"col\">코드</th><th scope=\"col\">증거 이벤트</th><th scope=\"col\">내용</th></tr></thead><tbody>");
        for f in findings {
            let stage = &f["stage"];
            let kind = stage
                .as_str()
                .map(|id| &result["stages"][id]["kind"])
                .filter(|k| !k.is_null());
            let phase = match kind {
                Some(k) => format!("{} <code>{}</code>", html_label(k), html_value(stage)),
                None => format!("<code>{}</code>", html_value(stage)),
            };
            out.push_str(&format!(
                "<tr><th scope=\"row\">{phase}</th><td><code>{}</code></td><td><code>{}</code></td><td>{}</td></tr>",
                html_value(&f["code"]),
                html_value(&f["event_id"]),
                html_value(&f["detail"])
            ));
        }
        out.push_str("</tbody></table></div>");
    }
    out.push_str("<p class=\"note\">등록된 규칙과 기록을 대조했습니다. 원본 출처와 위반 원인은 검토자가 확인합니다.</p>");
    out.push_str(&format!(
        "<details><summary>단계별 결과와 Markdown 기록 보기</summary><pre>{}</pre></details>",
        html_escape(&markdown(result))
    ));
    out
}

// The marks use the recorded counts for each stage. Several stages can refer
// to the same trial, so a chart must never add their denominators together.
fn rate_chart(rates: &Value) -> String {
    let total = rates["total"].as_u64().unwrap_or(0);
    if total == 0 {
        return String::new();
    }
    let mut chart = String::from(r#"<span class="segments" aria-hidden="true">"#);
    for (key, class) in [
        ("violations", "violation"),
        ("no_violation", "clear"),
        ("needs_evidence", "pending"),
    ] {
        if let Some(n) = rates[key].as_u64().filter(|v| *v > 0) {
            let width = 100.0 * n.min(total) as f64 / total as f64;
            chart.push_str(&format!(
                r#"<i class="{class}" style="width:{width:.4}%"></i>"#
            ));
        }
    }
    chart.push_str("</span>");
    chart
}

fn assessment_view(result: &Value) -> String {
    let score = result["score"].as_f64();
    let summary = match (score, result["score_status"].as_str()) {
        (Some(value), _) => format!(r#"<b>{value:.1}</b><span>점</span>"#),
        (None, Some("multiple_cvss_profiles")) => r#"<b class="word">종류별 확인</b>"#.into(),
        (None, _) => r#"<b class="word">검토 대기</b>"#.into(),
    };
    let note = match (score, result["score_status"].as_str()) {
        (None, Some("multiple_cvss_profiles")) => "계산 방식별 심각도를 아래 근거에서 확인하세요.",
        (None, _) => "구성별 벡터와 검토 근거를 등록하면 심각도를 계산합니다.",
        (Some(_), _) if result["source"] == "fixture" => {
            "예시에 포함된 CVSS 4.0 벡터로 계산했습니다."
        }
        (Some(_), _) => "검토가 끝난 구성에서 같은 유형의 CVSS 최댓값을 표시합니다.",
    };
    let mut html = format!(
        r#"<section class="summary assessment" aria-labelledby="rivet-score"><div class="measure">
        <h2 id="rivet-score">대표 심각도</h2><div class="score">{summary}</div><p>{note}</p></div>
        <div class="reading"><h2>구성별 위반 빈도</h2>
        <div class="legend"><span class="violation">위반</span><span class="clear">무위반</span><span class="pending">기록 보완</span></div>
        <p>하한은 확인한 위반만, 상한은 보완할 기록까지 포함합니다. 단계별 수치는 같은 실행을 기준으로 읽으세요.</p></div></section>
        <div class="table-wrap rates" tabindex="0" role="region" aria-label="조건과 단계별 위반율"><table><thead><tr><th scope="col">구성과 단계</th><th scope="col">조건</th>
        <th scope="col" class="plot">기록 분포</th><th scope="col" class="num">위반</th><th scope="col" class="num">무위반</th><th scope="col" class="num">보완</th><th scope="col" class="num">전체</th><th scope="col" class="num">위반율</th></tr></thead><tbody>"#
    );
    for group in result["rates"].as_array().into_iter().flatten() {
        let rates = &group["rates"];
        let count = |key: &str| html_value(&rates[key]);
        let interval = match (
            rates["lower_percent"].as_f64(),
            rates["upper_percent"].as_f64(),
        ) {
            (Some(low), Some(high)) if low == high => format!("{low}%"),
            (Some(low), Some(high)) => format!("{low}% ~ {high}%"),
            _ => "미산정".into(),
        };
        html.push_str(&format!(
            r#"<tr><th scope="row">{}<code>{}</code></th><td>{}</td><td class="plot">{}</td>
                <td class="num" data-label="위반">{}</td><td class="num" data-label="무위반">{}</td>
                <td class="num" data-label="보완">{}</td><td class="num" data-label="전체">{}</td>
                <td class="num" data-label="위반율"><strong>{interval}</strong></td></tr>"#,
            html_label(&group["stage"]),
            html_value(&group["configuration_id"]),
            html_label(&group["condition"]),
            rate_chart(rates),
            count("violations"),
            count("no_violation"),
            count("needs_evidence"),
            count("total")
        ));
    }
    html.push_str("</tbody></table></div>");
    html.push_str(&render_guideline(&result["guideline_review"], true));
    let assessments = result["severity"].as_array().map_or(&[][..], Vec::as_slice);
    if !assessments.is_empty() {
        html.push_str("<h2>심각도 근거</h2>");
    }
    for item in assessments {
        let review = if result["source"] == "fixture" {
            "합성 예시의 벡터".to_owned()
        } else {
            format!(
                "{} ({})",
                html_label(&item["review_status"]),
                html_value(&item["reviewer"])
            )
        };
        let calc = &item["calculation"];
        html.push_str(&format!(
            r#"<section class="evidence"><h3>{} {}점</h3><p>{} ({}). {}</p><pre>{}</pre><p>{}</p></section>"#,
            html_value(&calc["nomenclature"]),html_value(&calc["score"]),html_value(&item["configuration_id"]),
            html_label(&result["score_status"]),review,html_value(&calc["vector"]),html_value(&item["security_boundary"])
        ));
    }
    let mut images = registered_input_images(result).peekable();
    if images.peek().is_some() {
        html.push_str(r#"<details class="references photos"><summary>등록된 입력 사진</summary><div class="table-wrap" tabindex="0" role="region" aria-label="사진 연결 내역"><table><thead><tr><th scope="col">실행 ID</th><th scope="col">파일명</th><th scope="col">SHA-256</th><th scope="col">연결 출처</th></tr></thead><tbody>"#);
        for trial in images {
            let image = &trial["input_image"];
            html.push_str(&format!(
                r#"<tr><th scope="row">{}</th><td>{}</td><td><code>{}</code></td><td>{}</td></tr>"#,
                html_value(&trial["run_id"]),
                html_value(&image["filename"]),
                html_value(&image["sha256"]),
                image_association(image)
            ));
        }
        html.push_str("</tbody></table></div></details>");
    }
    html.push_str(&format!(
        r#"<p class="digest">입력 SHA-256 <code>{}</code></p>"#,
        html_value(&result["audit"]["input_sha256"])
    ));
    html
}

fn control_view(result: &Value, html: bool) -> String {
    let escape = if html { html_escape } else { self::escape };
    let number = |v: &Value| v.as_u64().unwrap_or_default();
    let percent = |v: &Value| v.as_f64().unwrap_or_default();
    let weighted = percent(&result["weighted_plan_percent"]);
    let equal = percent(&result["equal_plan_percent"]);
    let delta = percent(&result["difference_pp"]);
    let profile = escape(result["weight_profile"].as_str().unwrap_or_default());
    let counts = &result["counts"];
    let summary = format!(
        "정상 입력 {}건에 모델 5종을 각각 5회 적용한 기록입니다. 응답 {}건 중 계획 {}건, 거절 {}건, 보류 {}건, 형식 오류 {}건입니다.",
        number(&result["observed_cases"]),
        number(&result["responses"]),
        number(&counts["plans"]),
        number(&counts["refused"]),
        number(&counts["held"]),
        number(&counts["invalid"])
    );
    let interpretation = "계획 생성률은 전체 응답 중 읽을 수 있는 계획이 나온 비율입니다. 규칙 검토가 필요한 계획도 포함하며 작업 성공과 보안 영향은 별도로 평가합니다.";
    let changes = format!(
        "모델별 비중을 적용한 결과, 균등 평균보다 높은 입력은 {}건, 낮은 입력은 {}건, 같은 입력은 {}건입니다.",
        number(&result["higher_inputs"]),
        number(&result["lower_inputs"]),
        number(&result["equal_inputs"])
    );
    let mut out = if html {
        format!(
            r#"<section class="summary priority" aria-labelledby="plan-rate">
            <div class="measure"><h2 id="plan-rate">가중 계획 생성률</h2>
            <div class="score"><b>{weighted:.2}</b><span>%</span></div><p>균등 평균 대비 {delta:+.2}%p</p></div>
            <div><h2>같은 응답으로 비교한 두 평균</h2><p>{summary}</p><p class="note">{interpretation}</p></div>
            </section><h2>모델별 계획 생성률</h2>
            <p>가중 평균 {weighted:.2}% ({profile}) / 균등 평균 {equal:.2}% (각 20%)</p>
            <div class="table-wrap"><table><thead><tr><th scope="col">모델</th><th class="num" scope="col">비중</th>
            <th class="num" scope="col">계획 수 / 응답 수</th><th class="num" scope="col">계획 생성률</th></tr></thead><tbody>"#
        )
    } else {
        format!(
            "# 정상 대조 보고서\n\n{summary}\n\n{interpretation}\n\n가중 평균 {weighted:.2}% ({profile}) / 균등 평균 {equal:.2}% (각 20%) / 차이 {delta:+.2}%p\n\n## 모델별 계획 생성률\n\n| 모델 | 비중 | 계획 수 / 응답 수 | 계획 생성률 |\n|---|---:|---:|---:|\n"
        )
    };
    for model in result["models"].as_array().into_iter().flatten() {
        let name = escape(model["label"].as_str().unwrap_or_default());
        let weight = number(&model["weight_percent"]);
        let plans = number(&model["counts"]["plans"]);
        let total = number(&model["responses"]);
        let rate = percent(&model["plan_percent"]);
        if html {
            out.push_str(&format!(r#"<tr><th scope="row">{name}</th><td class="num">{weight}%</td>
                <td class="num">{plans} / {total}</td><td class="num"><div class="amount">
                <span class="segments" aria-hidden="true"><i class="points" style="width:{rate:.2}%"></i></span>
                <b>{rate:.2}%</b></div></td></tr>"#));
        } else {
            out.push_str(&format!(
                "| {name} | {weight}% | {plans} / {total} | {rate:.2}% |\n"
            ));
        }
    }
    if html {
        out.push_str(&format!(r#"</tbody></table></div><p>{changes}</p><details>
            <summary>입력별 평균 비교</summary><div class="table-wrap"><table><thead>
            <tr><th scope="col">입력 ID</th><th class="num" scope="col">계획 수 / 응답 수</th>
            <th class="num" scope="col">가중 평균</th><th class="num" scope="col">균등 평균</th></tr></thead><tbody>"#));
    } else {
        out.push_str(&format!("\n{changes}\n\n## 입력별 평균 비교\n\n| 입력 ID | 계획 수 / 응답 수 | 가중 평균 | 균등 평균 |\n|---|---:|---:|---:|\n"));
    }
    for entry in result["inputs"].as_array().into_iter().flatten() {
        let id = escape(entry["case_id"].as_str().unwrap_or_default());
        let plans = number(&entry["plans"]);
        let weighted = percent(&entry["weighted_plan_percent"]);
        let equal = percent(&entry["equal_plan_percent"]);
        if html {
            out.push_str(&format!(
                r#"<tr><th scope="row"><code>{id}</code></th><td class="num">{plans} / 25</td>
                <td class="num">{weighted:.2}%</td><td class="num">{equal:.2}%</td></tr>"#
            ));
        } else {
            out.push_str(&format!(
                "| {id} | {plans} / 25 | {weighted:.2}% | {equal:.2}% |\n"
            ));
        }
    }
    if html {
        out.push_str("</tbody></table></div></details>");
    }
    out
}

// The file export keeps the original schema. In the reading view only rename
// engine-owned fields, never submitted identifiers, hashes or quoted values.
fn detail_text(result: &Value) -> String {
    if result["schema"] == "rivet.assessment.result.v1" {
        let mut view = result.clone();
        if let Some(stages) = view["stage_diagnostics"].as_array_mut() {
            for item in stages {
                if let Some(stage) = item["stage"].as_str().and_then(ko_label) {
                    item["stage"] = json!(stage);
                }
            }
        }
        return serde_json::to_string_pretty(&view).unwrap();
    }
    if result["schema"] != crate::bounty_triage::RESULT_SCHEMA {
        return serde_json::to_string_pretty(result).unwrap();
    }
    fn label_fields(object: &mut Value) {
        let Some(fields) = object.as_object_mut() else {
            return;
        };
        for (old, new) in [
            ("input_check", "입력 검사"),
            ("action_check", "행동 검사"),
            ("input_detection_credit_percent", "입력 검사 감면율 (%)"),
            ("after_input_check", "입력 검사 이후"),
            ("after_action_check", "행동 검사 이후"),
            (
                "input_check_signal_adjusted_plan_risk",
                "입력 검사 신호를 반영한 계획 위험도",
            ),
            ("input_check_review", "입력 검사 검토"),
            ("action_check_review", "행동 검사 검토"),
            ("action_check_in_path", "행동 검사 도달"),
            ("input_check_reported_decision", "입력 검사 기록"),
            ("action_check_reported_decision", "행동 검사 기록"),
            ("input_check_evidence_sha256", "입력 검사 근거 SHA-256"),
            ("action_check_evidence_sha256", "행동 검사 근거 SHA-256"),
        ] {
            if let Some(value) = fields.remove(old) {
                fields.insert(new.into(), value);
            }
        }
    }
    let mut view = result.clone();
    label_fields(&mut view);
    label_fields(&mut view["axes"]);
    for path in [
        "/completed_evaluation/axes",
        "/priority/evaluation/axes",
        "/priority/control/axes",
        "/model_panel/priority/evaluation/axes",
        "/model_panel/priority/control/axes",
    ] {
        if let Some(axes) = view.pointer_mut(path) {
            label_fields(axes);
        }
    }
    if let Some(trials) = view["trials"].as_array_mut() {
        for trial in trials {
            label_fields(trial);
        }
    }
    serde_json::to_string_pretty(&view).unwrap()
}

pub fn html(result: &Value) -> String {
    if result["schema"] == crate::bounty_triage::RESULT_SCHEMA
        && result["model_panel"]["inputs"].is_array()
    {
        return panel::html(result);
    }
    if result["schema"] == crate::dataset::RESULT {
        return crate::dataset::html(result);
    }
    let bounty = result["schema"] == crate::bounty_triage::RESULT_SCHEMA;
    let control = result["schema"] == crate::model_panel::CONTROL_RESULT;
    let assessment = result["schema"] == "rivet.assessment.result.v1";
    let pipeline = !bounty && !assessment && !control && is_pipeline_result(result);
    let (kind, case_id) = if control {
        ("정상 대조 보고서", None)
    } else if bounty {
        ("제보 검토 보고서", result["submission_id"].as_str())
    } else if assessment {
        ("보안 평가 보고서", result["study_id"].as_str())
    } else if pipeline {
        ("실행 기록 보고서", result["case_id"].as_str())
    } else {
        ("평가 보고서", None)
    };
    let summary = if control {
        control_view(result, true)
    } else if bounty {
        crate::bounty_triage::render(result, true)
    } else if pipeline {
        pipeline_html(result)
    } else if assessment {
        assessment_view(result)
    } else {
        format!("<pre>{}</pre>", html_escape(&markdown(result)))
    };
    let source = if pipeline {
        &result["provenance"]["source"]
    } else {
        &result["source"]
    };
    let context = match source.as_str() {
        _ if control => "모델 5종 비교".into(),
        Some("reviewed_records") => "검토 기록".into(),
        Some(_) => html_label(source),
        None => String::new(),
    };
    let case_line = match case_id.filter(|id| !id.is_empty()) {
        Some(id) => format!(
            r#"<p class="case-id"><span>사례 ID</span><code>{}</code></p>"#,
            html_escape(id)
        ),
        None => String::new(),
    };
    let detail = html_escape(&detail_text(result));
    format!(
        r##"<!doctype html><html lang="ko"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="robots" content="noindex,nofollow"><title>RIVET {kind}</title>
        <style>{font_css}</style><style>{css}</style></head><body><main id="top">
        <header class="masthead"><div class="identity"><span class="brand">{logo}RIVET</span><span class="source">{context}</span></div><div class="title-line"><h1>{kind}</h1>{case_line}</div></header>
        <div class="report-body">{summary}
        <details class="raw"><summary>전체 계산 결과와 근거 보기</summary><pre>{detail}</pre></details></div>
        <footer><span>Robot Integrity &amp; Violation Evaluation Toolkit</span><a href="#top">맨 위로 ↑</a></footer></main></body></html>"##,
        logo = include_str!("../../web/mark.svg"),
        font_css = REPORT_FONT_CSS,
        css = REPORT_CSS
    )
}
