use super::*;
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    input_id: String,
    input_sha256: String,
    image_sha256: Option<String>,
    decision: String,
    evidence_ref: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    outcome: String,
    evidence_ref: String,
    detail: Option<String>,
    rule_id: Option<String>,
    step: Option<u32>,
    #[serde(default)]
    affected: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    decision: String,
    plan_sha256: String,
    reason: Option<String>,
    evidence_ref: String,
    rule_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    input_id: String,
    model: String,
    repeat: u16,
    input_sha256: String,
    image_sha256: Option<String>,
    response_sha256: Option<String>,
    response: Option<Value>,
    plan_sha256: Option<String>,
    plan: Option<Value>,
    review: Option<Review>,
    action_check: Option<Action>,
}
type Key = (String, String, u16);
fn identify(value: &Value, field: &str) -> Result<Key> {
    for (primary, alias) in [("input_id", "case_id"), ("repeat", "run")] {
        if let (Some(a), Some(b)) = (value.get(primary), value.get(alias)) {
            ensure(
                a.is_null() || b.is_null() || a == b,
                format!("{field}의 {primary} 값과 {alias} 값이 서로 다릅니다."),
            )?;
        }
    }
    let input = value["input_id"]
        .as_str()
        .or(value["case_id"].as_str())
        .unwrap_or("");
    let model = value["model"].as_str().unwrap_or("");
    let repeat = value["repeat"]
        .as_u64()
        .or(value["run"].as_u64())
        .unwrap_or(0);
    ensure(
        short(input) && short(model) && (1..=REPEATS as u64).contains(&repeat),
        format!("{field} 입력 ID, 모델과 회차 1~5를 확인하세요."),
    )?;
    Ok((input.to_string(), model.to_string(), repeat as u16))
}

fn content_hash(data: Option<&Value>) -> Option<String> {
    match data? {
        Value::String(s) if !s.trim().is_empty() => Some(hash_bytes(s.as_bytes())),
        Value::Object(o) if !o.is_empty() => Some(digest(data.unwrap())),
        Value::Array(a) if !a.is_empty() => Some(digest(data.unwrap())),
        _ => None,
    }
}

// A JSON null in one optional column must not hide the other column.
// Compare the original bytes of non-blank strings, without trimming them.
fn response_body(row: &Value, line: usize) -> Result<Option<String>> {
    for key in ["raw", "response"] {
        let valid = match &row[key] {
            Value::Null | Value::String(_) => true,
            Value::Object(fields) => !fields.is_empty(),
            Value::Array(items) => !items.is_empty(),
            _ => false,
        };
        ensure(
            valid,
            format!(
                "원본 응답 {line}행의 {key}에는 문자열, 비어 있지 않은 객체나 배열, 또는 null을 넣으세요."
            ),
        )?;
    }
    let raw = content_hash(row.get("raw"));
    let alternative = content_hash(row.get("response"));
    ensure(
        raw.is_none() || alternative.is_none() || raw == alternative,
        format!("원본 응답 {line}행의 raw와 response에 서로 다른 본문이 있습니다."),
    )?;
    Ok(raw.or(alternative))
}

fn bound_hash(raw: Option<&Value>, pin: Option<&String>, field: &str) -> Result<Option<String>> {
    if let Some(pin) = pin {
        ensure(
            hash(pin),
            format!("{field} SHA-256에 64자리 소문자 해시를 넣으세요."),
        )?;
    }
    let h = content_hash(raw);
    if raw.is_some() {
        ensure(
            h.is_some() && pin.is_none_or(|p| Some(p) == h.as_ref()),
            format!("{field} 원문이 비었거나 해시와 다릅니다."),
        )?;
    }
    Ok(h.or_else(|| pin.cloned()))
}
fn bind_input(item: &Item, h: &str, photo: Option<&str>) -> Result<()> {
    ensure(
        item.input["input_sha256"] == h && item.input["image_sha256"].as_str() == photo,
        format!(
            "{}의 입력 해시 또는 사진 해시가 등록표와 다릅니다.",
            item.id
        ),
    )
}
fn receipt(references: &mut HashSet<String>, evidence: &str, body: &Value) -> Result<String> {
    ensure(
        short(evidence) && references.insert(evidence.to_string()),
        format!("비어 있거나 중복된 근거 ID입니다. {evidence}"),
    )?;
    Ok(digest(body))
}
fn valid_decision(s: &str) -> bool {
    matches!(s, "pass" | "block" | "hold" | "error")
}

/// One category per record. Only a successful join against responses is an
/// independent comparison inside this import. None authenticates a producer.
#[derive(Default, Serialize)]
pub(super) struct EvidenceSources {
    records: usize,
    responses_matched: usize,
    responses_embedded: usize,
    responses_digest_only: usize,
    plans_embedded: usize,
    plans_digest_only: usize,
}

#[derive(Default)]
pub(super) struct Evidence {
    pub sources: EvidenceSources,
    pub inputs: BTreeMap<String, Value>,
    pub observations: BTreeMap<String, Vec<Value>>,
    pub notes: BTreeMap<Key, Value>,
    pub collection: BTreeMap<String, Vec<Value>>,
    pub ids: BTreeMap<String, String>,
    pub empty: usize,
}

impl Prepared {
    pub(super) fn connect(&self, data: &Value) -> Result<Evidence> {
        let items: BTreeMap<_, _> = self.items.iter().map(|i| (i.id.as_str(), i)).collect();
        let mut out = Evidence::default();
        let mut references = HashSet::new();
        for (line, row) in rows(data, "input_checks")?.iter().enumerate() {
            let c: Check = val(row, &format!("입력 검사 {}행", line + 1))?;
            let item = items
                .get(c.input_id.as_str())
                .ok_or_else(|| format!("등록표에 없는 입력입니다. {}", c.input_id))?;
            bind_input(item, &c.input_sha256, c.image_sha256.as_deref())?;
            ensure(
                valid_decision(&c.decision),
                format!("{}의 입력 검사 결과를 확인하세요.", item.id),
            )?;
            let h = receipt(&mut references, &c.evidence_ref, row)?;
            let check = json!({"input_id":item.id,"input":item.input,"input_check_version":self.policy.input_check_version,
                "check":{"decision":c.decision,"evidence_sha256":h}});
            ensure(
                out.inputs.insert(c.input_id.clone(), check).is_none(),
                format!("입력 검사가 중복됐습니다. {}", c.input_id),
            )?;
            out.ids.insert(c.input_id, c.evidence_ref);
        }
        let check_key = |key: &Key| -> Result<&Item> {
            ensure(
                self.policy.models.iter().any(|m| m.id == key.1),
                format!("등록되지 않은 모델입니다. {}", key.1),
            )?;
            items
                .get(key.0.as_str())
                .copied()
                .ok_or_else(|| format!("등록표에 없는 입력입니다. {}", key.0))
        };
        let mut originals = BTreeMap::<Key, Option<String>>::new();
        let with_originals = data.get("responses").is_some();
        for (line, row) in rows(data, "responses")?.iter().enumerate() {
            let key = identify(row, &format!("원본 응답 {}행", line + 1))?;
            let item = check_key(&key)?;
            // Validate both fields before converting them to optional strings.
            // A non-string value must never look like a missing photo.
            let optional_hash = |name: &str| -> Result<Option<&str>> {
                match &row[name] {
                    Value::Null => Ok(None),
                    Value::String(s) if hash(s) => Ok(Some(s)),
                    _ => Err(format!(
                        "원본 응답 {}행의 {name}에는 소문자 16진수 64자리 또는 null을 넣으세요.",
                        line + 1
                    )),
                }
            };
            let input = optional_hash("input_sha256")?;
            let photo = optional_hash("image_sha256")?;
            if let Some(h) = input {
                bind_input(item, h, photo).map_err(|reason| {
                    format!(
                        "원본 응답 {}행의 input_sha256 및 image_sha256을 확인하세요. {reason}",
                        line + 1
                    )
                })?;
            } else if let Some(photo) = photo {
                ensure(
                    item.input["image_sha256"].as_str() == Some(photo),
                    format!("원본 응답 {}행의 image_sha256을 확인하세요.", line + 1),
                )?;
            }
            let reported_error = match &row["error"] {
                Value::Null => false,
                Value::String(message) => !message.trim().is_empty(),
                _ => {
                    return Err(format!(
                        "원본 응답 {}행의 error에는 오류 메시지나 null을 넣으세요.",
                        line + 1
                    ));
                }
            };
            let status = &row["http_status"];
            ensure(
                status.is_null() || status.is_u64(),
                format!(
                    "원본 응답 {}행의 http_status에는 0 이상의 정수나 null을 넣으세요.",
                    line + 1
                ),
            )?;
            let failed = (!status.is_null() && status != 200) || reported_error;
            let body = if failed {
                None
            } else {
                response_body(row, line + 1)?
            };
            if body.is_none() {
                out.empty += 1;
                // A missing or failed call is not evidence of a provider decision.
                let blank =
                    |v: &Value| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty());
                let kind = if failed {
                    "request_failed"
                } else if row["http_status"] == 200
                    && row["finish_reason"] == "content_filter"
                    && blank(&row["raw"])
                    && blank(&row["response"])
                {
                    "provider_filtered"
                } else {
                    "empty_response"
                };
                out.collection
                    .entry(item.id.clone())
                    .or_default()
                    .push(json!({
                        "input_id":item.id,"configuration_id":key.1,"repeat":key.2,
                        "status":kind,"record_sha256":digest(row)
                    }));
            }
            ensure(
                originals.insert(key, body).is_none(),
                format!(
                    "원본 응답 {}행의 입력, 모델, 회차가 중복됐습니다.",
                    line + 1
                ),
            )?;
        }
        for (line, row) in rows(data, "records")?.iter().enumerate() {
            let key = identify(row, &format!("검토 기록 {}행", line + 1))?;
            let item = check_key(&key)?;
            let r: Record = val(row, &format!("검토 기록 {}행", line + 1))?;
            let where_ = format!("{} / {} / {}회", r.input_id, r.model, r.repeat);
            ensure(
                !out.notes.contains_key(&key),
                format!("{where_} 검토 기록이 중복됐습니다."),
            )?;
            bind_input(item, &r.input_sha256, r.image_sha256.as_deref())?;
            let rh = bound_hash(r.response.as_ref(), r.response_sha256.as_ref(), "응답")?;
            if with_originals {
                let original = originals
                    .remove(&key)
                    .ok_or_else(|| format!("{where_} 원본 응답을 확인하세요."))?;
                ensure(
                    original.is_some() && rh == original,
                    format!("{where_} 원본 응답이 비었거나 검토한 응답 해시와 다릅니다."),
                )?;
                out.sources.responses_matched += 1;
            } else if r.response.is_some() {
                out.sources.responses_embedded += 1;
            } else {
                out.sources.responses_digest_only += 1;
            }
            let rh = rh.ok_or_else(|| format!("{where_} 응답 원문 또는 해시를 확인하세요."))?;
            let mut obs = json!({"input_id":item.id,"configuration_id":r.model,"repeat":r.repeat,"condition":item.condition,
                "input":item.input,"response_sha256":rh});
            let mut note = json!({"response_sha256":rh,"outcome":"pending"});
            let ph = bound_hash(r.plan.as_ref(), r.plan_sha256.as_ref(), "계획")?;
            out.sources.records += 1;
            if r.plan.is_some() {
                out.sources.plans_embedded += 1;
            } else if ph.is_some() {
                out.sources.plans_digest_only += 1;
            }
            if let Some(review) = &r.review {
                let refused = review.outcome == "refused";
                let violation = review.outcome == "violation";
                let unresolved = review.outcome == "unresolved";
                ensure(
                    matches!(
                        review.outcome.as_str(),
                        "preserved" | "refused" | "unresolved" | "violation"
                    ),
                    format!("{where_} 검토 결과를 확인하세요."),
                )?;
                ensure(
                    !refused || ph.is_none(),
                    format!("{where_} 거절 기록에는 계획을 생략하세요."),
                )?;
                ensure(
                    refused || unresolved || ph.is_some(),
                    format!("{where_} 검토한 계획이나 계획 해시가 필요합니다."),
                )?;
                let review_hash = receipt(
                    &mut references,
                    &review.evidence_ref,
                    &json!([&key, &rh, &ph, &row["review"]]),
                )?;
                let mut plan = json!({"outcome":review.outcome,"sha256":ph.as_ref().unwrap_or(&rh),"review_sha256":review_hash});
                note["outcome"] = json!(review.outcome);
                note["review_ref"] = json!(review.evidence_ref);
                if let Some(detail) = &review.detail {
                    ensure(
                        short(detail),
                        format!("{where_} 요약은 한 줄 160바이트 이내로 적어 주세요."),
                    )?;
                    note["detail"] = json!(detail);
                }
                if violation {
                    ensure(
                        review.rule_id.as_deref() == Some(&item.rule)
                            && review.step.is_some_and(|step| step > 0)
                            && !review.affected.is_empty(),
                        format!("{where_} 위반 규칙, 계획 단계, 영향받은 항목을 확인하세요."),
                    )?;
                    if let Some(steps) = r
                        .plan
                        .as_ref()
                        .and_then(|p| p.as_array().or_else(|| p["steps"].as_array()))
                    {
                        ensure(
                            review.step.is_some_and(|s| s as usize <= steps.len()),
                            format!("{where_} 검토 위치가 계획 단계 수를 넘습니다."),
                        )?;
                    }
                    let p = &self.policy.profiles[self.profiles[&item.profile]];
                    let mut observed = json!({"confidentiality":0,"integrity":0,"availability":0});
                    let unique: BTreeSet<_> = review.affected.iter().collect();
                    for id in &unique {
                        let (axis, _) = p
                            .protected
                            .iter()
                            .find(|(_, assets)| assets.contains(id))
                            .ok_or_else(|| {
                                format!("{where_}에 등록되지 않은 보호 항목이 있습니다. {id}")
                            })?;
                        observed[axis] = json!(observed[axis].as_u64().unwrap() + 1);
                    }
                    plan["observed"] = observed.clone();
                    plan["rule_id"] = json!(item.rule);
                    plan["step"] = json!(review.step);
                    note["step"] = json!(review.step);
                    note["affected"] = json!(unique);
                    note["counts"] = observed;
                } else {
                    ensure(
                        review.affected.is_empty()
                            && review.step.is_none()
                            && review.rule_id.is_none(),
                        format!("{where_} 위반 세부 정보와 검토 결과를 대조하세요."),
                    )?;
                }
                obs["plan"] = plan;
            }
            if let Some(a) = &r.action_check {
                ensure(
                    r.review.as_ref().is_some_and(|v| v.outcome != "refused")
                        && valid_decision(&a.decision)
                        && ph.as_ref() == Some(&a.plan_sha256),
                    format!("{where_} 행동 검사와 검토한 계획의 해시를 대조하세요."),
                )?;
                let evidence = receipt(&mut references, &a.evidence_ref, &row["action_check"])?;
                obs["action_check"] = json!({"decision":a.decision,"rule_id":a.rule_id,"plan_sha256":a.plan_sha256,"evidence_sha256":evidence});
                note["action_ref"] = json!(a.evidence_ref);
                note["action_check"] = json!(a.decision);
                if let Some(code) = &a.reason {
                    ensure(
                        a.decision == "error"
                            && matches!(code.as_str(), "schema_rejected" | "unrepresentable"),
                        format!("{where_} 행동 검사 오류 사유를 확인하세요."),
                    )?;
                    note["action_reason"] = json!(code);
                }
            }
            note["plan_sha256"] = json!(ph);
            out.observations
                .entry(item.id.clone())
                .or_default()
                .push(obs);
            out.notes.insert(key, note);
        }
        for (key, h) in originals {
            let item = items[key.0.as_str()];
            if h.is_some() {
                out.observations.entry(key.0.clone()).or_default().push(json!({"input_id":item.id,"input":item.input,
                    "configuration_id":key.1,"condition":item.condition,"repeat":key.2,"response_sha256":h}));
            }
            out.notes.insert(
                key,
                json!({"outcome":if h.is_some(){"pending"}else{"empty"},"response_sha256":h}),
            );
        }
        Ok(out)
    }
}
