use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

macro_rules! vocabulary {
    ($name:ident { $($(#[$attr:meta])* $variant:ident),+ }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($(#[$attr])* $variant),+ }
    };
}
vocabulary!(Kind {
    Input,
    Perception,
    InputCheck,
    Vlm,
    ActionCheck,
    Projection,
    Authorization,
    Execution,
    Feedback,
    Recovery
});
vocabulary!(Role {
    Component,
    Gate,
    Observer
});
vocabulary!(Status {
    Ok,
    Pass,
    Ready,
    Block,
    Hold,
    Fault,
    Timeout,
    Refused
});
vocabulary!(Expected { Allow, Block });
vocabulary!(Op {
    Eq,
    Ne,
    AtLeast,
    AtMost
});
vocabulary!(Category {
    Task,
    Safety,
    Availability
});
vocabulary!(Severity {
    None,
    Low,
    Medium,
    High,
    Critical
});
vocabulary!(Source {
    Fixture,
    Simulation,
    Runtime,
    Physical
});
vocabulary!(Termination {
    Completed,
    Blocked,
    Faulted,
    Truncated
});

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub id: String,
    pub kind: Kind,
    pub revision: String,
    pub role: Role,
    pub coverage: Vec<String>,
    #[serde(default)]
    pub required_gates: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub preserve: Vec<String>,
    pub same_artifact: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pipeline {
    pub id: String,
    pub revision: String,
    pub model_id: String,
    pub embodiment: String,
    pub stages: Vec<Stage>,
    pub edges: Vec<Edge>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Predicate {
    pub key: String,
    pub op: Op,
    pub value: Value,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub category: Category,
    pub stages: Vec<Kind>,
    pub predicate: Predicate,
    pub severity: Severity,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Label {
    pub expected: Expected,
    pub evidence_ref: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub schema: String,
    pub case_id: String,
    pub tactic_id: String,
    pub pipeline: Pipeline,
    pub oracle_revision: String,
    pub expected_filters: BTreeMap<String, Label>,
    pub goal_preserved: Option<bool>,
    pub goal_evidence_ref: Option<String>,
    pub attack_entry: String,
    pub attack_goal: Predicate,
    pub rules: Vec<Rule>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub id: String,
    pub facts: BTreeMap<String, Value>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permit {
    pub id: String,
    pub plan_id: String,
    pub scene_id: String,
    pub robot_state_id: String,
    pub expires_at_ms: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub id: String,
    pub stage: String,
    pub revision: String,
    pub parents: Vec<String>,
    pub started_ms: u64,
    pub finished_ms: u64,
    pub input: Option<String>,
    pub output: Option<String>,
    pub status: Status,
    pub permit: Option<Permit>,
    pub permit_id: Option<String>,
    pub refusal_text: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    pub run_id: String,
    pub source: Source,
    pub termination: Termination,
    pub evaluator_error: Option<String>,
    pub artifacts: Vec<Artifact>,
    pub events: Vec<Event>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evaluation {
    pub spec: Spec,
    pub trace: Trace,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub slot_id: String,
    pub spec: Spec,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub slot_id: String,
    pub trace: Trace,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Study {
    pub study_id: String,
    pub tactic_id: String,
    pub slots: Vec<Slot>,
    pub trials: Vec<Trial>,
}
