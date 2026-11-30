//! The screens around battles in a gauntlet: choosing a deck, the preview of
//! the next opponent, and the final victory and defeat screens.

use bevy::{prelude::*, sprite::Anchor};

use super::{
    Run, RunPhase, TableSet,
    anim::{CardTarget, Interact},
    board::{Autoplay, win_reason_text},
    buttons::{ButtonAction, ButtonClicks, spawn_button},
    card_view::spawn_card,
    input::{CardEvents, CardInteraction},
    library::{DeckLibrary, DeckRef},
    shapes::Shapes,
    shelf::{self, ShelfEntry, ShelfItem, ShelfPart},
    style::*,
};
use crate::{
    rules::{
        battle::{OPPONENT, STARTING_RESOLVE},
        deck::PREBUILT,
        run::{ENCOUNTERS, RunState},
    },
    screens::Screen,
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(RunPhase::ChooseDeck), spawn_choose_deck);
    app.add_systems(OnEnter(RunPhase::Interlude), spawn_interlude);
    app.add_systems(OnEnter(RunPhase::Victory), spawn_victory);
    app.add_systems(OnEnter(RunPhase::Defeat), spawn_defeat);
    app.add_systems(
        Update,
        (
            (choose_deck, picker_to_title).run_if(in_state(RunPhase::ChooseDeck)),
            (continue_interlude, layout_showcase).run_if(in_state(RunPhase::Interlude)),
            end_screen_buttons
                .run_if(in_state(RunPhase::Victory).or_else(in_state(RunPhase::Defeat))),
        )
            .in_set(TableSet::Logic),
    );
}

/// The decks on offer and the shelf page being shown.
#[derive(Resource, Debug)]
struct Picker {
    refs: Vec<DeckRef>,
    page: usize,
}

fn shelf_entries(library: &DeckLibrary, refs: &[DeckRef]) -> Vec<ShelfEntry> {
    refs.iter()
        .map(|&r| {
            let deck = r.deck(library);
            ShelfEntry {
                title: deck.name.clone(),
                subtitle: r.subtitle(library),
                cover: deck.cover(),
                enabled: deck.is_legal(),
            }
        })
        .collect()
}

fn heading(commands: &mut Commands, phase: RunPhase, title: &str, body: String) {
    commands.spawn((
        text2d(
            title,
            26.0,
            GOLD,
            Anchor::CENTER,
            Vec3::new(0.0, 320.0, 940.0),
        ),
        DespawnOnExit(phase),
    ));
    commands.spawn((
        text2d_wrapped(body, 10.0, PAPER, 1000.0, Vec3::new(0.0, 290.0, 940.0)),
        DespawnOnExit(phase),
    ));
}

fn spawn_choose_deck(mut commands: Commands, shapes: Res<Shapes>, library: Res<DeckLibrary>) {
    let phase = RunPhase::ChooseDeck;
    heading(
        &mut commands,
        phase,
        "Choose your deck",
        format!(
            "You'll face {} opponents in a row, ending with a boss, using the same deck. \
             Build your own in the Deck Builder on the title screen.",
            ENCOUNTERS.len()
        ),
    );
    let refs = DeckRef::all(&library);
    shelf::spawn_shelf(
        &mut commands,
        &shapes,
        &shelf_entries(&library, &refs),
        0,
        DespawnOnExit(phase),
    );
    let back = spawn_button(
        &mut commands,
        &shapes,
        ButtonAction::ToTitle,
        "Back",
        Vec2::new(-540.0, -315.0),
        Vec2::new(120.0, 44.0),
        BUTTON_DISABLED.lighter(0.1),
    );
    commands.entity(back).insert(DespawnOnExit(phase));
    commands.insert_resource(Picker { refs, page: 0 });
}

fn choose_deck(
    mut commands: Commands,
    shapes: Res<Shapes>,
    library: Res<DeckLibrary>,
    mut picker: ResMut<Picker>,
    events: Res<CardEvents>,
    clicks: Res<ButtonClicks>,
    items: Query<&ShelfItem>,
    parts: Query<Entity, With<ShelfPart>>,
    autoplay: Option<Res<Autoplay>>,
    time: Res<Time>,
    mut waited: Local<f32>,
    mut next: ResMut<NextState<RunPhase>>,
) {
    let mut chosen = events
        .clicked
        .iter()
        .find_map(|&e| items.get(e).ok())
        .map(|item| picker.refs[item.index]);
    if autoplay.is_some() {
        *waited += time.delta_secs();
        if *waited > 1.5 {
            *waited = 0.0;
            chosen = Some(DeckRef::Prebuilt(rand::random_range(0..PREBUILT.len())));
        }
    }
    if let Some(r) = chosen {
        let deck = r.deck(&library);
        if deck.is_legal() {
            commands.insert_resource(Run {
                state: RunState::new(deck, rand::random()),
                loss: None,
            });
            next.set(RunPhase::Interlude);
        }
        return;
    }
    for click in &clicks.0 {
        if let ButtonAction::ShelfPage(dir) = *click {
            let pages = shelf::pages(picker.refs.len()) as i32;
            picker.page = (picker.page as i32 + dir).rem_euclid(pages) as usize;
            for e in &parts {
                commands.entity(e).despawn();
            }
            shelf::spawn_shelf(
                &mut commands,
                &shapes,
                &shelf_entries(&library, &picker.refs),
                picker.page,
                DespawnOnExit(RunPhase::ChooseDeck),
            );
        }
    }
}

/// A single card shown large in the middle of a screen.
#[derive(Component, Debug)]
struct Showcase;

fn spawn_interlude(mut commands: Commands, shapes: Res<Shapes>, run: Res<Run>) {
    let phase = RunPhase::Interlude;
    let Some(enc) = run.state.encounter() else {
        return;
    };
    let floor = run.state.floor;
    let title = if enc.is_boss() {
        "BOSS BATTLE".to_string()
    } else {
        format!("Round {} of {}", floor + 1, ENCOUNTERS.len())
    };
    let opener = match floor {
        0 => format!("You bring {}.", run.state.deck.name),
        _ => format!("You beat {}!", ENCOUNTERS[floor - 1].name),
    };
    heading(
        &mut commands,
        phase,
        &title,
        format!("{opener}  Your opponent:"),
    );
    commands.spawn((
        text2d(
            enc.name,
            22.0,
            PAPER,
            Anchor::CENTER,
            Vec3::new(0.0, 225.0, 940.0),
        ),
        DespawnOnExit(phase),
    ));
    commands.spawn((
        text2d_wrapped(
            format!(
                "{}\nResolve: {} (yours: {STARTING_RESOLVE})",
                enc.title, enc.resolve
            ),
            10.0,
            PAPER.with_alpha(0.85),
            700.0,
            Vec3::new(0.0, -150.0, 940.0),
        ),
        DespawnOnExit(phase),
    ));
    if let Some(cover) = enc.deck().cover() {
        let e = spawn_card(
            &mut commands,
            &shapes,
            cover,
            None,
            Vec2::new(0.0, -500.0),
            0.6,
            false,
        );
        commands.entity(e).insert((
            Showcase,
            DespawnOnExit(phase),
            CardTarget {
                hold: 0.2,
                ..CardTarget::at(Vec2::new(0.0, -500.0), false)
            },
        ));
    }
    let b = spawn_button(
        &mut commands,
        &shapes,
        ButtonAction::Continue,
        "Fight!",
        Vec2::new(0.0, -250.0),
        Vec2::new(160.0, 54.0),
        BUTTON,
    );
    commands.entity(b).insert(DespawnOnExit(phase));
}

fn layout_showcase(
    time: Res<Time>,
    interaction: Res<CardInteraction>,
    mut cards: Query<(Entity, &mut CardTarget), With<Showcase>>,
) {
    let t = time.elapsed_secs();
    for (entity, mut target) in &mut cards {
        if target.hold > 0.0 {
            continue;
        }
        let hovered = interaction.hovered == Some(entity);
        target.interact = Interact::Inspect;
        target.face_up = true;
        target.pos = Vec2::new(0.0, 40.0 + (t * 1.3).sin() * 6.0);
        target.rot = (t * 0.9).sin() * 0.04;
        target.scale = if hovered { 1.9 } else { 1.6 };
        target.z = 100.0;
        target.lift = 0.6;
    }
}

fn continue_interlude(
    clicks: Res<ButtonClicks>,
    autoplay: Option<Res<Autoplay>>,
    time: Res<Time>,
    mut waited: Local<f32>,
    mut next: ResMut<NextState<RunPhase>>,
) {
    let mut go = clicks.0.contains(&ButtonAction::Continue);
    if autoplay.is_some() {
        *waited += time.delta_secs();
        go |= *waited > 2.0;
    }
    if go {
        *waited = 0.0;
        next.set(RunPhase::Battle);
    }
}

fn spawn_end_screen(
    commands: &mut Commands,
    shapes: &Shapes,
    phase: RunPhase,
    title: &str,
    body: String,
    color: Color,
    buttons: &[(ButtonAction, &str)],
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
    let n = buttons.len() as f32;
    for (i, &(action, label)) in buttons.iter().enumerate() {
        let x = (i as f32 - (n - 1.0) / 2.0) * 220.0;
        let b = spawn_button(
            commands,
            shapes,
            action,
            label,
            Vec2::new(x, -120.0),
            Vec2::new(190.0, 54.0),
            if i == 0 { BUTTON } else { BUTTON_ALT },
        );
        commands.entity(b).insert(scoped.clone());
    }
}

fn spawn_victory(mut commands: Commands, run: Res<Run>, shapes: Res<Shapes>) {
    spawn_end_screen(
        &mut commands,
        &shapes,
        RunPhase::Victory,
        "GAUNTLET CLEARED",
        format!(
            "You beat all {} opponents with {}.",
            ENCOUNTERS.len(),
            run.state.deck.name
        ),
        GOLD,
        &[
            (ButtonAction::Continue, "Play again"),
            (ButtonAction::ToTitle, "Back to title"),
        ],
    );
}

fn spawn_defeat(mut commands: Commands, run: Res<Run>, shapes: Res<Shapes>) {
    let enc = run.state.encounter();
    let foe = enc.map_or("Your opponent", |e| e.name);
    let reason = run.loss.map_or("", |r| win_reason_text(OPPONENT, r));
    spawn_end_screen(
        &mut commands,
        &shapes,
        RunPhase::Defeat,
        "DEFEATED",
        format!(
            "{foe} beat you in round {} of {}. {reason}\n{}",
            run.state.floor + 1,
            ENCOUNTERS.len(),
            enc.map_or("", |e| e.title),
        ),
        DANGER,
        &[
            (ButtonAction::Retry, "Retry battle"),
            (ButtonAction::Continue, "Change deck"),
            (ButtonAction::ToTitle, "Back to title"),
        ],
    );
}

fn end_screen_buttons(
    mut commands: Commands,
    clicks: Res<ButtonClicks>,
    phase: Res<State<RunPhase>>,
    autoplay: Option<Res<Autoplay>>,
    time: Res<Time>,
    mut waited: Local<f32>,
    mut next_phase: ResMut<NextState<RunPhase>>,
    mut next_screen: ResMut<NextState<Screen>>,
) {
    let mut clicks = clicks.0.clone();
    // Dev autoplay keeps soaking: retry losses, start over after a win.
    if autoplay.is_some() {
        *waited += time.delta_secs();
        if *waited > 3.0 {
            *waited = 0.0;
            clicks.push(match phase.get() {
                RunPhase::Defeat => ButtonAction::Retry,
                _ => ButtonAction::Continue,
            });
        }
    }
    for click in &clicks {
        match click {
            ButtonAction::Retry => next_phase.set(RunPhase::Battle),
            ButtonAction::Continue => {
                commands.remove_resource::<Run>();
                next_phase.set(RunPhase::ChooseDeck);
            }
            ButtonAction::ToTitle => next_screen.set(Screen::Title),
            _ => {}
        }
    }
}

/// The Back button on the deck picker.
fn picker_to_title(clicks: Res<ButtonClicks>, mut next: ResMut<NextState<Screen>>) {
    if clicks.0.contains(&ButtonAction::ToTitle) {
        next.set(Screen::Title);
    }
}
