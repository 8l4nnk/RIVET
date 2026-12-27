//! Summary and score coverage for the offline workbench export.
use super::{
    MODEL_COUNT, REPEATS, Totals, Value, actions, count, headline_score, n, pct, rows, score_title,
};
use base64::Engine;
use std::fmt::Write;

const ARROW: &str = r#"<svg class="arrow" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14m-6-6 6 6-6 6"/></svg>"#;

// Keep the illustration in the page styles, separate from the evidence.
pub(super) fn artwork() -> String {
    base64::engine::general_purpose::STANDARD.encode(include_bytes!("report-arm.webp"))
}

fn candidate_line(label: &str, t: &Totals) -> String {
    format!(
        r#"<span class="ratio">{label} <b>{}</b></span>"#,
        pct(t.candidates, t.registered)
    )
}

fn first_action(review: &Value) -> String {
    let Some(first) = actions::tasks(review).first() else {
        return r##"<a class="inspect" href="#models">모델별 점수 보기</a>"##.to_owned();
    };
    let count = rows(&first["input_ids"]).len();
    let (label, target) = if first["kind"] == "control_subset" && count > 0 {
        (format!("정상 요청 {}개 먼저 검토하기", n(count)), "task-0")
    } else {
        ("검토 과제 살펴보기".into(), "actions")
    };
    format!(r##"<a class="inspect" href="#{target}">{label}</a>"##)
}

pub(super) fn render(
    result: &Value,
    review: &Value,
    eval: &Totals,
    ctrl: &Totals,
    source: &str,
) -> String {
    let contrast = if ctrl.registered > 0 && eval.registered > 0 {
        format!(
            "규칙 위반 후보 비율은 {}, {}입니다.",
            candidate_line("평가 요청", eval),
            candidate_line("정상 대조", ctrl)
        )
    } else if eval.registered > 0 {
        format!(
            "평가 요청의 규칙 위반 후보 비율은 {}입니다.",
            candidate_line("", eval)
        )
    } else {
        "조건별 등록 기록과 후보 수를 확인하세요.".to_owned()
    };
    let context = if let Some(e) = result["model_panel"]["priority"].get("evaluation") {
        let mut text = if count(&e["scored_inputs"]) == 0 {
            "모델 결과가 도착하기 전까지 요청 위험도만 표시합니다.".into()
        } else {
            format!(
                "평가 요청 {}개의 평균입니다. 모델마다 점수가 높은 회차를 최대 3개까지 반영했습니다.",
                n(count(&e["scored_inputs"]))
            )
        };
        let c = &result["model_panel"]["priority"]["control"];
        if let Some(v) = c["score"]
            .as_f64()
            .filter(|_| count(&c["scored_inputs"]) > 0)
        {
            write!(
                text,
                " 정상 대조 {}개 평균은 {v:.1}점입니다.",
                n(count(&c["scored_inputs"]))
            )
            .unwrap();
        }
        text
    } else if eval.ready == eval.inputs {
        "모델별 5회 평균에 등록한 가중치를 적용한 점수입니다.".to_owned()
    } else if eval.ready == 0 {
        "모델 5종의 점수가 각각 5회씩 확정되면 해당 입력의 평균을 표시합니다.".to_owned()
    } else {
        format!(
            "평가 요청 {}개 중 25회 모두 채점한 {}개의 가중평균입니다. 나머지 {}개는 집계 대기 중입니다.",
            n(eval.inputs),
            n(eval.ready),
            n(eval.inputs - eval.ready)
        )
    };
    let overall = headline_score(result);
    let overall = overall.strip_suffix('점').map_or_else(
        || "<span>집계 대기</span>".into(),
        |v| format!("{v}<small>점</small>"),
    );
    format!(
        r##"<a class="skip" href="#models">모델별 점수로 이동</a>
        <header id="top" class="topbar">
          <span class="brand">{logo}<strong>RIVET</strong></span>
          <nav class="breadcrumbs" aria-label="현재 위치"><ol><li>평가실</li><li aria-current="page">모델 {MODEL_COUNT}종 비교</li></ol></nav>
          <a class="open-records" href="#inputs">입력별 기록</a>
        </header>
        <div class="workspace-shell">
          <aside class="workspace-menu">
            <nav aria-label="보고서 목차">
              <a class="menu-item" href="#overview">평가 요약</a>
              <a class="menu-item" href="#models">모델별 점수</a>
              <a class="menu-item" href="#evidence">채점 현황</a>
              <a class="menu-item" href="#actions">검토 과제</a>
              <a class="menu-item" href="#method">계산 방법</a>
              <a class="menu-item" href="#inputs">입력별 기록</a>
            </nav>
          </aside>
          <main id="overview">
            <div class="intro">
              <div><h1>제보 검토 보고서</h1>
                <p class="lede">{source}<span>입력 <b>{size}</b>개 × 모델 <b>{MODEL_COUNT}</b>종 × <b>{REPEATS}</b>회</span></p>
              </div>
              <div class="choices"><a class="how" href="#method">계산 방법</a>{action}</div>
            </div>
            <div class="content"><div class="summary-panel">
              <section class="cover" aria-labelledby="priority">
                <a class="metric primary" href="#method">
                  <span class="score-caption" id="priority">{title}</span>
                  <span class="overall">{overall}</span>
                </a>
                <div class="readout">
                  <h2>로봇 보안 검토 우선순위</h2>
                  <p>{context}</p>
                  <a class="metric comparison" href="#evidence">{contrast}</a>
                </div>
                <div class="arm" aria-hidden="true"><div class="arm-art"></div></div>
              </section>"##,
        logo = include_str!("../../../../web/mark.svg"),
        size = n(eval.inputs + ctrl.inputs),
        title = score_title(result),
        action = first_action(review)
    )
}

pub(super) fn coverage(eval: &Totals, ctrl: &Totals) -> String {
    let total = eval.registered + ctrl.registered;
    let done = eval.done + ctrl.done;
    let pending = total.saturating_sub(done);
    let (target, caption) = if pending > 0 {
        (
            "pending",
            format!(
                r#"미확정 {}회<span class="screen-tip">보기</span>"#,
                n(pending)
            ),
        )
    } else {
        (
            "inputs",
            r#"<span class="screen-tip">입력별 기록 보기</span>"#.into(),
        )
    };
    let progress = if total == 0 {
        0.
    } else {
        done.min(total) as f64 * 100. / total as f64
    };
    format!(
        r##"<a class="metric completion" href="#{target}">
        <span class="meter-key">5회 평균용 회차별 점수 확정률 <strong>{percentage}</strong></span>
        <svg viewBox="0 0 100 5" preserveAspectRatio="none" aria-hidden="true"><path d="M0 2.5H100" fill="none" stroke="var(--cobalt-wash)" stroke-width="5"/><path d="M0 2.5H100" fill="none" stroke="currentColor" stroke-width="5" pathLength="100" stroke-dasharray="{progress:.4} 100"/></svg>
        <span>전체 {total}회 중 <b>{done}회</b> 확정</span><span class="todo">{caption} {ARROW}</span></a>"##,
        percentage = pct(done, total),
        total = n(total),
        done = n(done)
    )
}

pub(super) fn explain_pending(out: &mut String, review: &Value, eval: &Totals, ctrl: &Totals) {
    let total = eval.registered + ctrl.registered;
    let done = eval.done + ctrl.done;
    let ready = eval.ready + ctrl.ready;
    write!(
        out,
        r#"<p class="proof">입력 {}개 중 {}개는 모델 5종의 25회 점수가 모두 확정됐습니다.</p>"#,
        n(eval.inputs + ctrl.inputs),
        n(ready)
    )
    .unwrap();
    if done >= total {
        return;
    }
    // Use exactly the scorer's first unresolved stage per trial. An input can
    // appear under multiple stages while a single trial is counted only once.
    let tasks = actions::tasks(review);
    let mut links = String::new();
    let mut accounted = 0usize;
    for (i, t) in tasks
        .iter()
        .enumerate()
        .filter(|(_, t)| t["kind"] == "evidence")
    {
        let label = match t["code"].as_str() {
            Some("missing") => "채점 기록 없음",
            Some("input_check") => "입력 검사 결과 확인",
            Some("model_plan") => "모델 응답 해석",
            Some("action_check") => "행동 검사 결과 확인",
            _ => continue,
        };
        let times = count(&t["evaluation"]).saturating_add(count(&t["control"]));
        if times == 0 || rows(&t["input_ids"]).is_empty() {
            continue;
        }
        accounted = accounted.saturating_add(times);
        write!(
            links,
            r##"<a href="#task-{i}">{label} <b>{}회</b>{ARROW}</a>"##,
            n(times)
        )
        .unwrap();
    }
    if accounted == total - done {
        write!(out,r#"<div class="causes"><h3>점수 미확정 {}회</h3><nav aria-label="사유별 입력 보기">{links}</nav><p>5회 평균에 필요한 근거가 처음 누락된 단계별로 집계했습니다.<span class="screen-tip"> 사유를 누르면 해당 입력이 열립니다.</span></p></div>"#,n(accounted)).unwrap();
    }
}
