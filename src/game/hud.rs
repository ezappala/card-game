//! World-space HUD for the battle: player stats, resolve pips, hand and pile
//! counts, attack/end-turn buttons, contextual hints and the battle log.

use bevy::{prelude::*, sprite::Anchor};

use super::{
    RunPhase, TableSet,
    board::Battle,
    buttons::{ButtonAction, ButtonLabel, WorldButton, spawn_button},
    layout::{deck_pos, discard_pos},
    shapes::Shapes,
    style::*,
};
use crate::rules::{
    battle::{Action, HUMAN, OPPONENT, PlayerIdx, STARTING_RESOLVE},
    run::ENCOUNTERS,
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(RunPhase::Battle), spawn_hud);
    app.add_systems(
        Update,
        (update_texts, update_buttons, update_pips)
            .in_set(TableSet::Visuals)
            .run_if(resource_exists::<Battle>),
    );
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum HudText {
    Name(PlayerIdx),
    Hand(PlayerIdx),
    Deck(PlayerIdx),
    Discard(PlayerIdx),
    Turn,
    Round,
    Hint,
    Log,
}

#[derive(Component, Debug, Clone, Copy)]
struct ResolvePip {
    player: PlayerIdx,
    index: u32,
}

const LOG_LINES: usize = 6;

fn stats_y(p: PlayerIdx) -> f32 {
    if p == HUMAN { -40.0 } else { 200.0 }
}

fn spawn_hud(mut commands: Commands, shapes: Res<Shapes>, run: Res<super::Run>) {
    let scoped = DespawnOnExit(RunPhase::Battle);
    let text = |commands: &mut Commands,
                kind: HudText,
                size: f32,
                color: Color,
                anchor: Anchor,
                pos: Vec2| {
        commands.spawn((
            kind,
            text2d("", size, color, anchor, pos.extend(940.0)),
            scoped.clone(),
        ));
    };

    for p in [HUMAN, OPPONENT] {
        let y = stats_y(p);
        text(
            &mut commands,
            HudText::Name(p),
            12.0,
            PAPER,
            Anchor::CENTER_LEFT,
            Vec2::new(505.0, y),
        );
        let max_resolve = if p == HUMAN {
            STARTING_RESOLVE
        } else {
            run.state
                .encounter()
                .map_or(STARTING_RESOLVE, |e| e.resolve)
        };
        for i in 0..max_resolve {
            commands.spawn((
                ResolvePip {
                    player: p,
                    index: i,
                },
                shapes.circle(15.0, GOLD),
                Transform::from_xyz(512.0 + i as f32 * 19.0, y - 22.0, 940.0),
                scoped.clone(),
            ));
        }
        text(
            &mut commands,
            HudText::Hand(p),
            9.0,
            PAPER.with_alpha(0.8),
            Anchor::CENTER_LEFT,
            Vec2::new(505.0, y - 44.0),
        );

        let label_dy = if p == HUMAN { 60.0 } else { -60.0 };
        text(
            &mut commands,
            HudText::Deck(p),
            8.0,
            PAPER,
            Anchor::CENTER,
            deck_pos(p) + Vec2::Y * label_dy,
        );
        text(
            &mut commands,
            HudText::Discard(p),
            8.0,
            PAPER,
            Anchor::CENTER,
            discard_pos(p) + Vec2::Y * label_dy,
        );
    }
    text(
        &mut commands,
        HudText::Turn,
        10.0,
        PAPER,
        Anchor::CENTER_LEFT,
        Vec2::new(525.0, 60.0),
    );
    text(
        &mut commands,
        HudText::Round,
        9.0,
        GOLD,
        Anchor::CENTER_LEFT,
        Vec2::new(-628.0, 335.0),
    );
    text(
        &mut commands,
        HudText::Hint,
        8.5,
        GOLD,
        Anchor::CENTER_LEFT,
        Vec2::new(-130.0, -128.0),
    );
    text(
        &mut commands,
        HudText::Log,
        7.5,
        PAPER.with_alpha(0.75),
        Anchor::TOP_LEFT,
        Vec2::new(-628.0, 102.0),
    );

    let end = spawn_button(
        &mut commands,
        &shapes,
        ButtonAction::EndTurn,
        "End Turn",
        Vec2::new(560.0, -165.0),
        Vec2::new(140.0, 50.0),
        BUTTON,
    );
    commands.entity(end).insert(scoped.clone());
    for i in 0..2 {
        let b = spawn_button(
            &mut commands,
            &shapes,
            ButtonAction::Attack(i),
            "",
            Vec2::new(-50.0, -40.0 - i as f32 * 52.0),
            Vec2::new(150.0, 44.0),
            BUTTON_ALT,
        );
        commands.entity(b).insert(scoped.clone());
    }
}

fn set_text(text: &mut Text2d, value: String) {
    if text.0 != value {
        text.0 = value;
    }
}

fn update_texts(
    battle: Res<Battle>,
    run: Res<super::Run>,
    mut texts: Query<(&HudText, &mut Text2d)>,
) {
    let state = &battle.state;
    for (kind, mut text) in &mut texts {
        let value = match *kind {
            HudText::Name(p) => state.players[p].name.to_uppercase(),
            HudText::Hand(p) => {
                let me = &state.players[p];
                let mut s = format!("Hand {}", me.hand.len());
                if me.damage_bonus > 0 {
                    s.push_str(&format!("   +{} dmg", me.damage_bonus));
                }
                s
            }
            HudText::Deck(p) => {
                let n = state.players[p].deck.len();
                if n <= 5 {
                    format!("Deck {n}  LOW!")
                } else {
                    format!("Deck {n}")
                }
            }
            HudText::Discard(p) => format!("Discard {}", state.players[p].discard.len()),
            HudText::Turn => {
                let who = if state.current == HUMAN {
                    "Your move"
                } else {
                    "Opponent"
                };
                format!("Turn {}\n{who}", state.turn)
            }
            HudText::Round => match run.state.encounter() {
                Some(enc) => format!(
                    "{}  {} of {}  -  {}",
                    if enc.is_boss() { "BOSS" } else { "ROUND" },
                    run.state.floor + 1,
                    ENCOUNTERS.len(),
                    enc.name
                ),
                None => String::new(),
            },
            HudText::Hint => hint(&battle),
            HudText::Log => {
                let start = state.log.len().saturating_sub(LOG_LINES);
                state.log[start..].join("\n")
            }
        };
        set_text(&mut text, value);
    }
}

/// One line of contextual guidance for the human.
fn hint(battle: &Battle) -> String {
    let state = &battle.state;
    if state.winner.is_some() {
        return String::new();
    }
    if state.promoting() == Some(HUMAN) {
        return "Your active was knocked out! Click a benched creature.".into();
    }
    if state.actor() != Some(HUMAN) {
        return String::new();
    }
    let me = &state.players[HUMAN];
    if !me.energy_attached
        && me
            .hand
            .iter()
            .any(|&c| state.card(c).def().energy().is_some())
    {
        return "Drag an energy onto a creature (1 per turn).".into();
    }
    if state.turn == 1 {
        return "The first player can't attack on turn 1.".into();
    }
    if me.active.as_ref().is_some_and(|a| a.stunned) {
        return "Your active is stunned: it can't attack this turn. Retreat or switch?".into();
    }
    if (0..2).any(|index| state.validate(Action::Attack { index }).is_ok()) {
        return "Attacking ends your turn. Play your other cards first.".into();
    }
    if me.deck.len() <= 3 {
        return "Careful: you lose if you can't draw at the start of your turn.".into();
    }
    String::new()
}

fn update_buttons(
    battle: Res<Battle>,
    mut buttons: Query<(&mut WorldButton, &Children, &mut Visibility)>,
    mut labels: Query<&mut Text2d, With<ButtonLabel>>,
) {
    let state = &battle.state;
    let my_turn = state.actor() == Some(HUMAN) && state.promoting().is_none();
    let attacks = state.players[HUMAN]
        .active
        .as_ref()
        .and_then(|a| state.card(a.top()).def().creature())
        .map(|c| c.attacks);

    for (mut button, children, mut vis) in &mut buttons {
        let (label, enabled, visible) = match button.action {
            ButtonAction::EndTurn => ("End Turn".to_string(), my_turn, true),
            ButtonAction::Attack(i) => match attacks.and_then(|a| a.get(i)) {
                Some(atk) => {
                    let preview = state.attack_preview(HUMAN, i).expect("has attacks");
                    let dmg = if preview.damage == 0 && atk.damage == 0 {
                        String::new()
                    } else if preview.weak {
                        format!("  {}!", preview.damage)
                    } else {
                        format!("  {}", preview.damage)
                    };
                    let enabled = my_turn && state.validate(Action::Attack { index: i }).is_ok();
                    (format!("{}{dmg}", atk.name), enabled, true)
                }
                None => (String::new(), false, false),
            },
            _ => continue,
        };
        if button.enabled != enabled {
            button.enabled = enabled;
        }
        let want = if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
        for child in children.iter() {
            if let Ok(mut text) = labels.get_mut(child) {
                set_text(&mut text, label.clone());
            }
        }
    }
}

fn update_pips(
    battle: Res<Battle>,
    time: Res<Time>,
    mut pips: Query<(&ResolvePip, &mut Sprite, &mut Transform)>,
) {
    for (pip, mut sprite, mut t) in &mut pips {
        let resolve = battle.state.players[pip.player].resolve;
        let alive = pip.index < resolve;
        sprite.color = if alive {
            GOLD
        } else {
            Color::srgba(0.0, 0.0, 0.0, 0.35)
        };
        // Lost pips shrink; the last one throbs when resolve runs low.
        let base = if alive { 1.0 } else { 0.6 };
        let throb = if alive && resolve <= 2 && pip.index + 1 == resolve {
            1.0 + (time.elapsed_secs() * 6.0).sin() * 0.15
        } else {
            1.0
        };
        t.scale = Vec3::splat(base * throb);
    }
}
