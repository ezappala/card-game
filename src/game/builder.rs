//! The deck builder screen ([`Screen::Decks`]).
//!
//! Two views:
//!
//! - **Shelf**: every deck as a box. "New deck" starts from scratch, your
//!   decks open for editing, and prebuilt decks open as an unsaved copy.
//! - **Edit**: the whole collection on the left (filter by element or kind,
//!   page through it, click a card to add a copy) and the deck on the right
//!   (click a row to remove a copy, rename, save, delete).
//!
//! Every player owns every card in unlimited supply for now; the only limits
//! are the deck rules in [`crate::rules::deck`].

use bevy::{
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
    sprite::Anchor,
};

use super::{
    TableSet,
    anim::{CardTarget, Interact, Motion},
    board::spawn_popup_in,
    buttons::{
        ButtonAction, ButtonClicks, ButtonLabel, WorldButton, spawn_button, spawn_button_text,
    },
    card_view::spawn_card,
    input::{CardEvents, CardInteraction, PointerState},
    library::{DeckLibrary, DeckRef},
    shapes::Shapes,
    shelf::{self, ShelfEntry, ShelfItem, ShelfPart},
    style::*,
};
use crate::{
    rules::{
        card::{CardId, CardKind},
        deck::{self, DECK_SIZE, Deck, MAX_NAME_LEN, PREBUILT, copy_limit},
        element::Element,
    },
    save,
    screens::Screen,
};

pub(super) fn plugin(app: &mut App) {
    app.add_sub_state::<BuilderPhase>();
    app.add_systems(OnEnter(BuilderPhase::Shelf), spawn_shelf_view);
    #[cfg(feature = "dev")]
    if std::env::var("CARD_GAME_SKIP_TITLE").is_ok_and(|v| v == "edit") {
        app.add_systems(OnEnter(BuilderPhase::Shelf), open_editor_for_dev);
    }
    app.add_systems(OnEnter(BuilderPhase::Edit), spawn_editor);
    app.add_systems(
        Update,
        (
            shelf_input.run_if(in_state(BuilderPhase::Shelf)),
            (
                type_name,
                editor_buttons,
                grid_clicks,
                rebuild_grid,
                rebuild_rows,
            )
                .chain()
                .run_if(in_state(BuilderPhase::Edit)),
        )
            .in_set(TableSet::Logic),
    );
    app.add_systems(
        Update,
        layout_grid
            .in_set(TableSet::Layout)
            .run_if(in_state(BuilderPhase::Edit)),
    );
    app.add_systems(
        Update,
        (update_editor_visuals, update_editor_buttons)
            .in_set(TableSet::Visuals)
            .run_if(in_state(BuilderPhase::Edit)),
    );
}

/// Which view of the deck builder is showing.
#[derive(SubStates, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[source(Screen = Screen::Decks)]
enum BuilderPhase {
    #[default]
    Shelf,
    Edit,
}

// ---------------------------------------------------------------------------
// Shelf
// ---------------------------------------------------------------------------

/// What a box on the builder's shelf opens.
#[derive(Debug, Clone, Copy)]
enum ShelfChoice {
    New,
    Open(DeckRef),
}

#[derive(Resource, Debug)]
struct ShelfView {
    choices: Vec<ShelfChoice>,
    page: usize,
}

fn shelf_choices(library: &DeckLibrary) -> Vec<ShelfChoice> {
    std::iter::once(ShelfChoice::New)
        .chain(DeckRef::all(library).into_iter().map(ShelfChoice::Open))
        .collect()
}

fn shelf_entries(library: &DeckLibrary, choices: &[ShelfChoice]) -> Vec<ShelfEntry> {
    choices
        .iter()
        .map(|choice| match *choice {
            ShelfChoice::New => ShelfEntry {
                title: "New deck".into(),
                subtitle: "Start from scratch".into(),
                cover: None,
                enabled: true,
            },
            ShelfChoice::Open(r) => {
                let deck = r.deck(library);
                ShelfEntry {
                    title: deck.name.clone(),
                    subtitle: match r {
                        DeckRef::Saved(_) => r.subtitle(library),
                        DeckRef::Prebuilt(_) => "Prebuilt: edit a copy".into(),
                    },
                    cover: deck.cover(),
                    enabled: true,
                }
            }
        })
        .collect()
}

fn spawn_shelf_view(mut commands: Commands, shapes: Res<Shapes>, library: Res<DeckLibrary>) {
    let scope = DespawnOnExit(BuilderPhase::Shelf);
    let mut body = format!(
        "Every card is yours to use. Click a deck to edit it. Decks are saved to {}.",
        save::location()
    );
    if let Some(err) = &library.error {
        body.push_str(&format!("\nWarning: {err}"));
    }
    commands.spawn((
        text2d(
            "Deck Builder",
            26.0,
            GOLD,
            Anchor::CENTER,
            Vec3::new(0.0, 320.0, 940.0),
        ),
        scope.clone(),
    ));
    commands.spawn((
        text2d_wrapped(body, 9.0, PAPER, 1100.0, Vec3::new(0.0, 292.0, 940.0)),
        scope.clone(),
    ));
    let choices = shelf_choices(&library);
    shelf::spawn_shelf(
        &mut commands,
        &shapes,
        &shelf_entries(&library, &choices),
        0,
        scope.clone(),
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
    commands.entity(back).insert(scope);
    commands.insert_resource(ShelfView { choices, page: 0 });
}

fn shelf_input(
    mut commands: Commands,
    shapes: Res<Shapes>,
    library: Res<DeckLibrary>,
    mut view: ResMut<ShelfView>,
    events: Res<CardEvents>,
    clicks: Res<ButtonClicks>,
    items: Query<&ShelfItem>,
    parts: Query<Entity, With<ShelfPart>>,
    mut next_phase: ResMut<NextState<BuilderPhase>>,
    mut next_screen: ResMut<NextState<Screen>>,
) {
    if let Some(item) = events.clicked.iter().find_map(|&e| items.get(e).ok()) {
        let (deck, saved) = match view.choices[item.index] {
            ShelfChoice::New => (Deck::new("New Deck"), None),
            ShelfChoice::Open(r @ DeckRef::Saved(i)) => (r.deck(&library), Some(i)),
            ShelfChoice::Open(DeckRef::Prebuilt(i)) => {
                let mut deck = PREBUILT[i].deck();
                deck.name = deck::clean_name(&format!("{} copy", deck.name));
                (deck, None)
            }
        };
        commands.insert_resource(Editor::new(deck, saved));
        next_phase.set(BuilderPhase::Edit);
        return;
    }
    for click in &clicks.0 {
        match *click {
            ButtonAction::ShelfPage(dir) => {
                let pages = shelf::pages(view.choices.len()) as i32;
                view.page = (view.page as i32 + dir).rem_euclid(pages) as usize;
                for e in &parts {
                    commands.entity(e).despawn();
                }
                shelf::spawn_shelf(
                    &mut commands,
                    &shapes,
                    &shelf_entries(&library, &view.choices),
                    view.page,
                    DespawnOnExit(BuilderPhase::Shelf),
                );
            }
            ButtonAction::ToTitle => next_screen.set(Screen::Title),
            _ => {}
        }
    }
}

/// Dev aid (`CARD_GAME_SKIP_TITLE=edit`): open the editor on a copy of the
/// first prebuilt deck, once, so it can be screenshotted without clicking.
#[cfg(feature = "dev")]
fn open_editor_for_dev(
    mut commands: Commands,
    mut done: Local<bool>,
    mut next: ResMut<NextState<BuilderPhase>>,
) {
    if !std::mem::replace(&mut *done, true) {
        commands.insert_resource(Editor::new(PREBUILT[0].deck(), None));
        next.set(BuilderPhase::Edit);
    }
}

// ---------------------------------------------------------------------------
// Editor
// ---------------------------------------------------------------------------

/// Collection filters, in button order.
const FILTERS: [(&str, Filter); 9] = [
    ("All", Filter::All),
    ("Fire", Filter::Element(Element::Fire)),
    ("Water", Filter::Element(Element::Water)),
    ("Grass", Filter::Element(Element::Grass)),
    ("Lightning", Filter::Element(Element::Lightning)),
    ("Earth", Filter::Element(Element::Earth)),
    ("Neutral", Filter::Element(Element::Neutral)),
    ("Trainers", Filter::Trainers),
    ("Energy", Filter::Energy),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    /// Creatures of this element.
    Element(Element),
    Trainers,
    Energy,
}

impl Filter {
    fn matches(self, id: CardId) -> bool {
        match (self, &id.def().kind) {
            (Filter::All, _) => true,
            (Filter::Element(e), CardKind::Creature(c)) => c.element == e,
            (Filter::Trainers, CardKind::Trainer(_)) => true,
            (Filter::Energy, CardKind::Energy(_)) => true,
            _ => false,
        }
    }
}

const GRID_COLUMNS: usize = 7;
const GRID_ROWS: usize = 3;
const GRID_PAGE: usize = GRID_COLUMNS * GRID_ROWS;
const GRID_SCALE: f32 = 0.92;
/// Center of the collection grid, for the page controls.
const GRID_CENTER_X: f32 = -226.0;
/// Deck rows per column in the deck panel.
const ROWS_PER_COLUMN: usize = 18;

fn grid_pos(slot: usize) -> Vec2 {
    let (col, row) = (slot % GRID_COLUMNS, slot / GRID_COLUMNS);
    Vec2::new(-580.0 + col as f32 * 118.0, 205.0 - row as f32 * 178.0)
}

/// The deck being edited and the editor's view state.
#[derive(Resource, Debug)]
struct Editor {
    deck: Deck,
    /// Where in the library this deck is saved, if it has been.
    saved: Option<usize>,
    dirty: bool,
    renaming: bool,
    filter: usize,
    page: usize,
    /// A destructive button clicked once; clicking it again confirms.
    confirm: Option<ButtonAction>,
    message: Option<(String, Color)>,
    grid_stale: bool,
    rows_stale: bool,
}

impl Editor {
    fn new(deck: Deck, saved: Option<usize>) -> Self {
        Self {
            deck,
            saved,
            dirty: saved.is_none(),
            renaming: false,
            filter: 0,
            page: 0,
            confirm: None,
            message: None,
            grid_stale: true,
            rows_stale: true,
        }
    }

    fn visible_cards(&self) -> Vec<CardId> {
        let filter = FILTERS[self.filter].1;
        CardId::ALL
            .iter()
            .copied()
            .filter(|&id| filter.matches(id))
            .collect()
    }

    fn pages(&self) -> usize {
        self.visible_cards().len().div_ceil(GRID_PAGE).max(1)
    }

    fn say(&mut self, text: impl Into<String>, color: Color) {
        self.message = Some((text.into(), color));
    }
}

/// A card in the collection grid.
#[derive(Component, Debug, Clone, Copy)]
struct GridCard {
    id: CardId,
    slot: usize,
}

/// The "2 / 3" label under a grid card.
#[derive(Component, Debug, Clone, Copy)]
struct GridCount(CardId);

/// Entities rebuilt when the grid page or filter changes.
#[derive(Component, Debug, Clone, Copy)]
struct GridPart;

/// Entities rebuilt when the deck's contents change.
#[derive(Component, Debug, Clone, Copy)]
struct RowPart;

/// Editor text that updates every frame.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum EditorText {
    Name,
    Count,
    Problems,
    Message,
    Page,
}

fn spawn_editor(mut commands: Commands, shapes: Res<Shapes>, mut editor: ResMut<Editor>) {
    let scope = DespawnOnExit(BuilderPhase::Edit);
    editor.grid_stale = true;
    editor.rows_stale = true;

    for (i, (label, _)) in FILTERS.iter().enumerate() {
        let b = spawn_button_text(
            &mut commands,
            &shapes,
            ButtonAction::Filter(i),
            *label,
            Vec2::new(-590.0 + i as f32 * 92.0, 325.0),
            Vec2::new(86.0, 30.0),
            BUTTON_ALT,
            8.5,
        );
        commands.entity(b).insert(scope.clone());
    }
    for (dir, label, dx) in [(-1, "<", -110.0), (1, ">", 110.0)] {
        let b = spawn_button(
            &mut commands,
            &shapes,
            ButtonAction::Page(dir),
            label,
            Vec2::new(GRID_CENTER_X + dx, -305.0),
            Vec2::new(60.0, 38.0),
            BUTTON_ALT,
        );
        commands.entity(b).insert(scope.clone());
    }

    // The deck panel's backing.
    commands.spawn((
        shapes.rect(Vec2::new(420.0, 700.0), Color::srgba(0.0, 0.0, 0.0, 0.25)),
        Transform::from_xyz(430.0, 0.0, -5.0),
        scope.clone(),
    ));
    let texts = [
        (
            EditorText::Page,
            10.0,
            PAPER,
            Anchor::CENTER,
            Vec2::new(GRID_CENTER_X, -305.0),
        ),
        (
            EditorText::Name,
            14.0,
            GOLD,
            Anchor::CENTER_LEFT,
            Vec2::new(236.0, 325.0),
        ),
        (
            EditorText::Count,
            10.0,
            PAPER,
            Anchor::CENTER_LEFT,
            Vec2::new(236.0, 296.0),
        ),
    ];
    for (kind, size, color, anchor, pos) in texts {
        commands.spawn((
            kind,
            text2d("", size, color, anchor, pos.extend(940.0)),
            scope.clone(),
        ));
    }
    for (kind, size, y) in [
        (EditorText::Problems, 9.0, -200.0),
        (EditorText::Message, 9.0, -240.0),
    ] {
        commands.spawn((
            kind,
            text2d_wrapped("", size, PAPER, 390.0, Vec3::new(430.0, y, 940.0)),
            scope.clone(),
        ));
    }
    let buttons = [
        (
            ButtonAction::Rename,
            "Rename",
            Vec2::new(585.0, 325.0),
            Vec2::new(80.0, 30.0),
            BUTTON_ALT,
        ),
        (
            ButtonAction::Save,
            "Save",
            Vec2::new(310.0, -305.0),
            Vec2::new(110.0, 44.0),
            BUTTON,
        ),
        (
            ButtonAction::Back,
            "Back",
            Vec2::new(430.0, -305.0),
            Vec2::new(110.0, 44.0),
            BUTTON_ALT,
        ),
        (
            ButtonAction::Delete,
            "Delete",
            Vec2::new(550.0, -305.0),
            Vec2::new(110.0, 44.0),
            BUTTON_DISABLED.lighter(0.1),
        ),
    ];
    for (action, label, pos, size, color) in buttons {
        let b = spawn_button(&mut commands, &shapes, action, label, pos, size, color);
        commands.entity(b).insert(scope.clone());
    }
}

/// Respawns the collection grid after a filter or page change.
fn rebuild_grid(
    mut commands: Commands,
    shapes: Res<Shapes>,
    mut editor: ResMut<Editor>,
    parts: Query<Entity, With<GridPart>>,
) {
    if !editor.grid_stale {
        return;
    }
    editor.grid_stale = false;
    for e in &parts {
        commands.entity(e).despawn();
    }
    let scope = DespawnOnExit(BuilderPhase::Edit);
    let cards = editor.visible_cards();
    for (slot, &id) in cards
        .iter()
        .skip(editor.page * GRID_PAGE)
        .take(GRID_PAGE)
        .enumerate()
    {
        let pos = grid_pos(slot);
        // Deal in from just below, face up.
        let start = pos + Vec2::new(0.0, -60.0);
        let card = spawn_card(
            &mut commands,
            &shapes,
            id,
            None,
            start,
            GRID_SCALE * 0.8,
            true,
        );
        commands.entity(card).insert((
            GridCard { id, slot },
            GridPart,
            scope.clone(),
            CardTarget {
                hold: slot as f32 * 0.015,
                ..CardTarget::at(start, true)
            },
        ));
        commands.spawn((
            GridCount(id),
            text2d(
                "",
                8.0,
                PAPER,
                Anchor::CENTER,
                (pos + Vec2::new(0.0, -74.0)).extend(940.0),
            ),
            GridPart,
            scope.clone(),
        ));
    }
}

/// Respawns the deck list rows after the deck changes.
fn rebuild_rows(
    mut commands: Commands,
    shapes: Res<Shapes>,
    mut editor: ResMut<Editor>,
    parts: Query<Entity, With<RowPart>>,
) {
    if !editor.rows_stale {
        return;
    }
    editor.rows_stale = false;
    for e in &parts {
        commands.entity(e).despawn();
    }
    let entries = editor.deck.entries();
    let two_columns = entries.len() > ROWS_PER_COLUMN;
    let width = if two_columns { 192.0 } else { 390.0 };
    for (i, (id, n)) in entries.into_iter().enumerate() {
        let (col, row) = (i / ROWS_PER_COLUMN, i % ROWS_PER_COLUMN);
        let x = if two_columns {
            333.0 + col as f32 * 196.0
        } else {
            430.0
        };
        let def = id.def();
        let color = match def.kind {
            CardKind::Trainer(_) => Color::srgb(0.45, 0.37, 0.22),
            _ => element_colors(def.element()).0,
        };
        let b = spawn_button_text(
            &mut commands,
            &shapes,
            ButtonAction::RemoveCard(id),
            format!("{n}x  {}", def.name),
            Vec2::new(x, 266.0 - row as f32 * 24.0),
            Vec2::new(width, 21.0),
            color,
            8.0,
        );
        commands
            .entity(b)
            .insert((RowPart, DespawnOnExit(BuilderPhase::Edit)));
    }
}

/// Floats the grid cards and zooms the hovered one to readable size.
fn layout_grid(
    time: Res<Time>,
    interaction: Res<CardInteraction>,
    mut cards: Query<(Entity, &GridCard, &mut CardTarget)>,
) {
    let t = time.elapsed_secs();
    let half_design = DESIGN_SIZE / 2.0;
    for (entity, card, mut target) in &mut cards {
        if target.hold > 0.0 {
            continue;
        }
        let hovered = interaction.hovered == Some(entity);
        let mut pos =
            grid_pos(card.slot) + Vec2::new(0.0, (t * 1.2 + card.slot as f32).sin() * 1.5);
        let mut scale = GRID_SCALE;
        if hovered {
            scale = 1.9;
            let half = CARD_SIZE * scale / 2.0;
            pos = pos.clamp(-half_design + half, half_design - half);
        }
        target.interact = Interact::Click;
        target.face_up = true;
        target.pos = pos;
        target.rot = if hovered {
            0.0
        } else {
            (t * 0.8 + card.slot as f32).sin() * 0.015
        };
        target.scale = scale;
        target.z = 100.0 + card.slot as f32 * 2.0 + if hovered { 750.0 } else { 0.0 };
        target.lift = if hovered { 1.0 } else { 0.2 };
    }
}

/// Clicking a grid card adds a copy to the deck.
fn grid_clicks(
    mut commands: Commands,
    mut editor: ResMut<Editor>,
    events: Res<CardEvents>,
    pointer: Res<PointerState>,
    mut cards: Query<(&GridCard, &mut Motion)>,
) {
    for &e in &events.clicked {
        let Ok((card, mut motion)) = cards.get_mut(e) else {
            continue;
        };
        match editor.deck.add(card.id) {
            Ok(()) => {
                motion.juice_up(0.7);
                editor.dirty = true;
                editor.rows_stale = true;
                editor.confirm = None;
                editor.message = None;
            }
            Err(err) => {
                spawn_popup_in(
                    &mut commands,
                    err,
                    pointer.world + Vec2::Y * 30.0,
                    PAPER,
                    9.0,
                    1.6,
                    DespawnOnExit(BuilderPhase::Edit),
                );
            }
        }
    }
}

fn editor_buttons(
    clicks: Res<ButtonClicks>,
    mut editor: ResMut<Editor>,
    mut library: ResMut<DeckLibrary>,
    mut next: ResMut<NextState<BuilderPhase>>,
) {
    for &click in &clicks.0 {
        // Any other click cancels a pending confirmation.
        if editor.confirm.is_some_and(|c| c != click) {
            editor.confirm = None;
            editor.message = None;
        }
        match click {
            ButtonAction::Filter(i) => {
                editor.filter = i;
                editor.page = 0;
                editor.grid_stale = true;
            }
            ButtonAction::Page(dir) => {
                let pages = editor.pages() as i32;
                editor.page = (editor.page as i32 + dir).rem_euclid(pages) as usize;
                editor.grid_stale = true;
            }
            ButtonAction::RemoveCard(id) => {
                if editor.deck.remove(id) {
                    editor.dirty = true;
                    editor.rows_stale = true;
                }
            }
            ButtonAction::Rename => {
                editor.renaming = !editor.renaming;
                if !editor.renaming {
                    finish_rename(&mut editor);
                }
            }
            ButtonAction::Save => {
                finish_rename(&mut editor);
                let deck = editor.deck.clone();
                match editor.saved {
                    Some(i) => library.decks[i] = deck,
                    None => {
                        library.decks.push(deck);
                        editor.saved = Some(library.decks.len() - 1);
                    }
                }
                library.persist();
                match &library.error {
                    Some(err) => editor.say(format!("Save failed: {err}"), DANGER),
                    None => {
                        editor.dirty = false;
                        if editor.deck.is_legal() {
                            editor.say("Saved. Ready to play!", HEAL);
                        } else {
                            editor.say("Saved, but not legal to play yet.", GOLD);
                        }
                    }
                }
            }
            ButtonAction::Back => {
                if editor.dirty && editor.confirm != Some(click) {
                    editor.confirm = Some(click);
                    editor.say("Unsaved changes! Click Back again to discard them.", GOLD);
                } else {
                    next.set(BuilderPhase::Shelf);
                }
            }
            ButtonAction::Delete => match editor.saved {
                None => next.set(BuilderPhase::Shelf),
                Some(i) if editor.confirm == Some(click) => {
                    library.decks.remove(i);
                    library.persist();
                    next.set(BuilderPhase::Shelf);
                }
                Some(_) => {
                    editor.confirm = Some(click);
                    editor.say("Click Delete again to delete this deck for good.", DANGER);
                }
            },
            _ => {}
        }
    }
}

fn finish_rename(editor: &mut Editor) {
    editor.renaming = false;
    editor.deck.name = deck::clean_name(&editor.deck.name);
}

/// Types into the deck name while renaming.
fn type_name(mut keys: MessageReader<KeyboardInput>, mut editor: ResMut<Editor>) {
    for key in keys.read() {
        if !editor.renaming || key.state != ButtonState::Pressed {
            continue;
        }
        match &key.logical_key {
            Key::Enter | Key::Escape => finish_rename(&mut editor),
            Key::Backspace => {
                editor.deck.name.pop();
                editor.dirty = true;
            }
            _ => {
                if let Some(text) = &key.text {
                    for c in text.chars().filter(|c| !c.is_control()) {
                        if editor.deck.name.chars().count() < MAX_NAME_LEN {
                            editor.deck.name.push(c);
                            editor.dirty = true;
                        }
                    }
                }
            }
        }
    }
}

fn set_text(text: &mut Text2d, value: String) {
    if text.0 != value {
        text.0 = value;
    }
}

fn update_editor_visuals(
    time: Res<Time>,
    editor: Res<Editor>,
    mut texts: Query<
        (
            Option<&EditorText>,
            Option<&GridCount>,
            &mut Text2d,
            &mut TextColor,
        ),
        Or<(With<EditorText>, With<GridCount>)>,
    >,
) {
    let set = set_text;
    for (kind, count, mut text, mut color) in &mut texts {
        if let Some(&GridCount(id)) = count {
            let n = editor.deck.count(id);
            let limit = copy_limit(id);
            let value = if limit >= DECK_SIZE {
                format!("{n} in deck")
            } else {
                format!("{n} / {limit} in deck")
            };
            set(&mut text, value);
            color.set_if_neq(TextColor(if n == 0 { PAPER.with_alpha(0.6) } else { GOLD }));
            continue;
        }
        let Some(kind) = kind else {
            continue;
        };
        match kind {
            EditorText::Name => {
                let cursor = if editor.renaming && (time.elapsed_secs() * 2.0).fract() < 0.5 {
                    "_"
                } else {
                    ""
                };
                let star = if editor.dirty { " *" } else { "" };
                set(&mut text, format!("{}{cursor}{star}", editor.deck.name));
            }
            EditorText::Count => {
                let n = editor.deck.cards.len();
                set(
                    &mut text,
                    format!("{n} / {DECK_SIZE} cards   (click a row to remove)"),
                );
                color.set_if_neq(TextColor(if n == DECK_SIZE { HEAL } else { PAPER }));
            }
            EditorText::Problems => {
                let problems = editor.deck.problems();
                let (value, c) = if problems.is_empty() {
                    ("This deck is legal and ready to play.".to_string(), HEAL)
                } else {
                    (problems.join("\n"), GOLD)
                };
                set(&mut text, value);
                color.set_if_neq(TextColor(c));
            }
            EditorText::Message => {
                let (value, c) = editor.message.clone().unwrap_or((String::new(), PAPER));
                set(&mut text, value);
                color.set_if_neq(TextColor(c));
            }
            EditorText::Page => {
                set(
                    &mut text,
                    format!("Page {} of {}", editor.page + 1, editor.pages()),
                );
            }
        }
    }
}

/// Highlights the active filter and flips Rename to Done while typing.
fn update_editor_buttons(
    editor: Res<Editor>,
    mut buttons: Query<(&mut WorldButton, &Children)>,
    mut labels: Query<&mut Text2d, With<ButtonLabel>>,
) {
    for (mut button, children) in &mut buttons {
        match button.action {
            ButtonAction::Filter(i) => {
                let want = if i == editor.filter {
                    BUTTON
                } else {
                    BUTTON_ALT
                };
                if button.color != want {
                    button.color = want;
                }
            }
            ButtonAction::Rename => {
                let label = if editor.renaming { "Done" } else { "Rename" };
                for child in children.iter() {
                    if let Ok(mut text) = labels.get_mut(child) {
                        set_text(&mut text, label.to_string());
                    }
                }
            }
            _ => {}
        }
    }
}
