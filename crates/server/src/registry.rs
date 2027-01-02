use platform_core::{
    GameActionError, GameDescriptor, GameEvent, GameModule, PlayerId, PlayerInfo, RuleValue,
    TableSceneSpec,
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Type-erased game plugin interface so `RoomManager` can host any [`GameModule`].
pub trait DynGame: Send + Sync + 'static {
    fn id(&self) -> String;
    fn descriptor(&self) -> GameDescriptor;
    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String>;
    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Box<dyn DynGameState>, String>;
}

/// Type-erased active match state produced by a [`DynGame`].
pub trait DynGameState: Send + Sync + 'static {
    fn game_id(&self) -> &str;
    fn apply_action_json(
        &mut self,
        player_id: &PlayerId,
        action: serde_json::Value,
    ) -> Result<Vec<GameEvent>, GameActionError>;
    fn start_next_round(&mut self, seed: u64) -> Result<Vec<GameEvent>, GameActionError>;
    fn project_for_player_json(&self, viewer: Option<&PlayerId>) -> serde_json::Value;
    fn project_for_tv_json(&self) -> serde_json::Value;
    fn project_table_scene(&self) -> TableSceneSpec;
    fn is_match_over(&self) -> bool;
    fn step_bot(
        &mut self,
        bot_id: &PlayerId,
        rng_seed: u64,
    ) -> Result<Option<Vec<GameEvent>>, GameActionError>;
}

struct ModuleAdapter<M: GameModule>(Arc<M>);

struct ModuleStateAdapter<M: GameModule> {
    game_id: String,
    module: Arc<M>,
    state: M::State,
}

impl<M: GameModule> DynGame for ModuleAdapter<M> {
    fn id(&self) -> String {
        self.0.descriptor().id
    }

    fn descriptor(&self) -> GameDescriptor {
        self.0.descriptor()
    }

    fn validate_rules(&self, rules: &BTreeMap<String, RuleValue>) -> Result<(), String> {
        self.0.validate_rules(rules)
    }

    fn new_match(
        &self,
        players: &[PlayerInfo],
        rules: &BTreeMap<String, RuleValue>,
        seed: u64,
    ) -> Result<Box<dyn DynGameState>, String> {
        let state = self.0.new_match(players, rules, seed)?;
        Ok(Box::new(ModuleStateAdapter {
            game_id: self.id(),
            module: Arc::clone(&self.0),
            state,
        }))
    }
}

impl<M: GameModule> DynGameState for ModuleStateAdapter<M> {
    fn game_id(&self) -> &str {
        &self.game_id
    }

    fn apply_action_json(
        &mut self,
        player_id: &PlayerId,
        action: serde_json::Value,
    ) -> Result<Vec<GameEvent>, GameActionError> {
        let typed: M::Action = serde_json::from_value(action)
            .map_err(|err| GameActionError::InvalidPayload(err.to_string()))?;
        self.module.apply_action(&mut self.state, player_id, typed)
    }

    fn start_next_round(&mut self, seed: u64) -> Result<Vec<GameEvent>, GameActionError> {
        self.module.start_next_round(&mut self.state, seed)
    }

    fn project_for_player_json(&self, viewer: Option<&PlayerId>) -> serde_json::Value {
        let view = self.module.project_for_player(&self.state, viewer);
        serde_json::to_value(view).unwrap_or(serde_json::Value::Null)
    }

    fn project_for_tv_json(&self) -> serde_json::Value {
        let view = self.module.project_for_tv(&self.state);
        serde_json::to_value(view).unwrap_or(serde_json::Value::Null)
    }

    fn project_table_scene(&self) -> TableSceneSpec {
        self.module.project_table_scene(&self.state)
    }

    fn is_match_over(&self) -> bool {
        self.module.is_match_over(&self.state)
    }

    fn step_bot(
        &mut self,
        bot_id: &PlayerId,
        rng_seed: u64,
    ) -> Result<Option<Vec<GameEvent>>, GameActionError> {
        let Some(action) = self.module.bot_decide(&mut self.state, bot_id, rng_seed) else {
            return Ok(None);
        };
        self.module
            .apply_action(&mut self.state, bot_id, action)
            .map(Some)
    }
}

/// Ordered registry of available game plugins.
#[derive(Clone, Default)]
pub struct GameRegistry {
    order: Vec<String>,
    games: BTreeMap<String, Arc<dyn DynGame>>,
}

impl GameRegistry {
    /// Creates the default platform catalog with all 8 built-in games.
    pub fn default_catalog() -> Self {
        let mut registry = Self::default();
        registry.register(game_cabo::CaboGame);
        registry.register(game_uno::UnoGame);
        registry.register(game_flip7::Flip7Game);
        registry.register(game_flip7_vengeance::Flip7VengeanceGame);
        registry.register(game_nope::NopeGame);
        registry.register(game_skyjo::SkyjoGame);
        registry.register(game_exploding_kittens::ExplodingKittensGame);
        registry.register(game_wizard::WizardGame);
        registry
    }

    /// Registers a strongly typed [`GameModule`] plugin in one line.
    pub fn register<M: GameModule>(&mut self, module: M) {
        let adapter: Arc<dyn DynGame> = Arc::new(ModuleAdapter(Arc::new(module)));
        let id = adapter.id();
        if !self.games.contains_key(&id) {
            self.order.push(id.clone());
        }
        self.games.insert(id, adapter);
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn DynGame>> {
        self.games.get(id).cloned()
    }

    pub fn default_game_id(&self) -> String {
        self.order
            .first()
            .cloned()
            .expect("GameRegistry must have at least one registered game")
    }

    pub fn descriptors(&self) -> Vec<GameDescriptor> {
        self.order
            .iter()
            .filter_map(|id| self.games.get(id).map(|g| g.descriptor()))
            .collect()
    }

    pub fn game_ids(&self) -> Vec<String> {
        self.order.clone()
    }
}
