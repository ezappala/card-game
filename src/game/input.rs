//! Pointer handling for the card table: hover, drag & drop and clicks.
//!
//! Cards are hit-tested against their *animated* position ([`Motion`]),
//! respecting rotation and scale, and the topmost card wins. Input only
//! produces [`CardEvents`]; turning those into game actions is up to the
//! screen that owns the cards (battle, deck picker or deck builder).

use bevy::{prelude::*, window::PrimaryWindow};

use super::{
    GameAssets, TableSet,
    anim::{CardTarget, Interact, Motion},
    buttons::ButtonHover,
    style::CARD_SIZE,
};
use crate::audio::sound_effect;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<PointerState>();
    app.init_resource::<CardInteraction>();
    app.init_resource::<CardEvents>();
    app.add_systems(
        Update,
        update_pointer.in_set(crate::AppSystems::RecordInput),
    );
    app.add_systems(
        Update,
        pick_cards
            .in_set(TableSet::Input)
            .after(super::buttons::hover_buttons),
    );
}

/// Distance the pointer must travel before a press becomes a drag.
const DRAG_THRESHOLD: f32 = 8.0;

#[derive(Resource, Debug, Default)]
pub struct PointerState {
    /// Pointer position in world (design) coordinates.
    pub world: Vec2,
    pub pressed: bool,
    pub just_pressed: bool,
    pub just_released: bool,
}

#[derive(Debug, Clone)]
pub struct Drag {
    pub entity: Entity,
    /// Offset from the pointer to the card center when grabbed.
    pub grab_offset: Vec2,
    pub start: Vec2,
    /// Whether the pointer has moved far enough to count as a drag.
    pub moved: bool,
    pub interact: Interact,
}

#[derive(Resource, Debug, Default)]
pub struct CardInteraction {
    pub hovered: Option<Entity>,
    /// A card being pressed or dragged.
    pub dragging: Option<Drag>,
}

/// Card interactions that happened this frame, consumed by the owning screen.
#[derive(Resource, Debug, Default)]
pub struct CardEvents {
    pub clicked: Vec<Entity>,
    /// A dragged card released at a world position.
    pub dropped: Vec<(Entity, Vec2)>,
}

fn update_pointer(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform)>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut pointer: ResMut<PointerState>,
) {
    let (camera, camera_transform) = *camera;
    // Off-window pointers are parked far away so nothing stays hovered.
    pointer.world = window
        .cursor_position()
        .and_then(|c| camera.viewport_to_world_2d(camera_transform, c).ok())
        .unwrap_or(Vec2::splat(1.0e6));
    pointer.pressed = mouse.pressed(MouseButton::Left);
    pointer.just_pressed = mouse.just_pressed(MouseButton::Left);
    pointer.just_released = mouse.just_released(MouseButton::Left);
}

fn pick_cards(
    mut commands: Commands,
    pointer: Res<PointerState>,
    button_hover: Res<ButtonHover>,
    assets: If<Res<GameAssets>>,
    mut interaction: ResMut<CardInteraction>,
    mut events: ResMut<CardEvents>,
    mut cards: Query<(Entity, &mut Motion, &CardTarget)>,
) {
    events.clicked.clear();
    events.dropped.clear();

    // Forget cards that were despawned or stopped being interactive.
    if let Some(drag) = &interaction.dragging
        && cards
            .get(drag.entity)
            .map_or(true, |(_, _, t)| t.interact == Interact::None)
    {
        interaction.dragging = None;
    }

    // Hover: topmost interactive card under the pointer.
    let hovered = if button_hover.0.is_some() {
        None
    } else {
        cards
            .iter()
            .filter(|(_, m, t)| {
                t.interact != Interact::None && m.contains(pointer.world, CARD_SIZE)
            })
            .max_by(|a, b| a.1.z.total_cmp(&b.1.z))
            .map(|(e, ..)| e)
    };
    if interaction.dragging.is_none() && hovered != interaction.hovered {
        if let Some(e) = hovered {
            if let Ok((_, mut m, _)) = cards.get_mut(e) {
                m.juice_up(0.25);
            }
            commands.spawn_scene(sound_effect(assets.hover.clone()));
        }
        interaction.hovered = hovered;
    }

    if pointer.just_pressed
        && interaction.dragging.is_none()
        && let Some(e) = interaction.hovered
        && let Ok((_, m, t)) = cards.get(e)
    {
        interaction.dragging = Some(Drag {
            entity: e,
            grab_offset: m.pos - pointer.world,
            start: pointer.world,
            moved: false,
            interact: t.interact,
        });
    }

    if let Some(drag) = interaction.dragging.as_mut() {
        if drag.interact == Interact::Drag && pointer.world.distance(drag.start) > DRAG_THRESHOLD {
            drag.moved = true;
        }
        if pointer.just_released || !pointer.pressed {
            let drag = interaction.dragging.take().expect("checked");
            if drag.moved {
                events.dropped.push((drag.entity, pointer.world));
            } else if hovered == Some(drag.entity) {
                events.clicked.push(drag.entity);
            }
            if let Ok((_, mut m, _)) = cards.get_mut(drag.entity) {
                m.juice_up(0.4);
            }
            interaction.hovered = hovered;
        }
    }
}
