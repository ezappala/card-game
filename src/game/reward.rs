//! Between-battle screens: card reward draft, run victory and run defeat.

use bevy::{prelude::*, sprite::Anchor};

use super::{
    Run, RunPhase, TableSet,
    anim::{CardTarget, Interact},
    board::Autoplay,
    buttons::{ButtonAction, ButtonClicks, spawn_button},
    card_view::{CardView, spawn_card},
    input::{CardEvents, CardInteraction},
    shapes::Shapes,
    style::*,
};
use crate::{rules::run::ENCOUNTERS, screens::Screen};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(RunPhase::Reward), spawn_reward);
    app.add_systems(OnEnter(RunPhase::Victory), spawn_victory);
    app.add_systems(OnEnter(RunPhase::Defeat), spawn_defeat);
    app.add_systems(
        Update,
        (layout_rewards, pick_reward)
            .in_set(TableSet::Logic)
            .run_if(in_state(RunPhase::Reward)),
    );
    app.add_systems(Update, to_title.in_set(TableSet::Logic));
}

/// A card offered as a reward; the index into [`Run::reward`].
#[derive(Component, Debug, Clone, Copy)]
struct RewardCard(usize);

const REWARD_SCALE: f32 = 1.45;

fn reward_pos(i: usize) -> Vec2 {
    Vec2::new(-230.0 + i as f32 * 230.0, 10.0)
}

fn spawn_reward(mut commands: Commands, run: Res<Run>, shapes: Res<Shapes>) {
    let scoped = DespawnOnExit(RunPhase::Reward);
    let beaten = ENCOUNTERS[run.state.floor - 1].name;
    let next = run.state.encounter().map_or("", |e| e.name);
    commands.spawn((
        text2d(
            format!("{beaten} defeated!"),
            30.0,
            GOLD,
            Anchor::CENTER,
            Vec3::new(0.0, 280.0, 940.0),
        ),
        scoped.clone(),
    ));
    let bought = if run.last_bought.is_empty() {
        "You bought nothing from the market this battle.".to_string()
    } else {
        let names: Vec<_> = run.last_bought.iter().map(|c| c.def().name).collect();
        format!(
            "Bought this battle (now in your deck): {}",
            names.join(", ")
        )
    };
    commands.spawn((
        text2d_wrapped(
            format!(
                "{bought}\nChoose one card to add to your deck ({} cards), or skip to keep it lean.\nNext: {next}",
                run.state.deck.len()
            ),
            10.0,
            PAPER,
            900.0,
            Vec3::new(0.0, 240.0, 940.0),
        ),
        scoped.clone(),
    ));

    for (i, &id) in run.reward.iter().enumerate() {
        // Deal in from below, face down, then flip up.
        let e = spawn_card(
            &mut commands,
            &shapes,
            id,
            None,
            Vec2::new(0.0, -500.0),
            0.6,
            false,
        );
        commands.entity(e).insert((
            RewardCard(i),
            scoped.clone(),
            CardTarget {
                hold: 0.15 + i as f32 * 0.15,
                ..CardTarget::at(Vec2::new(0.0, -500.0), false)
            },
        ));
    }

    let skip = spawn_button(
        &mut commands,
        &shapes,
        ButtonAction::SkipReward,
        "Skip",
        Vec2::new(0.0, -250.0),
        Vec2::new(140.0, 50.0),
        BUTTON_DISABLED.lighter(0.1),
    );
    commands.entity(skip).insert(scoped);
}

fn layout_rewards(
    time: Res<Time>,
    interaction: Res<CardInteraction>,
    mut cards: Query<(Entity, &RewardCard, &mut CardTarget)>,
) {
    let t = time.elapsed_secs();
    for (entity, reward, mut target) in &mut cards {
        if target.hold > 0.0 {
            continue;
        }
        let i = reward.0;
        let hovered = interaction.hovered == Some(entity);
        target.interact = Interact::Click;
        target.face_up = true;
        target.pos = reward_pos(i) + Vec2::new(0.0, (t * 1.3 + i as f32 * 2.0).sin() * 6.0);
        target.rot = (t * 1.1 + i as f32).sin() * 0.03;
        target.scale = REWARD_SCALE * if hovered { 1.15 } else { 1.0 };
        target.z = 100.0 + i as f32 + if hovered { 50.0 } else { 0.0 };
        target.lift = if hovered { 1.0 } else { 0.3 };
    }
}

fn pick_reward(
    time: Res<Time>,
    autoplay: Option<Res<Autoplay>>,
    mut waited: Local<f32>,
    mut run: ResMut<Run>,
    events: Res<CardEvents>,
    clicks: Res<ButtonClicks>,
    rewards: Query<(&RewardCard, &CardView)>,
    mut next: ResMut<NextState<RunPhase>>,
) {
    for &e in &events.clicked {
        if let Ok((_, view)) = rewards.get(e) {
            run.state.deck.push(view.id);
            next.set(RunPhase::Battle);
            return;
        }
    }
    if clicks.0.contains(&ButtonAction::SkipReward) {
        next.set(RunPhase::Battle);
    }
    // Dev autoplay: take the first reward after a moment.
    if autoplay.is_some() {
        *waited += time.delta_secs();
        if *waited > 2.5
            && let Some(&id) = run.reward.first()
        {
            *waited = 0.0;
            run.state.deck.push(id);
            next.set(RunPhase::Battle);
        }
    }
}

fn spawn_end_screen(
    commands: &mut Commands,
    shapes: &Shapes,
    phase: RunPhase,
    title: &str,
    body: String,
    color: Color,
) {
    let scoped = DespawnOnExit(phase);
    commands.spawn((
        text2d(
            title,
            44.0,
            color,
            Anchor::CENTER,
            Vec3::new(0.0, 120.0, 940.0),
        ),
        scoped.clone(),
    ));
    commands.spawn((
        text2d_wrapped(body, 12.0, PAPER, 800.0, Vec3::new(0.0, 60.0, 940.0)),
        scoped.clone(),
    ));
    let b = spawn_button(
        commands,
        shapes,
        ButtonAction::ToTitle,
        "Back to title",
        Vec2::new(0.0, -120.0),
        Vec2::new(180.0, 54.0),
        BUTTON,
    );
    commands.entity(b).insert(scoped);
}

fn spawn_victory(mut commands: Commands, run: Res<Run>, shapes: Res<Shapes>) {
    spawn_end_screen(
        &mut commands,
        &shapes,
        RunPhase::Victory,
        "RUN COMPLETE",
        format!(
            "You defeated all {} opponents with a {}-card deck.",
            ENCOUNTERS.len(),
            run.state.deck.len()
        ),
        GOLD,
    );
}

fn spawn_defeat(mut commands: Commands, run: Res<Run>, shapes: Res<Shapes>) {
    let foe = run.state.encounter().map_or("your opponent", |e| e.name);
    spawn_end_screen(
        &mut commands,
        &shapes,
        RunPhase::Defeat,
        "DEFEATED",
        format!(
            "{foe} broke your resolve on battle {} of {}.\nTip: the Tide Warden is strong against Fire. Buy or draft some Lightning.",
            run.state.floor + 1,
            ENCOUNTERS.len()
        ),
        DANGER,
    );
}

fn to_title(clicks: Res<ButtonClicks>, mut next: ResMut<NextState<Screen>>) {
    if clicks.0.contains(&ButtonAction::ToTitle) {
        next.set(Screen::Title);
    }
}
