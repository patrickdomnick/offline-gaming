use platform_core::{
    RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue, validate_rules_against_schema,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique game plugin identifier for NOPE!
pub const GAME_ID: &str = "nope";

/// Configurable house rules for a NOPE! match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NopeRules {
    /// Includes the 12 action cards (4 Reset, 4 Invisible, 4 Nominate).
    /// Disable for Kids / Basic 92-card mode.
    pub action_cards_enabled: bool,
    /// Configured starting hand size (5..=10). In 2-player games, leaving this at
    /// the default `6` applies the official 2-player starting hand size of `8`.
    pub starting_hand_size: u8,
    /// Draw 2 cards on a miss in 2-player games.
    pub two_player_double_draw: bool,
    /// Number of round wins required to win the match.
    pub rounds_to_win: u8,
}

impl Default for NopeRules {
    fn default() -> Self {
        Self {
            action_cards_enabled: true,
            starting_hand_size: 6,
            two_player_double_draw: true,
            rounds_to_win: 1,
        }
    }
}

impl NopeRules {
    /// Returns the actual number of cards dealt per player at the start of a round.
    /// Official NOPE! rules deal 8 cards in 2-player games when left at the default `6`.
    pub fn effective_starting_hand_size(&self, player_count: usize) -> u8 {
        if player_count == 2 && self.starting_hand_size == 6 {
            8
        } else {
            self.starting_hand_size
        }
    }

    /// Returns the number of cards drawn on a miss for this match player count.
    pub fn draw_penalty_count(&self, player_count: usize) -> usize {
        if player_count == 2 && self.two_player_double_draw {
            2
        } else {
            1
        }
    }

    /// Parses and validates rules from a schema-driven rule map.
    pub fn from_map(map: &BTreeMap<String, RuleValue>) -> Result<Self, String> {
        validate_rules_against_schema(&rule_schema(), map)?;

        Ok(Self {
            action_cards_enabled: get_bool(map, "action_cards_enabled")?,
            starting_hand_size: get_u8(map, "starting_hand_size")?,
            two_player_double_draw: get_bool(map, "two_player_double_draw")?,
            rounds_to_win: get_u8(map, "rounds_to_win")?,
        })
    }

    /// Serializes this rule set into the platform's generic rule map format.
    pub fn to_map(&self) -> BTreeMap<String, RuleValue> {
        let mut map = BTreeMap::new();
        map.insert(
            "action_cards_enabled".into(),
            RuleValue::Bool(self.action_cards_enabled),
        );
        map.insert(
            "starting_hand_size".into(),
            RuleValue::Int(self.starting_hand_size.into()),
        );
        map.insert(
            "two_player_double_draw".into(),
            RuleValue::Bool(self.two_player_double_draw),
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

/// Declarative schema describing all configurable NOPE! rules for lobby UI generation.
pub fn rule_schema() -> Vec<RuleFieldSchema> {
    vec![
        RuleFieldSchema {
            key: "action_cards_enabled".into(),
            label: "Action Cards".into(),
            description: "Include the 12 action cards (4 Reset, 4 Invisible, 4 Nominate). Turn off for Kids/Basic 92-card mode.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "starting_hand_size".into(),
            label: "Starting Hand Size".into(),
            description: "Cards dealt to each player at round start (2-player games deal 8 when left at default 6).".into(),
            kind: RuleFieldKind::Int {
                min: 5,
                max: 10,
                step: 1,
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "two_player_double_draw".into(),
            label: "2-Player Double Draw".into(),
            description: "Draw 2 penalty cards instead of 1 when unable to play in a 2-player game.".into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "rounds_to_win".into(),
            label: "Rounds to Win".into(),
            description: "First player to survive and win this many rounds wins the match.".into(),
            kind: RuleFieldKind::Int {
                min: 1,
                max: 5,
                step: 1,
            },
            visible_when: None,
        },
    ]
}

/// Returns the three built-in rule presets for NOPE!.
pub fn built_in_presets() -> Vec<RulePreset> {
    let official = NopeRules::default();
    let kids_basic = NopeRules {
        action_cards_enabled: false,
        ..NopeRules::default()
    };
    let best_of_3 = NopeRules {
        rounds_to_win: 3,
        ..NopeRules::default()
    };

    vec![
        RulePreset {
            id: "official-nope".into(),
            game_id: GAME_ID.into(),
            name: "Official NOPE!".into(),
            description: "Full 104-card deck with Reset, Invisible, and Nominate action cards. Last player standing wins.".into(),
            built_in: true,
            values: official.to_map(),
        },
        RulePreset {
            id: "kids-basic".into(),
            game_id: GAME_ID.into(),
            name: "Kids / Basic".into(),
            description: "92-card color-and-number deck with all 12 action cards removed.".into(),
            built_in: true,
            values: kids_basic.to_map(),
        },
        RulePreset {
            id: "best-of-3".into(),
            game_id: GAME_ID.into(),
            name: "Best of 3".into(),
            description: "Full 104-card NOPE! match played until one player wins 3 rounds.".into(),
            built_in: true,
            values: best_of_3.to_map(),
        },
    ]
}
