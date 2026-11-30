//! The main menu (seen on the title screen).

use bevy::prelude::*;

use crate::{
    asset_tracking::ResourceHandles,
    menus::Menu,
    screens::{AfterLoading, Screen},
    theme::widget,
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Menu::Main), spawn_main_menu.spawn());
}

fn spawn_main_menu() -> impl Scene {
    bsn! {
        @widget::ui_root("Main Menu")
        GlobalZIndex(2)
        DespawnOnExit<Menu>(Menu::Main)
        Children [
            @widget::button("Play", enter_loading_or_gameplay_screen)
            --
            @widget::button("Deck Builder", enter_deck_builder)
            --
            @widget::button("Settings", open_settings_menu)
            --
            @widget::button("Credits", open_credits_menu)
            --
            { #[cfg(not(target_family = "wasm"))] bsn! { @widget::button("Exit", exit_app) } }
        ]
    }
}

fn enter_loading_or_gameplay_screen(
    _: On<PointerClick>,
    mut commands: Commands,
    resource_handles: Res<ResourceHandles>,
    mut next_screen: ResMut<NextState<Screen>>,
) {
    go_to(
        &mut commands,
        &resource_handles,
        &mut next_screen,
        Screen::Gameplay,
    );
}

fn enter_deck_builder(
    _: On<PointerClick>,
    mut commands: Commands,
    resource_handles: Res<ResourceHandles>,
    mut next_screen: ResMut<NextState<Screen>>,
) {
    go_to(
        &mut commands,
        &resource_handles,
        &mut next_screen,
        Screen::Decks,
    );
}

/// Goes to `screen`, through the loading screen if assets aren't ready yet.
fn go_to(
    commands: &mut Commands,
    resource_handles: &ResourceHandles,
    next_screen: &mut NextState<Screen>,
    screen: Screen,
) {
    if resource_handles.is_all_done() {
        next_screen.set(screen);
    } else {
        commands.insert_resource(AfterLoading(screen));
        next_screen.set(Screen::Loading);
    }
}

fn open_settings_menu(_: On<PointerClick>, mut next_menu: ResMut<NextState<Menu>>) {
    next_menu.set(Menu::Settings);
}

fn open_credits_menu(_: On<PointerClick>, mut next_menu: ResMut<NextState<Menu>>) {
    next_menu.set(Menu::Credits);
}

#[cfg(not(target_family = "wasm"))]
fn exit_app(_: On<PointerClick>, mut app_exit: MessageWriter<AppExit>) {
    app_exit.write(AppExit::Success);
}
