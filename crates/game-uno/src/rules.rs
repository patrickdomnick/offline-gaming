use platform_core::rules::{RuleEnumOption, RuleVisibilityCondition};
use platform_core::{
    RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue, validate_rules_against_schema,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique game plugin identifier for UNO.
pub const GAME_ID: &str = "uno";

/// Determines whether a UNO match finishes after a single hand or plays to a target score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UnoScoringMode {
    #[default]
    SingleHand,
    TargetScore,
}

impl UnoScoringMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SingleHand => "single_hand",
            Self::TargetScore => "target_score",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "single_hand" => Ok(Self::SingleHand),
            "target_score" => Ok(Self::TargetScore),
            other => Err(format!("unsupported scoring_mode '{other}'")),
        }
    }
}

/// Configurable house rules for a UNO match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnoRules {
    pub scoring_mode: UnoScoringMode,
    pub target_score: u32,
    pub stack_draw_two: bool,
    pub stack_draw_four: bool,
    pub draw_until_playable: bool,
    pub seven_zero_swap: bool,
    pub jump_in: bool,
    pub uno_call_penalty: bool,
}

impl Default for UnoRules {
    fn default() -> Self {
        Self {
            scoring_mode: UnoScoringMode::SingleHand,
            target_score: 500,
            stack_draw_two: false,
            stack_draw_four: false,
            draw_until_playable: false,
            seven_zero_swap: false,
            jump_in: false,
            uno_call_penalty: true,
        }
    }
}

impl UnoRules {
    /// Parses and validates rules from a schema-driven rule map.
    pub fn from_map(map: &BTreeMap<String, RuleValue>) -> Result<Self, String> {
        validate_rules_against_schema(&rule_schema(), map)?;

        let scoring_mode_str = map
            .get("scoring_mode")
            .and_then(RuleValue::as_str)
            .ok_or_else(|| "missing or invalid 'scoring_mode'".to_owned())?;
        let scoring_mode = UnoScoringMode::parse(scoring_mode_str)?;

        let target_score = get_u32(map, "target_score")?;
        let stack_draw_two = get_bool(map, "stack_draw_two")?;
        let stack_draw_four = get_bool(map, "stack_draw_four")?;
        let draw_until_playable = get_bool(map, "draw_until_playable")?;
        let seven_zero_swap = get_bool(map, "seven_zero_swap")?;
        let jump_in = get_bool(map, "jump_in")?;
        let uno_call_penalty = get_bool(map, "uno_call_penalty")?;

        Ok(Self {
            scoring_mode,
            target_score,
            stack_draw_two,
            stack_draw_four,
            draw_until_playable,
            seven_zero_swap,
            jump_in,
            uno_call_penalty,
        })
    }

    /// Serializes this rule set into the platform's generic rule map format.
    pub fn to_map(&self) -> BTreeMap<String, RuleValue> {
        let mut map = BTreeMap::new();
        map.insert(
            "scoring_mode".into(),
            RuleValue::Enum(self.scoring_mode.as_str().into()),
        );
        map.insert(
            "target_score".into(),
            RuleValue::Int(i64::from(self.target_score)),
        );
        map.insert(
            "stack_draw_two".into(),
            RuleValue::Bool(self.stack_draw_two),
        );
        map.insert(
            "stack_draw_four".into(),
            RuleValue::Bool(self.stack_draw_four),
        );
        map.insert(
            "draw_until_playable".into(),
            RuleValue::Bool(self.draw_until_playable),
        );
        map.insert(
            "seven_zero_swap".into(),
            RuleValue::Bool(self.seven_zero_swap),
        );
        map.insert("jump_in".into(), RuleValue::Bool(self.jump_in));
        map.insert(
            "uno_call_penalty".into(),
            RuleValue::Bool(self.uno_call_penalty),
        );
        map
    }
}

fn get_i64(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<i64, String> {
    map.get(key)
        .and_then(RuleValue::as_i64)
        .ok_or_else(|| format!("missing or invalid integer rule '{key}'"))
}

fn get_u32(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<u32, String> {
    u32::try_from(get_i64(map, key)?).map_err(|_| format!("rule '{key}' does not fit in u32"))
}

fn get_bool(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<bool, String> {
    map.get(key)
        .and_then(RuleValue::as_bool)
        .ok_or_else(|| format!("missing or invalid boolean rule '{key}'"))
}

fn visible_when_target_score() -> Option<RuleVisibilityCondition> {
    Some(RuleVisibilityCondition {
        key: "scoring_mode".into(),
        equals: RuleValue::Enum(UnoScoringMode::TargetScore.as_str().into()),
    })
}

/// Declarative schema describing all configurable UNO rules for lobby UI generation.
pub fn rule_schema() -> Vec<RuleFieldSchema> {
    vec![
        RuleFieldSchema {
            key: "scoring_mode".into(),
            label: "Scoring Mode".into(),
            description: "Play a single quick hand or accumulate points until someone reaches the target score.".into(),
            kind: RuleFieldKind::Enum {
                options: vec![
                    RuleEnumOption {
                        value: UnoScoringMode::SingleHand.as_str().into(),
                        label: "Single Hand".into(),
                    },
                    RuleEnumOption {
                        value: UnoScoringMode::TargetScore.as_str().into(),
                        label: "Target Score".into(),
                    },
                ],
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "target_score".into(),
            label: "Target Score".into(),
            description: "Points needed to win the match in Target Score mode.".into(),
            kind: RuleFieldKind::Int {
                min: 100,
                max: 1000,
                step: 50,
            },
            visible_when: visible_when_target_score(),
        },
        RuleFieldSchema {
            key: "stack_draw_two".into(),
            label: "Stack +2".into(),
            description: "Allow stacking a Draw Two onto a pending +2 penalty to pass the growing draw to the next player.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "stack_draw_four".into(),
            label: "Stack +4".into(),
            description: "Allow stacking a Wild Draw Four onto a pending +4 (or +2) penalty.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "draw_until_playable".into(),
            label: "Draw Until Playable".into(),
            description: "Keep drawing cards until you draw a playable card (or the deck runs dry).".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "seven_zero_swap".into(),
            label: "7-0 Hand Swap".into(),
            description: "Playing a 7 swaps hands with a chosen opponent; playing a 0 rotates all hands in play direction.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "jump_in".into(),
            label: "Jump-In".into(),
            description: "Play an exact same color and kind card out of turn to steal the turn.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "uno_call_penalty".into(),
            label: "UNO Call Penalty".into(),
            description: "Dropping to 1 card without calling UNO leaves you catchable for a +2 card penalty.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
    ]
}

/// Returns the three built-in rule presets for UNO.
pub fn built_in_presets() -> Vec<RulePreset> {
    let official = UnoRules::default();
    let chaos = UnoRules {
        scoring_mode: UnoScoringMode::SingleHand,
        target_score: 500,
        stack_draw_two: true,
        stack_draw_four: true,
        draw_until_playable: true,
        seven_zero_swap: true,
        jump_in: true,
        uno_call_penalty: true,
    };
    let tournament = UnoRules {
        scoring_mode: UnoScoringMode::TargetScore,
        target_score: 500,
        stack_draw_two: false,
        stack_draw_four: false,
        draw_until_playable: false,
        seven_zero_swap: false,
        jump_in: false,
        uno_call_penalty: true,
    };

    vec![
        RulePreset {
            id: "official-uno".into(),
            game_id: GAME_ID.into(),
            name: "Official UNO".into(),
            description: "Classic single-hand UNO with standard actions and +2 UNO catch penalty."
                .into(),
            built_in: true,
            values: official.to_map(),
        },
        RulePreset {
            id: "chaos-house-rules".into(),
            game_id: GAME_ID.into(),
            name: "Chaos House Rules".into(),
            description: "Stack +2/+4, draw until playable, 7-0 hand swaps, Jump-In, and UNO catch penalties.".into(),
            built_in: true,
            values: chaos.to_map(),
        },
        RulePreset {
            id: "tournament-500".into(),
            game_id: GAME_ID.into(),
            name: "Tournament 500".into(),
            description: "Official rules played across multiple hands — first player to 500 points wins.".into(),
            built_in: true,
            values: tournament.to_map(),
        },
    ]
}
