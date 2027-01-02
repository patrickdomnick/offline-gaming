use platform_core::rules::{RuleEnumOption, RuleVisibilityCondition};
use platform_core::{
    RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue, validate_rules_against_schema,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique game plugin identifier for Flip 7.
pub const GAME_ID: &str = "flip7";

/// Determines when a Flip 7 match concludes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Flip7EndMode {
    #[default]
    ScoreLimit,
    FixedRounds,
}

impl Flip7EndMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ScoreLimit => "score_limit",
            Self::FixedRounds => "fixed_rounds",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "score_limit" => Ok(Self::ScoreLimit),
            "fixed_rounds" => Ok(Self::FixedRounds),
            other => Err(format!("unsupported end_mode '{other}'")),
        }
    }
}

/// Configurable house rules for a Flip 7 match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flip7Rules {
    pub end_mode: Flip7EndMode,
    pub target_score: u16,
    pub fixed_rounds: u8,
    pub flip7_bonus: u16,
    pub allow_self_target_actions: bool,
}

impl Default for Flip7Rules {
    fn default() -> Self {
        Self {
            end_mode: Flip7EndMode::ScoreLimit,
            target_score: 200,
            fixed_rounds: 5,
            flip7_bonus: 15,
            allow_self_target_actions: true,
        }
    }
}

impl Flip7Rules {
    /// Parses and validates rules from a schema-driven rule map.
    pub fn from_map(map: &BTreeMap<String, RuleValue>) -> Result<Self, String> {
        validate_rules_against_schema(&rule_schema(), map)?;

        let end_mode_str = map
            .get("end_mode")
            .and_then(RuleValue::as_str)
            .ok_or_else(|| "missing or invalid 'end_mode'".to_owned())?;
        let end_mode = Flip7EndMode::parse(end_mode_str)?;

        let target_score = get_u16(map, "target_score")?;
        let fixed_rounds = get_u8(map, "fixed_rounds")?;
        let flip7_bonus = get_u16(map, "flip7_bonus")?;
        let allow_self_target_actions = get_bool(map, "allow_self_target_actions")?;

        Ok(Self {
            end_mode,
            target_score,
            fixed_rounds,
            flip7_bonus,
            allow_self_target_actions,
        })
    }

    /// Serializes this rule set into the platform's generic rule map format.
    pub fn to_map(&self) -> BTreeMap<String, RuleValue> {
        let mut map = BTreeMap::new();
        map.insert(
            "end_mode".into(),
            RuleValue::Enum(self.end_mode.as_str().into()),
        );
        map.insert(
            "target_score".into(),
            RuleValue::Int(self.target_score.into()),
        );
        map.insert(
            "fixed_rounds".into(),
            RuleValue::Int(self.fixed_rounds.into()),
        );
        map.insert(
            "flip7_bonus".into(),
            RuleValue::Int(self.flip7_bonus.into()),
        );
        map.insert(
            "allow_self_target_actions".into(),
            RuleValue::Bool(self.allow_self_target_actions),
        );
        map
    }
}

fn get_i64(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<i64, String> {
    map.get(key)
        .and_then(RuleValue::as_i64)
        .ok_or_else(|| format!("missing or invalid integer rule '{key}'"))
}

fn get_u16(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<u16, String> {
    u16::try_from(get_i64(map, key)?).map_err(|_| format!("rule '{key}' does not fit in u16"))
}

fn get_u8(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<u8, String> {
    u8::try_from(get_i64(map, key)?).map_err(|_| format!("rule '{key}' does not fit in u8"))
}

fn get_bool(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<bool, String> {
    map.get(key)
        .and_then(RuleValue::as_bool)
        .ok_or_else(|| format!("missing or invalid boolean rule '{key}'"))
}

fn visible_when_score_limit() -> Option<RuleVisibilityCondition> {
    Some(RuleVisibilityCondition {
        key: "end_mode".into(),
        equals: RuleValue::Enum(Flip7EndMode::ScoreLimit.as_str().into()),
    })
}

fn visible_when_fixed_rounds() -> Option<RuleVisibilityCondition> {
    Some(RuleVisibilityCondition {
        key: "end_mode".into(),
        equals: RuleValue::Enum(Flip7EndMode::FixedRounds.as_str().into()),
    })
}

/// Declarative schema describing all configurable Flip 7 rules for lobby UI generation.
pub fn rule_schema() -> Vec<RuleFieldSchema> {
    vec![
        RuleFieldSchema {
            key: "end_mode".into(),
            label: "Match End Mode".into(),
            description:
                "Play until a player reaches the target score or for a fixed number of rounds."
                    .into(),
            kind: RuleFieldKind::Enum {
                options: vec![
                    RuleEnumOption {
                        value: Flip7EndMode::ScoreLimit.as_str().into(),
                        label: "Score Limit".into(),
                    },
                    RuleEnumOption {
                        value: Flip7EndMode::FixedRounds.as_str().into(),
                        label: "Fixed Rounds".into(),
                    },
                ],
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "target_score".into(),
            label: "Target Score".into(),
            description:
                "Match ends after a round in which any player reaches or exceeds this score.".into(),
            kind: RuleFieldKind::Int {
                min: 50,
                max: 500,
                step: 25,
            },
            visible_when: visible_when_score_limit(),
        },
        RuleFieldSchema {
            key: "fixed_rounds".into(),
            label: "Number of Rounds".into(),
            description: "Total rounds played in Fixed Rounds mode.".into(),
            kind: RuleFieldKind::Int {
                min: 1,
                max: 15,
                step: 1,
            },
            visible_when: visible_when_fixed_rounds(),
        },
        RuleFieldSchema {
            key: "flip7_bonus".into(),
            label: "Flip 7 Bonus".into(),
            description:
                "Bonus points awarded for collecting 7 distinct Number cards in one round.".into(),
            kind: RuleFieldKind::Int {
                min: 5,
                max: 40,
                step: 5,
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "allow_self_target_actions".into(),
            label: "Allow Self-Target Actions".into(),
            description: "Allow Freeze and Flip Three to target yourself while active.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
    ]
}

/// Returns the four built-in rule presets for Flip 7.
pub fn built_in_presets() -> Vec<RulePreset> {
    let official = Flip7Rules::default();
    let quick = Flip7Rules {
        end_mode: Flip7EndMode::ScoreLimit,
        target_score: 100,
        ..Flip7Rules::default()
    };
    let sprint = Flip7Rules {
        end_mode: Flip7EndMode::FixedRounds,
        fixed_rounds: 3,
        ..Flip7Rules::default()
    };
    let mega = Flip7Rules {
        end_mode: Flip7EndMode::ScoreLimit,
        target_score: 250,
        flip7_bonus: 30,
        ..Flip7Rules::default()
    };

    vec![
        RulePreset {
            id: "official-flip7".into(),
            game_id: GAME_ID.into(),
            name: "Official Flip 7".into(),
            description: "Standard 200-point race with a +15 Flip 7 bonus.".into(),
            built_in: true,
            values: official.to_map(),
        },
        RulePreset {
            id: "quick-flip7".into(),
            game_id: GAME_ID.into(),
            name: "Quick Flip 7".into(),
            description: "Snappy 100-point match for fast party rounds.".into(),
            built_in: true,
            values: quick.to_map(),
        },
        RulePreset {
            id: "three-round-sprint".into(),
            game_id: GAME_ID.into(),
            name: "3-Round Sprint".into(),
            description: "Play exactly 3 rounds; highest total score wins.".into(),
            built_in: true,
            values: sprint.to_map(),
        },
        RulePreset {
            id: "mega-bonus".into(),
            game_id: GAME_ID.into(),
            name: "Mega Bonus".into(),
            description: "250-point push with a massive +30 Flip 7 bonus.".into(),
            built_in: true,
            values: mega.to_map(),
        },
    ]
}
