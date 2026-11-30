//! A paged shelf of decks, shown as their cover card with a label. Used by
//! the deck picker before a gauntlet and by the deck builder's deck list.
//!
//! The owner spawns it with [`spawn_shelf`], reads clicks on [`ShelfItem`]
//! cards from [`CardEvents`](super::input::CardEvents), and respawns it when
//! the page changes. [`layout_shelf`] animates the boxes.

use bevy::{prelude::*, sprite::Anchor};

use super::{
    TableSet,
    anim::{CardTarget, Interact},
    buttons::{ButtonAction, spawn_button},
    card_view::spawn_card,
    input::CardInteraction,
    shapes::Shapes,
    style::*,
};
use crate::rules::card::CardId;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, layout_shelf.in_set(TableSet::Layout));
}

/// Deck boxes per page.
pub const PER_PAGE: usize = 12;
const COLUMNS: usize = 6;
const SCALE: f32 = 1.0;

/// One deck box.
pub struct ShelfEntry {
    pub title: String,
    pub subtitle: String,
    /// The card shown face up, or `None` for a face-down "new deck" box.
    pub cover: Option<CardId>,
    /// Dimmed and unclickable when false.
    pub enabled: bool,
}

/// A deck box card; the index into the full entry list.
#[derive(Component, Debug, Clone, Copy)]
pub struct ShelfItem {
    pub index: usize,
    slot: usize,
    enabled: bool,
    face_up: bool,
}

/// Everything spawned by [`spawn_shelf`], so the owner can despawn it.
#[derive(Component, Debug, Clone, Copy)]
pub struct ShelfPart;

/// Number of pages for `n` entries.
pub fn pages(n: usize) -> usize {
    n.div_ceil(PER_PAGE).max(1)
}

fn slot_pos(slot: usize) -> Vec2 {
    let (col, row) = (slot % COLUMNS, slot / COLUMNS);
    Vec2::new(-500.0 + col as f32 * 200.0, 120.0 - row as f32 * 255.0)
}

/// Spawns page `page` of `entries`, tagged with [`ShelfPart`] and `scope`.
pub fn spawn_shelf<C: Component + Clone>(
    commands: &mut Commands,
    shapes: &Shapes,
    entries: &[ShelfEntry],
    page: usize,
    scope: C,
) {
    let start = page * PER_PAGE;
    for (slot, entry) in entries.iter().enumerate().skip(start).take(PER_PAGE) {
        let (index, slot) = (slot, slot - start);
        let pos = slot_pos(slot);
        let card = spawn_card(
            commands,
            shapes,
            entry.cover.unwrap_or(CardId::Emberkit),
            None,
            pos + Vec2::new(0.0, -420.0),
            0.6,
            false,
        );
        commands.entity(card).insert((
            ShelfItem {
                index,
                slot,
                enabled: entry.enabled,
                face_up: entry.cover.is_some(),
            },
            ShelfPart,
            scope.clone(),
            CardTarget {
                hold: 0.05 + slot as f32 * 0.04,
                ..CardTarget::at(pos + Vec2::new(0.0, -420.0), false)
            },
        ));
        let alpha = if entry.enabled { 1.0 } else { 0.45 };
        commands.spawn((
            text2d(
                entry.title.clone(),
                11.0,
                PAPER.with_alpha(alpha),
                Anchor::CENTER,
                (pos + Vec2::new(0.0, -92.0)).extend(940.0),
            ),
            ShelfPart,
            scope.clone(),
        ));
        commands.spawn((
            text2d(
                entry.subtitle.clone(),
                8.0,
                if entry.enabled {
                    GOLD
                } else {
                    DANGER.lighter(0.15)
                },
                Anchor::CENTER,
                (pos + Vec2::new(0.0, -108.0)).extend(940.0),
            ),
            ShelfPart,
            scope.clone(),
        ));
    }

    let total = pages(entries.len());
    if total > 1 {
        for (dir, label, x) in [(-1, "<", -110.0), (1, ">", 110.0)] {
            let b = spawn_button(
                commands,
                shapes,
                ButtonAction::ShelfPage(dir),
                label,
                Vec2::new(x, -315.0),
                Vec2::new(60.0, 40.0),
                BUTTON_ALT,
            );
            commands.entity(b).insert((ShelfPart, scope.clone()));
        }
        commands.spawn((
            text2d(
                format!("Page {} of {total}", page + 1),
                10.0,
                PAPER,
                Anchor::CENTER,
                Vec3::new(0.0, -315.0, 940.0),
            ),
            ShelfPart,
            scope,
        ));
    }
}

/// Floats the deck boxes and pops the hovered one.
pub fn layout_shelf(
    time: Res<Time>,
    interaction: Res<CardInteraction>,
    mut cards: Query<(Entity, &ShelfItem, &mut CardTarget)>,
) {
    let t = time.elapsed_secs();
    for (entity, item, mut target) in &mut cards {
        if target.hold > 0.0 {
            continue;
        }
        let i = item.slot as f32;
        let hovered = interaction.hovered == Some(entity) && item.enabled;
        target.interact = if item.enabled {
            Interact::Click
        } else {
            Interact::None
        };
        target.face_up = item.face_up;
        target.pos = slot_pos(item.slot) + Vec2::new(0.0, (t * 1.3 + i * 1.7).sin() * 4.0);
        target.rot = (t * 1.1 + i).sin() * 0.025;
        target.scale = SCALE * if hovered { 1.12 } else { 1.0 };
        target.z = 100.0 + i * 2.0 + if hovered { 50.0 } else { 0.0 };
        target.lift = if hovered { 1.0 } else { 0.3 };
    }
}
