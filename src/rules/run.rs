//! The gauntlet: a fixed ladder of opponents ending in a boss, played with
//! one deck of the player's choosing.

use rand::{Rng, SeedableRng, rngs::StdRng};

use super::card::CardId::*;
use super::{
    battle::{BattleState, Combatant, Event, STARTING_RESOLVE},
    deck::{Deck, DeckList},
};

/// A scripted opponent with a fixed, legal deck.
pub struct Encounter {
    pub name: &'static str,
    pub title: &'static str,
    /// Resolve the opponent starts with (the main difficulty knob).
    pub resolve: u32,
    pub list: DeckList,
}

impl Encounter {
    pub fn deck(&self) -> Deck {
        Deck::from_list(self.name, self.list)
    }

    /// Whether this is the final battle.
    pub fn is_boss(&self) -> bool {
        std::ptr::eq(self, ENCOUNTERS.last().expect("encounters"))
    }
}

/// The battles of a gauntlet, in order. The last one is the boss.
pub static ENCOUNTERS: [Encounter; 5] = [
    Encounter {
        name: "Grove Keeper",
        title: "A patient tender of moss and vine. Fire burns her garden.",
        resolve: 3,
        list: &[
            (3, Sproutling),
            (1, Thornwarden),
            (3, Sporeling),
            (2, Scamperpup),
            (14, GrassEnergy),
            (3, Potion),
            (1, FieldMedic),
            (3, QuickDraw),
        ],
    },
    Encounter {
        name: "Cinder Duelist",
        title: "Burns through her own energy for huge hits. Water douses her flames.",
        resolve: 4,
        list: &[
            (3, Emberkit),
            (3, Blazefang),
            (2, Infernadon),
            (3, Cinderpaw),
            (2, Pyrrhawk),
            (1, Magmaurus),
            (11, FireEnergy),
            (2, GrowthCharm),
            (1, TauntingHorn),
            (1, BattleCry),
            (1, FieldResearcher),
        ],
    },
    Encounter {
        name: "Storm Tinkerer",
        title: "Stuns you, then strips your energy. Earth grounds her sparks.",
        resolve: 4,
        list: &[
            (3, Voltwisp),
            (1, Stormcaller),
            (3, Sparkit),
            (1, Ampereel),
            (2, Scamperpup),
            (13, LightningEnergy),
            (1, Sabotage),
            (3, QuickDraw),
            (1, Switch),
            (2, Potion),
        ],
    },
    Encounter {
        name: "Quarry Baron",
        title: "Walls of stone and a heavy fist. Grass splits the rock.",
        resolve: 5,
        list: &[
            (3, Pebblet),
            (2, Cragmaw),
            (1, Titanolith),
            (2, Boulderback),
            (2, Grizzlord),
            (13, EarthEnergy),
            (2, Potion),
            (2, BattleCry),
            (2, FieldResearcher),
            (1, GrowthCharm),
        ],
    },
    Encounter {
        name: "The Tempest Queen",
        title: "The final challenger. Her tides drown fire and her storms break water; \
                only a deck that can answer both will win.",
        resolve: 6,
        list: &[
            (3, Puddlefin),
            (2, Tidalisk),
            (1, Leviathorn),
            (3, Voltwisp),
            (2, Stormcaller),
            (1, Tempestral),
            (6, WaterEnergy),
            (6, LightningEnergy),
            (2, Potion),
            (1, BattleCry),
            (1, TauntingHorn),
            (2, FieldResearcher),
        ],
    },
];

/// One attempt at beating every encounter with one deck.
pub struct RunState {
    pub deck: Deck,
    /// Index into [`ENCOUNTERS`] of the next battle.
    pub floor: usize,
    rng: StdRng,
}

impl RunState {
    pub fn new(deck: Deck, seed: u64) -> Self {
        Self {
            deck,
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

    /// Starts the battle for the current floor (also used to retry it).
    pub fn start_battle(&mut self) -> Option<(BattleState, Vec<Event>)> {
        let enc = self.encounter()?;
        let seed = self.rng.random();
        Some(BattleState::new(
            Combatant {
                name: "You".to_string(),
                deck: self.deck.cards.clone(),
                resolve: STARTING_RESOLVE,
            },
            Combatant {
                name: enc.name.to_string(),
                deck: enc.deck().cards,
                resolve: enc.resolve,
            },
            seed,
        ))
    }

    /// Records a victory and moves on to the next opponent.
    pub fn record_victory(&mut self) {
        self.floor += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::deck::PREBUILT;

    #[test]
    fn encounter_decks_are_legal() {
        for enc in &ENCOUNTERS {
            let deck = enc.deck();
            assert!(deck.is_legal(), "{}: {:?}", enc.name, deck.problems());
            crate::rules::deck::tests::assert_evolutions_supported(&deck, enc.name);
        }
        assert!(ENCOUNTERS.last().unwrap().is_boss());
        assert!(!ENCOUNTERS[0].is_boss());
    }

    #[test]
    fn victory_advances_through_the_gauntlet() {
        let mut run = RunState::new(PREBUILT[0].deck(), 1);
        for _ in 0..ENCOUNTERS.len() {
            assert!(run.start_battle().is_some());
            run.record_victory();
        }
        assert!(run.is_complete());
        assert!(run.start_battle().is_none());
    }
}
