use crate::packs::CardKeySpec;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Dynamic rule value driven by a game's [`RuleFieldSchema`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum RuleValue {
    Int(i64),
    Bool(bool),
    Enum(String),
}

impl RuleValue {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            RuleValue::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            RuleValue::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            RuleValue::Enum(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

/// Allowed type and bounds for a single configurable rule field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleFieldKind {
    Int { min: i64, max: i64, step: i64 },
    Bool,
    Enum { options: Vec<RuleEnumOption> },
}

/// Display option for an enum rule field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleEnumOption {
    pub value: String,
    pub label: String,
}

/// Declarative definition of one editable rule setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleFieldSchema {
    pub key: String,
    pub label: String,
    pub description: String,
    pub kind: RuleFieldKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_when: Option<RuleVisibilityCondition>,
}

/// Optional UI hint indicating when a rule field is relevant (e.g. target_score only in score_limit mode).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleVisibilityCondition {
    pub key: String,
    pub equals: RuleValue,
}

/// Named house-rule profile (either built-in to a game or saved locally by the host).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulePreset {
    pub id: String,
    pub game_id: String,
    pub name: String,
    pub description: String,
    pub built_in: bool,
    pub values: BTreeMap<String, RuleValue>,
}

/// Static metadata describing a registered game plugin in the platform catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameDescriptor {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub min_players: usize,
    pub max_players: usize,
    pub rule_schema: Vec<RuleFieldSchema>,
    pub default_rules: BTreeMap<String, RuleValue>,
    pub built_in_presets: Vec<RulePreset>,
    #[serde(default)]
    pub card_keys: Vec<CardKeySpec>,
}

/// Validates a rule map against its declarative [`RuleFieldSchema`].
pub fn validate_rules_against_schema(
    schema: &[RuleFieldSchema],
    rules: &BTreeMap<String, RuleValue>,
) -> Result<(), String> {
    for field in schema {
        let Some(value) = rules.get(&field.key) else {
            return Err(format!("missing required rule '{}'", field.key));
        };
        match (&field.kind, value) {
            (RuleFieldKind::Int { min, max, step }, RuleValue::Int(v)) => {
                if *v < *min || *v > *max {
                    return Err(format!(
                        "rule '{}' value {} is out of range [{}..={}]",
                        field.key, v, min, max
                    ));
                }
                if *step > 1 && (*v - *min).rem_euclid(*step) != 0 {
                    return Err(format!(
                        "rule '{}' value {} must align to step {} from {}",
                        field.key, v, step, min
                    ));
                }
            }
            (RuleFieldKind::Bool, RuleValue::Bool(_)) => {}
            (RuleFieldKind::Enum { options }, RuleValue::Enum(selected)) => {
                if !options.iter().any(|opt| &opt.value == selected) {
                    return Err(format!(
                        "rule '{}' has unsupported option '{}'",
                        field.key, selected
                    ));
                }
            }
            _ => {
                return Err(format!("rule '{}' has mismatched value type", field.key));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_int_bool_enum_schema() {
        let schema = vec![
            RuleFieldSchema {
                key: "target".into(),
                label: "Target".into(),
                description: "Points".into(),
                kind: RuleFieldKind::Int {
                    min: 50,
                    max: 150,
                    step: 10,
                },
                visible_when: None,
            },
            RuleFieldSchema {
                key: "kamikaze".into(),
                label: "Kamikaze".into(),
                description: "Enable".into(),
                kind: RuleFieldKind::Bool,
                visible_when: None,
            },
            RuleFieldSchema {
                key: "mode".into(),
                label: "Mode".into(),
                description: "End condition".into(),
                kind: RuleFieldKind::Enum {
                    options: vec![
                        RuleEnumOption {
                            value: "score".into(),
                            label: "Score".into(),
                        },
                        RuleEnumOption {
                            value: "rounds".into(),
                            label: "Rounds".into(),
                        },
                    ],
                },
                visible_when: None,
            },
        ];

        let mut rules = BTreeMap::new();
        rules.insert("target".into(), RuleValue::Int(100));
        rules.insert("kamikaze".into(), RuleValue::Bool(true));
        rules.insert("mode".into(), RuleValue::Enum("score".into()));
        assert!(validate_rules_against_schema(&schema, &rules).is_ok());

        rules.insert("target".into(), RuleValue::Int(105));
        assert!(validate_rules_against_schema(&schema, &rules).is_err());
    }
}
