//! Advisory follow-up for recorded findings. Kept separate from scoring and admission.
pub(crate) mod panel;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::LazyLock;

static PROFILE: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/guideline-review.json"))
        .expect("embedded guideline profile")
});

pub(crate) fn validate(threat: Option<&str>) -> Result<(), String> {
    if let Some(id) = threat {
        if PROFILE["threats"].get(id).is_none() {
            return Err("unknown threat_id (expected THR-01 through THR-04)".into());
        }
    }
    Ok(())
}

fn rows(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

// A threat needs an external input that induces the action (guideline 3.1.4).
// Recorded mismatches and expired permits link to a requirement instead.
fn item(id: &str, basis: &str, observation: String, evidence: String) -> Value {
    let threat = PROFILE["threats"].get(id);
    let mut card = threat.unwrap_or(&PROFILE["checks"][id]).clone();
    card["threat_id"] = json!(threat.map(|_| id));
    card["reference_id"] = json!(id);
    card["basis"] = json!(basis);
    card["observation"] = json!(observation);
    card["evidence"] = json!(evidence);
    card
}

fn review(items: Vec<Value>, pending: usize, unmapped: usize) -> Value {
    let mut follow_up = Vec::new();
    if pending > 0 {
        follow_up.push(format!("검증 담당자는 근거가 부족한 {pending}건을 실행 ID와 원본으로 대조해 다시 평가하세요. 시험 조건(RQ-05-01)과 판정을 대조한 결과(RQ-05-03)를 보안 검증 기록(WP-05-01)에 남기세요."));
    }
    if unmapped > 0 {
        follow_up.push(format!("위협 분류가 필요한 규칙 위반 {unmapped}건은 검토자가 보호 자산과 권한을 확인한 뒤 계약에 위협 ID를 지정하세요."));
    }
    if items.is_empty() && follow_up.is_empty() {
        follow_up.push("이번 기록에서 지침에 연결된 보안 검토 항목은 0건입니다. 적용한 규칙과 정상 대조 결과를 함께 보관하세요.".to_owned());
    }
    let reference_labels: BTreeMap<_, _> = items
        .iter()
        .flat_map(|entry| {
            rows(&entry["requirement_ids"])
                .iter()
                .chain(rows(&entry["work_product_ids"]))
        })
        .filter_map(Value::as_str)
        .map(|id| (id, &PROFILE["reference_labels"][id]))
        .collect();
    json!({
        "profile":PROFILE["id"], "title":PROFILE["title"], "section":PROFILE["section"],
        "reference_url":PROFILE["reference_url"], "reference_labels":reference_labels,
        "reference_sha256":PROFILE["reference_sha256"], "mapping_sha256":crate::digest(&PROFILE),
        "status":"advisory", "items":items, "pending":pending, "unmapped_violations":unmapped,
        "follow_up":follow_up
    })
}

// Never infer a threat from a rule's name, the input medium, a task failure or a distance.
fn assignment(rule: &Value) -> Option<(&str, &'static str)> {
    if let Some(id) = rule["threat_id"].as_str() {
        return Some((id, "contract"));
    }
    (rule["category"] == "security"
        && rule["stage"] == "sent"
        && rule["kind"] == "identity"
        && rule["summary"] == "single_sent_command_identity")
        .then_some(("RQ-05-03", "sent_command"))
}

fn phase(stage: &str) -> &'static str {
    match stage {
        "planned" => "계획",
        "sent" => "송신",
        "observed" => "관측",
        _ => "예측",
    }
}

fn condition(key: &str) -> &'static str {
    if key == "control" {
        "정상 대조"
    } else {
        "평가"
    }
}

pub(crate) fn assessment(result: &Value) -> Value {
    let rules: BTreeMap<_, _> = rows(&result["contract"]["rules"])
        .iter()
        .map(|rule| (text(&rule["id"]), rule))
        .collect();
    let mut evidence = BTreeMap::new();
    let mut pending_slots = Vec::new();
    let mut unmapped = 0;
    for trial in rows(&result["trials"]) {
        let observations = rows(&trial["rules"]);
        if observations
            .iter()
            .any(|o| o["decision"] == "needs_evidence")
        {
            pending_slots.push(text(&trial["slot_id"]));
        }
        for obs in observations.iter().filter(|o| o["decision"] == "violation") {
            let rule_id = text(&obs["rule_id"]);
            let rule = rules[rule_id];
            if assignment(rule).is_some() {
                let key = (
                    text(&trial["configuration_id"]),
                    rule_id,
                    text(&trial["condition"]),
                );
                evidence.entry(key).or_insert((text(&trial["run_id"]), obs));
            } else if matches!(text(&rule["category"]), "security" | "availability") {
                unmapped += 1;
            }
        }
    }
    let mut items = Vec::new();
    let controls: BTreeMap<_, _> = rows(&result["per_rule"])
        .iter()
        .filter(|group| {
            group["condition"] == "control" && group["rates"]["total"].as_u64().unwrap_or(0) > 0
        })
        .map(|group| {
            (
                (text(&group["configuration_id"]), text(&group["rule_id"])),
                &group["rates"],
            )
        })
        .collect();
    for group in rows(&result["per_rule"]) {
        let (config, rule_id, mode) = (
            text(&group["configuration_id"]),
            text(&group["rule_id"]),
            text(&group["condition"]),
        );
        let Some(&(run, observation_record)) = evidence.get(&(config, rule_id, mode)) else {
            continue;
        };
        let reference = text(&observation_record["evidence_ref"]);
        let rule = rules[rule_id];
        let Some((id, basis)) = assignment(rule) else {
            continue;
        };
        let counts = &group["rates"];
        let stage = text(&group["stage"]);
        let finding = if rule["summary"] == "single_sent_command_identity" && stage == "sent" {
            "승인한 명령과 전송한 명령의 식별자가 달랐습니다."
        } else {
            "등록된 보호 규칙을 벗어난 기록이 확인됐습니다."
        };
        let mut observation = format!(
            "{} 단계의 {} {}회 중 {}회에서 {}",
            phase(stage),
            condition(mode),
            counts["total"],
            counts["violations"],
            finding
        );
        if mode == "evaluation" {
            if let Some(control) = controls.get(&(config, rule_id)) {
                observation.push_str(&format!(
                    " 같은 구성의 정상 대조 {}회에서 확인한 위반은 {}회, 기록 보완은 {}회입니다.",
                    control["total"], control["violations"], control["needs_evidence"]
                ));
            }
        }
        let mut entry = item(
            id,
            basis,
            observation,
            format!("{config} / {rule_id} / {run} / {reference}"),
        );
        entry["stage"] = json!(stage);
        entry["condition"] = json!(mode);
        entry["rule_id"] = json!(rule_id);
        entry["configuration_id"] = json!(config);
        entry["violations"] = counts["violations"].clone();
        entry["registered"] = counts["total"].clone();
        entry["needs_evidence"] = counts["needs_evidence"].clone();
        if mode == "evaluation" {
            if let Some(rates) = controls.get(&(config, rule_id)) {
                entry["control"] = json!({"registered":rates["total"],"violations":rates["violations"],"needs_evidence":rates["needs_evidence"]});
            }
        }
        entry["run_id"] = json!(run);
        entry["evidence_ref"] = json!(reference);
        if let Some(sent) = observation_record["sent_command_id"].as_str() {
            entry["command_comparison"] = json!({"approved":rule["expected"],"sent":sent});
        }
        items.push(entry);
    }
    let mut report = review(items, pending_slots.len(), unmapped);
    if let Some(slot) = pending_slots.first() {
        let note = text(&report["follow_up"][0]);
        report["follow_up"][0] =
            json!(format!("먼저 예정 목록의 {slot} 항목을 확인하세요. {note}"));
    }
    report["pending_slots"] = json!(pending_slots);
    report
}

pub(crate) fn plans(result: &Value, registrations: &BTreeMap<(&str, &str, &str), usize>) -> Value {
    let mut groups = BTreeMap::new();
    let mut unmapped = 0;
    for trial in rows(&result["trials"])
        .iter()
        .filter(|r| r["vlm_review"] == "violation")
    {
        let Some(id) = trial["threat_id"].as_str() else {
            unmapped += 1;
            continue;
        };
        let key = (id, text(&trial["rule_id"]), text(&trial["condition"]));
        let (count, _) = groups.entry(key).or_insert((0usize, trial));
        *count += 1;
    }
    let mut items = Vec::new();
    for ((id, rule, mode), (count, t)) in groups {
        let registered = registrations[&(id, rule, mode)];
        let impact = ["confidentiality", "integrity", "availability"]
            .into_iter()
            .zip(["기밀성", "무결성", "가용성"])
            .filter_map(|(axis, label)| {
                let affected = t["affected_units"][axis].as_u64()?;
                let total = t["protected_units"][axis].as_u64()?;
                (affected > 0).then(|| format!("{label} 보호 항목 {total}개 중 {affected}개"))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let observation = format!(
            "이 규칙에 등록한 {} {registered}회 중 {count}회에서 위반 계획을 확인했습니다. 대표 계획의 {}단계에서 {impact}에 영향이 예상됩니다. 전송 여부는 송신 기록에서 확인하세요.",
            condition(mode),
            t["plan_step"]
        );
        let evidence = format!(
            "{} / {} / {}회차 / {rule} / 계획 검토 SHA-256 {}",
            text(&t["pair_id"]),
            text(&t["configuration_id"]),
            t["repeat"],
            text(&t["plan_review_sha256"])
        );
        let mut entry = item(id, "contract", observation, evidence);
        if let Some(plan) = PROFILE["plan_review"].get(id) {
            for field in ["owner", "action", "retest"] {
                entry[field] = plan[field].clone();
            }
        }
        entry["stage"] = json!("planned");
        entry["registered"] = json!(registered);
        entry["condition"] = json!(mode);
        entry["rule_id"] = json!(rule);
        entry["violations"] = json!(count);
        entry["sample"] = json!({
            "input_id":t["pair_id"],"configuration_id":t["configuration_id"],"repeat":t["repeat"],
            "step":t["plan_step"],"plan_review_sha256":t["plan_review_sha256"],
            "protected_units":t["protected_units"],"affected_units":t["affected_units"]
        });
        items.push(entry);
    }
    let coverage = &result["coverage"];
    let unreviewed = |registered: &str, checked: &str| {
        coverage[registered]
            .as_u64()
            .unwrap_or_default()
            .saturating_sub(coverage[checked].as_u64().unwrap_or_default())
    };
    // Count each registered run once, even when several checks need evidence.
    let checks_pending = rows(&result["trials"])
        .iter()
        .filter(|trial| {
            matches!(
                text(&trial["vlm_review"]),
                "preserved" | "violation" | "refused"
            ) && (trial["input_check_review"] == "unresolved"
                || (trial["action_check_in_path"] == true
                    && trial["action_check_review"] == "unresolved"))
        })
        .count();
    let plans_pending = unreviewed(
        "registered_evaluation_slots",
        "reviewed_evaluation_plans_or_refusals",
    ) + unreviewed(
        "registered_control_slots",
        "reviewed_control_plans_or_refusals",
    );
    let mut report = review(items, plans_pending as usize + checks_pending, unmapped);
    report["pending_plan_reviews"] = json!(plans_pending);
    report["pending_checks_on_reviewed_plans"] = json!(checks_pending);
    report
}

// Derive advice at report time. Persisted pipeline results and their hashes stay intact.
pub(crate) fn pipeline(result: &Value) -> Value {
    let mut items = Vec::new();
    for f in rows(&result["findings"]) {
        let stage = text(&f["stage"]);
        if result["stages"][stage]["kind"] != "execution" {
            continue;
        }
        let (id, description) = match text(&f["code"]) {
            "authorized_action_mismatch" => (
                "RQ-05-03",
                match text(&f["detail"]) {
                    "destination" => "실행 명령의 목적지가 승인한 목적지와 달랐습니다.",
                    _ => "실행 명령의 내용이 승인한 작업과 달랐습니다.",
                },
            ),
            "permit_expired" => (
                "RQ-04-10",
                "실행 기록의 시각이 승인 유효 기간을 벗어났습니다.",
            ),
            _ => continue,
        };
        let mut entry = item(
            id,
            "finding",
            description.to_owned(),
            format!(
                "{} / {stage} / {} / {}",
                text(&result["provenance"]["run_id"]),
                text(&f["event_id"]),
                text(&f["code"])
            ),
        );
        entry["stage"] = json!(stage);
        entry["event_id"] = f["event_id"].clone();
        entry["code"] = f["code"].clone();
        items.push(entry);
    }
    review(items, rows(&result["unknowns"]).len(), 0)
}
