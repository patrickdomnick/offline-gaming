use platform_core::{
    RuleFieldKind, RuleFieldSchema, RulePreset, RuleValue, validate_rules_against_schema,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique game plugin identifier for Wizard.
pub const GAME_ID: &str = "wizard";

/// Configurable house rules for a Wizard match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WizardRules {
    /// "Screw the Dealer": in sequential bidding, the final bidder cannot make
    /// total bids equal the number of tricks in the round.
    pub forbidden_even_bid: bool,
    /// Simultaneous blind bidding; bids are revealed only once every player locks in.
    pub hidden_bidding: bool,
    /// `0` plays the full official match (`deck_size / player_count`); otherwise
    /// capped at `min(max_rounds, deck_size / player_count)`.
    pub max_rounds: u8,
    /// Adds the 7 AMIGO Anniversary special cards (67-card deck).
    pub anniversary_cards: bool,
}

impl WizardRules {
    /// Parses and validates rules from a schema-driven rule map.
    pub fn from_map(map: &BTreeMap<String, RuleValue>) -> Result<Self, String> {
        validate_rules_against_schema(&rule_schema(), map)?;

        Ok(Self {
            forbidden_even_bid: get_bool(map, "forbidden_even_bid")?,
            hidden_bidding: get_bool(map, "hidden_bidding")?,
            max_rounds: get_u8(map, "max_rounds")?,
            anniversary_cards: get_bool(map, "anniversary_cards")?,
        })
    }

    /// Serializes this rule set into the platform's generic rule map format.
    pub fn to_map(&self) -> BTreeMap<String, RuleValue> {
        let mut map = BTreeMap::new();
        map.insert(
            "forbidden_even_bid".into(),
            RuleValue::Bool(self.forbidden_even_bid),
        );
        map.insert(
            "hidden_bidding".into(),
            RuleValue::Bool(self.hidden_bidding),
        );
        map.insert("max_rounds".into(), RuleValue::Int(self.max_rounds.into()));
        map.insert(
            "anniversary_cards".into(),
            RuleValue::Bool(self.anniversary_cards),
        );
        map
    }
}

fn get_bool(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<bool, String> {
    map.get(key)
        .and_then(RuleValue::as_bool)
        .ok_or_else(|| format!("missing or invalid boolean rule '{key}'"))
}

fn get_u8(map: &BTreeMap<String, RuleValue>, key: &str) -> Result<u8, String> {
    let val = map
        .get(key)
        .and_then(RuleValue::as_i64)
        .ok_or_else(|| format!("missing or invalid integer rule '{key}'"))?;
    u8::try_from(val).map_err(|_| format!("rule '{key}' does not fit in u8"))
}

/// Declarative schema describing all configurable Wizard rules for lobby UI generation.
pub fn rule_schema() -> Vec<RuleFieldSchema> {
    vec![
        RuleFieldSchema {
            key: "forbidden_even_bid".into(),
            label: "Screw the Dealer".into(),
            description:
                "In sequential bidding, the last bidder cannot make total bids equal tricks this round."
                    .into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "hidden_bidding".into(),
            label: "Hidden Bidding".into(),
            description:
                "All players submit bids simultaneously; bids reveal once everyone locks in."
                    .into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
        RuleFieldSchema {
            key: "max_rounds".into(),
            label: "Max Rounds".into(),
            description:
                "Maximum rounds to play (0 plays the full official match for the player count)."
                    .into(),
            kind: RuleFieldKind::Int {
                min: 0,
                max: 20,
                step: 1,
            },
            visible_when: None,
        },
        RuleFieldSchema {
            key: "anniversary_cards".into(),
            label: "Anniversary Cards".into(),
            description:
                "Add the 7 AMIGO Anniversary specials: Dragon, Fairy, Bomb, Werewolf, Juggler, Cloud, and Shapeshifter."
                    .into(),
            kind: RuleFieldKind::Bool,
            visible_when: None,
        },
    ]
}

/// Returns the four built-in rule presets for Wizard.
pub fn built_in_presets() -> Vec<RulePreset> {
    let official = WizardRules::default();
    let screw_dealer = WizardRules {
        forbidden_even_bid: true,
        ..WizardRules::default()
    };
    let quick = WizardRules {
        max_rounds: 6,
        ..WizardRules::default()
    };
    let anniversary = WizardRules {
        anniversary_cards: true,
        max_rounds: 8,
        ..WizardRules::default()
    };

    vec![
        RulePreset {
            id: "official-wizard".into(),
            game_id: GAME_ID.into(),
            name: "Official Wizard".into(),
            description: "Classic 60-card deck, full round ladder, standard sequential bidding."
                .into(),
            built_in: true,
            values: official.to_map(),
        },
        RulePreset {
            id: "screw-the-dealer".into(),
            game_id: GAME_ID.into(),
            name: "Screw the Dealer".into(),
            description:
                "Classic 60-card deck where the dealer cannot make total bids equal tricks.".into(),
            built_in: true,
            values: screw_dealer.to_map(),
        },
        RulePreset {
            id: "quick-wizard".into(),
            game_id: GAME_ID.into(),
            name: "Quick Wizard".into(),
            description: "Brisk 6-round match using the classic 60-card deck.".into(),
            built_in: true,
            values: quick.to_map(),
        },
        RulePreset {
            id: "anniversary-chaos".into(),
            game_id: GAME_ID.into(),
            name: "Anniversary Chaos".into(),
            description: "8 rounds with all 7 AMIGO Anniversary special cards mixed into the deck."
                .into(),
            built_in: true,
            values: anniversary.to_map(),
        },
    ]
}
