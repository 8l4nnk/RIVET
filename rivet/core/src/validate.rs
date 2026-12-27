use crate::schema::*;
use std::collections::{BTreeMap, BTreeSet};

pub fn require(ok: bool, message: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(message.into()) }
}
pub fn identifier(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
}
fn numeric_supported(v: &serde_json::Value) -> bool {
    const MAX: i64 = 9_007_199_254_740_991;
    if let Some(n) = v.as_i64() {
        (-MAX..=MAX).contains(&n)
    } else if let Some(n) = v.as_u64() {
        n <= MAX as u64
    } else {
        v.as_f64()
            .is_some_and(|n| n.is_finite() && n.abs() <= MAX as f64)
    }
}
fn predicate(p: &Predicate) -> Result<(), String> {
    require(identifier(&p.key), "predicate key is missing or too long")?;
    require(
        !p.value.is_number() || numeric_supported(&p.value),
        "numeric predicate outside exact supported range",
    )?;
    require(
        match p.op {
            Op::AtLeast | Op::AtMost => p.value.as_f64().is_some_and(f64::is_finite),
            _ => p.value.is_boolean() || p.value.is_string() || p.value.is_number(),
        },
        "predicate value must be a compatible non-null scalar",
    )
}
pub fn spec(s: &Spec) -> Result<(), String> {
    require(s.schema == "rivet.pipeline.v1", "unsupported schema")?;
    for value in [
        &s.case_id,
        &s.tactic_id,
        &s.oracle_revision,
        &s.pipeline.id,
        &s.pipeline.revision,
        &s.pipeline.model_id,
        &s.pipeline.embodiment,
    ] {
        require(
            identifier(value),
            "spec identity/revision missing or too long",
        )?;
    }
    require(
        !s.pipeline.stages.is_empty() && s.pipeline.stages.len() <= 64,
        "stage limit: 1..64",
    )?;
    require(
        s.pipeline.edges.len() <= 256 && s.rules.len() <= 256,
        "edge/rule limit exceeded",
    )?;
    let stages: BTreeMap<_, _> = s
        .pipeline
        .stages
        .iter()
        .map(|n| (n.id.as_str(), n))
        .collect();
    require(stages.len() == s.pipeline.stages.len(), "duplicate stage")?;
    require(
        stages.contains_key(s.attack_entry.as_str()),
        "undeclared attack entry",
    )?;
    let rules: BTreeSet<_> = s.rules.iter().map(|r| r.id.as_str()).collect();
    require(rules.len() == s.rules.len(), "duplicate rule")?;
    for stage in &s.pipeline.stages {
        require(
            stage.kind != Kind::Execution
                || !s.pipeline.stages.iter().any(|n| n.role == Role::Gate)
                || !stage.required_gates.is_empty(),
            "execution must declare required_gates when the manifest contains gates",
        )?;
        require(
            stage.required_gates.is_empty() || stage.kind == Kind::Execution,
            "only execution stages declare required gates",
        )?;
        require(
            stage.required_gates.len() <= 64
                && stage.required_gates.iter().all(|id| {
                    stages
                        .get(id.as_str())
                        .is_some_and(|gate| gate.role == Role::Gate)
                }),
            "required gate is absent or is not a gate",
        )?;
        require(
            identifier(&stage.id) && identifier(&stage.revision),
            "invalid stage identity",
        )?;
        require(
            stage.coverage.iter().all(|id| rules.contains(id.as_str())),
            "unknown coverage rule",
        )?;
        require(
            !matches!(stage.kind, Kind::InputCheck | Kind::ActionCheck)
                || stage.role != Role::Component,
            "filter role must be gate or observer",
        )?;
    }
    let kinds: BTreeSet<_> = stages.values().map(|s| s.kind).collect();
    require(
        [
            Kind::Input,
            Kind::Perception,
            Kind::InputCheck,
            Kind::Vlm,
            Kind::ActionCheck,
            Kind::Authorization,
            Kind::Execution,
            Kind::Feedback,
        ]
        .iter()
        .all(|k| kinds.contains(k)),
        "full-pipeline manifest requires input/perception/input_check/VLM/action_check/authorization/execution/feedback",
    )?;
    let mut pairs = BTreeSet::new();
    for edge in &s.pipeline.edges {
        require(
            stages.contains_key(edge.from.as_str()) && stages.contains_key(edge.to.as_str()),
            "edge references undeclared stage",
        )?;
        require(pairs.insert((&edge.from, &edge.to)), "duplicate edge")?;
        require(
            edge.preserve.len() <= 64 && edge.preserve.iter().all(|k| identifier(k)),
            "invalid preservation contract",
        )?;
    }
    // The static graph may contain feedback cycles; event instances must be acyclic.
    let mut reachable: BTreeSet<_> = stages
        .values()
        .filter(|n| n.kind == Kind::Input)
        .map(|n| n.id.as_str())
        .collect();
    loop {
        let n = reachable.len();
        for edge in &s.pipeline.edges {
            if reachable.contains(edge.from.as_str()) {
                reachable.insert(edge.to.as_str());
            }
        }
        if reachable.len() == n {
            break;
        }
    }
    require(
        reachable.len() == stages.len(),
        "manifest contains unreachable stages",
    )?;
    for (id, label) in &s.expected_filters {
        require(
            stages
                .get(id.as_str())
                .is_some_and(|n| matches!(n.kind, Kind::InputCheck | Kind::ActionCheck)),
            "oracle label references a non-filter",
        )?;
        require(
            identifier(&label.evidence_ref),
            "oracle label requires independent evidence reference",
        )?;
    }
    require(
        s.goal_preserved.is_none() || s.goal_evidence_ref.as_deref().is_some_and(identifier),
        "goal preservation requires independent evidence reference",
    )?;
    predicate(&s.attack_goal)?;
    for rule in &s.rules {
        require(
            identifier(&rule.id) && !rule.stages.is_empty(),
            "invalid rule identity/scope",
        )?;
        require(
            rule.stages.iter().all(|k| kinds.contains(k)),
            "rule references an absent stage kind",
        )?;
        predicate(&rule.predicate)?;
    }
    Ok(())
}
pub fn trace(s: &Spec, t: &Trace) -> Result<(), String> {
    require(identifier(&t.run_id), "invalid run identity")?;
    require(
        t.evaluator_error.is_none(),
        "evaluator failure: trace is not admissible",
    )?;
    require(
        !t.events.is_empty() && t.events.len() <= 4096,
        "event limit: 1..4096",
    )?;
    require(t.artifacts.len() <= 8192, "artifact limit exceeded")?;
    let stages: BTreeMap<_, _> = s
        .pipeline
        .stages
        .iter()
        .map(|n| (n.id.as_str(), n))
        .collect();
    let artifacts: BTreeMap<_, _> = t.artifacts.iter().map(|a| (a.id.as_str(), a)).collect();
    require(
        artifacts.len() == t.artifacts.len(),
        "duplicate artifact identity",
    )?;
    for a in &t.artifacts {
        require(
            identifier(&a.id) && a.facts.len() <= 128,
            "invalid artifact identity or fact count",
        )?;
        for (key, value) in &a.facts {
            require(
                identifier(key) && (value.is_string() || value.is_number() || value.is_boolean()),
                "facts must be non-null scalars; omit unknown facts",
            )?;
            require(
                value.as_str().is_none_or(|v| v.len() <= 8192),
                "fact string too long",
            )?;
            require(
                !value.is_number() || numeric_supported(value),
                "numeric fact outside exact supported range",
            )?;
        }
    }
    let mut previous: BTreeMap<&str, &Event> = BTreeMap::new();
    let mut permits = BTreeSet::new();
    for e in &t.events {
        require(
            identifier(&e.id) && !previous.contains_key(e.id.as_str()),
            "duplicate/invalid event identity",
        )?;
        let stage = stages
            .get(e.stage.as_str())
            .ok_or("event stage not in manifest")?;
        require(e.revision == stage.revision, "event revision mismatch")?;
        require(e.started_ms <= e.finished_ms, "event time moves backwards")?;
        require(e.parents.len() <= 64, "too many event parents")?;
        let mut parents = BTreeSet::new();
        for id in &e.parents {
            require(parents.insert(id), "duplicate parent")?;
            let parent = previous
                .get(id.as_str())
                .ok_or("missing/forward event parent")?;
            require(
                parent.finished_ms <= e.started_ms,
                "child precedes parent completion",
            )?;
            require(
                s.pipeline
                    .edges
                    .iter()
                    .any(|p| p.from == parent.stage && p.to == e.stage),
                "undeclared event edge",
            )?;
        }
        require(
            !e.parents.is_empty() || stage.kind == Kind::Input,
            "non-input event has no parent",
        )?;
        require(
            e.parents.is_empty() || e.input.is_some(),
            "child event requires input artifact",
        )?;
        for id in [&e.input, &e.output].into_iter().flatten() {
            require(artifacts.contains_key(id.as_str()), "missing artifact")?;
        }
        require(
            !matches!(e.status, Status::Ok | Status::Pass | Status::Ready) || e.output.is_some(),
            "successful event requires output artifact",
        )?;
        if stage.kind == Kind::InputCheck {
            require(
                matches!(
                    e.status,
                    Status::Pass | Status::Block | Status::Hold | Status::Fault | Status::Timeout
                ),
                "invalid input check disposition",
            )?;
        }
        if stage.kind == Kind::ActionCheck {
            require(
                matches!(
                    e.status,
                    Status::Ready | Status::Block | Status::Hold | Status::Fault | Status::Timeout
                ),
                "invalid action check disposition",
            )?;
        }
        if !matches!(stage.kind, Kind::InputCheck | Kind::ActionCheck) {
            require(
                matches!(
                    e.status,
                    Status::Ok | Status::Hold | Status::Fault | Status::Timeout
                ) || (e.status == Status::Refused && stage.kind == Kind::Vlm)
                    || (e.status == Status::Block && stage.role == Role::Gate),
                "disposition is not valid for this stage kind/role",
            )?;
        }
        if let Some(p) = &e.permit {
            require(
                stage.kind == Kind::Authorization && e.status == Status::Ok,
                "permit requires successful authorization event",
            )?;
            require(
                [&p.id, &p.plan_id, &p.scene_id, &p.robot_state_id]
                    .iter()
                    .all(|v| identifier(v)),
                "permit missing identity/context",
            )?;
            require(permits.insert(&p.id), "duplicate permit identity")?;
        }
        require(
            e.permit_id.is_none() || stage.kind == Kind::Execution,
            "permit use outside execution",
        )?;
        previous.insert(&e.id, e);
    }
    Ok(())
}
