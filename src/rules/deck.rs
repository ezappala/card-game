//! Decks: construction rules, prebuilt lists and the save-file text format.
//!
//! A legal deck has exactly [`DECK_SIZE`] cards, at most [`MAX_COPIES`] of any
//! card except basic energy, and at least one basic creature.
//!
//! Decks are saved as plain text, one deck per block:
//!
//! ```text
//! deck: Blaze Rush
//! 3 emberkit
//! 11 fireenergy
//!
//! deck: Another Deck
//! ...
//! ```
//!
//! Card names are [`CardId::key`]s. Unknown cards and malformed lines are
//! skipped when loading, so a renamed card only drops out of a saved deck
//! rather than corrupting the file.

use super::card::CardId;
use CardId::*;

/// Cards in a legal deck.
pub const DECK_SIZE: usize = 30;
/// Copies allowed of any one card, except basic energy (unlimited).
pub const MAX_COPIES: usize = 3;
/// Longest allowed deck name, in characters.
pub const MAX_NAME_LEN: usize = 24;

/// A compact deck list: `(copies, card)` pairs.
pub type DeckList = &'static [(u32, CardId)];

/// A named deck. Cards are kept sorted in collection order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deck {
    pub name: String,
    pub cards: Vec<CardId>,
}

/// Copies of `id` a deck may hold.
pub fn copy_limit(id: CardId) -> usize {
    if id.def().energy().is_some() {
        DECK_SIZE
    } else {
        MAX_COPIES
    }
}

impl Deck {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            cards: Vec::new(),
        }
    }

    /// Builds a deck from a compact list.
    pub fn from_list(name: impl Into<String>, list: DeckList) -> Self {
        let mut deck = Self::new(name);
        for &(n, id) in list {
            deck.cards.extend(std::iter::repeat_n(id, n as usize));
        }
        deck.cards.sort();
        deck
    }

    pub fn count(&self, id: CardId) -> usize {
        self.cards.iter().filter(|&&c| c == id).count()
    }

    /// Distinct cards with their counts, in collection order.
    pub fn entries(&self) -> Vec<(CardId, usize)> {
        let mut out: Vec<(CardId, usize)> = Vec::new();
        for &id in &self.cards {
            match out.last_mut() {
                Some((last, n)) if *last == id => *n += 1,
                _ => out.push((id, 1)),
            }
        }
        out
    }

    /// Adds a copy of `id`, if the size and copy limits allow it.
    pub fn add(&mut self, id: CardId) -> Result<(), &'static str> {
        if self.cards.len() >= DECK_SIZE {
            return Err("Your deck is full.");
        }
        if self.count(id) >= copy_limit(id) {
            return Err("You already have the maximum copies of that card.");
        }
        let at = self.cards.partition_point(|&c| c <= id);
        self.cards.insert(at, id);
        Ok(())
    }

    /// Removes one copy of `id`. Returns whether there was one.
    pub fn remove(&mut self, id: CardId) -> bool {
        match self.cards.iter().position(|&c| c == id) {
            Some(i) => {
                self.cards.remove(i);
                true
            }
            None => false,
        }
    }

    /// Everything that stops this deck from being legal. Empty if it's legal.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let n = self.cards.len();
        if n < DECK_SIZE {
            out.push(format!("Add {} more card(s).", DECK_SIZE - n));
        } else if n > DECK_SIZE {
            out.push(format!("Remove {} card(s).", n - DECK_SIZE));
        }
        for (id, count) in self.entries() {
            if count > copy_limit(id) {
                out.push(format!("Too many copies of {}.", id.def().name));
            }
        }
        if !self.cards.iter().any(|id| id.def().is_basic()) {
            out.push("Needs at least one basic creature.".into());
        }
        out
    }

    pub fn is_legal(&self) -> bool {
        self.problems().is_empty()
    }

    /// The card that represents this deck on its box: its highest-stage
    /// creature, preferring the most copies.
    pub fn cover(&self) -> Option<CardId> {
        self.entries()
            .into_iter()
            .filter_map(|(id, n)| id.def().creature().map(|c| (c.stage.level(), n, id)))
            .max_by_key(|&(level, n, id)| (level, n, std::cmp::Reverse(id)))
            .map(|(.., id)| id)
    }

    /// The main element(s) of the deck's creatures, for labels.
    pub fn elements(&self) -> Vec<super::element::Element> {
        let mut out: Vec<_> = self
            .cards
            .iter()
            .filter_map(|id| id.def().creature().map(|c| c.element))
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

/// Serializes decks in the save-file format.
pub fn to_text(decks: &[Deck]) -> String {
    let mut out = String::from("# card-game decks v1\n");
    for deck in decks {
        out.push_str(&format!("\ndeck: {}\n", deck.name.trim()));
        for (id, n) in deck.entries() {
            out.push_str(&format!("{n} {}\n", id.key()));
        }
    }
    out
}

/// Parses decks from the save-file format, skipping anything unreadable.
pub fn from_text(text: &str) -> Vec<Deck> {
    let mut decks: Vec<Deck> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix("deck:") {
            decks.push(Deck::new(clean_name(name)));
            continue;
        }
        let Some(deck) = decks.last_mut() else {
            continue;
        };
        let mut parts = line.split_whitespace();
        let (Some(n), Some(key)) = (parts.next(), parts.next()) else {
            continue;
        };
        let (Ok(n), Some(id)) = (n.parse::<usize>(), CardId::from_key(key)) else {
            continue;
        };
        deck.cards.extend(std::iter::repeat_n(id, n.min(DECK_SIZE)));
    }
    for deck in &mut decks {
        deck.cards.sort();
    }
    decks
}

/// Trims a deck name and limits its length. Falls back to "Untitled".
pub fn clean_name(name: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_LEN)
        .collect();
    if name.is_empty() {
        "Untitled".into()
    } else {
        name
    }
}

/// A ready-made deck players can pick or copy.
pub struct Prebuilt {
    pub name: &'static str,
    pub blurb: &'static str,
    pub list: DeckList,
}

impl Prebuilt {
    pub fn deck(&self) -> Deck {
        Deck::from_list(self.name, self.list)
    }
}

/// Decks every player has from the start. Each is built around one element
/// and its full evolution lines.
pub static PREBUILT: [Prebuilt; 6] = [
    Prebuilt {
        name: "Blaze Rush",
        blurb: "Fire. Hits hard and fast, then burns its energy.",
        list: &[
            (3, Emberkit),
            (2, Blazefang),
            (1, Infernadon),
            (3, Cinderpaw),
            (2, Pyrrhawk),
            (1, Magmaurus),
            (11, FireEnergy),
            (2, Potion),
            (2, QuickDraw),
            (1, BattleCry),
            (1, GrowthCharm),
            (1, FieldResearcher),
        ],
    },
    Prebuilt {
        name: "Tidal Guard",
        blurb: "Water. Stuns, heals and strips the foe's energy.",
        list: &[
            (3, Puddlefin),
            (2, Tidalisk),
            (1, Leviathorn),
            (2, Shellby),
            (1, Bastioclam),
            (2, Frostray),
            (11, WaterEnergy),
            (2, Potion),
            (1, Remedy),
            (1, Sabotage),
            (2, FieldResearcher),
            (1, GrowthCharm),
            (1, Switch),
        ],
    },
    Prebuilt {
        name: "Overgrowth",
        blurb: "Grass. Poisons the foe and outlasts it.",
        list: &[
            (3, Sproutling),
            (2, Thornwarden),
            (1, Elderoak),
            (3, Sporeling),
            (2, Fungaroth),
            (1, Mossback),
            (11, GrassEnergy),
            (1, FieldMedic),
            (1, Potion),
            (2, GrowthCharm),
            (1, TrailMap),
            (2, FieldResearcher),
        ],
    },
    Prebuilt {
        name: "Storm Surge",
        blurb: "Lightning. Fragile, but stuns and scales with energy.",
        list: &[
            (3, Voltwisp),
            (2, Stormcaller),
            (1, Tempestral),
            (3, Sparkit),
            (2, Ampereel),
            (1, Thunderhoof),
            (11, LightningEnergy),
            (2, EnergyRecycler),
            (2, QuickDraw),
            (1, Switch),
            (1, EnergyPouch),
            (1, GrowthCharm),
        ],
    },
    Prebuilt {
        name: "Bedrock",
        blurb: "Earth. Huge health and brutal finishers.",
        list: &[
            (3, Pebblet),
            (2, Cragmaw),
            (1, Titanolith),
            (3, Molekin),
            (2, Talonite),
            (1, Boulderback),
            (12, EarthEnergy),
            (2, Potion),
            (1, GrowthCharm),
            (2, FieldResearcher),
            (1, Switch),
        ],
    },
    Prebuilt {
        name: "Wild Pack",
        blurb: "Neutral. Runs on any energy: no weakness to exploit, but few to fear.",
        list: &[
            (3, Scamperpup),
            (3, Barkhound),
            (2, Wanderwing),
            (2, Grizzlord),
            (2, Hoardling),
            (11, EarthEnergy),
            (2, TauntingHorn),
            (2, QuickDraw),
            (1, TrailMap),
            (1, BattleCry),
            (1, FieldResearcher),
        ],
    },
];

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::rules::card::Stage;

    #[test]
    fn prebuilt_decks_are_legal_and_complete_their_lines() {
        for pre in &PREBUILT {
            let deck = pre.deck();
            assert!(deck.is_legal(), "{}: {:?}", pre.name, deck.problems());
            assert_evolutions_supported(&deck, pre.name);
        }
    }

    /// Every evolution in a deck has what it evolves from in the same deck.
    pub(crate) fn assert_evolutions_supported(deck: &Deck, name: &str) {
        for &id in &deck.cards {
            if let Some(c) = id.def().creature()
                && let Stage::Stage1(from) | Stage::Stage2(from) = c.stage
            {
                assert!(
                    deck.cards.contains(&from),
                    "{name}: {id:?} without {from:?}"
                );
            }
        }
    }

    #[test]
    fn add_respects_limits() {
        let mut deck = Deck::new("Test");
        for _ in 0..MAX_COPIES {
            deck.add(Emberkit).unwrap();
        }
        assert!(deck.add(Emberkit).is_err());
        for _ in 0..(DECK_SIZE - MAX_COPIES) {
            deck.add(FireEnergy).unwrap();
        }
        assert!(deck.add(Potion).is_err(), "full");
        assert!(deck.is_legal());
        assert!(deck.remove(Emberkit));
        assert_eq!(deck.problems(), vec!["Add 1 more card(s).".to_string()]);
    }

    #[test]
    fn energy_only_decks_are_illegal() {
        let deck = Deck::from_list("E", &[(30, FireEnergy)]);
        assert!(!deck.is_legal());
    }

    #[test]
    fn text_format_roundtrips_and_tolerates_junk() {
        let decks: Vec<Deck> = PREBUILT.iter().map(Prebuilt::deck).collect();
        assert_eq!(from_text(&to_text(&decks)), decks);

        let junk = "garbage before\ndeck:  Mine \n2 emberkit\n1 notacard\nx potion\n\n3 potion\n";
        let parsed = from_text(junk);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "Mine");
        assert_eq!(
            parsed[0].cards,
            vec![Emberkit, Emberkit, Potion, Potion, Potion]
        );
    }

    #[test]
    fn cover_prefers_the_highest_stage() {
        assert_eq!(PREBUILT[0].deck().cover(), Some(Infernadon));
    }
}
