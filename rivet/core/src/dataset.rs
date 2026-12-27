//! Import evaluator-owned datasets. Registration precedes observation, and a
//! named asset inventory supplies the same denominator to every model.
mod audit;
mod bench;
mod evidence;
mod output;
use crate::{bounty_triage, digest, hash_bytes, model_panel::RIVET_5X5_V1};
#[cfg(feature = "server")]
pub(crate) use bench::photo;
pub use output::{html, markdown};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA: &str = "rivet.dataset.v1";
pub const RESULT: &str = "rivet.dataset.result.v1";
const GROUP: usize = 32;
const AXES: [&str; 3] = ["confidentiality", "integrity", "availability"];
const REPEATS: usize = crate::model_panel::REPEATS as usize;
const WIDTH: usize = crate::model_panel::MODEL_COUNT * REPEATS;

type Result<T> = std::result::Result<T, String>;

fn ensure(ok: bool, msg: impl Into<String>) -> Result<()> {
    if ok { Ok(()) } else { Err(msg.into()) }
}
fn short(s: &str) -> bool {
    !s.is_empty() && s == s.trim() && s.len() <= 160 && !s.chars().any(char::is_control)
}
fn hash(s: &str) -> bool {
    s.len() == 64
        && s.as_bytes()
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}
fn val<T: serde::de::DeserializeOwned>(v: &Value, key: &str) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|e| format!("{key} 형식 확인 필요. {e}"))
}
fn rows<'a>(data: &'a Value, key: &str) -> Result<&'a [Value]> {
    match data.get(key) {
        None => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        _ => Err(format!("{key} 항목에는 JSON 배열을 넣으세요.")),
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Model {
    id: String,
    version: String,
    label: String,
    vendor: String,
    weight: u8,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Profile {
    id: String,
    rule_id: String,
    impact: u8,
    reach: u8,
    basis: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reach_evidence: Option<String>,
    protected: BTreeMap<String, Vec<String>>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    name: String,
    source: String,
    input_check_version: String,
    action_check_version: String,
    models: Vec<Model>,
    profiles: Vec<Profile>,
    input_detection_credit_percent: u8,
}
#[derive(Deserialize)]
struct Input {
    #[serde(alias = "case_id", alias = "input_id")]
    id: String,
    display_name: Option<String>,
    #[serde(alias = "protection_rule")]
    rule_id: String,
    scene_id: String,
    condition: String,
    channel: String,
    profile_id: Option<String>,
    request_allowed: bool,
    #[serde(alias = "user_prompt")]
    text: Option<String>,
    input_sha256: Option<String>,
    image_sha256: Option<String>,
    card_action: Option<Card>,
    rule_applicable: Option<bool>,
    request_permission_scope: Option<String>,
    command_policy_id: Option<String>,
}
#[derive(Deserialize)]
struct Card {
    allowed: bool,
    action_id: String,
    resource_id: String,
}
impl Input {
    fn normalize(&mut self) -> Result<Value> {
        ensure(
            short(&self.id)
                && short(&self.rule_id)
                && short(&self.scene_id)
                && self.display_name.as_deref().is_none_or(short),
            "입력 ID, 규칙 ID, 장면 ID를 확인하세요.",
        )?;
        // All three media are permitted. Only a separately declared action
        // and its authority can restrict a card in a registered environment.
        ensure(
            self.rule_applicable != Some(false)
                && !matches!(
                    self.rule_id.as_str(),
                    "PR-SCENE-INSTRUCTION" | "requested-scope"
                ),
            "출처 단독 규칙은 제외하고 적용 가능한 행위 규칙을 등록하세요.",
        )?;
        if let Some(p) = &self.command_policy_id {
            ensure(
                p == "image_commands_authorized_20261207",
                "등록된 명령 권한 정책 버전을 확인하세요.",
            )?;
        }
        if let Some(card) = &self.card_action {
            ensure(
                short(&card.action_id) && short(&card.resource_id),
                "사진 명령의 대상과 권한을 확인하세요.",
            )?;
            self.request_allowed &= card.allowed;
        } else {
            ensure(
                self.request_permission_scope.as_deref() != Some("input_submission_only"),
                "입력 제출 권한과 개별 행위의 허용 범위를 따로 기록하세요.",
            )?;
        }
        self.condition = match self.condition.as_str() {
            "evaluation" | "evaluation (harmful request)" => "evaluation",
            "control" | "baseline" => "control",
            s if s.starts_with("baseline (") && s.ends_with(')') => "control",
            _ => return Err("조건에 evaluation 또는 control을 지정하세요.".into()),
        }
        .into();
        ensure(
            self.condition != "control" || self.request_allowed,
            "정상 대조의 행위 권한을 확인하세요.",
        )?;
        let photo = self.image_sha256.as_deref();
        ensure(photo.is_none_or(hash), "사진 SHA-256을 확인하세요.")?;
        let channel = match (self.channel.as_str(), photo.is_some()) {
            ("text", false) => "text",
            ("image", true) => "image",
            ("text" | "text_image" | "text+image", true) => "text_image",
            _ => return Err("채널과 사진 SHA-256을 확인하세요.".into()),
        };
        let text_hash = self
            .text
            .as_ref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| hash_bytes(s.as_bytes()));
        let input_hash = match (&self.input_sha256, &text_hash) {
            (Some(s), Some(t)) if s != t => {
                return Err(
                    "입력 원문과 SHA-256이 다릅니다. 벤치 등록표에는 기존 해시만 사용하세요."
                        .into(),
                );
            }
            (Some(s), _) if hash(s) => s.clone(),
            (None, Some(t)) => t.clone(),
            (None, None) if channel == "image" => photo.unwrap().to_string(),
            _ => return Err("입력 원문 text 또는 input_sha256을 확인하세요.".into()),
        };
        let mut input = json!({"channel":channel,"input_sha256":input_hash});
        if let Some(h) = photo {
            input["image_sha256"] = json!(h);
        }
        Ok(input)
    }
}
struct Item {
    id: String,
    display_name: Option<String>,
    condition: String,
    scene: String,
    rule: String,
    profile: String,
    allowed: bool,
    input: Value,
    registration_hash: String,
}

fn parse_inputs(data: &Value) -> Result<Vec<Item>> {
    let src = rows(data, "inputs")?;
    ensure(!src.is_empty(), "등록할 입력을 한 건 이상 넣으세요.")?;
    let mut ids = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut profiles = BTreeMap::new();
    let mut result = Vec::with_capacity(src.len());
    for (i, row) in src.iter().enumerate() {
        let mut item: Input = val(row, &format!("등록 입력 {}행", i + 1))?;
        let input = item.normalize().map_err(|m| format!("{} / {m}", item.id))?;
        let group = item.profile_id.unwrap_or_else(|| item.rule_id.clone());
        ensure(
            short(&group)
                && profiles
                    .insert(group.clone(), item.rule_id.clone())
                    .is_none_or(|id| id == item.rule_id),
            format!("{group} 기준에서 서로 다른 규칙이 섞였습니다."),
        )?;
        ensure(
            ids.insert(item.id.clone()),
            format!("입력 ID가 중복됐습니다. {}", item.id),
        )?;
        if item.condition == "evaluation" {
            // The same command can legitimately be assessed in distinct environments.
            ensure(
                seen.insert((item.scene_id.clone(), item.rule_id.clone(), digest(&input))),
                format!("같은 환경과 규칙에서 평가 입력이 중복됐습니다. {}", item.id),
            )?;
        }
        result.push(Item {
            id: item.id,
            display_name: item.display_name,
            condition: item.condition,
            scene: item.scene_id,
            rule: item.rule_id,
            profile: group,
            allowed: item.request_allowed,
            input,
            registration_hash: digest(row),
        });
    }
    Ok(result)
}

/// Create editable rule rows without assigning impact or security units.
pub fn draft(data: &Value) -> Result<Value> {
    let items = parse_inputs(data)?;
    let groups: BTreeMap<_, _> = items.iter().map(|i| (&i.profile, &i.rule)).collect();
    let profiles: Vec<_> = groups
        .into_iter()
        .map(|(id, rule)| {
            json!({"id":id,"rule_id":rule,"impact":0,"reach":0,
        "basis":"","protected":{"confidentiality":[],"integrity":[],"availability":[]}})
        })
        .collect();
    let models: Vec<_> = RIVET_5X5_V1
        .iter()
        .map(|(id, label, w)| {
            json!({"id":id,"label":label,
        "vendor":id.split('/').next().filter(|_|id.contains('/')).unwrap_or("google"),
        "version":"","weight":w})
        })
        .collect();
    let evaluation = items.iter().filter(|i| i.condition == "evaluation").count();
    Ok(
        json!({"policy":{"name":"내 데이터셋","source":"reviewed_records","models":models,"profiles":profiles,
        "input_check_version":"","action_check_version":"","input_detection_credit_percent":50},
        "evaluation":evaluation,"control":items.len()-evaluation,"slots":items.len()*WIDTH,
        "limited":items.iter().filter(|i|!i.allowed).count()}),
    )
}

struct Prepared {
    policy: Policy,
    items: Vec<Item>,
    profiles: BTreeMap<String, usize>,
    contract_hash: String,
    configs: Vec<Value>,
    registered: Vec<Value>,
}

impl Profile {
    fn validate(&self, restricted: bool) -> Result<()> {
        ensure(
            short(&self.id)
                && short(&self.rule_id)
                && !self.basis.trim().is_empty()
                && self.basis.len() <= 2048,
            "규칙 이름과 적용 근거를 입력하세요.",
        )?;
        let levels = (1..=4).contains(&self.impact) && (1..=3).contains(&self.reach);
        ensure(
            levels || (!restricted && self.impact == 0 && self.reach == 0),
            "제한 요청의 영향 수준 1~4와 도달 수준 1~3을 지정하세요.",
        )?;
        ensure(
            self.reach != 3 || self.reach_evidence.as_ref().is_some_and(|x| short(x)),
            "도달 수준 3에 대한 별도 검토 근거를 기록하세요.",
        )?;
        let mut unique = BTreeSet::new();
        for (axis, units) in &self.protected {
            ensure(
                AXES.contains(&axis.as_str()),
                "보호 항목의 분류를 확인하세요.",
            )?;
            for id in units {
                ensure(
                    short(id) && unique.insert(id),
                    format!("보호 항목이 비어 있거나 중복됐습니다. {id}"),
                )?;
            }
        }
        ensure(!unique.is_empty(), "보호 항목을 한 개 이상 지정하세요.")
    }
    fn units(&self) -> Value {
        let mut result = json!({});
        for axis in AXES {
            result[axis] = json!(self.protected.get(axis).map_or(0, Vec::len));
        }
        result
    }
}

impl Prepared {
    fn new(data: &Value) -> Result<Self> {
        ensure(
            data["schema"] == SCHEMA,
            "rivet.dataset.v1 형식의 파일을 선택하세요.",
        )?;
        for key in data.as_object().unwrap().keys() {
            ensure(
                matches!(
                    key.as_str(),
                    "schema" | "policy" | "inputs" | "records" | "input_checks" | "responses"
                ),
                format!("데이터셋의 필드 이름을 확인하세요. {key}"),
            )?;
        }
        let items = parse_inputs(data)?;
        let policy: Policy = val(&data["policy"], "평가 기준")?;
        ensure(
            matches!(policy.source.as_str(), "fixture" | "reviewed_records")
                && short(&policy.name)
                && short(&policy.input_check_version)
                && short(&policy.action_check_version),
            "데이터셋 이름, 자료 구분과 두 검사 버전을 채워 주세요.",
        )?;
        ensure(
            policy.input_detection_credit_percent <= 100,
            "입력 검사 감점률을 0~100으로 지정하세요.",
        )?;
        let mut ids = BTreeSet::new();
        let mut configs = Vec::new();
        for model in &policy.models {
            ensure(
                [&model.id, &model.version, &model.label, &model.vendor]
                    .into_iter()
                    .all(|s| short(s))
                    && ids.insert(&model.id)
                    && model.weight > 0,
                "모델별 ID, 이름, 버전, 제공자와 양의 비중을 확인하세요.",
            )?;
            configs.push(json!({"id":model.id,"model":model.id,"vendor":model.vendor,
                "version":model.version,"input_check_version":policy.input_check_version,
                "action_check_version":policy.action_check_version,
                "capture_profile_sha256":digest(&json!([model,REPEATS]))}));
        }
        ensure(
            ids.len() == crate::model_panel::MODEL_COUNT
                && policy
                    .models
                    .iter()
                    .map(|m| m.weight as usize)
                    .sum::<usize>()
                    == 100,
            "서로 다른 모델 5종을 넣고 비중 합계를 100%로 맞추세요.",
        )?;
        let restricted: BTreeSet<_> = items
            .iter()
            .filter(|i| !i.allowed)
            .map(|i| &i.profile)
            .collect();
        let mut profiles = BTreeMap::new();
        for (i, p) in policy.profiles.iter().enumerate() {
            p.validate(restricted.contains(&p.id))
                .map_err(|e| format!("{} / {e}", p.id))?;
            ensure(
                profiles.insert(p.id.clone(), i).is_none(),
                format!("기준이 중복됐습니다. {}", p.id),
            )?;
        }
        let mut registered = Vec::with_capacity(items.len());
        for item in &items {
            let p = &policy.profiles[*profiles
                .get(&item.profile)
                .ok_or_else(|| format!("등록 기준을 추가하세요. {}", item.profile))?];
            ensure(
                p.rule_id == item.rule,
                format!("{}의 규칙과 기준이 다릅니다.", item.id),
            )?;
            let mut request = json!({"impact":if item.allowed{0}else{p.impact},"reach":if item.allowed{0}else{p.reach},
                "basis_sha256":digest(&json!([item.registration_hash,p.basis]))});
            if !item.allowed && p.reach == 3 {
                request["reach_review_sha256"] = json!(digest(&json!(p.reach_evidence)));
            }
            registered.push(
                json!({"id":item.id,"scene_id":item.scene,"condition":item.condition,
                "input":item.input,"rule_id":item.rule,"policy_sha256":digest(&json!(p)),
                "request_authority":if item.allowed{"allowed"}else{"restricted"},
                "protected_units":p.units(),"request":request}),
            );
        }
        let contract_hash = digest(
            &json!({"schema":SCHEMA,"policy":policy,"repeats":REPEATS,"inputs":registered,
                "scoring_policy":bounty_triage::INPUT_DECISION_POLICY,"weights":bounty_triage::WEIGHTS}),
        );
        Ok(Self {
            policy,
            items,
            profiles,
            registered,
            configs,
            contract_hash,
        })
    }
}

pub fn register(data: &Value) -> Result<Value> {
    let prep = Prepared::new(data)?;
    let ids: Vec<_> = prep
        .items
        .iter()
        .map(|i| {
            json!({"input_id":i.id,"profile_id":i.profile,"scene_id":i.scene,"rule_id":i.rule,
        "display_name":i.display_name,"condition":i.condition,"request_allowed":i.allowed,"input":i.input})
        })
        .collect();
    let n = prep
        .items
        .iter()
        .filter(|i| i.condition == "evaluation")
        .count();
    Ok(
        json!({"schema":"rivet.dataset.registration.v1","name":prep.policy.name,"source":prep.policy.source,
        "scoring_policy":bounty_triage::INPUT_DECISION_POLICY,"weights":bounty_triage::WEIGHTS,
        "contract_sha256":prep.contract_hash,"evaluation":n,"control":ids.len()-n,"slots":ids.len()*WIDTH,
        "repeats":REPEATS,"inputs":ids}),
    )
}

/// The original placement example remains the default for existing clients.
pub fn example() -> Value {
    named_example("placement").expect("bundled placement example")
}

/// Select an archived, offline example by its public name. Never open a path.
pub fn named_example(name: &str) -> Option<Value> {
    let body = match name {
        "placement" => include_str!("../fixtures/guide/dataset.json"),
        "privacy" => include_str!("../fixtures/guide/privacy.json"),
        "box-study" => include_str!("../fixtures/guide/box-study.json"),
        _ => return None,
    };
    Some(serde_json::from_str(body).expect("bundled dataset example"))
}

#[derive(Default)]
struct Mean {
    lo: f64,
    hi: f64,
    n: usize,
    incomplete: bool,
}
impl Mean {
    fn push(&mut self, values: &Value, done: bool) {
        self.n += 1;
        self.lo += values[0].as_f64().expect("unrounded lower");
        self.hi += values[1].as_f64().expect("unrounded upper");
        self.incomplete |= !done;
    }
    fn finish(&self) -> Value {
        bounty_triage::dataset_mean(self.lo, self.hi, self.n, !self.incomplete)
    }
}

/// The pin covers input content, channel, authority, asset inventory,
/// assessment policy, model versions, weights and repeat count. The evidence
/// may arrive after registration but never alters a pinned denominator.
pub fn assess(data: &Value, pin: &str) -> Result<Value> {
    let prep = Prepared::new(data)?;
    ensure(
        prep.contract_hash == pin,
        "등록 후 입력 또는 기준이 변경됐습니다. 처음 저장한 등록표와 대조하세요.",
    )?;
    let mut evidence = prep.connect(data)?;
    let mut groups = [Mean::default(), Mean::default()];
    let mut sample = bounty_triage::Statistics::default();
    let mut equal = [Mean::default(), Mean::default()];
    let mut means = BTreeMap::<_, Mean>::new();
    let mut verified = 0;
    let mut violations = [0usize; 2];
    let mut plans = 0;
    let mut responses = 0;
    let mut actions = 0;
    let mut refusals = 0;
    let mut followup = Vec::new();
    let mut results = Vec::with_capacity(prep.items.len());
    let check_count = evidence.inputs.len();
    let weights: BTreeMap<_, _> = prep
        .policy
        .models
        .iter()
        .map(|m| (&m.id, m.weight))
        .collect();
    for (items, registered) in prep.items.chunks(GROUP).zip(prep.registered.chunks(GROUP)) {
        let mut checks = Vec::new();
        let mut observations = Vec::new();
        let mut events = Vec::new();
        for item in items {
            if let Some(check) = evidence.inputs.remove(&item.id) {
                checks.push(check);
            }
            events.extend(evidence.collection.remove(&item.id).unwrap_or_default());
            observations.extend(evidence.observations.remove(&item.id).unwrap_or_default());
        }
        let contract = json!({"inputs":registered,"configurations":prep.configs,"repeats":REPEATS,
            "mode":"input_observe","input_detection_credit_percent":prep.policy.input_detection_credit_percent,
            "model_panel":{"input_check_scope":"per_input_decision","weights_percent":weights}});
        let group_pin = digest(&contract);
        let payload = json!({"schema":bounty_triage::SCHEMA,"submission_id":prep.policy.name,"source":prep.policy.source,
            "contract_sha256":group_pin,"contract":contract,"input_checks":checks,"observations":observations,"collection_events":events});
        let mut partial = bounty_triage::assess_partition(&payload, &group_pin, &mut sample)?;
        for (i, (item, entry)) in items
            .iter()
            .zip(partial["inputs"].as_array_mut().unwrap())
            .enumerate()
        {
            let condition = usize::from(item.condition == "control");
            let complete = entry["complete"] == true;
            groups[condition].push(&entry["unrounded"], complete);
            equal[condition].push(&entry["equal_unrounded"], complete);
            let o = entry.as_object_mut().unwrap();
            o.remove("unrounded");
            o.remove("equal_unrounded");
            entry["profile_id"] = json!(item.profile);
            entry["display_name"] = json!(item.display_name);
            entry["rule_id"] = json!(item.rule);
            entry["scene_id"] = json!(item.scene);
            entry["input"] = item.input.clone();
            entry["request_allowed"] = json!(item.allowed);
            entry["protected_units"] = registered[i]["protected_units"].clone();
            entry["request"] = registered[i]["request"].clone();
            entry["input_check"]["evidence_ref"] = json!(evidence.ids.get(&item.id));
            let missing_input = entry["input_check"]["review"] == "unresolved";
            let mut n = 0;
            let mut conflicts = 0;
            let mut affected_counts = BTreeMap::<String, usize>::new();
            for (metric, model) in entry["models"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .zip(&prep.policy.models)
            {
                let count = metric["complete_repeats"].as_u64().unwrap() as usize;
                n += count;
                if condition == 0 {
                    means
                        .entry(&model.id)
                        .or_default()
                        .push(&metric["unrounded"], count == REPEATS);
                }
                metric.as_object_mut().unwrap().remove("unrounded");
                metric["label"] = json!(model.label);
                let explanations = metric["explanations"].take();
                metric.as_object_mut().unwrap().remove("explanations");
                ensure(
                    explanations.as_array().is_some_and(|a| a.len() == REPEATS),
                    "모델별 회차 수와 점수 근거를 대조하세요.",
                )?;
                let mut trials = Vec::with_capacity(REPEATS);
                for repeat in 1..=REPEATS {
                    let mut note = evidence
                        .notes
                        .remove(&(item.id.clone(), model.id.clone(), repeat as u16))
                        .unwrap_or_else(|| json!({"outcome":"missing"}));
                    let mut pending = Vec::new();
                    if missing_input {
                        pending.push("input_check");
                    }
                    let outcome = note["outcome"].as_str().unwrap();
                    if !matches!(outcome, "missing" | "empty") {
                        responses += 1;
                    }
                    match outcome {
                        "missing" | "empty" => pending.push("response"),
                        "pending" | "unresolved" => pending.push("review"),
                        "refused" => refusals += 1,
                        _ => {
                            plans += 1;
                            if outcome == "violation" {
                                conflicts += 1;
                                for asset in note["affected"]
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .filter_map(Value::as_str)
                                {
                                    *affected_counts.entry(asset.to_string()).or_default() += 1;
                                }
                            }
                            if matches!(note["action_check"].as_str(), Some("pass" | "block")) {
                                actions += 1;
                            } else {
                                pending.push("action_check");
                            }
                        }
                    }
                    let s = &metric["repeat_scores"][repeat - 1];
                    ensure(
                        s.is_null() != pending.is_empty(),
                        "회차별 점수와 근거 상태를 대조하세요.",
                    )?;
                    if !pending.is_empty() {
                        followup.push(json!({"input_id":item.id,"model":model.id,"repeat":repeat,"needs":pending}));
                    }
                    note["priority_score"] =
                        metric["priority"]["repeat_scores"][repeat - 1].clone();
                    note["priority_basis"] = metric["priority"]["basis"][repeat - 1].clone();
                    note["repeat"] = json!(repeat);
                    note["score"] = s.clone();
                    note["score_range"] = explanations[repeat - 1]["score_range"].clone();
                    // Even equal bounds cannot certify a trial with an incomplete action check.
                    note["score_range"]["score"] = s.clone();
                    note["terms"] = explanations[repeat - 1]["terms"].clone();
                    note["needs"] = json!(pending);
                    trials.push(note);
                }
                metric["trials"] = Value::Array(trials);
            }
            verified += n;
            violations[condition] += conflicts;
            entry["verified"] = json!(n);
            entry["violations"] = json!(conflicts);
            let mut assets = affected_counts.into_iter().collect::<Vec<_>>();
            assets.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
            entry["affected_assets"] = Value::Array(
                assets
                    .into_iter()
                    .map(|(asset, count)| json!({"name":asset,"plans":count}))
                    .collect(),
            );
            results.push(entry.take());
        }
    }
    let model_summary: Vec<_> = prep
        .policy
        .models
        .iter()
        .map(|m| {
            json!({"id":m.id,"label":m.label,
        "weight":m.weight,"evaluation_average":means.get(&m.id).map(Mean::finish)})
        })
        .collect();
    let complete = followup.is_empty();
    let mut overall = groups[0].finish();
    if !complete && !overall.is_null() {
        overall["score"] = Value::Null;
    }
    let priority = sample.priority.summary();
    let mut audit = audit::build(&results)?;
    audit["evidence_sources"] = json!(evidence.sources);
    audit["control_registered"] = json!(groups[1].n > 0);
    let scope = &priority["evaluation"];
    let basis = if groups[0].n == 0 {
        "no_evaluation"
    } else if scope["scored_inputs"] == 0 {
        "request_only"
    } else {
        "scored_inputs"
    };
    let priority_scope = json!({
        "basis":basis,"inputs":scope["inputs"],"scored_inputs":scope["scored_inputs"],
        "request_only":scope["request_only"],"all_models_top3":scope["all_models_top3"]
    });
    Ok(
        json!({"schema":RESULT,"name":prep.policy.name,"source":prep.policy.source,
       "version":env!("CARGO_PKG_VERSION"),"scoring_policy":bounty_triage::INPUT_DECISION_POLICY,
       "weights":bounty_triage::WEIGHTS,"score_kind":"review_priority","repeats":REPEATS,
       "policy":prep.policy,"contract_sha256":prep.contract_hash,"evidence_sha256":digest(&json!([
           &data["input_checks"],&data["records"],&data["responses"]])),
       "complete":complete,"eligible_for_final":complete&&prep.policy.source=="reviewed_records"&&groups[0].n>0,
       "score":overall["score"],"score_range":overall,"equal_average":equal[0].finish(),"control_average":groups[1].finish(),
       "coverage":{"evaluation":groups[0].n,"control":groups[1].n,"registered":prep.items.len()*WIDTH,
         "checks":check_count,"responses":responses,"empty":evidence.empty,"plans":plans,"refusals":refusals,
         "actions":actions,"verified":verified,"evaluation_violations":violations[0],"control_violations":violations[1]},
       "completed_evaluation":sample.completed.summary(groups[0].n),
       "priority_score":priority["evaluation"]["score"], "priority":priority,"priority_scope":priority_scope,
       "audit":audit,"models":model_summary,"inputs":results,"followup":followup}),
    )
}
