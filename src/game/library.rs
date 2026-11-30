//! The player's saved decks, loaded at startup and written on every change.

use bevy::prelude::*;

use crate::{
    rules::deck::{self, Deck, PREBUILT},
    save,
};

pub(super) fn plugin(app: &mut App) {
    app.insert_resource(DeckLibrary::load());
}

/// Decks the player has built and saved. Prebuilt decks are not stored here;
/// they come from [`PREBUILT`].
#[derive(Resource, Debug, Default)]
pub struct DeckLibrary {
    pub decks: Vec<Deck>,
    /// The last load or save error, shown in the deck builder.
    pub error: Option<String>,
}

impl DeckLibrary {
    fn load() -> Self {
        match save::load_decks() {
            Ok(text) => Self {
                decks: text.as_deref().map(deck::from_text).unwrap_or_default(),
                error: None,
            },
            Err(e) => {
                warn!("Couldn't load saved decks: {e}");
                Self {
                    decks: Vec::new(),
                    error: Some(e),
                }
            }
        }
    }

    /// Writes every deck to storage.
    pub fn persist(&mut self) {
        match save::save_decks(&deck::to_text(&self.decks)) {
            Ok(()) => self.error = None,
            Err(e) => {
                warn!("Couldn't save decks: {e}");
                self.error = Some(e);
            }
        }
    }
}

/// A deck the player can pick: one of theirs or a prebuilt one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckRef {
    Saved(usize),
    Prebuilt(usize),
}

impl DeckRef {
    /// Every deck, the player's own first.
    pub fn all(library: &DeckLibrary) -> Vec<DeckRef> {
        (0..library.decks.len())
            .map(DeckRef::Saved)
            .chain((0..PREBUILT.len()).map(DeckRef::Prebuilt))
            .collect()
    }

    pub fn deck(self, library: &DeckLibrary) -> Deck {
        match self {
            DeckRef::Saved(i) => library.decks[i].clone(),
            DeckRef::Prebuilt(i) => PREBUILT[i].deck(),
        }
    }

    /// A short second line for the deck's label.
    pub fn subtitle(self, library: &DeckLibrary) -> String {
        match self {
            DeckRef::Saved(_) => {
                let deck = self.deck(library);
                match deck.problems().first() {
                    Some(problem) => problem.clone(),
                    None => "Your deck".to_string(),
                }
            }
            DeckRef::Prebuilt(_) => "Prebuilt".to_string(),
        }
    }
}
