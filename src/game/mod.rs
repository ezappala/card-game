//! The Bevy presentation layer: the card table, its animation and input.
//!
//! See the crate-level docs in `lib.rs` for the overall design. In short:
//! [`crate::rules`] owns all game logic; this module renders that state and
//! translates pointer input into [`crate::rules::battle::Action`]s.

mod anim;
mod backdrop;
pub(crate) mod board;
mod builder;
mod buttons;
mod card_view;
mod gauntlet;
mod hud;
mod input;
mod layout;
mod library;
mod shapes;
mod shelf;
mod style;

use bevy::{camera::ScalingMode, prelude::*};

use crate::{
    AppSystems, PausableSystems,
    asset_tracking::LoadResource,
    audio::music,
    rules::{battle::WinReason, run::RunState},
    screens::Screen,
};

pub(super) fn plugin(app: &mut App) {
    app.add_sub_state::<RunPhase>();
    app.load_resource::<GameAssets>();

    app.configure_sets(
        Update,
        (
            TableSet::Input,
            TableSet::Logic,
            TableSet::Layout,
            TableSet::Animate,
            TableSet::Visuals,
        )
            .chain()
            .in_set(AppSystems::Update)
            .in_set(PausableSystems)
            .run_if(in_state(Screen::Gameplay).or_else(in_state(Screen::Decks))),
    );

    app.add_plugins((
        shapes::plugin,
        anim::plugin,
        backdrop::plugin,
        input::plugin,
        buttons::plugin,
        layout::plugin,
        board::plugin,
        hud::plugin,
        library::plugin,
        shelf::plugin,
        gauntlet::plugin,
        builder::plugin,
    ));

    app.add_systems(PostStartup, configure_camera);
    app.add_systems(OnEnter(Screen::Gameplay), start_run);
    app.add_systems(OnExit(Screen::Gameplay), end_run);
}

/// Ordering of the card-table systems within [`AppSystems::Update`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TableSet {
    /// Pointer hover/drag/click detection.
    Input,
    /// Turning input into actions, running the AI, phase transitions.
    Logic,
    /// Writing [`anim::CardTarget`]s from game state.
    Layout,
    /// Springs, flips, popups.
    Animate,
    /// Syncing text and badges with game state.
    Visuals,
}

/// Where we are within a gauntlet. Only exists during [`Screen::Gameplay`].
#[derive(SubStates, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[source(Screen = Screen::Gameplay)]
enum RunPhase {
    /// Picking the deck to play the gauntlet with.
    #[default]
    ChooseDeck,
    /// Previewing the next opponent.
    Interlude,
    Battle,
    Victory,
    Defeat,
}

/// The current gauntlet. Exists from choosing a deck until leaving gameplay.
#[derive(Resource)]
struct Run {
    state: RunState,
    /// How the last battle was lost, for the defeat screen.
    loss: Option<WinReason>,
}

#[derive(Resource, Asset, Clone, Reflect)]
#[reflect(Resource)]
struct GameAssets {
    #[dependency]
    music: Handle<AudioSource>,
    #[dependency]
    hover: Handle<AudioSource>,
    #[dependency]
    click: Handle<AudioSource>,
}

impl FromWorld for GameAssets {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self {
            music: assets.load("audio/music/Fluffing A Duck.ogg"),
            hover: assets.load("audio/sound_effects/button_hover.ogg"),
            click: assets.load("audio/sound_effects/button_click.ogg"),
        }
    }
}

/// Scale the fixed design resolution to fit any window.
fn configure_camera(mut projections: Query<&mut Projection, With<Camera2d>>) {
    for mut projection in &mut projections {
        if let Projection::Orthographic(ortho) = projection.as_mut() {
            ortho.scaling_mode = ScalingMode::AutoMin {
                min_width: style::DESIGN_SIZE.x,
                min_height: style::DESIGN_SIZE.y,
            };
        }
    }
}

fn start_run(mut commands: Commands, assets: Res<GameAssets>) {
    commands.spawn_scene(bsn! {
        #GameplayMusic
        DespawnOnExit<Screen>(Screen::Gameplay)
        @music(assets.music.clone())
    });
}

fn end_run(mut commands: Commands) {
    commands.remove_resource::<Run>();
}
