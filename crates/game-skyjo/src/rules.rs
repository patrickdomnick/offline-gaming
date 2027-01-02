use platform_core::rules::{RuleEnumOption, RuleVisibilityCondition};
use platform_core::{
    RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue, validate_rules_against_schema,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique game plugin identifier for Skyjo.
pub const GAME_ID: &str = "skyjo";

/// Determines when a Skyjo match concludes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkyjoEndMode {
    #[default]
    ScoreLimit,
    FixedRounds,
}

impl SkyjoEndMode {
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

/// Configurable house rules for a Skyjo match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkyjoRules {
    pub end_mode: SkyjoEndMode,
    pub target_score: u16,
    pub fixed_rounds: u8,
    pub double_opener_penalty: bool,
    pub column_clear_enabled: bool,
}

impl Default for SkyjoRules {
    fn default() -> Self {
        Self {
            end_mode: SkyjoEndMode::ScoreLimit,
            target_score: 100,
            fixed_rounds: 4,
            double_opener_penalty: true,
            column_clear_enabled: true,
        }
    }
}

impl SkyjoRules {
    /// Parses and validates rules from a schema-driven rule map.
    pub fn from_map(map: &BTreeMap<String, RuleValue>) -> Result<Self, String> {
        validate_rules_against_schema(&rule_schema(), map)?;

        let end_mode_str = map
            .get("end_mode")
            .and_then(RuleValue::as_str)
            .ok_or_else(|| "missing or invalid 'end_mode'".to_owned())?;
        let end_mode = SkyjoEndMode::parse(end_mode_str)?;

        let target_score = get_u16(map, "target_score")?;
        let fixed_rounds = get_u8(map, "fixed_rounds")?;
        let double_opener_penalty = get_bool(map, "double_opener_penalty")?;
        let column_clear_enabled = get_bool(map, "column_clear_enabled")?;

        Ok(Self {
            end_mode,
            target_score,
            fixed_rounds,
            double_opener_penalty,
            column_clear_enabled,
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
            "double_opener_penalty".into(),
            RuleValue::Bool(self.double_opener_penalty),
        );
        map.insert(
            "column_clear_enabled".into(),
            RuleValue::Bool(self.column_clear_enabled),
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
        equals: RuleValue::Enum(SkyjoEndMode::ScoreLimit.as_str().into()),
    })
}

fn visible_when_fixed_rounds() -> Option<RuleVisibilityCondition> {
    Some(RuleVisibilityCondition {
        key: "end_mode".into(),
        equals: RuleValue::Enum(SkyjoEndMode::FixedRounds.as_str().into()),
    })
}

/// Declarative schema describing all configurable Skyjo rules for lobby UI generation.
pub fn rule_schema() -> Vec<RuleFieldSchema> {
    vec![
        RuleFieldSchema {
            key: "end_mode".into(),
            label: "Match End Mode".into(),
            description: "Play until a player reaches the score limit or for a fixed number of rounds.".into(),
            kind: RuleFieldKind::Enum {
                options: vec![
                    RuleEnumOption {
                        value: SkyjoEndMode::ScoreLimit.as_str().into(),
                        label: "Score Limit".into(),
                    },
                    RuleEnumOption {
                        value: SkyjoEndMode::FixedRounds.as_str().into(),
                        label: "Fixed Rounds".into(),
                    },
                ],
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "target_score".into(),
            label: "Target Score".into(),
            description: "Match ends when any player finishes a round at or above this score.".into(),
            kind: RuleFieldKind::Int {
                min: 40,
                max: 200,
                step: 10,
            },
            visible_when: visible_when_score_limit(),
        },
        RuleFieldSchema {
            key: "fixed_rounds".into(),
            label: "Number of Rounds".into(),
            description: "Total rounds played in Fixed Rounds mode.".into(),
            kind: RuleFieldKind::Int {
                min: 1,
                max: 12,
                step: 1,
            },
            visible_when: visible_when_fixed_rounds(),
        },
        RuleFieldSchema {
            key: "double_opener_penalty".into(),
            label: "Double Opener Penalty".into(),
            description: "If the player who finishes their grid first does not have the strictly lowest positive round score, their round score is doubled.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "column_clear_enabled".into(),
            label: "Column Clear".into(),
            description: "Three matching face-up cards in the same column are discarded from the grid.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
    ]
}

/// Returns the four built-in rule presets for Skyjo.
pub fn built_in_presets() -> Vec<RulePreset> {
    let official = SkyjoRules::default();
    let quick = SkyjoRules {
        end_mode: SkyjoEndMode::ScoreLimit,
        target_score: 50,
        ..SkyjoRules::default()
    };
    let three_round = SkyjoRules {
        end_mode: SkyjoEndMode::FixedRounds,
        fixed_rounds: 3,
        ..SkyjoRules::default()
    };
    let no_doubles = SkyjoRules {
        double_opener_penalty: false,
        ..SkyjoRules::default()
    };

    vec![
        RulePreset {
            id: "official-skyjo".into(),
            game_id: GAME_ID.into(),
            name: "Official Skyjo".into(),
            description: "Standard 100-point limit with column clears and double opener penalty."
                .into(),
            built_in: true,
            values: official.to_map(),
        },
        RulePreset {
            id: "quick-skyjo".into(),
            game_id: GAME_ID.into(),
            name: "Quick Skyjo".into(),
            description: "Brisk 50-point match for fast rounds.".into(),
            built_in: true,
            values: quick.to_map(),
        },
        RulePreset {
            id: "three-round-skyjo".into(),
            game_id: GAME_ID.into(),
            name: "3-Round Skyjo".into(),
            description: "Play exactly 3 rounds; lowest total score wins.".into(),
            built_in: true,
            values: three_round.to_map(),
        },
        RulePreset {
            id: "no-doubles".into(),
            game_id: GAME_ID.into(),
            name: "No Doubles".into(),
            description: "Standard 100-point limit without doubling the first finisher's score."
                .into(),
            built_in: true,
            values: no_doubles.to_map(),
        },
    ]
}
