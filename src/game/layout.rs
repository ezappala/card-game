//! Maps the rules state to where every card should be on the table.
//!
//! The table is laid out in a fixed 1280x720 design space (see
//! [`DESIGN_SIZE`]); the camera scales it to the window.
//!
//! ```text
//!  y
//! 360 ┌──────────────────────────────────────────────────────────────┐
//!     │            [opponent hand, face down]          disc  deck    │
//! 190 │ [bench][bench][bench]  [ACTIVE]                 opp stats    │
//!     │  log ...                        [market x5]  mkt-deck        │
//! -70 │ [bench][bench][bench]  [ACTIVE] [atk btns]      your stats   │
//!     │                                   [played]     [END TURN]    │
//!-300 │                [your hand, fanned]             disc  deck    │
//!-360 └──────────────────────────────────────────────────────────────┘
//!    -640                         0                                640
//! ```

use bevy::prelude::*;

use super::{
    TableSet,
    anim::{CardTarget, Interact},
    board::Battle,
    card_view::CardView,
    input::{CardInteraction, PointerState},
    style::{CARD_SIZE, DESIGN_SIZE},
};
use crate::rules::{
    battle::{Action, BattleState, CardUid, HUMAN, OPPONENT, Pending, PlayerIdx, Slot},
    card::{CardKind, Stage, Targeting},
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        layout_battle
            .in_set(TableSet::Layout)
            .run_if(resource_exists::<Battle>),
    );
}

pub const ACTIVE_SCALE: f32 = 1.0;
pub const BENCH_SCALE: f32 = 0.85;
pub const PILE_SCALE: f32 = 0.7;
pub const MARKET_SCALE: f32 = 0.62;
pub const PLAYED_SCALE: f32 = 0.5;
pub const ENERGY_SCALE: f32 = 0.34;
pub const HOVER_ZOOM: f32 = 1.75;

pub fn active_pos(p: PlayerIdx) -> Vec2 {
    Vec2::new(-200.0, row_y(p))
}

pub fn bench_pos(p: PlayerIdx, i: usize) -> Vec2 {
    Vec2::new(-580.0 + i as f32 * 110.0, row_y(p))
}

fn row_y(p: PlayerIdx) -> f32 {
    if p == HUMAN { -70.0 } else { 190.0 }
}

pub fn deck_pos(p: PlayerIdx) -> Vec2 {
    Vec2::new(580.0, if p == HUMAN { -285.0 } else { 285.0 })
}

pub fn discard_pos(p: PlayerIdx) -> Vec2 {
    Vec2::new(480.0, if p == HUMAN { -285.0 } else { 285.0 })
}

fn played_pos(p: PlayerIdx, i: usize) -> Vec2 {
    Vec2::new(
        100.0 + i as f32 * 28.0,
        if p == HUMAN { -175.0 } else { 120.0 },
    )
}

pub fn market_pos(i: usize) -> Vec2 {
    Vec2::new(70.0 + i as f32 * 80.0, 45.0)
}

pub const MARKET_DECK_POS: Vec2 = Vec2::new(480.0, 45.0);

/// The area that accepts cards to pitch for coins.
pub fn market_rect() -> Rect {
    Rect::new(20.0, -15.0, 520.0, 100.0)
}

/// The human's bench row (drop a basic creature anywhere here).
fn bench_row_rect() -> Rect {
    Rect::new(-640.0, -150.0, -310.0, 10.0)
}

fn hand_center(p: PlayerIdx) -> Vec2 {
    if p == HUMAN {
        Vec2::new(-110.0, -300.0)
    } else {
        Vec2::new(-110.0, 345.0)
    }
}

/// Stable small pseudo-random value in `-1..1` for a card.
fn jitter(uid: CardUid, salt: u32) -> f32 {
    let mut x = uid
        .0
        .wrapping_mul(2_654_435_761)
        .wrapping_add(salt.wrapping_mul(40_503));
    x ^= x >> 15;
    x = x.wrapping_mul(2_246_822_519);
    x ^= x >> 13;
    (x % 2001) as f32 / 1000.0 - 1.0
}

/// Zone keys distinguish *where* a card is for stagger purposes.
mod zone {
    pub const DECK: u32 = 1;
    pub const HAND: u32 = 2;
    pub const DISCARD: u32 = 3;
    pub const PLAYED: u32 = 4;
    pub const PLAY: u32 = 5;
    pub const MARKET: u32 = 6;
    pub const MARKET_DECK: u32 = 7;
}

#[derive(Debug, Clone)]
struct Placement {
    pos: Vec2,
    rot: f32,
    scale: f32,
    z: f32,
    face_up: bool,
    zone: u32,
    /// Position within the zone, used to stagger.
    index: usize,
    interact: Interact,
    shadow: bool,
}

impl Placement {
    fn new(pos: Vec2, scale: f32, z: f32, face_up: bool, zone: u32, index: usize) -> Self {
        Self {
            pos,
            rot: 0.0,
            scale,
            z,
            face_up,
            zone,
            index,
            interact: Interact::None,
            shadow: true,
        }
    }
}

/// Computes a placement for every card in the battle.
fn place_all(state: &BattleState, t: f32) -> Vec<(CardUid, Placement)> {
    let mut out = Vec::new();
    for p in [HUMAN, OPPONENT] {
        let me = &state.players[p];
        let zone_of = |z: u32| z * 2 + p as u32;

        for (i, &c) in me.deck.iter().enumerate() {
            let pos = deck_pos(p) + Vec2::new(0.0, i as f32 * 0.6);
            let mut pl = Placement::new(pos, PILE_SCALE, 10.0 + i as f32, false, 0, i);
            pl.zone = zone_of(zone::DECK);
            pl.shadow = i + 1 == me.deck.len();
            out.push((c, pl));
        }
        for (i, &c) in me.discard.iter().enumerate() {
            let pos = discard_pos(p) + Vec2::new(jitter(c, 1), jitter(c, 2)) * 4.0;
            let mut pl = Placement::new(pos, PILE_SCALE, 60.0 + i as f32, true, 0, i);
            pl.rot = jitter(c, 3) * 0.12;
            pl.zone = zone_of(zone::DISCARD);
            pl.shadow = i + 1 == me.discard.len();
            out.push((c, pl));
        }
        for (i, &c) in me.played.iter().enumerate() {
            let mut pl =
                Placement::new(played_pos(p, i), PLAYED_SCALE, 120.0 + i as f32, true, 0, i);
            pl.rot = jitter(c, 4) * 0.08;
            pl.zone = zone_of(zone::PLAYED);
            pl.interact = Interact::Inspect;
            out.push((c, pl));
        }

        // Hand fan.
        let n = me.hand.len();
        let mid = (n as f32 - 1.0) / 2.0;
        let (spacing, scale) = if p == HUMAN {
            ((560.0 / n.max(1) as f32).min(82.0), 1.0)
        } else {
            ((360.0 / n.max(1) as f32).min(50.0), 0.6)
        };
        for (i, &c) in me.hand.iter().enumerate() {
            let d = i as f32 - mid;
            let sway = (t * 1.6 + c.0 as f32 * 1.3).sin();
            let mut pos = hand_center(p) + Vec2::new(d * spacing, -d * d * 2.2);
            let mut rot = -d * 0.045;
            if p == OPPONENT {
                pos.y = hand_center(p).y + d * d * 1.5;
                rot = -rot;
            } else {
                pos.y += (t * 1.2 + c.0 as f32).sin() * 1.5;
                rot += sway * 0.02;
            }
            let mut pl = Placement::new(pos, scale, 400.0 + i as f32, p == HUMAN, 0, i);
            pl.rot = rot;
            pl.zone = zone_of(zone::HAND);
            pl.interact = if p == HUMAN {
                Interact::Drag
            } else {
                Interact::None
            };
            out.push((c, pl));
        }

        // Creatures in play.
        for slot in me.slots() {
            let ip = me.slot(slot).expect("listed");
            let (base, scale, zbase) = match slot {
                Slot::Active => (active_pos(p), ACTIVE_SCALE, 300.0),
                Slot::Bench(i) => (bench_pos(p, i), BENCH_SCALE, 220.0 + i as f32 * 20.0),
            };
            for (j, &e) in ip.energy.iter().enumerate() {
                let pos = base + Vec2::new(-40.0 + j as f32 * 14.0, -64.0) * scale;
                let mut pl =
                    Placement::new(pos, ENERGY_SCALE * scale, zbase + j as f32, true, 0, j);
                pl.rot = jitter(e, 5) * 0.1;
                pl.zone = zone_of(zone::PLAY);
                out.push((e, pl));
            }
            let height = ip.stack.len();
            for (k, &c) in ip.stack.iter().enumerate() {
                let under = (height - 1 - k) as f32;
                let pos = base + Vec2::new(-4.0 * under, 12.0 * under) * scale;
                let mut pl = Placement::new(pos, scale, zbase + 18.0 - under, true, 0, k);
                pl.rot = -0.03 * under;
                pl.zone = zone_of(zone::PLAY);
                pl.interact = if k + 1 == height {
                    if p == HUMAN && matches!(slot, Slot::Bench(_)) {
                        Interact::Drag
                    } else {
                        Interact::Inspect
                    }
                } else {
                    Interact::None
                };
                out.push((c, pl));
            }
        }
    }

    for (i, &c) in state.market.deck.iter().enumerate() {
        let pos = MARKET_DECK_POS + Vec2::new(0.0, i as f32 * 0.4);
        let mut pl = Placement::new(pos, MARKET_SCALE, 150.0 + i as f32, false, 0, i);
        pl.zone = zone::MARKET_DECK * 2;
        pl.shadow = i + 1 == state.market.deck.len();
        out.push((c, pl));
    }
    for (i, c) in state.market.row.iter().enumerate() {
        if let Some(c) = *c {
            let mut pl = Placement::new(market_pos(i), MARKET_SCALE, 210.0 + i as f32, true, 0, i);
            pl.zone = zone::MARKET * 2;
            pl.interact = Interact::Click;
            out.push((c, pl));
        }
    }
    out
}

/// Which slot of player `p` (if any) is under `point`.
pub fn slot_at(state: &BattleState, p: PlayerIdx, point: Vec2) -> Option<Slot> {
    let me = &state.players[p];
    me.slots().into_iter().find(|&slot| {
        let (pos, scale) = match slot {
            Slot::Active => (active_pos(p), ACTIVE_SCALE),
            Slot::Bench(i) => (bench_pos(p, i), BENCH_SCALE),
        };
        Rect::from_center_size(pos, CARD_SIZE * scale * 1.1).contains(point)
    })
}

/// Translates dropping hand card `card` at `point` into an action.
pub fn drop_action(state: &BattleState, card: CardUid, point: Vec2) -> Option<Action> {
    if market_rect().contains(point) {
        return Some(Action::Pitch { card });
    }
    let slot = slot_at(state, HUMAN, point);
    let def = state.card(card).def();
    match &def.kind {
        CardKind::Creature(c) => match (c.stage, slot) {
            (Stage::Stage1(_), Some(target)) => Some(Action::Evolve { card, target }),
            (Stage::Basic, _) if bench_row_rect().contains(point) || slot.is_some() => {
                Some(Action::PlayBasic { card })
            }
            _ => None,
        },
        CardKind::Energy(_) => slot.map(|target| Action::AttachEnergy { card, target }),
        CardKind::Trainer(t) => match t.targeting {
            Targeting::None => {
                (point.y > -200.0).then_some(Action::PlayTrainer { card, target: None })
            }
            Targeting::OwnCreature | Targeting::OwnBench => slot.map(|s| Action::PlayTrainer {
                card,
                target: Some(s),
            }),
        },
    }
}

/// What clicking a hand card (without dragging) does: its most obvious play.
pub fn click_action(state: &BattleState, card: CardUid) -> Option<Action> {
    let candidates = [
        Action::PlayBasic { card },
        Action::Evolve {
            card,
            target: Slot::Active,
        },
        Action::AttachEnergy {
            card,
            target: Slot::Active,
        },
        Action::PlayTrainer { card, target: None },
        Action::PlayTrainer {
            card,
            target: Some(Slot::Active),
        },
    ];
    candidates
        .into_iter()
        .find(|&a| state.validate(a).is_ok())
        .or_else(|| {
            // Fall back to the first evolvable bench creature.
            (0..state.players[HUMAN].bench.len())
                .map(|i| Action::Evolve {
                    card,
                    target: Slot::Bench(i),
                })
                .find(|&a| state.validate(a).is_ok())
        })
}

/// Whether dropping the currently dragged card on `slot` would be legal.
fn accepts(state: &BattleState, dragged: CardUid, slot: Slot) -> bool {
    let me = &state.players[HUMAN];
    if me.hand.contains(&dragged) {
        let probe = match slot {
            Slot::Active => active_pos(HUMAN),
            Slot::Bench(i) => bench_pos(HUMAN, i),
        };
        return drop_action(state, dragged, probe).is_some_and(|a| state.validate(a).is_ok());
    }
    // A benched creature dragged onto the active slot retreats (or promotes).
    if slot == Slot::Active
        && let Some(Slot::Bench(bench)) = me.slot_of(dragged)
    {
        return state.validate(Action::Retreat { bench }).is_ok()
            || state.validate(Action::Promote { bench }).is_ok();
    }
    false
}

/// How long to wait before the `index`th card of a batch starts moving.
fn stagger(index: usize) -> f32 {
    0.02 + index as f32 * 0.07
}

fn layout_battle(
    battle: Res<Battle>,
    time: Res<Time>,
    pointer: Res<PointerState>,
    interaction: Res<CardInteraction>,
    mut cards: Query<(Entity, &CardView, &mut CardTarget)>,
) {
    let state = &battle.state;
    let t = time.elapsed_secs();
    let dragged_uid = interaction
        .dragging
        .as_ref()
        .filter(|d| d.moved)
        .and_then(|d| cards.get(d.entity).ok())
        .and_then(|(_, v, _)| v.uid);
    let promoting = state.pending == Some(Pending::Promote(HUMAN));
    let half_design = DESIGN_SIZE / 2.0;

    let mut placements: std::collections::HashMap<CardUid, Placement> =
        place_all(state, t).into_iter().collect();

    // Pulse creatures that would accept the dragged card (or must be chosen).
    for slot in state.players[HUMAN].slots() {
        let ip = state.players[HUMAN].slot(slot).expect("listed");
        let pulse = match dragged_uid {
            Some(d) => accepts(state, d, slot),
            None => promoting && matches!(slot, Slot::Bench(_)),
        };
        if pulse && let Some(pl) = placements.get_mut(&ip.top()) {
            pl.scale *= 1.07 + (t * 9.0).sin() * 0.03;
            pl.rot += (t * 7.0).sin() * 0.03;
        }
    }

    for (entity, view, mut target) in &mut cards {
        let Some(pl) = view.uid.and_then(|u| placements.remove(&u)) else {
            continue;
        };
        if pl.zone != target.zone {
            target.zone = pl.zone;
            // Stagger batches arriving in a hand or discard pile, so draws
            // look dealt one at a time.
            let base = pl.zone / 2;
            if base == zone::HAND || base == zone::DISCARD {
                target.hold = stagger(pl.index % 8);
            }
        }
        target.interact = pl.interact;
        if target.hold > 0.0 {
            continue;
        }

        let mut pl = pl;
        let mut stiffness = 1.0;
        let mut lift = 0.0;

        let drag = interaction.dragging.as_ref().filter(|d| d.moved);
        let hovered = interaction.hovered == Some(entity) && drag.is_none();
        let dragging = drag.filter(|d| d.entity == entity);
        if let Some(drag) = dragging {
            pl.pos = pointer.world + drag.grab_offset;
            pl.rot = 0.0;
            pl.scale *= 1.08;
            pl.z = 900.0;
            stiffness = 3.5;
            lift = 1.0;
        } else if hovered && pl.interact != Interact::None {
            lift = 0.8;
            pl.z = 850.0;
            if pl.zone / 2 == zone::HAND {
                pl.pos.y += 42.0;
                pl.scale *= 1.22;
                // Lean toward the cursor, like the card is being pressed.
                pl.rot = ((pointer.world.x - pl.pos.x) / CARD_SIZE.x).clamp(-1.0, 1.0) * -0.08;
            } else {
                let zoom = (HOVER_ZOOM / pl.scale).max(1.15);
                pl.scale *= zoom;
                pl.rot = 0.0;
                // Keep the zoomed card on screen.
                let half = CARD_SIZE * pl.scale / 2.0;
                pl.pos = pl.pos.clamp(-half_design + half, half_design - half);
            }
        }

        target.pos = pl.pos;
        target.rot = pl.rot;
        target.scale = pl.scale;
        target.z = pl.z;
        target.face_up = pl.face_up;
        target.stiffness = stiffness;
        target.lift = lift;
        target.shadow = pl.shadow || dragging.is_some() || hovered;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{
        battle::{BattleState, Combatant},
        card::CardId::{self, *},
    };

    fn battle(deck: Vec<CardId>) -> BattleState {
        BattleState::new(
            Combatant {
                name: "You".into(),
                deck,
                resolve: 5,
            },
            Combatant {
                name: "Foe".into(),
                deck: vec![Puddlefin; 8],
                resolve: 5,
            },
            vec![Potion; 8],
            3,
        )
        .0
    }

    fn in_hand(b: &BattleState, id: CardId) -> CardUid {
        *b.players[HUMAN]
            .hand
            .iter()
            .find(|&&c| b.card(c) == id)
            .expect("in hand")
    }

    #[test]
    fn dropping_energy_on_a_creature_attaches_it() {
        let b = battle(vec![
            Emberkit, FireEnergy, FireEnergy, FireEnergy, FireEnergy, FireEnergy,
        ]);
        let e = in_hand(&b, FireEnergy);
        assert_eq!(
            drop_action(&b, e, active_pos(HUMAN)),
            Some(Action::AttachEnergy {
                card: e,
                target: Slot::Active
            })
        );
        // Dropped on empty table: nothing happens (the card springs back).
        assert_eq!(drop_action(&b, e, Vec2::new(0.0, 300.0)), None);
    }

    #[test]
    fn dropping_anything_on_the_market_pitches_it() {
        let b = battle(vec![
            Emberkit, FireEnergy, Emberkit, Potion, FireEnergy, FireEnergy,
        ]);
        for &c in &b.players[HUMAN].hand {
            assert_eq!(
                drop_action(&b, c, market_pos(2)),
                Some(Action::Pitch { card: c })
            );
        }
    }

    #[test]
    fn basics_go_to_the_bench_row() {
        let b = battle(vec![
            Emberkit, Emberkit, Emberkit, Emberkit, Emberkit, Emberkit,
        ]);
        let c = b.players[HUMAN].hand[0];
        assert_eq!(
            drop_action(&b, c, bench_pos(HUMAN, 1)),
            Some(Action::PlayBasic { card: c })
        );
        assert_eq!(click_action(&b, c), Some(Action::PlayBasic { card: c }));
    }

    #[test]
    fn slot_hit_testing_matches_layout() {
        let b = battle(vec![
            Emberkit, FireEnergy, FireEnergy, FireEnergy, FireEnergy, FireEnergy,
        ]);
        assert_eq!(slot_at(&b, HUMAN, active_pos(HUMAN)), Some(Slot::Active));
        assert_eq!(
            slot_at(&b, OPPONENT, active_pos(OPPONENT)),
            Some(Slot::Active)
        );
        // No benched creatures yet.
        assert_eq!(slot_at(&b, HUMAN, bench_pos(HUMAN, 0)), None);
    }
}
