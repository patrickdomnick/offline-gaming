use platform_core::{
    RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue, validate_rules_against_schema,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique game plugin identifier for Exploding Kittens.
pub const GAME_ID: &str = "exploding-kittens";

/// Configurable house rules for an Exploding Kittens match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EkRules {
    /// Playing Attack while already attacked adds `+2` turns onto the next player.
    pub attack_stacking: bool,
    /// Enable 2-of-a-kind random steal, 3-of-a-kind named steal, and 5-different discard fetch.
    pub combos_enabled: bool,
    /// Starting hand size per player (includes 1 guaranteed Defuse).
    pub starting_hand_size: u8,
    /// Number of round wins required to win the match.
    pub rounds_to_win: u8,
}

impl Default for EkRules {
    fn default() -> Self {
        Self {
            attack_stacking: true,
            combos_enabled: true,
            starting_hand_size: 8,
            rounds_to_win: 1,
        }
    }
}

impl EkRules {
    /// Parses and validates rules from the platform's generic rule map.
    pub fn from_map(map: &BTreeMap<String, RuleValue>) -> Result<Self, String> {
        validate_rules_against_schema(&rule_schema(), map)?;

        let attack_stacking = get_bool(map, "attack_stacking")?;
        let combos_enabled = get_bool(map, "combos_enabled")?;
        let starting_hand_size = get_u8(map, "starting_hand_size")?;
        let rounds_to_win = get_u8(map, "rounds_to_win")?;

        Ok(Self {
            attack_stacking,
            combos_enabled,
            starting_hand_size,
            rounds_to_win,
        })
    }

    /// Serializes this rule set into the platform's generic rule map format.
    pub fn to_map(&self) -> BTreeMap<String, RuleValue> {
        let mut map = BTreeMap::new();
        map.insert(
            "attack_stacking".into(),
            RuleValue::Bool(self.attack_stacking),
        );
        map.insert(
            "combos_enabled".into(),
            RuleValue::Bool(self.combos_enabled),
        );
        map.insert(
            "starting_hand_size".into(),
            RuleValue::Int(self.starting_hand_size.into()),
        );
        map.insert(
            "rounds_to_win".into(),
            RuleValue::Int(self.rounds_to_win.into()),
        );
        map
    }
}

fn get_i64(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<i64, String> {
    map.get(key)
        .and_then(RuleValue::as_i64)
        .ok_or_else(|| format!("missing or invalid integer rule '{key}'"))
}

fn get_u8(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<u8, String> {
    u8::try_from(get_i64(map, key)?).map_err(|_| format!("rule '{key}' does not fit in u8"))
}

fn get_bool(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<bool, String> {
    map.get(key)
        .and_then(RuleValue::as_bool)
        .ok_or_else(|| format!("missing or invalid boolean rule '{key}'"))
}

/// Declarative schema describing all configurable Exploding Kittens rules.
pub fn rule_schema() -> Vec<RuleFieldSchema> {
    vec![
        RuleFieldSchema {
            key: "attack_stacking".into(),
            label: "Stacking Attacks".into(),
            description: "Playing Attack while under attack adds +2 turns onto the next player."
                .into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "combos_enabled".into(),
            label: "Special Combos".into(),
            description:
                "Allow 2-of-a-kind random steals, 3-of-a-kind named steals, and 5-different discard picks."
                    .into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "starting_hand_size".into(),
            label: "Starting Hand Size".into(),
            description: "Cards dealt to each player at round start (includes 1 Defuse).".into(),
            kind: RuleFieldKind::Int {
                min: 5,
                max: 8,
                step: 1,
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "rounds_to_win".into(),
            label: "Rounds to Win".into(),
            description: "First player to survive this many rounds wins the match.".into(),
            kind: RuleFieldKind::Int {
                min: 1,
                max: 5,
                step: 1,
            },
            visible_when: None,
        },
    ]
}

/// Returns the built-in rule presets for Exploding Kittens.
pub fn built_in_presets() -> Vec<RulePreset> {
    let official = EkRules::default();
    let quick_fuse = EkRules {
        starting_hand_size: 5,
        ..EkRules::default()
    };
    let party_chaos = EkRules {
        attack_stacking: true,
        combos_enabled: true,
        starting_hand_size: 8,
        rounds_to_win: 3,
    };

    vec![
        RulePreset {
            id: "official-ek".into(),
            game_id: GAME_ID.into(),
            name: "Official Exploding Kittens".into(),
            description: "Stacking attacks, combos enabled, 8-card starting hands, 1 round.".into(),
            built_in: true,
            values: official.to_map(),
        },
        RulePreset {
            id: "quick-fuse".into(),
            game_id: GAME_ID.into(),
            name: "Quick Fuse".into(),
            description: "Lean 5-card starting hands so every draw gets tense immediately.".into(),
            built_in: true,
            values: quick_fuse.to_map(),
        },
        RulePreset {
            id: "party-chaos".into(),
            game_id: GAME_ID.into(),
            name: "Party Chaos".into(),
            description: "First to 3 surviving rounds with full combos and stacking attacks."
                .into(),
            built_in: true,
            values: party_chaos.to_map(),
        },
    ]
}
