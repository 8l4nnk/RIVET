//! Model comparisons render only core-supplied point estimates. Never average rounded scores.
use super::html_escape as esc;
use serde_json::Value;
use std::fmt::Write;

pub(crate) const CSS: &str = include_str!("comparison.css");

pub(crate) struct Row<'a> {
    pub label: &'a str,
    pub weight: usize,
    pub score: &'a Value,
    pub done: usize,
    pub total: usize,
}

pub(super) fn n(x: usize) -> String {
    let s = x.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub(crate) fn point(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v["score"].as_f64())
}

pub(crate) fn mean(v: &Value) -> String {
    point(v).map_or_else(|| "대기".into(), |x| format!("{x:.1}"))
}

pub(crate) fn five_run_mean(model: &Value) -> String {
    let done = model["complete_repeats"].as_u64().unwrap_or(0);
    if done == u64::from(crate::model_panel::REPEATS) {
        mean(&model["priority_mean"])
    } else {
        format!("확정 {done}/5")
    }
}

// For a lone input, a model may have its own full five-run mean even when
// another model is missing data. Never use different subsets in one ranking.
pub(crate) fn model_average<'a>(sample: &'a Value, id: &str, fallback: &'a Value) -> &'a Value {
    if sample["inputs"].as_u64().unwrap_or(0) > 0 {
        &sample["models"][id]["score"]
    } else {
        fallback
    }
}

pub(super) fn pct(a: usize, b: usize) -> String {
    if b == 0 {
        "해당 없음".to_string()
    } else {
        format!("{:.1}%", a as f64 * 100. / b as f64)
    }
}

fn chart(v: &Value) -> String {
    let Some(score) = point(v) else {
        return String::new();
    };
    let start = score.clamp(0., 10.) * 10.;
    format!(
        r#"<span class="rail exact" aria-hidden="true"><i style="left:{start:.2}%"></i></span>"#
    )
}

pub(crate) fn render<'a>(out: &mut String, entries: impl IntoIterator<Item = Row<'a>>) {
    render_rows(out, entries.into_iter().map(|row| (row, "")), false, false);
}

pub(super) fn render_panel<'a>(
    out: &mut String,
    operational: bool,
    entries: impl IntoIterator<Item = (Row<'a>, &'a str)>,
) {
    render_rows(out, entries, true, operational);
}

// The model panel includes per-input records. Dataset summaries use the chart alone.
fn render_rows<'a>(
    out: &mut String,
    entries: impl IntoIterator<Item = (Row<'a>, &'a str)>,
    panel: bool,
    operational: bool,
) {
    let model_label = if panel { "등록 모델" } else { "모델" };
    let count_label = if operational {
        "반영 입력 / 등록 입력"
    } else if panel {
        "확정 회차 / 등록 회차"
    } else {
        "근거 확보 / 등록 회차"
    };
    write!(out,r#"<div class="chart" role="table" aria-label="평가 요청 모델별 검토 우선순위">
        <div class="model chart-head" role="row"><span role="columnheader">{model_label}</span><span role="columnheader">가중치</span>
            <span role="columnheader" class="scale"><span class="sr-only">10점 척도</span><b>0</b><b>2</b><b>4</b><b>6</b><b>8</b><b>10</b></span>
            <span role="columnheader">평균 점수</span><span role="columnheader">{count_label}</span></div>"#).unwrap();
    let mut any_score = false;
    for (
        index,
        (
            Row {
                label,
                weight,
                score,
                done,
                total,
            },
            id,
        ),
    ) in entries.into_iter().enumerate()
    {
        let label = esc(label);
        let fraction = pct(done, total);
        let value = mean(score);
        any_score |= point(score).is_some();
        let id_line = if panel && !id.is_empty() && esc(id) != label {
            format!(r#"<code class="model-id">{}</code>"#, esc(id))
        } else {
            String::new()
        };
        let coverage = if panel && !operational && done < total {
            format!(
                r##"<a class="drill" href="#gaps-{index}" aria-label="{label} 점수 확정률 {fraction}, 미확정 평가 입력 보기" title="미확정 평가 입력 보기"><span>{fraction}</span><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4l9 8m-7 0h7V5"/></svg></a>"##
            )
        } else {
            format!("<span>{fraction}</span>")
        };
        write!(out,r#"<div class="model" role="row"><strong role="rowheader">{label}{id_line}</strong>
            <span role="cell" class="weight">{weight}%</span><span role="cell" class="range">{}</span>
            <span role="cell" class="figure">{value}</span><span role="cell" class="coverage">{} <small>/ {}</small>{coverage}</span></div>"#,
            chart(score),n(done),n(total)).unwrap();
    }
    out.push_str("</div>");
    if any_score {
        out.push_str(r#"<div class="legend"><span class="legend-key"><i></i>평균 점수</span><p>모델 비중은 입력별 점수를 계산할 때 적용합니다.</p></div>"#);
    }
}
