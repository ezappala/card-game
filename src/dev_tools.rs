//! Development tools for the game. This plugin is only enabled in dev builds.
//!
//! Environment switches (dev builds only):
//! - `CARD_GAME_SKIP_TITLE=1` jumps from the title screen straight into a run.
//! - `CARD_GAME_AUTOPLAY=1` lets the AI play the human's side too.

use bevy::{
    dev_tools::states::log_transitions, input::common_conditions::input_just_pressed, prelude::*,
};

use crate::{game::board::Autoplay, screens::Screen};

pub(super) fn plugin(app: &mut App) {
    // Log `Screen` state transitions.
    app.add_systems(Update, log_transitions::<Screen>);

    if std::env::var_os("CARD_GAME_SKIP_TITLE").is_some() {
        app.add_systems(OnEnter(Screen::Title), skip_title);
    }
    if std::env::var_os("CARD_GAME_AUTOPLAY").is_some() {
        app.init_resource::<Autoplay>();
    }

    // Toggle the debug overlay for UI.
    app.add_systems(
        Update,
        toggle_debug_ui.run_if(input_just_pressed(TOGGLE_KEY)),
    );
}

const TOGGLE_KEY: KeyCode = KeyCode::Backquote;

fn skip_title(mut next: ResMut<NextState<Screen>>) {
    next.set(Screen::Loading);
}

fn toggle_debug_ui(mut options: ResMut<GlobalUiDebugOptions>) {
    options.toggle();
}
