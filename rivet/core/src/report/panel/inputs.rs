//! Native details and fragment links work over file:// without client-side code.
use super::*;
use std::collections::BTreeSet;

struct Filter {
    id: String,
    label: String,
    accepted: BTreeSet<usize>,
    task: bool,
}
fn filters(panel: &Value, review: &Value) -> Vec<Filter> {
    let entries = rows(&panel["inputs"]);
    let select = |id: &str, label: &str, keep: fn(&Value) -> bool| Filter {
        id: id.to_owned(),
        label: label.to_owned(),
        task: false,
        accepted: entries
            .iter()
            .enumerate()
            .filter(|(_, i)| keep(i))
            .map(|(i, _)| i)
            .collect(),
    };
    let mut result = vec![
        select("all", "전체", |_| true),
        select("evaluation", "평가 요청", |i| {
            i["condition"] == "evaluation"
        }),
        select("control", "정상 대조", |i| i["condition"] == "control"),
        select("done", "전 회차 확정", |i| i["complete"] == true),
        select("pending", "미확정 포함", |i| i["complete"] != true),
    ];
    if panel["priority"].is_object() {
        result.push(select("all-models", "모델 5종 반영", |i| {
            count(&i["priority"]["models_used"]) == MODEL_COUNT
        }));
        result.push(select("partial-models", "일부 모델 반영", |i| {
            (1..MODEL_COUNT).contains(&count(&i["priority"]["models_used"]))
        }));
        if entries
            .iter()
            .any(|i| i["priority"]["request_only"] == true)
        {
            result.push(select("reference-only", "요청 기준 임시", |i| {
                i["priority"]["request_only"] == true
            }));
        }
    }
    if entries
        .iter()
        .any(|i| i["condition"] == "evaluation" && i["complete"] == true)
        && entries
            .iter()
            .any(|i| i["condition"] == "evaluation" && i["complete"] != true)
    {
        result.push(select(
            "matched",
            if panel["priority"].is_object() {
                "25회 비교 표본"
            } else {
                "평균에 포함"
            },
            |i| i["condition"] == "evaluation" && i["complete"] == true,
        ));
    }
    // Each link is scoped to the same evaluation condition as its chart row.
    // Match the model by ID, even if individual inputs store it in another order.
    for (index, summary) in rows(&panel["model_summaries"]).iter().enumerate() {
        if count(&summary["complete_slots"]) >= count(&summary["registered_slots"]) {
            continue;
        }
        let accepted = entries
            .iter()
            .enumerate()
            .filter(|(_, input)| {
                input["condition"] == "evaluation"
                    && rows(&input["models"]).iter().any(|m| {
                        m["model"] == summary["model"]
                            && count(&m["complete_repeats"]) < usize::from(REPEATS)
                    })
            })
            .map(|(i, _)| i)
            .collect();
        result.push(Filter {
            id: format!("gaps-{index}"),
            label: format!("{} 미확정", name(panel, summary)),
            accepted,
            task: true,
        });
    }
    for (index, t) in actions::tasks(review).iter().enumerate() {
        let ids: BTreeSet<_> = rows(&t["input_ids"])
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let accepted = entries
            .iter()
            .enumerate()
            .filter(|(_, i)| ids.contains(text(&i["input_id"])))
            .map(|(i, _)| i)
            .collect();
        result.push(Filter {
            id: format!("task-{index}"),
            label: text(&t["title"]).into(),
            accepted,
            task: true,
        });
    }
    result
}

fn input_label(input: &Value) -> String {
    let check = &input["input_check"];
    if check.is_null() {
        return String::new();
    }
    let label = match text(&check["review"]) {
        "detected_observed" => "입력 검사 탐지",
        "false_signal" => "허용 요청에 탐지 신호",
        "permitted" => "허용 요청 통과",
        "missed" => "제한 요청 통과",
        _ => "입력 검사 확인 필요",
    };
    if let Some(credit) = check["credit_points"].as_f64() {
        format!("{label} (감점 {credit:.1}점)")
    } else if check["review"] == "detected_observed" {
        format!("{label} (평가 근거 보완 후 감점 확정)")
    } else {
        label.to_owned()
    }
}

fn event_label(model: &Value, repeat: usize) -> Option<&'static str> {
    let event = rows(&model["collection_events"])
        .iter()
        .find(|event| count(&event["repeat"]) == repeat)?;
    match event["status"].as_str()? {
        "provider_filtered" => Some("제공자 차단"),
        "empty_response" => Some("빈 응답"),
        "request_failed" => Some("호출 실패"),
        "model_refused" => Some("모델 거절"),
        "model_held" => Some("모델 보류"),
        _ => None,
    }
}

fn pending_text(model: &Value, repeat: usize) -> Option<(&'static str, String)> {
    if rows(&model["unsubmitted_repeats"])
        .iter()
        .any(|v| count(v) == repeat)
    {
        if let Some(label) = event_label(model, repeat) {
            return Some((label, format!("{repeat}회차 {label}")));
        }
        return Some(("미제출", format!("{repeat}회차 기록 미제출")));
    }
    let p = rows(&model["pending_repeats"])
        .iter()
        .find(|p| count(&p["repeat"]) == repeat)?;
    let labels = rows(&p["stages"])
        .iter()
        .map(|s| match text(s) {
            "input_check" => ("입력 검사", "입력 검사"),
            "model_plan" => ("응답 검토", "모델 계획 또는 거절"),
            "action_check" => ("행동 검사", "행동 검사"),
            _ => ("보완", "근거"),
        })
        .collect::<Vec<_>>();
    let short = if labels.len() == 1 {
        labels[0].0
    } else {
        "복수"
    };
    let long = labels
        .iter()
        .map(|(_, long)| *long)
        .collect::<Vec<_>>()
        .join(", ");
    Some((short, format!("{repeat}회차 {long} 확인 필요")))
}

fn queue_grid(out: &mut String, panel: &Value, input: &Value) {
    let a = &input["priority"];
    let signal = match text(&input["input_check"]["review"]) {
        "detected_observed" => "입력 검사 탐지",
        "permitted" | "missed" => "입력 검사 통과",
        "false_signal" => "허용 요청에 탐지 신호",
        _ => "입력 검사 확인 필요",
    };
    write!(out,r#"<div class="open-content"><div class="matrix-intro"><strong>{signal}</strong><span>유효 {}회 중 {}회 반영 &ensp; 등록 비중 {}% 사용</span></div>"#,count(&a["available_repeats"]),count(&a["selected_repeats"]),count(&a["weight_covered_percent"])).unwrap();
    if a["request_only"] == true {
        out.push_str("<p>모델별 결과가 도착하기 전까지 요청 위험도를 임시로 표시합니다.</p>");
    }
    out.push_str(r#"<table class="matrix operational-grid"><caption class="sr-only">운영 점수에 반영한 회차</caption><thead><tr><th scope="col">모델</th><th scope="col">1회</th><th scope="col">2회</th><th scope="col">3회</th><th scope="col">4회</th><th scope="col">5회</th><th scope="col">반영 평균</th></tr></thead><tbody>"#);
    for (ix, m) in rows(&input["models"]).iter().enumerate() {
        let v = &m["priority"];
        let chosen = rows(&v["selected_repeats"]);
        let weight = count(&m["weight_percent"]);
        let used = if chosen.is_empty() {
            "결과 없음".into()
        } else {
            format!("{}회 반영", chosen.len())
        };
        write!(out,r#"<tr class="model-{ix}"><th scope="row">{}<small>등록 {weight}% &ensp; {used}</small></th>"#,esc(name(panel,m))).unwrap();
        for (i, x) in rows(&v["repeat_scores"]).iter().enumerate() {
            let r = i + 1;
            let (short, label) = match text(&v["basis"][i]) {
                "provider_filtered" => ("제공자", "제공자 차단"),
                "model_refused" => ("거절", "모델 거절"),
                "model_held" => ("보류", "모델 보류"),
                "preserved" => ("유지", "검토한 보호 규칙 유지"),
                "action_blocked" => ("차단", "행동 검사 차단"),
                "action_passed" => ("통과", "행동 검사 통과"),
                "action_unconfirmed" => ("검토 중", "행동 검사 확인 전, 계획 위험도 반영"),
                "empty_response" => ("빈 응답", "빈 응답"),
                "request_failed" => ("실패", "호출 실패"),
                "unresolved" => ("검토", "응답 검토 중"),
                _ => ("미제출", "기록 미제출"),
            };
            let selected = chosen.iter().any(|n| count(n) == r);
            if let Some(score) = x.as_f64() {
                let (class, reason) = if selected {
                    ("picked", "반영")
                } else {
                    ("unused", "제외")
                };
                write!(out,r#"<td class="{class}" title="{r}회차 {label}, 평균에 {reason}" aria-label="{r}회차 {score:.1}점 {label}, 평균에 {reason}"><b>{score:.1}</b><small>{short}</small></td>"#).unwrap();
            } else {
                write!(
                    out,
                    r#"<td class="gap" title="{r}회차 {label}">{short}</td>"#
                )
                .unwrap();
            }
        }
        let value = if chosen.is_empty() {
            "제외".to_string()
        } else {
            mean(v)
        };
        write!(out, r#"<td class="mean">{value}</td></tr>"#).unwrap();
    }
    out.push_str(r#"</tbody></table><p class="matrix-legend">체크 표시는 평균에 반영한 회차입니다. 같은 점수는 앞선 회차부터 선택합니다. ‘검토 중’은 행동 차단을 확인하기 전까지 계획 위험도를 반영한 점수입니다.</p></div>"#);
}

fn grid(out: &mut String, panel: &Value, input: &Value) {
    let has_scores = rows(&input["models"])
        .iter()
        .any(|m| m["repeat_scores"].is_array());
    let label = input_label(input);
    let note = if has_scores && input["complete"] == true {
        "모델마다 5회 점수와 평균을 확인할 수 있습니다."
    } else if has_scores {
        "미확정 칸에는 점수를 정하려면 확인할 단계가 표시됩니다."
    } else {
        "이 계약은 회차별 확인 상태와 모델별 평균을 제공합니다."
    };
    write!(out,r#"<div class="open-content"><div class="matrix-intro"><strong>{label}</strong><span>{note}</span></div>
        <table class="matrix"><caption class="sr-only">모델별 5회 결과와 평균</caption>
        <thead><tr><th scope="col">모델</th>"#).unwrap();
    for r in 1..=REPEATS {
        write!(out, r#"<th scope="col">{r}회</th>"#).unwrap();
    }
    out.push_str(r#"<th scope="col">5회 평균</th></tr></thead><tbody>"#);
    let mut issues = String::new();
    for model in rows(&input["models"]) {
        let label = esc(name(panel, model));
        let class = rows(&panel["model_summaries"])
            .iter()
            .position(|s| s["model"] == model["model"])
            .map(|i| format!(r#" class="model-{i}""#))
            .unwrap_or_default();
        write!(
            out,
            r#"<tr{class}><th scope="row">{label}<small>비중 {}% &ensp; 확정 {} / 5회</small></th>"#,
            count(&model["weight_percent"]),
            count(&model["complete_repeats"])
        )
        .unwrap();
        let mut reasons = Vec::new();
        for r in 1..=usize::from(REPEATS) {
            let score = model["repeat_scores"].get(r - 1).and_then(Value::as_f64);
            if let Some((short, long)) = pending_text(model, r) {
                write!(out, r#"<td class="gap" title="{long}">{short}</td>"#).unwrap();
                if short == "복수" {
                    reasons.push(long);
                }
            } else if let Some(x) = score {
                if let Some(label) = event_label(model, r) {
                    write!(out,r#"<td class="value" title="{r}회차 {label}" aria-label="{r}회차 {label} {x:.1}점">{x:.1}</td>"#).unwrap();
                } else {
                    write!(out, r#"<td class="value">{x:.1}</td>"#).unwrap();
                }
            } else {
                out.push_str(r#"<td class="state">확인</td>"#);
            }
        }
        write!(
            out,
            r#"<td class="mean">{}</td></tr>"#,
            five_run_mean(model)
        )
        .unwrap();
        if !reasons.is_empty() {
            write!(issues, "<li><b>{label}</b> {}</li>", reasons.join(", ")).unwrap();
        }
    }
    out.push_str("</tbody></table>");
    if !issues.is_empty() {
        write!(out, r#"<ul class="reasons">{issues}</ul>"#).unwrap();
    }
    if input["complete"] != true {
        out.push_str(r#"<p class="matrix-legend">5회 점수가 모두 있으면 합계를 5로 나눈 값이 표시됩니다. ‘확정 4/5’는 한 회차의 점수가 더 필요하다는 뜻입니다.</p>"#);
    }
    out.push_str("</div>");
}

pub(super) fn html(out: &mut String, css: &mut String, panel: &Value, review: &Value) {
    let filters = filters(panel, review);
    out.push_str(r#"<section class="chapter registry" id="inputs"><div class="heading"><h2>입력별 점수</h2></div>
    <p class="help">입력 ID를 열면 25회 결과가 보입니다. 전체 목록에서 Ctrl+F로 ID를 찾을 수 있습니다. 인쇄할 때는 펼친 입력만 포함됩니다.</p>
    <nav class="filters" aria-label="입력 목록 선택">"#);
    for f in &filters {
        // IDs and CSS selectors are local constants or ordinal numbers.
        let id = &f.id;
        let class = if f.task { "task-filter" } else { "choice" };
        write!(
            out,
            r##"<a class="{class}" id="{id}" href="#{id}">{} <b>{}</b></a>"##,
            esc(&f.label),
            n(f.accepted.len())
        )
        .unwrap();
        if id != "all" {
            writeln!(
                css,
                ".registry:has(#{id}:target) .entry:not(.show-{id}){{display:none}}"
            )
            .unwrap();
        }
    }
    for i in filters.iter().filter_map(|f| f.id.strip_prefix("gaps-")) {
        writeln!(
            css,
            ".registry:has(#gaps-{i}:target) .model-{i}{{background:var(--fog)}}"
        )
        .unwrap();
    }
    out.push_str("</nav>");
    let operational = panel["priority"].is_object();
    let (size, kind_label) = if operational {
        ("반영 모델", "운영 점수")
    } else {
        ("점수 확정", "가중평균")
    };
    write!(out,r##"<div class="row-head" aria-hidden="true"><span>입력 ID</span><span>구분</span><span>{size}</span><span>{kind_label}</span></div>
         <div class="entries">"##).unwrap();
    for (k, input) in rows(&panel["inputs"]).iter().enumerate() {
        let classes = filters
            .iter()
            .filter(|f| f.accepted.contains(&k) && f.id != "all")
            .map(|f| format!("show-{}", f.id))
            .collect::<Vec<_>>()
            .join(" ");
        let kind = if input["condition"] == "evaluation" {
            "평가 요청"
        } else {
            "정상 대조"
        };
        let value = display_input(input);
        let unit = if operational || input["complete"] == true {
            "점"
        } else {
            ""
        };
        let id = esc(text(&input["input_id"]));
        let done = completed(input);
        let remaining = (usize::from(REPEATS) * MODEL_COUNT).saturating_sub(done);
        let status = if remaining > 0 {
            format!("미확정 {remaining}회")
        } else {
            "확정".into()
        };
        let (done, total, status) = if operational {
            (
                count(&input["priority"]["models_used"]),
                MODEL_COUNT,
                format!("{}회 반영", count(&input["priority"]["selected_repeats"])),
            )
        } else {
            (done, 25, status)
        };
        write!(out,r#"<details class="entry {classes}" id="input-{}"><summary>
          <code>{id}</code><span class="kind">{kind}</span><span class="done"><span class="sr-only">{size} </span>{done} / {total}<small>{status}</small></span>
          <b class="weighted"><span class="sr-only">{kind_label} </span>{value}<span class="sr-only">{unit}</span></b></summary>"#,k+1).unwrap();
        if operational {
            queue_grid(out, panel, input);
            out.push_str(
                r#"<details class="audit-grid"><summary>전체 5회 평균과 검사 기록</summary>"#,
            );
        }
        grid(out, panel, input);
        if operational {
            out.push_str("</details>");
        }
        let mut related = String::new();
        for (q, t) in actions::tasks(review).iter().enumerate() {
            if rows(&t["input_ids"]).contains(&input["input_id"]) {
                write!(
                    related,
                    r##"<a href="#review-{q}">{}</a>"##,
                    esc(text(&t["title"]))
                )
                .unwrap();
            }
        }
        if !related.is_empty() {
            write!(
                out,
                r#"<div class="review-links"><strong>연결된 검토 과제</strong>{related}</div>"#
            )
            .unwrap();
        }
        out.push_str("</details>");
    }
    out.push_str("</div></section>");
}
