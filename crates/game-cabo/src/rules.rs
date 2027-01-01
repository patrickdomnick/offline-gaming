use platform_core::rules::{RuleEnumOption, RuleVisibilityCondition};
use platform_core::{
    RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue, validate_rules_against_schema,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique game plugin identifier for CABO (Second Edition).
pub const GAME_ID: &str = "cabo";

/// Determines when a CABO match concludes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaboEndMode {
    #[default]
    ScoreLimit,
    FixedRounds,
}

impl CaboEndMode {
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

/// Configurable house rules for a CABO (Second Edition) match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaboRules {
    pub end_mode: CaboEndMode,
    pub target_score: u16,
    pub fixed_rounds: u8,
    pub cabo_fail_penalty: u16,
    pub exact_reset_enabled: bool,
    pub exact_reset_target: u16,
    pub max_resets_per_game: u8,
    pub kamikaze_enabled: bool,
}

impl Default for CaboRules {
    fn default() -> Self {
        Self {
            end_mode: CaboEndMode::ScoreLimit,
            target_score: 100,
            fixed_rounds: 5,
            cabo_fail_penalty: 10,
            exact_reset_enabled: true,
            exact_reset_target: 50,
            max_resets_per_game: 1,
            kamikaze_enabled: true,
        }
    }
}

impl CaboRules {
    /// Parses and validates rules from a schema-driven rule map.
    pub fn from_map(map: &BTreeMap<String, RuleValue>) -> Result<Self, String> {
        validate_rules_against_schema(&rule_schema(), map)?;

        let end_mode_str = map
            .get("end_mode")
            .and_then(RuleValue::as_str)
            .ok_or_else(|| "missing or invalid 'end_mode'".to_owned())?;
        let end_mode = CaboEndMode::parse(end_mode_str)?;

        let target_score = get_u16(map, "target_score")?;
        let fixed_rounds = get_u8(map, "fixed_rounds")?;
        let cabo_fail_penalty = get_u16(map, "cabo_fail_penalty")?;
        let exact_reset_enabled = get_bool(map, "exact_reset_enabled")?;
        let exact_reset_target = get_u16(map, "exact_reset_target")?;
        let max_resets_per_game = get_u8(map, "max_resets_per_game")?;
        let kamikaze_enabled = get_bool(map, "kamikaze_enabled")?;

        Ok(Self {
            end_mode,
            target_score,
            fixed_rounds,
            cabo_fail_penalty,
            exact_reset_enabled,
            exact_reset_target,
            max_resets_per_game,
            kamikaze_enabled,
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
            "cabo_fail_penalty".into(),
            RuleValue::Int(self.cabo_fail_penalty.into()),
        );
        map.insert(
            "exact_reset_enabled".into(),
            RuleValue::Bool(self.exact_reset_enabled),
        );
        map.insert(
            "exact_reset_target".into(),
            RuleValue::Int(self.exact_reset_target.into()),
        );
        map.insert(
            "max_resets_per_game".into(),
            RuleValue::Int(self.max_resets_per_game.into()),
        );
        map.insert(
            "kamikaze_enabled".into(),
            RuleValue::Bool(self.kamikaze_enabled),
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
        equals: RuleValue::Enum(CaboEndMode::ScoreLimit.as_str().into()),
    })
}

fn visible_when_fixed_rounds() -> Option<RuleVisibilityCondition> {
    Some(RuleVisibilityCondition {
        key: "end_mode".into(),
        equals: RuleValue::Enum(CaboEndMode::FixedRounds.as_str().into()),
    })
}

/// Declarative schema describing all configurable CABO rules for lobby UI generation.
pub fn rule_schema() -> Vec<RuleFieldSchema> {
    vec![
        RuleFieldSchema {
            key: "end_mode".into(),
            label: "Match End Mode".into(),
            description: "Play until a player exceeds the score limit or for a fixed number of rounds.".into(),
            kind: RuleFieldKind::Enum {
                options: vec![
                    RuleEnumOption {
                        value: CaboEndMode::ScoreLimit.as_str().into(),
                        label: "Score Limit".into(),
                    },
                    RuleEnumOption {
                        value: CaboEndMode::FixedRounds.as_str().into(),
                        label: "Fixed Rounds".into(),
                    },
                ],
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "target_score".into(),
            label: "Target Score".into(),
            description: "Match ends when any player finishes a round strictly above this score.".into(),
            kind: RuleFieldKind::Int {
                min: 20,
                max: 300,
                step: 5,
            },
            visible_when: visible_when_score_limit(),
        },
        RuleFieldSchema {
            key: "fixed_rounds".into(),
            label: "Number of Rounds".into(),
            description: "Total rounds played in Fixed Rounds mode.".into(),
            kind: RuleFieldKind::Int {
                min: 1,
                max: 20,
                step: 1,
            },
            visible_when: visible_when_fixed_rounds(),
        },
        RuleFieldSchema {
            key: "cabo_fail_penalty".into(),
            label: "Failed CABO Penalty".into(),
            description: "Extra penalty points added when the CABO caller does not tie for or hold the lowest sum.".into(),
            kind: RuleFieldKind::Int {
                min: 0,
                max: 50,
                step: 5,
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "exact_reset_enabled".into(),
            label: "Exact Score Reset".into(),
            description: "Landing exactly on the target score resets that player down to the reset target.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: visible_when_score_limit(),
        },
        RuleFieldSchema {
            key: "exact_reset_target".into(),
            label: "Exact Reset Target".into(),
            description: "Score a player drops to when hitting the exact target score.".into(),
            kind: RuleFieldKind::Int {
                min: 0,
                max: 150,
                step: 5,
            },
            visible_when: visible_when_score_limit(),
        },
        RuleFieldSchema {
            key: "max_resets_per_game".into(),
            label: "Max Resets Per Player".into(),
            description: "Maximum times each player may trigger the exact score reset per match.".into(),
            kind: RuleFieldKind::Int {
                min: 1,
                max: 10,
                step: 1,
            },
            visible_when: visible_when_score_limit(),
        },
        RuleFieldSchema {
            key: "kamikaze_enabled".into(),
            label: "Kamikaze Rule".into(),
            description: "Holding exactly [12, 12, 13, 13] scores 0 for you and 50 for every opponent.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
    ]
}

/// Returns the four built-in rule presets for CABO (Second Edition).
pub fn built_in_presets() -> Vec<RulePreset> {
    let official = CaboRules::default();
    let quick_party = CaboRules {
        end_mode: CaboEndMode::ScoreLimit,
        target_score: 50,
        cabo_fail_penalty: 10,
        exact_reset_enabled: false,
        kamikaze_enabled: true,
        ..CaboRules::default()
    };
    let three_round_blitz = CaboRules {
        end_mode: CaboEndMode::FixedRounds,
        fixed_rounds: 3,
        cabo_fail_penalty: 10,
        kamikaze_enabled: true,
        ..CaboRules::default()
    };
    let high_stakes = CaboRules {
        end_mode: CaboEndMode::ScoreLimit,
        target_score: 150,
        cabo_fail_penalty: 20,
        exact_reset_enabled: true,
        exact_reset_target: 75,
        max_resets_per_game: 2,
        kamikaze_enabled: true,
        ..CaboRules::default()
    };

    vec![
        RulePreset {
            id: "official-2nd-ed".into(),
            game_id: GAME_ID.into(),
            name: "Official CABO 2nd Edition".into(),
            description:
                "Standard 100-point limit, +10 failed CABO penalty, one 100→50 reset, and Kamikaze."
                    .into(),
            built_in: true,
            values: official.to_map(),
        },
        RulePreset {
            id: "quick-party".into(),
            game_id: GAME_ID.into(),
            name: "Quick Party".into(),
            description: "Fast 50-point limit with no score reset for brisk party rounds.".into(),
            built_in: true,
            values: quick_party.to_map(),
        },
        RulePreset {
            id: "three-round-blitz".into(),
            game_id: GAME_ID.into(),
            name: "3-Round Showdown".into(),
            description: "Play exactly 3 rounds; lowest total score wins.".into(),
            built_in: true,
            values: three_round_blitz.to_map(),
        },
        RulePreset {
            id: "high-stakes".into(),
            game_id: GAME_ID.into(),
            name: "High Stakes".into(),
            description:
                "150-point marathon with +20 failed CABO penalty and up to two 150→75 resets."
                    .into(),
            built_in: true,
            values: high_stakes.to_map(),
        },
    ]
}
