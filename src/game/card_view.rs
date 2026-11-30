//! Spawning the visual representation of a card.
//!
//! A card is a root entity carrying [`CardView`], [`Motion`], [`CardTarget`],
//! [`Flip`] and [`Juice`], with three children: a shadow, a face root and a
//! back root. Only one of face/back is visible at a time (see [`Flip`]).
//!
//! Local z offsets inside a card stay within `0.0..1.0` so that cards whose
//! root z differs by at least 1 never interleave.

use bevy::{prelude::*, sprite::Anchor};

use super::{
    anim::{CardShadow, CardTarget, Flip, Juice, Motion, SortedZ},
    shapes::Shapes,
    style::*,
};
use crate::rules::{
    battle::CardUid,
    card::{CardId, CardKind, Stage, TrainerClass, TrainerEffect},
    element::Element,
};

/// Marks a card entity and identifies what it shows.
#[derive(Component, Debug, Clone)]
pub struct CardView {
    /// The physical card in the current battle, if any (deck boxes and collection cards have none).
    pub uid: Option<CardUid>,
}

/// Handles to the parts of a card that change at runtime.
#[derive(Component, Debug, Clone)]
pub struct CardParts {
    pub damage_badge: Entity,
    pub damage_text: Entity,
    pub status_badge: Entity,
    pub status_text: Entity,
}

/// Spawns a card at `pos`, showing its face or back.
pub fn spawn_card(
    commands: &mut Commands,
    shapes: &Shapes,
    id: CardId,
    uid: Option<CardUid>,
    pos: Vec2,
    scale: f32,
    face_up: bool,
) -> Entity {
    let root = commands
        .spawn((
            Name::new(format!("Card {}", id.def().name)),
            CardView { uid },
            Motion::at(pos, scale),
            CardTarget {
                scale,
                ..CardTarget::at(pos, face_up)
            },
            Juice::default(),
            SortedZ::default(),
            Transform::from_translation(pos.extend(0.0)).with_scale(Vec3::splat(scale)),
            Visibility::default(),
        ))
        .id();

    commands.spawn((
        CardShadow,
        shapes.shadow(CARD_SIZE, SHADOW),
        Transform::from_xyz(3.0, -5.0, 0.0),
        ChildOf(root),
    ));

    let face = commands
        .spawn((
            Name::new("Face"),
            Transform::default(),
            if face_up {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
            ChildOf(root),
        ))
        .id();
    let parts = spawn_face(commands, shapes, id, face);

    let back = commands
        .spawn((
            Name::new("Back"),
            Transform::default(),
            if face_up {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
            ChildOf(root),
        ))
        .id();
    spawn_back(commands, shapes, back);

    commands.entity(root).insert((
        Flip {
            showing_face: face_up,
            t: 1.0,
            face,
            back,
        },
        parts,
    ));
    root
}

fn spawn_back(commands: &mut Commands, shapes: &Shapes, back: Entity) {
    commands.spawn((
        shapes.rect(CARD_SIZE, BACK_OUTER),
        Transform::from_xyz(0.0, 0.0, 0.05),
        ChildOf(back),
    ));
    commands.spawn((
        shapes.rect(CARD_SIZE - 14.0, BACK_INNER),
        Transform::from_xyz(0.0, 0.0, 0.10),
        ChildOf(back),
    ));
    for (i, d) in [56.0, 40.0, 24.0].into_iter().enumerate() {
        let color = if i % 2 == 0 { GOLD } else { BACK_OUTER };
        commands.spawn((
            shapes.circle(d, color),
            Transform::from_xyz(0.0, 0.0, 0.15 + i as f32 * 0.02),
            ChildOf(back),
        ));
    }
    for (x, y) in [(-30.0, 48.0), (30.0, 48.0), (-30.0, -48.0), (30.0, -48.0)] {
        commands.spawn((
            shapes.circle(10.0, GOLD.with_alpha(0.6)),
            Transform::from_xyz(x, y, 0.15),
            ChildOf(back),
        ));
    }
}

/// Spawns the face children. Returns the badges that change at runtime.
fn spawn_face(commands: &mut Commands, shapes: &Shapes, id: CardId, face: Entity) -> CardParts {
    let def = id.def();
    let element = def.element();
    let (frame, body, art) = element_colors(element);
    let trainer_tint = Color::srgb(0.95, 0.90, 0.78);
    let body = if def.trainer().is_some() {
        trainer_tint
    } else {
        body
    };

    let mut child =
        |bundle: (Sprite, Transform)| commands.spawn((bundle.0, bundle.1, ChildOf(face))).id();
    child((
        shapes.rect(CARD_SIZE, frame),
        Transform::from_xyz(0.0, 0.0, 0.05),
    ));
    child((
        shapes.rect(CARD_SIZE - 6.0, body),
        Transform::from_xyz(0.0, 0.0, 0.10),
    ));
    child((
        shapes.rect(Vec2::new(86.0, 46.0), art),
        Transform::from_xyz(0.0, 25.0, 0.15),
    ));

    // Name.
    let name_size = if def.name.len() > 12 { 7.5 } else { 9.0 };
    commands.spawn((
        text2d(
            def.name,
            name_size,
            INK,
            Anchor::CENTER_LEFT,
            Vec3::new(-44.0, 57.0, 0.4),
        ),
        ChildOf(face),
    ));

    // Art.
    match &def.kind {
        CardKind::Creature(c) => {
            spawn_critter(commands, shapes, face, id, c.element, c.stage.level())
        }
        CardKind::Energy(e) => {
            commands.spawn((
                shapes.circle(40.0, frame),
                Transform::from_xyz(0.0, 25.0, 0.2),
                ChildOf(face),
            ));
            commands.spawn((
                shapes.circle(34.0, PAPER),
                Transform::from_xyz(0.0, 25.0, 0.21),
                ChildOf(face),
            ));
            commands.spawn((
                text2d(
                    e.glyph().to_string(),
                    20.0,
                    frame,
                    Anchor::CENTER,
                    Vec3::new(0.0, 25.0, 0.3),
                ),
                ChildOf(face),
            ));
        }
        CardKind::Trainer(t) => {
            let glyph = match t.effect {
                TrainerEffect::Heal(_) | TrainerEffect::HealAll(_) => "+",
                TrainerEffect::Cure(_) => "+!",
                TrainerEffect::Draw(_) => "?",
                TrainerEffect::Refresh(_) => "~",
                TrainerEffect::SwitchActive => "<>",
                TrainerEffect::PullOpponent => ">>",
                TrainerEffect::DiscardOpponentEnergy => "X",
                TrainerEffect::RecoverEnergy(_) => "@",
                TrainerEffect::SearchBasic
                | TrainerEffect::SearchEvolution
                | TrainerEffect::SearchEnergy(_) => "#",
                TrainerEffect::DamageBoost(_) => "!",
                TrainerEffect::Revive => "^",
            };
            commands.spawn((
                shapes.rect(Vec2::splat(36.0), INK),
                Transform::from_xyz(0.0, 25.0, 0.2).with_rotation(Quat::from_rotation_z(0.785)),
                ChildOf(face),
            ));
            commands.spawn((
                text2d(glyph, 18.0, GOLD, Anchor::CENTER, Vec3::new(0.0, 25.0, 0.3)),
                ChildOf(face),
            ));
        }
    }

    // Type line and body text.
    let type_line = match &def.kind {
        CardKind::Creature(c) => match c.stage {
            Stage::Basic => format!("Basic {}", c.element),
            Stage::Stage1(from) => format!("Stage 1 - from {}", from.def().name),
            Stage::Stage2(from) => format!("Stage 2 - from {}", from.def().name),
        },
        CardKind::Energy(_) => "Basic Energy".to_string(),
        CardKind::Trainer(t) => match t.class {
            TrainerClass::Item => "Item".to_string(),
            TrainerClass::Supporter => "Supporter (1 per turn)".to_string(),
        },
    };
    commands.spawn((
        text2d(
            type_line,
            6.0,
            INK_SOFT,
            Anchor::CENTER,
            Vec3::new(0.0, -3.0, 0.4),
        ),
        ChildOf(face),
    ));

    match &def.kind {
        CardKind::Creature(c) => {
            commands.spawn((
                text2d(
                    format!("{}", c.hp),
                    10.0,
                    DANGER.darker(0.15),
                    Anchor::CENTER_RIGHT,
                    Vec3::new(45.0, 57.0, 0.4),
                ),
                ChildOf(face),
            ));
            for (i, attack) in c.attacks.iter().enumerate() {
                let y = -15.0 - i as f32 * 21.0;
                commands.spawn((
                    text2d(
                        attack.name,
                        8.0,
                        INK,
                        Anchor::CENTER_LEFT,
                        Vec3::new(-43.0, y, 0.4),
                    ),
                    ChildOf(face),
                ));
                if attack.damage > 0 {
                    commands.spawn((
                        text2d(
                            attack.damage.to_string(),
                            10.0,
                            INK,
                            Anchor::CENTER_RIGHT,
                            Vec3::new(45.0, y, 0.4),
                        ),
                        ChildOf(face),
                    ));
                }
                for (j, pip) in attack.cost.iter().enumerate() {
                    spawn_pip(
                        commands,
                        shapes,
                        face,
                        *pip,
                        Vec3::new(-39.0 + j as f32 * 9.0, y - 9.0, 0.3),
                    );
                }
                if let Some(text) = attack.effect.short() {
                    let x = -39.0 + attack.cost.len() as f32 * 9.0;
                    commands.spawn((
                        text2d(
                            text,
                            6.0,
                            INK_SOFT,
                            Anchor::CENTER_LEFT,
                            Vec3::new(x, y - 9.0, 0.4),
                        ),
                        ChildOf(face),
                    ));
                }
            }
            let fmt = |e: Option<Element>| e.map_or("-".to_string(), |e| e.glyph().to_string());
            commands.spawn((
                text2d(
                    format!(
                        "weak {}  res {}  retreat {}",
                        fmt(c.weakness),
                        fmt(c.resistance),
                        c.retreat
                    ),
                    5.5,
                    INK_SOFT,
                    Anchor::CENTER,
                    Vec3::new(0.0, -61.0, 0.4),
                ),
                ChildOf(face),
            ));
        }
        CardKind::Energy(e) => {
            commands.spawn((
                text2d_wrapped(
                    format!("Provides {e} energy.\nAttach one energy per turn."),
                    7.0,
                    INK,
                    84.0,
                    Vec3::new(0.0, -14.0, 0.4),
                ),
                ChildOf(face),
            ));
        }
        CardKind::Trainer(t) => {
            commands.spawn((
                text2d_wrapped(t.text, 7.0, INK, 84.0, Vec3::new(0.0, -14.0, 0.4)),
                ChildOf(face),
            ));
        }
    }

    // Damage badge (hidden until damaged).
    let damage_badge = commands
        .spawn((
            shapes.circle(24.0, DANGER),
            Transform::from_xyz(36.0, 40.0, 0.5),
            Visibility::Hidden,
            ChildOf(face),
        ))
        .id();
    let damage_text = commands
        .spawn((
            text2d("", 9.0, PAPER, Anchor::CENTER, Vec3::new(0.0, 0.0, 0.05)),
            ChildOf(damage_badge),
        ))
        .id();
    // Status badge (hidden unless poisoned or stunned).
    let status_badge = commands
        .spawn((
            shapes.rect(Vec2::new(44.0, 16.0), STATUS),
            Transform::from_xyz(-24.0, 40.0, 0.5),
            Visibility::Hidden,
            ChildOf(face),
        ))
        .id();
    let status_text = commands
        .spawn((
            text2d("", 6.5, PAPER, Anchor::CENTER, Vec3::new(0.0, 0.0, 0.05)),
            ChildOf(status_badge),
        ))
        .id();
    CardParts {
        damage_badge,
        damage_text,
        status_badge,
        status_text,
    }
}

fn spawn_pip(
    commands: &mut Commands,
    shapes: &Shapes,
    parent: Entity,
    element: Element,
    pos: Vec3,
) {
    let (frame, _, art) = element_colors(element);
    commands.spawn((
        shapes.circle(8.5, frame),
        Transform::from_translation(pos),
        ChildOf(parent),
    ));
    commands.spawn((
        shapes.circle(6.5, art),
        Transform::from_translation(pos + Vec3::Z * 0.01),
        ChildOf(parent),
    ));
}

/// Simple procedural creature portrait built from circles: a body, ears or
/// horns, and eyes that differ per design.
fn spawn_critter(
    commands: &mut Commands,
    shapes: &Shapes,
    parent: Entity,
    id: CardId,
    element: Element,
    level: u32,
) {
    let evolved = level > 0;
    let (frame, body_light, _) = element_colors(element);
    let seed = id as u32;
    let center = Vec2::new(0.0, 22.0);
    let body = 30.0 + level as f32 * 5.0;
    let ear = 11.0 + level as f32 * 3.0;
    let ear_spread = body * 0.42 + (seed % 3) as f32 * 2.0;
    let ear_y = body * 0.38;
    let z = 0.2;

    let mut circle = |d: f32, color: Color, p: Vec2, dz: f32| {
        commands.spawn((
            shapes.circle(d, color),
            Transform::from_translation((center + p).extend(z + dz)),
            ChildOf(parent),
        ));
    };
    circle(ear, frame, Vec2::new(-ear_spread, ear_y), 0.0);
    circle(ear, frame, Vec2::new(ear_spread, ear_y), 0.0);
    if level == 1 {
        circle(10.0, GOLD, Vec2::new(0.0, body * 0.52), 0.0);
    } else if level >= 2 {
        // A three-point crown for stage 2s.
        for x in [-9.0, 0.0, 9.0] {
            let y = if x == 0.0 { 0.6 } else { 0.5 };
            circle(9.0, GOLD, Vec2::new(x, body * y), 0.0);
        }
    }
    circle(body + 3.0, frame, Vec2::ZERO, 0.01);
    circle(body, body_light, Vec2::ZERO, 0.02);
    // Belly.
    circle(
        body * 0.45,
        PAPER.with_alpha(0.7),
        Vec2::new(0.0, -body * 0.2),
        0.03,
    );
    // Eyes.
    let eye_gap = 6.0 + (seed % 4) as f32;
    let eye = if evolved {
        8.0
    } else {
        9.0 + (seed % 2) as f32 * 2.0
    };
    for side in [-1.0, 1.0] {
        let p = Vec2::new(side * eye_gap, body * 0.12);
        circle(eye, PAPER, p, 0.04);
        circle(eye * 0.5, INK, p + Vec2::new(side * 0.8, -0.6), 0.05);
    }
}
