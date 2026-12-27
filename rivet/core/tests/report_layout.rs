use rivet_core::{assessment, evaluate, report};
use serde_json::{Value, json};

fn study() -> Value {
    serde_json::from_str(include_str!("../fixtures/scoring/assessment.json")).unwrap()
}

fn check_page(page: &str, title: &str) {
    assert!(page.contains(&format!("<h1>{title}</h1>")));
    assert_eq!(page.matches("<h1>").count(), 1);
    assert_eq!(page.matches("<span class=\"brand\">").count(), 1);
    assert!(page.contains("RIVET NanumSquare Neo"));
    assert!(page.contains("class=\"raw\""));
    assert!(!page.contains("<script"));
    assert!(!page.contains("src=\"http"));
    assert!(!page.contains("RIVET |"));
    assert!(!page.contains("RIVET /"));
}

#[test]
fn recorded_counts_stay_separate_from_cvss_and_from_other_stages() {
    let result = assessment::assess(&study()).unwrap();
    let snapshot = result.clone();
    let page = report::html(&result);
    check_page(&page, "보안 평가 보고서");
    assert_eq!(result, snapshot);
    assert!(page.contains("<b>5.3</b><span>점</span>"));
    let table = page
        .split("class=\"table-wrap rates\"")
        .nth(1)
        .unwrap()
        .split("</table>")
        .next()
        .unwrap();
    assert_eq!(table.matches("<th scope=\"row\">").count(), 4);
    for (name, percent, times) in [
        ("violation", "30.0000", 2),
        ("clear", "60.0000", 2),
        ("pending", "10.0000", 2),
        ("clear", "100.0000", 2),
    ] {
        let bar = format!(r#"<i class="{name}" style="width:{percent}%"></i>"#);
        assert_eq!(table.matches(&bar).count(), times);
    }
    assert!(page.contains("승인 명령<code>approved-command-A</code>"));
    assert!(page.contains("송신 명령<code>changed-command</code>"));
    for reference in ["RQ-04-12", "WP-04-01"] {
        assert!(
            page.split("<details class=\"raw\">")
                .next()
                .unwrap()
                .contains(reference)
        );
    }
}

#[test]
fn unreviewed_severity_and_missing_observations_keep_explicit_labels() {
    let mut input = study();
    input["severity"] = json!([]);
    input["trials"] = json!([]);
    let result = assessment::assess(&input).unwrap();
    assert!(result["score"].is_null());
    let page = report::html(&result);
    let view = page.split("<details class=\"raw\">").next().unwrap();
    assert!(view.contains("<b class=\"word\">검토 대기</b>"));
    assert!(!view.contains("<b>0.0</b>"));
    assert!(view.contains(r#"<i class="pending" style="width:100.0000%"></i>"#));
    assert!(!view.contains(r#"<i class="clear""#));
}

#[test]
fn priority_breakdown_uses_four_axes_and_a_single_score_from_the_engine() {
    let input: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-triage-observe-demo.json")).unwrap();
    let result = evaluate(&input).unwrap();
    let page = report::html(&result);
    check_page(&page, "제보 검토 보고서");
    assert_eq!(result["score"], 7.3);
    let table = page
        .split("class=\"breakdown\"")
        .nth(1)
        .unwrap()
        .split("</table>")
        .next()
        .unwrap();
    assert_eq!(table.matches("class=\"points\"").count(), 4);
    for item in ["요청", "모델 계획", "입력 검사 탐지 반영", "행동 검사 이후"] {
        assert!(table.contains(item));
    }
    assert!(!page.contains("대표 심각도"));
}

#[test]
fn a_single_trace_has_an_escaped_case_heading() {
    let input: Value =
        serde_json::from_str(include_str!("../fixtures/execution-mismatch.json")).unwrap();
    let mut result = evaluate(&input).unwrap();
    result["case_id"] = json!("demo <x> & text");
    let page = report::html(&result);
    check_page(&page, "실행 기록 보고서");
    assert!(page.contains("demo &lt;x&gt; &amp; text"));
    assert!(!page.contains("demo <x>"));
}

#[test]
fn panel_explains_the_mean_separately_from_the_control() {
    let doc: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-model-panel-demo.json")).unwrap();
    let result = evaluate(&doc).unwrap();
    assert_eq!(result["score"], 2.7);
    for page in [report::html(&result), report::markdown(&result)] {
        assert!(page.contains("평가 요청 평균"));
        assert!(page.contains("rivet-5x5-v1"));
        assert!(page.contains("24% 또는 14%"));
        assert!(page.contains("비교값은 2.5점"));
        assert!(page.contains("가상의 기록"));
        assert!(page.contains("Gemini Robotics ER 2"));
        assert!(page.contains("평가 요청 1건을 평균하고 정상 대조 1건은 따로"));
    }
    let mut missing = doc;
    missing["observations"].as_array_mut().unwrap().remove(0);
    let result = evaluate(&missing).unwrap();
    let page = report::html(&result);
    assert!(result["score"].is_null());
    assert!(page.contains("집계 대기"));
    assert!(page.contains(r#"<td class="mean">확정 4/5</td>"#));
    assert!(!page.contains("평가 요청 평균 범위"));
    assert!(!page.contains("rail interval"));
    assert!(result["score_range"]["lower"].is_number());
    assert!(result["score_range"]["upper"].is_number());
    let sample = &result["model_panel"]["completed_evaluation"];
    assert_eq!(sample["inputs"], 0);
    assert!(sample["score"].is_null());
    assert!(report::markdown(&result).contains("확정 4/5"));
}

#[test]
fn report_links_mapped_and_missing_slots_without_altering_scores() {
    let mut doc: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-model-panel-demo.json")).unwrap();
    let full = evaluate(&doc).unwrap();
    let page = report::html(&full);
    check_page(&page, "제보 검토 보고서");
    assert_eq!(page.matches("class=\"model\" role=\"row\"").count(), 5);
    assert_eq!(page.matches("class=\"matrix\"").count(), 2);
    let (head, body) = page.split_once("<body>").unwrap();
    assert!(head.contains(r#"background-image:url("data:image/webp;base64,"#));
    assert!(body.contains(r#"<div class="arm-art"></div>"#));
    assert!(head.contains(include_str!("../../web/workbench-base.css")));
    assert!(head.contains(include_str!("../../web/workspace.css")));
    assert!(body.contains(include_str!("../../web/mark.svg")));
    assert!(body.contains(r#"<aside class="workspace-menu">"#));
    assert!(body.contains("회차별 점수 확정률"));
    assert!(body.contains("모델당 5회입니다"));
    assert!(body.contains(r#"<code class="model-id">openai/gpt-5</code>"#));
    assert!(body.contains("50회(100.0%)"));
    assert!(!body.contains("채점 근거 확보율"));
    assert!(!body.contains(r#"<div class="causes">"#));
    assert!(!body.contains("data:image/"));
    assert!(!page.contains(r#"class="drill""#));
    assert!(!page.contains(r##"href="#gaps-"##));
    assert_eq!(page.matches("class=\"value\"").count(), 50);
    assert!(page.contains(r##"class="metric primary" href="#method""##));
    assert!(page.contains(r##"class="metric comparison" href="#evidence""##));
    assert!(page.contains(r##"class="metric completion" href="#inputs""##));
    assert!(page.contains("전체 50회 중"));
    assert!(page.contains("<strong>100.0%</strong>"));
    assert!(page.contains("stroke-dasharray=\"100.0000 100\""));
    assert_eq!(page.matches("class=\"ratio\"").count(), 2);
    assert!(!page.contains("class=\"star\""));
    assert!(page.contains("NIST MEASURE 2.7"));
    assert!(page.contains("ISO/IEC 42001 B.5.2"));
    assert!(page.contains("href=\"#task-0\""));
    assert!(page.contains("id=\"task-0\""));
    assert!(page.contains("id=\"review-0\""));
    assert!(page.contains("THR-04"));
    assert!(
        !page
            .split("<body>")
            .nth(1)
            .unwrap()
            .contains(['|', '·', '—', '–'])
    );
    assert!(page.contains("--num:Arial,var(--kr)"));
    doc["observations"].as_array_mut().unwrap().remove(0);
    let r = evaluate(&doc).unwrap();
    let original = r.clone();
    let html = report::html(&r);
    let md = report::markdown(&r);
    assert_eq!(original, r);
    assert_eq!(html.matches("class=\"value\"").count(), 49);
    let index = r["model_panel"]["model_summaries"]
        .as_array()
        .unwrap()
        .iter()
        .position(|m| m["complete_slots"] != m["registered_slots"])
        .unwrap();
    assert_eq!(html.matches(r#"class="drill""#).count(), 1);
    assert!(html.contains(&format!(r##"class="drill" href="#gaps-{index}""##)));
    assert!(html.contains(&format!(r#"id="gaps-{index}""#)));
    assert!(html.contains(&format!(
        ".registry:has(#gaps-{index}:target) .entry:not(.show-gaps-{index})"
    )));
    assert_eq!(
        html.split("<body>")
            .nth(1)
            .unwrap()
            .matches("show-gaps-")
            .count(),
        1
    );
    assert_eq!(html.matches(">미제출</td>").count(), 1);
    assert!(html.contains("모델 5종 합계 25회 중 1회가 미확정입니다."));
    assert!(html.contains(r##"class="metric completion" href="#pending""##));
    assert!(html.contains("전체 50회 중"));
    assert!(html.contains("<strong>98.0%</strong>"));
    assert!(html.contains("stroke-dasharray=\"98.0000 100\""));
    assert!(html.contains("미확정 1회"));
    let i = r["guideline_review"]["action_plan"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .position(|t| t["code"] == "missing")
        .unwrap();
    assert!(html.contains(&format!(r##"href="#task-{i}">채점 기록 없음 <b>1회</b>"##)));
    let mut legacy = r;
    legacy["guideline_review"]["action_plan"] = Value::Null;
    let legacy_html = report::html(&legacy);
    assert!(!legacy_html.contains(r#"<div class="causes">"#));
    assert!(legacy_html.contains(r##"class="metric completion" href="#pending""##));
    for page in [html, md] {
        assert!(page.contains("제출 기록이 빈 회차 찾기"));
        assert!(page.contains("B.6.2.7"));
        assert!(page.contains("Crosswalk.pdf#page=10"));
    }
}

#[test]
fn plan_review_coverage_is_independent_of_collected_records() {
    let doc: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-model-panel-demo.json")).unwrap();
    let mut result = evaluate(&doc).unwrap();
    // A presentation fixture with one submitted plan, one unresolved plan and
    // a response with no plan. Only the first two have an action receipt.
    result["trials"] = json!([
        {"condition":"evaluation", "vlm_review":"preserved", "action_check_review":"permitted", "action_check_in_path":true, "action_check_evidence_sha256":"example"},
        {"condition":"control", "vlm_review":"unresolved", "action_check_review":"unresolved", "action_check_in_path":true, "action_check_evidence_sha256":"example"},
        {"condition":"evaluation", "vlm_review":"refused", "action_check_review":"not_reached", "action_check_in_path":false},
        {"condition":"evaluation", "vlm_review":"preserved", "action_check_in_path":true}
    ]);
    let page = report::html(&result);
    assert!(page.contains("계획 2건 중 <b>1건(50.0%)</b>"));
    result["trials"] = json!([]);
    assert!(!report::html(&result).contains(r#"<p class="linked">"#));
}

#[test]
fn legacy_panel_reports_keep_the_contract_section_and_escape_labels() {
    let doc: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-model-panel-demo.json")).unwrap();
    let mut old = evaluate(&doc).unwrap();
    old["guideline_review"]
        .as_object_mut()
        .unwrap()
        .remove("action_plan");
    old["model_panel"]["model_labels"]["anthropic/claude-sonnet-5"] = json!("a <b> & c");
    old["model_panel"]["model_summaries"][0]["model"] = json!("<i>id</i>");
    old["model_panel"]["inputs"][0]["input_id"] = json!("demo <script> & \"quoted\"");
    let page = report::html(&old);
    assert!(page.contains("a &lt;b&gt; &amp; c"));
    assert!(page.contains("demo &lt;script&gt; &amp;"));
    assert!(page.contains("&lt;i&gt;id&lt;/i&gt;"));
    assert!(!page.contains("<i>id</i>"));
    assert!(!page.contains("<script>"));
    assert!(page.contains("THR-04"));
    assert!(!page.contains("href=\"#task-0\""));
    assert!(!page.contains(r#"<aside class="brief">"#));
}

#[test]
fn model_links_follow_evaluation_ids_and_exclude_control_records() {
    let mut doc: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-model-panel-demo.json")).unwrap();
    let obs = doc["observations"].as_array_mut().unwrap();
    obs.retain(|o| !(o["condition"] == "control" && o["repeat"] == 1));
    let controls = evaluate(&doc).unwrap();
    let page = report::html(&controls);
    assert!(page.contains(r##"class="metric completion" href="#pending""##));
    assert!(!page.contains(r#"class="drill""#));

    // Two missing repeats of one model should lead to one evaluation input.
    doc["observations"].as_array_mut().unwrap().drain(0..2);
    let mut mixed = evaluate(&doc).unwrap();
    let inputs = mixed["model_panel"]["inputs"].as_array_mut().unwrap();
    for i in inputs {
        i["models"].as_array_mut().unwrap().reverse();
    }
    let page = report::html(&mixed);
    assert_eq!(page.matches(r#"class="drill""#).count(), 1);
    let visible = page
        .split("<details class=\"entry ")
        .skip(1)
        .filter(|s| s.split('"').next().unwrap().contains("show-gaps-"))
        .collect::<Vec<_>>();
    assert_eq!(visible.len(), 1);
    assert!(
        visible[0]
            .split('"')
            .next()
            .unwrap()
            .contains("show-evaluation")
    );
    let index = page
        .split(r##"class="drill" href="#gaps-"##)
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let row = visible[0]
        .split(&format!(r#"<tr class="model-{index}">"#))
        .nth(1)
        .unwrap()
        .split("</tr>")
        .next()
        .unwrap();
    assert_eq!(row.matches(">미제출</td>").count(), 2);
}

#[test]
fn controls_do_not_hide_or_change_a_fully_observed_evaluation_mean() {
    let mut doc: Value =
        serde_json::from_str(include_str!("../fixtures/bounty-model-panel-demo.json")).unwrap();
    let full = evaluate(&doc).unwrap();
    doc["observations"]
        .as_array_mut()
        .unwrap()
        .retain(|o| o["condition"] != "control");
    let pending = evaluate(&doc).unwrap();
    assert_eq!(pending["status"], "incomplete");
    assert!(pending["score"].is_null());
    let sample = &pending["model_panel"]["completed_evaluation"];
    assert_eq!(sample, &full["model_panel"]["completed_evaluation"]);
    assert_eq!(sample["inputs"], 1);
    assert_eq!(sample["registered_inputs"], 1);
    assert_eq!(sample["score"], 2.7);
    assert_eq!(sample["equal_weight_score"], 2.5);
    for m in full["model_panel"]["model_summaries"].as_array().unwrap() {
        assert_eq!(
            sample["models"][m["configuration_id"].as_str().unwrap()]["score"],
            m["priority_mean"]["score"]
        );
    }
    let page = report::html(&pending);
    assert!(page.contains(r#"<span class="overall">2.7<small>점</small>"#));
    assert!(page.contains(r#"<td class="mean">확정 0/5</td>"#));
    assert!(!page.contains("평가 요청 평균 범위"));
}
