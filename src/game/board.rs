//! The battle screen: owns the [`BattleState`], turns pointer input into rule
//! actions, paces the AI, and turns rule [`Event`](enum@Event)s into feedback.

use std::collections::HashMap;

use bevy::{
    prelude::*,
    sprite::{Anchor, Text2dShadow},
};

use super::{
    GameAssets, Run, RunPhase, TableSet,
    anim::{Juice, Motion, Popup},
    buttons::{ButtonAction, ButtonClicks},
    card_view::{CardParts, CardView, spawn_card},
    input::{CardEvents, PointerState},
    layout::{
        self, ACTIVE_SCALE, BENCH_SCALE, MARKET_DECK_POS, active_pos, bench_pos, click_action,
        deck_pos, discard_pos, drop_action, market_pos, slot_at,
    },
    shapes::Shapes,
    style::*,
};
use crate::{
    audio::sound_effect,
    rules::{
        ai,
        battle::{
            Action, BENCH_SIZE, BattleState, CardUid, Event, HUMAN, MARKET_SIZE, OPPONENT, Pending,
            PlayerIdx, Slot, opponent_of,
        },
    },
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(RunPhase::Battle), start_battle);
    app.add_systems(OnExit(RunPhase::Battle), end_battle);
    app.add_systems(
        Update,
        (handle_card_events, handle_buttons, run_ai, finish_battle)
            .chain()
            .in_set(TableSet::Logic)
            .run_if(resource_exists::<Battle>),
    );
    app.add_systems(
        Update,
        (play_feedback, update_damage_badges)
            .in_set(TableSet::Visuals)
            .run_if(resource_exists::<Battle>),
    );
}

/// Seconds the AI waits after each kind of action, so the player can follow.
fn ai_delay(action: Action) -> f32 {
    match action {
        Action::Pitch { .. } => 0.3,
        Action::Attack { .. } => 1.4,
        Action::EndTurn => 0.9,
        _ => 0.65,
    }
}
/// Pause before the AI's first action of a turn.
const AI_THINK: f32 = 1.0;
/// Pause after the winner is decided before leaving the battle.
const END_DELAY: f32 = 2.4;

#[derive(Resource)]
pub struct Battle {
    pub state: BattleState,
    pub entities: HashMap<CardUid, Entity>,
    /// Rule events waiting to be turned into feedback.
    feed: Vec<Event>,
    ai_cooldown: f32,
    end_timer: f32,
}

impl Battle {
    /// Applies an action for the human and queues feedback or an error toast.
    fn act(&mut self, action: Action, toasts: &mut Vec<String>) {
        if self.state.actor() != Some(HUMAN) {
            toasts.push("Wait for your turn.".into());
            return;
        }
        match self.state.apply(action) {
            Ok(events) => self.feed.extend(events),
            Err(err) => toasts.push(err.to_string()),
        }
    }
}

fn start_battle(mut commands: Commands, mut run: ResMut<Run>, shapes: Res<Shapes>) {
    let Some((state, events)) = run.state.start_battle() else {
        return;
    };
    spawn_table_markings(&mut commands, &shapes);

    let mut entities = HashMap::new();
    for uid in state.all_cards() {
        let owner = [HUMAN, OPPONENT]
            .into_iter()
            .find(|&p| owns(&state, p, uid));
        let origin = owner.map_or(MARKET_DECK_POS, deck_pos);
        let e = spawn_card(
            &mut commands,
            &shapes,
            state.card(uid),
            Some(uid),
            origin,
            0.7,
            false,
        );
        commands.entity(e).insert(DespawnOnExit(RunPhase::Battle));
        entities.insert(uid, e);
    }

    commands.insert_resource(Battle {
        state,
        entities,
        feed: events,
        ai_cooldown: AI_THINK,
        end_timer: 0.0,
    });
}

fn end_battle(mut commands: Commands) {
    commands.remove_resource::<Battle>();
}

fn owns(state: &BattleState, p: PlayerIdx, uid: CardUid) -> bool {
    let me = &state.players[p];
    me.deck.contains(&uid)
        || me.hand.contains(&uid)
        || me.discard.contains(&uid)
        || me.slot_of(uid).is_some()
}

/// Faint outlines for every card slot so the table reads at a glance.
fn spawn_table_markings(commands: &mut Commands, shapes: &Shapes) {
    let mut mark = |pos: Vec2, size: Vec2, alpha: f32| {
        commands.spawn((
            shapes.rect(size, Color::srgba(0.0, 0.0, 0.0, alpha)),
            Transform::from_translation(pos.extend(-5.0)),
            DespawnOnExit(RunPhase::Battle),
        ));
    };
    for p in [HUMAN, OPPONENT] {
        mark(active_pos(p), CARD_SIZE * ACTIVE_SCALE + 10.0, 0.22);
        for i in 0..BENCH_SIZE {
            mark(bench_pos(p, i), CARD_SIZE * BENCH_SCALE + 8.0, 0.15);
        }
        mark(deck_pos(p), CARD_SIZE * 0.7 + 8.0, 0.15);
        mark(discard_pos(p), CARD_SIZE * 0.7 + 8.0, 0.15);
    }
    let market = layout::market_rect();
    mark(market.center(), market.size(), 0.12);
    for i in 0..MARKET_SIZE {
        mark(market_pos(i), CARD_SIZE * layout::MARKET_SCALE + 6.0, 0.12);
    }
}

fn handle_card_events(
    mut commands: Commands,
    mut battle: ResMut<Battle>,
    events: Res<CardEvents>,
    pointer: Res<PointerState>,
    assets: If<Res<GameAssets>>,
    views: Query<&CardView>,
) {
    let mut toasts = Vec::new();
    let mut acted = false;
    for &entity in &events.clicked {
        let Some(uid) = views.get(entity).ok().and_then(|v| v.uid) else {
            continue;
        };
        let state = &battle.state;
        let action = if let Some(slot) = state.market.row.iter().position(|&c| c == Some(uid)) {
            Some(Action::Buy { slot })
        } else if state.players[HUMAN].hand.contains(&uid) {
            let a = click_action(state, uid);
            if a.is_none() {
                toasts.push("Drag it onto a target, or onto the market to pitch it.".into());
            }
            a
        } else if let Some(Slot::Bench(bench)) = state.players[HUMAN].slot_of(uid)
            && state.pending == Some(Pending::Promote(HUMAN))
        {
            Some(Action::Promote { bench })
        } else {
            None
        };
        if let Some(a) = action {
            battle.act(a, &mut toasts);
            acted = true;
        }
    }
    for &(entity, point) in &events.dropped {
        let Some(uid) = views.get(entity).ok().and_then(|v| v.uid) else {
            continue;
        };
        let state = &battle.state;
        let action = if state.players[HUMAN].hand.contains(&uid) {
            drop_action(state, uid, point)
        } else if let Some(Slot::Bench(bench)) = state.players[HUMAN].slot_of(uid) {
            (slot_at(state, HUMAN, point) == Some(Slot::Active)).then(|| {
                if state.pending == Some(Pending::Promote(HUMAN)) {
                    Action::Promote { bench }
                } else {
                    Action::Retreat { bench }
                }
            })
        } else {
            None
        };
        if let Some(a) = action {
            battle.act(a, &mut toasts);
            acted = true;
        }
    }
    if acted {
        commands.spawn_scene(sound_effect(assets.click.clone()));
    }
    for text in toasts {
        spawn_popup(
            &mut commands,
            text,
            pointer.world + Vec2::Y * 30.0,
            PAPER,
            9.0,
            1.8,
        );
    }
}

fn handle_buttons(
    mut commands: Commands,
    mut battle: ResMut<Battle>,
    clicks: Res<ButtonClicks>,
    pointer: Res<PointerState>,
) {
    let mut toasts = Vec::new();
    for &click in &clicks.0 {
        match click {
            ButtonAction::EndTurn => battle.act(Action::EndTurn, &mut toasts),
            ButtonAction::Attack(index) => battle.act(Action::Attack { index }, &mut toasts),
            _ => {}
        }
    }
    for text in toasts {
        spawn_popup(
            &mut commands,
            text,
            pointer.world + Vec2::Y * 30.0,
            PAPER,
            9.0,
            1.8,
        );
    }
}

/// Dev aid: when present, the AI also plays the human's side.
#[derive(Resource, Debug, Default)]
pub struct Autoplay;

fn run_ai(time: Res<Time>, mut battle: ResMut<Battle>, autoplay: Option<Res<Autoplay>>) {
    let ai_acts = match battle.state.actor() {
        Some(OPPONENT) => true,
        Some(HUMAN) => autoplay.is_some(),
        _ => false,
    };
    if !ai_acts {
        battle.ai_cooldown = AI_THINK;
        return;
    }
    battle.ai_cooldown -= time.delta_secs();
    if battle.ai_cooldown > 0.0 {
        return;
    }
    let Some(action) = ai::choose_action(&battle.state) else {
        return;
    };
    match battle.state.apply(action) {
        Ok(events) => battle.feed.extend(events),
        Err(err) => {
            // Should be impossible: the AI only picks legal actions.
            error!("AI chose an illegal action {action:?}: {err}");
            if let Ok(events) = battle.state.apply(Action::EndTurn) {
                battle.feed.extend(events);
            }
        }
    }
    battle.ai_cooldown = ai_delay(action);
}

fn finish_battle(
    time: Res<Time>,
    mut battle: ResMut<Battle>,
    mut run: ResMut<Run>,
    mut next: ResMut<NextState<RunPhase>>,
) {
    let Some(winner) = battle.state.winner else {
        return;
    };
    battle.end_timer += time.delta_secs();
    if battle.end_timer < END_DELAY {
        return;
    }
    battle.end_timer = f32::NEG_INFINITY;
    if winner == HUMAN {
        let bought = battle.state.players[HUMAN].bought.clone();
        run.state.record_victory(&bought);
        run.last_bought = bought;
        if run.state.is_complete() {
            next.set(RunPhase::Victory);
        } else {
            run.reward = run.state.reward_choices();
            next.set(RunPhase::Reward);
        }
    } else {
        next.set(RunPhase::Defeat);
    }
}

/// Spawns floating text that pops in, drifts up and fades out.
pub fn spawn_popup(
    commands: &mut Commands,
    text: impl Into<String>,
    pos: Vec2,
    color: Color,
    size: f32,
    lifetime: f32,
) {
    commands.spawn((
        text2d(text, size, color, Anchor::CENTER, pos.extend(980.0)),
        Text2dShadow {
            offset: Vec2::new(2.0, -2.0),
            color: Color::srgba(0.0, 0.0, 0.0, 0.7),
        },
        Popup {
            age: 0.0,
            lifetime,
            velocity: Vec2::new(0.0, 40.0),
            color,
        },
        DespawnOnExit(RunPhase::Battle),
    ));
}

/// Turns rule events into juice: pops, lunges, shakes and floating numbers.
fn play_feedback(
    mut commands: Commands,
    mut battle: ResMut<Battle>,
    assets: If<Res<GameAssets>>,
    mut cards: Query<(&mut Motion, &mut Juice)>,
) {
    let feed = std::mem::take(&mut battle.feed);
    let pos_of = |cards: &Query<(&mut Motion, &mut Juice)>, uid: CardUid| {
        battle
            .entities
            .get(&uid)
            .and_then(|&e| cards.get(e).ok())
            .map(|(m, _)| m.pos)
    };
    let juice =
        |cards: &mut Query<(&mut Motion, &mut Juice)>, uid: CardUid, amount: f32, shake: f32| {
            if let Some(&e) = battle.entities.get(&uid)
                && let Ok((mut m, mut j)) = cards.get_mut(e)
            {
                m.juice_up(amount);
                j.shake += shake;
            }
        };

    for event in feed {
        match event {
            Event::TurnStarted { player, turn } => {
                let text = if player == HUMAN {
                    format!("Your turn  -  turn {turn}")
                } else {
                    format!("{}'s turn", battle.state.players[player].name)
                };
                spawn_popup(&mut commands, text, Vec2::new(-50.0, 60.0), GOLD, 20.0, 1.6);
            }
            Event::Played { card, .. } | Event::NewActive { card, .. } => {
                juice(&mut cards, card, 0.8, 0.0);
            }
            Event::Evolved { card, .. } => {
                juice(&mut cards, card, 1.5, 4.0);
                if let Some(p) = pos_of(&cards, card) {
                    spawn_popup(
                        &mut commands,
                        "Evolved!",
                        p + Vec2::Y * 60.0,
                        GOLD,
                        14.0,
                        1.2,
                    );
                }
            }
            Event::Attached { card, target, .. } => {
                juice(&mut cards, card, 0.6, 0.0);
                juice(&mut cards, target, 0.5, 0.0);
            }
            Event::Pitched { card, .. } => juice(&mut cards, card, 0.8, 0.0),
            Event::CoinsGained { player, amount } => {
                let pos = if player == HUMAN {
                    Vec2::new(230.0, -5.0)
                } else {
                    Vec2::new(230.0, 95.0)
                };
                // Jitter so rapid pitches don't stack illegibly.
                let jitter = Vec2::new(
                    rand::random_range(-60.0..60.0),
                    rand::random_range(-10.0..10.0),
                );
                spawn_popup(
                    &mut commands,
                    format!("+{amount} coin"),
                    pos + jitter,
                    GOLD,
                    13.0,
                    1.0,
                );
            }
            Event::Bought { card, .. } => {
                juice(&mut cards, card, 1.2, 0.0);
                commands.spawn_scene(sound_effect(assets.click.clone()));
            }
            Event::Attacked {
                player,
                attacker,
                attack,
            } => {
                let dir = (active_pos(opponent_of(player)) - active_pos(player)).normalize();
                if let Some(&e) = battle.entities.get(&attacker)
                    && let Ok((mut m, _)) = cards.get_mut(e)
                {
                    m.impulse(dir * 1100.0);
                    m.juice_up(0.6);
                }
                if let Some(p) = pos_of(&cards, attacker) {
                    spawn_popup(
                        &mut commands,
                        attack,
                        p + Vec2::new(0.0, -10.0),
                        PAPER,
                        14.0,
                        1.2,
                    );
                }
                commands.spawn_scene(sound_effect(assets.click.clone()));
            }
            Event::Damaged {
                card, amount, weak, ..
            } => {
                juice(&mut cards, card, 0.7, 6.0 + amount as f32 / 6.0);
                if let Some(p) = pos_of(&cards, card) {
                    let text = if weak {
                        format!("-{amount}  WEAK!")
                    } else {
                        format!("-{amount}")
                    };
                    spawn_popup(
                        &mut commands,
                        text,
                        p + Vec2::new(30.0, 30.0),
                        DANGER,
                        18.0,
                        1.3,
                    );
                }
            }
            Event::Healed { card, amount } => {
                juice(&mut cards, card, 0.6, 0.0);
                if let Some(p) = pos_of(&cards, card) {
                    spawn_popup(
                        &mut commands,
                        format!("+{amount}"),
                        p + Vec2::Y * 30.0,
                        HEAL,
                        16.0,
                        1.2,
                    );
                }
            }
            Event::EnergyDiscarded { card } => juice(&mut cards, card, 0.6, 3.0),
            Event::KnockedOut {
                card, resolve_lost, ..
            } => {
                juice(&mut cards, card, 2.0, 22.0);
                if let Some(p) = pos_of(&cards, card) {
                    spawn_popup(
                        &mut commands,
                        format!("KNOCKED OUT  -{resolve_lost} resolve"),
                        p + Vec2::Y * 80.0,
                        DANGER,
                        16.0,
                        1.8,
                    );
                }
            }
            Event::GameOver { winner } => {
                let text = if winner == HUMAN {
                    "VICTORY!"
                } else {
                    "DEFEAT"
                };
                let color = if winner == HUMAN { GOLD } else { DANGER };
                spawn_popup(
                    &mut commands,
                    text,
                    Vec2::new(-50.0, 60.0),
                    color,
                    40.0,
                    END_DELAY,
                );
            }
            Event::Drew { .. } | Event::Shuffled { .. } => {}
        }
    }
}

/// Shows accumulated damage on creatures in play.
fn update_damage_badges(
    battle: Res<Battle>,
    cards: Query<(&CardView, &CardParts)>,
    mut vis: Query<&mut Visibility>,
    mut texts: Query<&mut Text2d>,
) {
    let mut damage: HashMap<CardUid, u32> = HashMap::new();
    for p in [HUMAN, OPPONENT] {
        let me = &battle.state.players[p];
        for slot in me.slots() {
            let ip = me.slot(slot).expect("listed");
            damage.insert(ip.top(), ip.damage);
        }
    }
    for (view, parts) in &cards {
        let dmg = view.uid.and_then(|u| damage.get(&u)).copied().unwrap_or(0);
        if let Ok(mut v) = vis.get_mut(parts.damage_badge) {
            let want = if dmg > 0 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if *v != want {
                *v = want;
            }
        }
        if dmg > 0
            && let Ok(mut text) = texts.get_mut(parts.damage_text)
        {
            let s = dmg.to_string();
            if text.0 != s {
                text.0 = s;
            }
        }
    }
}
