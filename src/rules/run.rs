//! Run structure: a sequence of battles with deck growth in between.

use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};

use super::{
    battle::{BattleState, Combatant, Event, STARTING_RESOLVE},
    card::{CardId, CardKind, Stage},
};
use CardId::*;

/// A scripted opponent.
pub struct Encounter {
    pub name: &'static str,
    pub title: &'static str,
    /// Resolve the opponent starts with (the StS-style "enemy HP" knob).
    pub resolve: u32,
    pub deck: &'static [CardId],
}

/// The battles of a run, in order.
pub static ENCOUNTERS: [Encounter; 3] = [
    Encounter {
        name: "Grove Keeper",
        title: "A patient tender of moss and vine.",
        resolve: 3,
        deck: &[
            Sproutling,
            Sproutling,
            Sproutling,
            Thornwarden,
            GrassEnergy,
            GrassEnergy,
            GrassEnergy,
            GrassEnergy,
            GrassEnergy,
            GrassEnergy,
            Potion,
            QuickDraw,
        ],
    },
    Encounter {
        name: "Storm Tinkerer",
        title: "Hoards coins and sparks in equal measure.",
        resolve: 4,
        deck: &[
            Voltwisp,
            Voltwisp,
            Stormcaller,
            Scamperpup,
            Scamperpup,
            LightningEnergy,
            LightningEnergy,
            LightningEnergy,
            LightningEnergy,
            LightningEnergy,
            LightningEnergy,
            CoinPurse,
            Sabotage,
        ],
    },
    Encounter {
        name: "Tide Warden",
        title: "The final guardian. Fire fears the water.",
        resolve: 4,
        deck: &[
            Puddlefin,
            Puddlefin,
            Hoardling,
            Tidalisk,
            WaterEnergy,
            WaterEnergy,
            WaterEnergy,
            WaterEnergy,
            WaterEnergy,
            WaterEnergy,
            WaterEnergy,
            FieldResearcher,
            Potion,
            Merchant,
        ],
    },
];

/// The deck every run starts with.
pub fn starter_deck() -> Vec<CardId> {
    vec![
        Emberkit, Emberkit, Emberkit, Blazefang, Scamperpup, FireEnergy, FireEnergy, FireEnergy,
        FireEnergy, FireEnergy, FireEnergy, Potion, CoinPurse,
    ]
}

/// The cards shuffled into each battle's shared market.
pub fn market_pool() -> Vec<CardId> {
    let mut pool = Vec::new();
    for id in CardId::ALL {
        let copies = match &id.def().kind {
            CardKind::Energy(_) => 3,
            CardKind::Creature(c) if c.stage == Stage::Basic => 2,
            CardKind::Creature(_) => 2,
            CardKind::Trainer(_) => 2,
        };
        pool.extend(std::iter::repeat_n(id, copies));
    }
    pool
}

/// Long-lived state for one attempt at clearing every encounter.
pub struct RunState {
    pub deck: Vec<CardId>,
    /// Index into [`ENCOUNTERS`] of the next battle.
    pub floor: usize,
    rng: StdRng,
}

impl RunState {
    pub fn new(seed: u64) -> Self {
        Self {
            deck: starter_deck(),
            floor: 0,
            rng: StdRng::seed_from_u64(seed),
        }
    }

    pub fn encounter(&self) -> Option<&'static Encounter> {
        ENCOUNTERS.get(self.floor)
    }

    pub fn is_complete(&self) -> bool {
        self.floor >= ENCOUNTERS.len()
    }

    /// Starts the battle for the current floor.
    pub fn start_battle(&mut self) -> Option<(BattleState, Vec<Event>)> {
        let enc = self.encounter()?;
        let seed = self.rng.random();
        Some(BattleState::new(
            Combatant {
                name: "You".to_string(),
                deck: self.deck.clone(),
                resolve: STARTING_RESOLVE,
            },
            Combatant {
                name: enc.name.to_string(),
                deck: enc.deck.to_vec(),
                resolve: enc.resolve,
            },
            market_pool(),
            seed,
        ))
    }

    /// Records a victory: cards bought during the battle join the deck.
    pub fn record_victory(&mut self, bought: &[CardId]) {
        self.deck.extend_from_slice(bought);
        self.floor += 1;
    }

    /// Three distinct non-energy cards to choose a reward from.
    pub fn reward_choices(&mut self) -> Vec<CardId> {
        let mut pool: Vec<CardId> = CardId::ALL
            .into_iter()
            .filter(|id| id.def().energy().is_none())
            .collect();
        pool.shuffle(&mut self.rng);
        pool.truncate(3);
        pool
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_deck_has_a_basic_creature() {
        let has_basic = |deck: &[CardId]| {
            deck.iter()
                .any(|id| id.def().creature().is_some_and(|c| c.stage == Stage::Basic))
        };
        assert!(has_basic(&starter_deck()));
        for enc in &ENCOUNTERS {
            assert!(has_basic(enc.deck), "{}", enc.name);
        }
    }

    #[test]
    fn victory_adds_bought_cards_and_advances() {
        let mut run = RunState::new(1);
        let before = run.deck.len();
        run.record_victory(&[Potion, Merchant]);
        assert_eq!(run.deck.len(), before + 2);
        assert_eq!(run.floor, 1);
        let choices = run.reward_choices();
        assert_eq!(choices.len(), 3);
        assert!(choices.iter().all(|c| c.def().energy().is_none()));
    }
}
