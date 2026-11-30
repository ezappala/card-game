//! Chunky in-world buttons (End Turn, attacks, menus, the deck builder).
//!
//! They live in world space with the cards, so they scale with the table and
//! share the same pointer handling. Hovering pops them up; pressing squishes.

use bevy::{prelude::*, sprite::Anchor};

use super::{
    GameAssets, TableSet,
    input::PointerState,
    shapes::Shapes,
    style::{BUTTON_DISABLED, PAPER, SHADOW, text2d},
};
use crate::{audio::sound_effect, rules::card::CardId};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<ButtonHover>();
    app.init_resource::<ButtonClicks>();
    app.add_systems(
        Update,
        (hover_buttons, animate_buttons)
            .chain()
            .in_set(TableSet::Input),
    );
}

/// What a button does when clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonAction {
    EndTurn,
    Attack(usize),
    /// Move on from the between-battle screen.
    Continue,
    /// Replay the battle just lost.
    Retry,
    ToTitle,
    /// Flip a deck shelf page by this many pages.
    ShelfPage(i32),
    /// Deck builder: show only cards matching this filter index.
    Filter(usize),
    /// Deck builder: flip the collection by this many pages.
    Page(i32),
    /// Deck builder: take one copy of this card out of the deck.
    RemoveCard(CardId),
    Rename,
    Save,
    Delete,
    /// Deck builder: back to the deck shelf.
    Back,
}

#[derive(Component, Debug, Clone)]
pub struct WorldButton {
    pub action: ButtonAction,
    pub size: Vec2,
    pub enabled: bool,
    pub color: Color,
    body: Entity,
    /// Animated scale.
    scale: f32,
    scale_vel: f32,
}

/// The label child of a [`WorldButton`].
#[derive(Component, Debug, Clone)]
pub struct ButtonLabel;

/// The button under the pointer, if any. Cards ignore the pointer while set.
#[derive(Resource, Debug, Default)]
pub struct ButtonHover(pub Option<Entity>, Option<Entity>);

/// Buttons clicked this frame.
#[derive(Resource, Debug, Default)]
pub struct ButtonClicks(pub Vec<ButtonAction>);

pub fn spawn_button(
    commands: &mut Commands,
    shapes: &Shapes,
    action: ButtonAction,
    label: impl Into<String>,
    pos: Vec2,
    size: Vec2,
    color: Color,
) -> Entity {
    spawn_button_text(commands, shapes, action, label, pos, size, color, 11.0)
}

/// Like [`spawn_button`] with a custom label size.
pub fn spawn_button_text(
    commands: &mut Commands,
    shapes: &Shapes,
    action: ButtonAction,
    label: impl Into<String>,
    pos: Vec2,
    size: Vec2,
    color: Color,
    text_size: f32,
) -> Entity {
    let root = commands
        .spawn((
            Name::new("Button"),
            Transform::from_translation(pos.extend(950.0)),
            Visibility::default(),
        ))
        .id();
    commands.spawn((
        shapes.shadow(size, SHADOW),
        Transform::from_xyz(3.0, -5.0, 0.0),
        ChildOf(root),
    ));
    let body = commands
        .spawn((
            shapes.rect(size, color),
            Transform::from_xyz(0.0, 0.0, 0.1),
            ChildOf(root),
        ))
        .id();
    commands.spawn((
        ButtonLabel,
        text2d(
            label,
            text_size,
            PAPER,
            Anchor::CENTER,
            Vec3::new(0.0, 0.0, 0.2),
        ),
        ChildOf(root),
    ));
    commands.entity(root).insert(WorldButton {
        action,
        size,
        enabled: true,
        color,
        body,
        scale: 1.0,
        scale_vel: 0.0,
    });
    root
}

pub(super) fn hover_buttons(
    mut commands: Commands,
    pointer: Res<PointerState>,
    assets: If<Res<GameAssets>>,
    mut hover: ResMut<ButtonHover>,
    mut clicks: ResMut<ButtonClicks>,
    mut buttons: Query<(
        Entity,
        &mut WorldButton,
        &GlobalTransform,
        &InheritedVisibility,
    )>,
) {
    clicks.0.clear();
    let hovered = buttons
        .iter()
        .find(|(_, b, t, vis)| {
            vis.get()
                && Rect::from_center_size(t.translation().truncate(), b.size)
                    .contains(pointer.world)
        })
        .map(|(e, ..)| e);
    if hovered != hover.0 {
        if let Some(e) = hovered
            && let Ok((_, mut b, ..)) = buttons.get_mut(e)
            && b.enabled
        {
            b.scale_vel += 4.0;
            commands.spawn_scene(sound_effect(assets.hover.clone()));
        }
        hover.0 = hovered;
    }
    if pointer.just_pressed {
        hover.1 = hover.0;
    }
    if pointer.just_released
        && let Some(e) = hover.0
        && hover.1.take() == Some(e)
        && let Ok((_, mut b, ..)) = buttons.get_mut(e)
        && b.enabled
    {
        b.scale_vel -= 6.0;
        clicks.0.push(b.action);
        commands.spawn_scene(sound_effect(assets.click.clone()));
    }
}

fn animate_buttons(
    time: Res<Time>,
    pointer: Res<PointerState>,
    hover: Res<ButtonHover>,
    mut buttons: Query<(Entity, &mut WorldButton, &mut Transform)>,
    mut sprites: Query<&mut Sprite>,
) {
    let dt = time.delta_secs().min(1.0 / 30.0);
    for (entity, mut b, mut transform) in &mut buttons {
        let hovered = hover.0 == Some(entity) && b.enabled;
        let goal = match (hovered, pointer.pressed) {
            (true, true) => 0.94,
            (true, false) => 1.08,
            _ => 1.0,
        };
        let k = 400.0;
        let acc = (goal - b.scale) * k - b.scale_vel * 2.0 * k.sqrt() * 0.45;
        b.scale_vel += acc * dt;
        let v = b.scale_vel;
        b.scale += v * dt;
        transform.scale = Vec3::splat(b.scale);
        // Gentle idle bob on the focused button, Balatro-style.
        transform.rotation = Quat::from_rotation_z(if hovered {
            (time.elapsed_secs() * 3.0).sin() * 0.02
        } else {
            0.0
        });
        if let Ok(mut sprite) = sprites.get_mut(b.body) {
            sprite.color = if !b.enabled {
                BUTTON_DISABLED
            } else if hovered {
                b.color.lighter(0.06)
            } else {
                b.color
            };
        }
    }
}
