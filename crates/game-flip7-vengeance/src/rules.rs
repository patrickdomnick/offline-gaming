use platform_core::rules::{RuleEnumOption, RuleVisibilityCondition};
use platform_core::{
    RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue, validate_rules_against_schema,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique game plugin identifier for Flip 7: With a Vengeance ("Totally Evil" / "Voll Fies").
pub const GAME_ID: &str = "flip7-vengeance";

/// Determines when a Flip 7: With a Vengeance match concludes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VengeanceEndMode {
    #[default]
    ScoreLimit,
    FixedRounds,
}

impl VengeanceEndMode {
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

/// Configurable house rules for a Flip 7: With a Vengeance match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VengeanceRules {
    pub end_mode: VengeanceEndMode,
    pub target_score: i32,
    pub fixed_rounds: u8,
    pub flip7_bonus: i32,
    pub brutal_mode: bool,
}

impl Default for VengeanceRules {
    fn default() -> Self {
        Self {
            end_mode: VengeanceEndMode::ScoreLimit,
            target_score: 200,
            fixed_rounds: 5,
            flip7_bonus: 15,
            brutal_mode: false,
        }
    }
}

impl VengeanceRules {
    /// Parses and validates rules from a schema-driven rule map.
    pub fn from_map(map: &BTreeMap<String, RuleValue>) -> Result<Self, String> {
        validate_rules_against_schema(&rule_schema(), map)?;

        let end_mode_str = map
            .get("end_mode")
            .and_then(RuleValue::as_str)
            .ok_or_else(|| "missing or invalid 'end_mode'".to_owned())?;
        let end_mode = VengeanceEndMode::parse(end_mode_str)?;

        let target_score = get_i32(map, "target_score")?;
        let fixed_rounds = get_u8(map, "fixed_rounds")?;
        let flip7_bonus = get_i32(map, "flip7_bonus")?;
        let brutal_mode = get_bool(map, "brutal_mode")?;

        Ok(Self {
            end_mode,
            target_score,
            fixed_rounds,
            flip7_bonus,
            brutal_mode,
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
            RuleValue::Int(i64::from(self.target_score)),
        );
        map.insert(
            "fixed_rounds".into(),
            RuleValue::Int(i64::from(self.fixed_rounds)),
        );
        map.insert(
            "flip7_bonus".into(),
            RuleValue::Int(i64::from(self.flip7_bonus)),
        );
        map.insert("brutal_mode".into(), RuleValue::Bool(self.brutal_mode));
        map
    }
}

fn get_i64(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<i64, String> {
    map.get(key)
        .and_then(RuleValue::as_i64)
        .ok_or_else(|| format!("missing or invalid integer rule '{key}'"))
}

fn get_i32(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<i32, String> {
    i32::try_from(get_i64(map, key)?).map_err(|_| format!("rule '{key}' does not fit in i32"))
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
        equals: RuleValue::Enum(VengeanceEndMode::ScoreLimit.as_str().into()),
    })
}

fn visible_when_fixed_rounds() -> Option<RuleVisibilityCondition> {
    Some(RuleVisibilityCondition {
        key: "end_mode".into(),
        equals: RuleValue::Enum(VengeanceEndMode::FixedRounds.as_str().into()),
    })
}

/// Declarative schema describing all configurable Flip 7: With a Vengeance rules.
pub fn rule_schema() -> Vec<RuleFieldSchema> {
    vec![
        RuleFieldSchema {
            key: "end_mode".into(),
            label: "Match End Mode".into(),
            description: "Play until a player reaches the target score or for a fixed number of rounds.".into(),
            kind: RuleFieldKind::Enum {
                options: vec![
                    RuleEnumOption {
                        value: VengeanceEndMode::ScoreLimit.as_str().into(),
                        label: "Score Limit".into(),
                    },
                    RuleEnumOption {
                        value: VengeanceEndMode::FixedRounds.as_str().into(),
                        label: "Fixed Rounds".into(),
                    },
                ],
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "target_score".into(),
            label: "Target Score".into(),
            description: "Match ends after a round where any player reaches or exceeds this score.".into(),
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
            description: "Bonus points awarded for collecting 7 unique numbers (or subtracted from an opponent in Brutal Mode).".into(),
            kind: RuleFieldKind::Int {
                min: 5,
                max: 40,
                step: 5,
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "brutal_mode".into(),
            label: "Brutal Mode".into(),
            description: "Scores can go below 0, negative modifiers can target busted players, and Flip 7 lets you penalize an opponent instead.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
    ]
}

/// Returns the four built-in rule presets for Flip 7: With a Vengeance.
pub fn built_in_presets() -> Vec<RulePreset> {
    let official = VengeanceRules::default();
    let brutal = VengeanceRules {
        brutal_mode: true,
        ..VengeanceRules::default()
    };
    let quick_revenge = VengeanceRules {
        end_mode: VengeanceEndMode::ScoreLimit,
        target_score: 100,
        brutal_mode: true,
        ..VengeanceRules::default()
    };
    let three_round_chaos = VengeanceRules {
        end_mode: VengeanceEndMode::FixedRounds,
        fixed_rounds: 3,
        brutal_mode: true,
        ..VengeanceRules::default()
    };

    vec![
        RulePreset {
            id: "official-vengeance".into(),
            game_id: GAME_ID.into(),
            name: "Official Vengeance".into(),
            description: "Standard 200-point race with +15 Flip 7 bonus and non-negative total scores.".into(),
            built_in: true,
            values: official.to_map(),
        },
        RulePreset {
            id: "brutal-mode".into(),
            game_id: GAME_ID.into(),
            name: "Brutal Mode".into(),
            description: "200-point showdown where totals go negative, busted players take penalties, and Flip 7 strikes back.".into(),
            built_in: true,
            values: brutal.to_map(),
        },
        RulePreset {
            id: "quick-revenge".into(),
            game_id: GAME_ID.into(),
            name: "Quick Revenge".into(),
            description: "Fast 100-point Brutal Mode match built for instant sabotage.".into(),
            built_in: true,
            values: quick_revenge.to_map(),
        },
        RulePreset {
            id: "three-round-chaos".into(),
            game_id: GAME_ID.into(),
            name: "3-Round Chaos".into(),
            description: "Three ruthless Brutal Mode rounds; highest surviving score wins.".into(),
            built_in: true,
            values: three_round_chaos.to_map(),
        },
    ]
}
