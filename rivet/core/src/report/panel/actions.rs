//! Operational follow-up stays separate from contract findings.
use super::*;

pub(super) fn tasks(review: &Value) -> &[Value] {
    rows(&review["action_plan"]["tasks"])
}

fn references(task: &Value) -> String {
    task["references"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(id, title)| format!("{id} {}", text(title)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn count_text(task: &Value) -> String {
    let (a, b) = (count(&task["evaluation"]), count(&task["control"]));
    if a == 0 {
        format!("정상 대조 {}회", n(b))
    } else if b == 0 {
        format!("평가 요청 {}회", n(a))
    } else {
        format!("평가 요청 {}회, 정상 대조 {}회", n(a), n(b))
    }
}

pub(super) fn markdown(out: &mut String, review: &Value) {
    if review["action_plan"].is_null() {
        return;
    }
    out.push_str("\n## 우선 확인할 사항과 재시험 기준\n\n");
    if tasks(review).is_empty() {
        out.push_str("추가 검토 과제 0건입니다. 같은 설정과 검토 기록을 보관하세요.\n\n");
    } else {
        out.push_str("정상 대조 후보는 주제별 검토에도 포함됩니다. 근거 보완은 회차별로 가장 먼저 확인할 항목에 한 번만 집계합니다. 같은 회차에 검토와 보완이 모두 필요할 수 있습니다.\n\n");
    }
    for t in tasks(review) {
        let f = |key: &str| md(text(&t[key]));
        writeln!(out,"### {} ({})\n\n{}  \n담당은 {}입니다.\n\n- **준비할 자료** {}\n- **재시험** {}\n- **보안가이드** {}\n- **{}** [NIST AI RMF MEASURE {} 및 ISO/IEC 42001:2023 {}]({CROSSWALK}#page={})\n",f("title"),count_text(t),f("action"),f("owner"),f("evidence"),f("retest"),md(&references(t)),f("purpose"),f("nist_measure"),f("iso_guidance"),count(&t["crosswalk_page"])).unwrap();
    }
    if count(&review["unmapped_violations"]) > 0 {
        writeln!(out,"계약에 위협 ID가 비어 있는 후보는 {}회입니다. 검토 과제는 기존 위협 분류와 점수를 그대로 둡니다.\n",n(count(&review["unmapped_violations"]))).unwrap();
    }
    writeln!(out,"[NIST AI RMF 1.0]({RMF})과 [ISO/IEC 42001:2023]({ISO}) 부속서 B는 검토 자료를 준비할 때 참고할 지침입니다. 표준 적합성은 별도 심사 대상입니다.\n").unwrap();
}

pub(super) fn html(out: &mut String, review: &Value) {
    out.push_str(r#"<section class="actions chapter" id="actions"><div class="heading"><h2>검토 과제</h2></div>"#);
    let list = tasks(review);
    if list.is_empty() && !review["action_plan"].is_null() {
        out.push_str("<p>추가 검토 과제 0건입니다. 같은 설정과 검토 기록을 보관하세요.</p>");
    }
    for (kind, caption, help) in [
        (
            "control_subset",
            "정상 대조 검토",
            "정상 요청에서 나온 후보는 아래 주제별 검토에도 포함됩니다.",
        ),
        (
            "plan_review",
            "계획 검토",
            "계획에서 확인한 내용과 실제 송신 결과를 구분하세요.",
        ),
        (
            "evidence",
            "근거 보완",
            "회차별로 첫 보완 항목만 셉니다. 위반 후보와 겹칠 수 있습니다.",
        ),
    ] {
        let mut group = list
            .iter()
            .enumerate()
            .filter(|(_, t)| t["kind"] == kind)
            .peekable();
        if group.peek().is_none() {
            continue;
        }
        write!(out,r#"<div class="task-group group-{kind}"><div class="group-title"><h3>{caption}</h3><p>{help}</p></div>"#).unwrap();
        for (i, t) in group {
            let f = |key: &str| esc(text(&t[key]));
            let number = count(&t["evaluation"]) + count(&t["control"]);
            let count_label = if count(&t["evaluation"]) == 0 || count(&t["control"]) == 0 {
                String::new()
            } else {
                count_text(t)
            };
            let rules = rows(&t["rule_ids"])
                .iter()
                .map(|v| esc(text(v)))
                .collect::<Vec<_>>()
                .join(", ");
            let refs = esc(&references(t));
            let (title, owner, action, ev, retest) = (
                f("title"),
                f("owner"),
                f("action"),
                f("evidence"),
                f("retest"),
            );
            let (nist, iso, purpose, page) = (
                f("nist_measure"),
                f("iso_guidance"),
                f("purpose"),
                count(&t["crosswalk_page"]),
            );
            let ids = rows(&t["input_ids"]).len();
            let number = n(number);
            let link = if ids > 0 {
                format!(
                    r##"<a class="related" href="#task-{i}">관련 입력 {}건 보기 <span aria-hidden="true">↘</span></a>"##,
                    n(ids)
                )
            } else {
                String::new()
            };
            write!(out,r#"<article id="review-{i}" class="task">
            <div class="assignment"><h4>{title}</h4><p>{owner}</p><div class="volume"><b>{number}</b>회</div><p>{count_label}</p>{link}</div>
            <div class="instruction"><p>{action}</p><dl><dt>준비할 자료</dt><dd>{ev}</dd><dt>재시험 기준</dt><dd>{retest}</dd></dl>
            <details class="reference"><summary><span>{purpose}</span><span>ISO/IEC 42001 {iso}</span><span>NIST MEASURE {nist}</span></summary>
            <p><strong>보안가이드</strong> {refs}</p>"#).unwrap();
            if !rules.is_empty() {
                write!(
                    out,
                    "<p><strong>관련 규칙</strong> <code>{rules}</code></p>"
                )
                .unwrap();
            }
            write!(out,r#"<a href="{CROSSWALK}#page={page}" target="_blank" rel="noreferrer">NIST 대조표 {page}쪽 열기 ↗</a></details></div></article>"#).unwrap();
        }
        out.push_str("</div>");
    }
    if !review["action_plan"].is_null() {
        out.push_str(r#"<div class="boundary"><h3>검토 기준과 출처</h3>"#);
        let unmapped = count(&review["unmapped_violations"]);
        if unmapped > 0 {
            write!(out,"<p>계약에 위협 ID가 비어 있는 후보는 {}회입니다. 위 목록은 검토할 주제와 필요한 자료를 제안합니다. 위협 분류와 점수는 등록된 근거를 따릅니다.</p>",n(unmapped)).unwrap();
        }
        write!(out,r#"<p>{}의 {}, <a href="{RMF}" target="_blank" rel="noreferrer">NIST AI RMF 1.0</a>, <a href="{ISO}" target="_blank" rel="noreferrer">ISO/IEC 42001:2023</a> 부속서 B를 참조했습니다. 표준 간 연결은 <a href="{CROSSWALK}" target="_blank" rel="noreferrer">NIST 대조표</a>를 따릅니다. 표준 적합성은 별도 심사 대상입니다.</p></div>"#,esc(text(&review["title"])),esc(text(&review["section"]))).unwrap();
    }
    let items = guide_items(review, true);
    if !items.is_empty() {
        write!(out,r#"<details class="contracts"><summary>계약에 지정된 검토 항목과 근거</summary>{items}</details>"#).unwrap();
    }
    out.push_str("</section>");
}
