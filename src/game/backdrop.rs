//! The table backdrop, which shows whose turn it is.
//!
//! On your turn the table is a bright, saturated teal with soft light pooled
//! along your (bottom) edge, drifting and breathing briskly. On the AI's turn
//! it dims to a cool slate, the light slides over to the opponent's (top)
//! edge, and the motion slows to a crawl. Changes crossfade, so the light
//! visibly sweeps across the table when the turn passes, and the start of
//! your turn adds a brief flash.

use bevy::prelude::*;

use super::{RunPhase, board::Battle, shapes::Shapes, style};
use crate::{AppSystems, rules::battle::HUMAN, screens::Screen};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Mood>();
    app.add_systems(OnEnter(Screen::Gameplay), spawn_backdrop);
    app.add_systems(OnEnter(Screen::Decks), spawn_backdrop);
    app.add_systems(
        Update,
        animate_backdrop
            .in_set(AppSystems::Update)
            .run_if(in_state(Screen::Gameplay).or_else(in_state(Screen::Decks))),
    );
}

/// Number of glow pools along the active edge.
const GLOWS: usize = 5;
const GLOW_DIAMETER: f32 = 620.0;
/// Glow centers sit just past the screen edge (the design space is +/-360
/// tall) so the light pools at the edge rather than behind the board.
const PLAYER_EDGE_Y: f32 = -400.0;
const AI_EDGE_Y: f32 = 400.0;
/// How quickly the backdrop crossfades between moods (per second).
const MOOD_RATE: f32 = 4.0;
/// Drift speed of the glows on each side's turn.
const PLAYER_TEMPO: f32 = 0.55;
const AI_TEMPO: f32 = 0.12;
const PLAYER_GLOW_ALPHA: f32 = 0.16;
const AI_GLOW_ALPHA: f32 = 0.07;

/// The animated state of the backdrop.
#[derive(Resource, Debug)]
struct Mood {
    /// 1 = the player's turn, 0 = the AI's, eased between.
    mix: f32,
    /// Extra brightness at the start of the player's turn, decaying to 0.
    flash: f32,
    /// Whether the player was acting last frame, to detect turn changes.
    player: bool,
    /// Animation clock, advancing faster on the player's turn.
    clock: f32,
}

impl Default for Mood {
    fn default() -> Self {
        Self {
            mix: 1.0,
            flash: 0.0,
            player: true,
            clock: 0.0,
        }
    }
}

/// The solid fill behind everything.
#[derive(Component)]
struct TableFill;

/// A soft pool of light along the acting player's edge.
#[derive(Component)]
struct Glow {
    index: usize,
}

fn spawn_backdrop(
    mut commands: Commands,
    shapes: Res<Shapes>,
    screen: Res<State<Screen>>,
    mut mood: ResMut<Mood>,
) {
    *mood = Mood::default();
    let scope = DespawnOnExit(*screen.get());
    commands.spawn((
        TableFill,
        Sprite::from_color(style::TABLE_PLAYER, Vec2::new(4000.0, 4000.0)),
        Transform::from_xyz(0.0, 0.0, -20.0),
        scope.clone(),
    ));
    for index in 0..GLOWS {
        commands.spawn((
            Glow { index },
            shapes.glow(GLOW_DIAMETER, style::GLOW_PLAYER.with_alpha(0.0)),
            Transform::from_xyz(0.0, PLAYER_EDGE_Y, -15.0 + index as f32 * 0.1),
            scope.clone(),
        ));
    }
}

/// Whether the backdrop should show the player's (bright) mood.
fn player_mood(battle: Option<&Battle>, phase: Option<&State<RunPhase>>) -> bool {
    if let Some(battle) = battle {
        return match battle.state.actor() {
            Some(actor) => actor == HUMAN,
            // Battle decided: celebrate a win, sulk on a loss.
            None => battle.state.winner == Some(HUMAN),
        };
    }
    phase.is_none_or(|p| *p.get() != RunPhase::Defeat)
}

fn mix_color(ai: Color, player: Color, t: f32) -> Color {
    Oklaba::from(ai).mix(&Oklaba::from(player), t).into()
}

fn animate_backdrop(
    time: Res<Time>,
    mut mood: ResMut<Mood>,
    battle: Option<Res<Battle>>,
    phase: Option<Res<State<RunPhase>>>,
    mut fill: Single<&mut Sprite, (With<TableFill>, Without<Glow>)>,
    mut glows: Query<(&Glow, &mut Sprite, &mut Transform), Without<TableFill>>,
) {
    let dt = time.delta_secs();
    let player = player_mood(battle.as_deref(), phase.as_deref());
    if player && !mood.player {
        mood.flash = 1.0;
    }
    mood.player = player;

    let goal = if player { 1.0 } else { 0.0 };
    mood.mix += (goal - mood.mix) * (1.0 - (-MOOD_RATE * dt).exp());
    mood.flash *= (-2.5 * dt).exp();
    let m = mood.mix;
    mood.clock += dt * (AI_TEMPO + (PLAYER_TEMPO - AI_TEMPO) * m);
    let (t, flash) = (mood.clock, mood.flash);

    fill.color = mix_color(style::TABLE_AI, style::TABLE_PLAYER, m);

    let glow_color = mix_color(style::GLOW_AI, style::GLOW_PLAYER, m);
    let alpha = AI_GLOW_ALPHA + (PLAYER_GLOW_ALPHA - AI_GLOW_ALPHA) * m + flash * 0.14;
    // Smoothstep so the sweep across the table eases in and out.
    let edge_y = AI_EDGE_Y + (PLAYER_EDGE_Y - AI_EDGE_Y) * (m * m * (3.0 - 2.0 * m));
    let spacing = style::DESIGN_SIZE.x / (GLOWS - 1) as f32;
    for (glow, mut sprite, mut transform) in &mut glows {
        let i = glow.index as f32;
        let p = i * 1.9;
        let x = -style::DESIGN_SIZE.x / 2.0 + i * spacing + (t + p).sin() * 110.0;
        let y = edge_y + (t * 0.8 + p * 1.3).cos() * 60.0;
        transform.translation.x = x;
        transform.translation.y = y;
        transform.scale = Vec3::splat(1.0 + (t * 1.4 + p).sin() * 0.14 + flash * 0.25);
        sprite.color = glow_color.with_alpha(alpha);
    }
}
