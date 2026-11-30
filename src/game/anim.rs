//! Balatro-style card motion.
//!
//! Nothing in the game ever sets a card's [`Transform`] directly. Instead,
//! layout code writes a [`CardTarget`] every frame and [`Motion`] chases it
//! with damped springs. That single rule gives us, for free:
//!
//! - cards that fly between zones whenever the rules move them,
//! - overshoot and settle ("bounce") when they arrive,
//! - a lean into the direction of travel (rotation driven by velocity),
//! - squash-free scale pops when juiced (scale spring impulse),
//! - wobble when juiced (rotation spring impulse).
//!
//! On top of that, [`Flip`] animates face-up/face-down changes by squashing
//! the card horizontally and swapping faces at the midpoint, and [`Juice`]
//! adds decaying screen-space shake.

use std::f32::consts::PI;

use bevy::prelude::*;
use rand::Rng;

use super::TableSet;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            animate_motion,
            refresh_depth_sorting,
            animate_flip,
            animate_shadow,
            animate_popups,
        )
            .chain()
            .in_set(TableSet::Animate),
    );
}

/// What the player can do with a card right now (decided by layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Interact {
    #[default]
    None,
    /// Hover to zoom in.
    Inspect,
    /// Hover to zoom, press to drag (or click for its default action).
    Drag,
    /// Hover to zoom, click to activate (pick a deck, add a card).
    Click,
}

/// Where a card wants to be. Written by layout systems every frame.
#[derive(Component, Debug, Clone)]
pub struct CardTarget {
    pub pos: Vec2,
    pub rot: f32,
    pub scale: f32,
    pub z: f32,
    pub face_up: bool,
    /// Multiplier on spring stiffness (dragged cards follow more tightly).
    pub stiffness: f32,
    /// 0 = resting on the table, 1 = held up high (bigger, softer shadow).
    pub lift: f32,
    /// Whether to draw a drop shadow (off for cards buried in a pile).
    pub shadow: bool,
    pub interact: Interact,
    /// Remaining delay before a newly assigned target takes effect, used to
    /// stagger cards dealt or discarded together.
    pub hold: f32,
    /// The zone key the target was last computed for (see layout).
    pub zone: u32,
}

impl CardTarget {
    pub fn at(pos: Vec2, face_up: bool) -> Self {
        Self {
            pos,
            rot: 0.0,
            scale: 1.0,
            z: 0.0,
            face_up,
            stiffness: 1.0,
            lift: 0.0,
            shadow: true,
            interact: Interact::None,
            hold: 0.0,
            zone: u32::MAX,
        }
    }
}

/// The card's current animated state.
#[derive(Component, Debug, Clone)]
pub struct Motion {
    pub pos: Vec2,
    pub vel: Vec2,
    pub rot: f32,
    pub rot_vel: f32,
    pub scale: f32,
    pub scale_vel: f32,
    pub z: f32,
    pub lift: f32,
}

impl Motion {
    pub fn at(pos: Vec2, scale: f32) -> Self {
        Self {
            pos,
            vel: Vec2::ZERO,
            rot: 0.0,
            rot_vel: 0.0,
            scale,
            scale_vel: 0.0,
            z: 0.0,
            lift: 0.0,
        }
    }

    /// The signature Balatro "juice up": a scale pop plus a rotational wobble.
    pub fn juice_up(&mut self, amount: f32) {
        let mut rng = rand::rng();
        self.scale_vel += 9.0 * amount;
        let sign = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
        self.rot_vel += sign * 7.0 * amount;
    }

    /// Kick the card toward `dir` (used for attack lunges).
    pub fn impulse(&mut self, dir: Vec2) {
        self.vel += dir;
    }

    /// Whether a world point lies on this card (respecting rotation and scale).
    pub fn contains(&self, point: Vec2, size: Vec2) -> bool {
        let local = Vec2::from_angle(-self.rot).rotate(point - self.pos) / self.scale.max(0.01);
        local.x.abs() <= size.x / 2.0 && local.y.abs() <= size.y / 2.0
    }
}

/// Workaround for Bevy 0.20 sprite depth sorting.
///
/// Sprites are rendered as retained `Mesh2d`s whose transparent-phase sort
/// key is captured when they are (re)specialized, *not* when their transform
/// changes. A card whose z changes (moving between zones, hover, drag) would
/// keep drawing at its old depth, e.g. its body covering its own text, which
/// is sorted fresh every frame. Marking `Mesh2d` as changed forces a requeue
/// with the current depth. Only done for cards whose z actually changed.
fn refresh_depth_sorting(
    mut cards: Query<(Entity, &Motion, &mut SortedZ)>,
    children: Query<&Children>,
    mut meshes: Query<&mut Mesh2d>,
) {
    for (entity, motion, mut sorted) in &mut cards {
        if sorted.0 == motion.z {
            continue;
        }
        sorted.0 = motion.z;
        for e in children.iter_descendants(entity) {
            if let Ok(mut mesh) = meshes.get_mut(e) {
                mesh.set_changed();
            }
        }
    }
}

/// The z a card's sprites were last depth-sorted at (see
/// [`refresh_depth_sorting`]).
#[derive(Component, Debug, Clone, Default)]
pub struct SortedZ(pub f32);

/// Face-flip animation state.
#[derive(Component, Debug, Clone)]
pub struct Flip {
    /// Which side is currently rendered.
    pub showing_face: bool,
    /// Progress of the current flip in `0..=1`; `1` means idle.
    pub t: f32,
    pub face: Entity,
    pub back: Entity,
}

/// Decaying positional shake (on damage).
#[derive(Component, Debug, Clone, Default)]
pub struct Juice {
    pub shake: f32,
}

/// The drop-shadow child of a card, offset more the higher the card is lifted.
#[derive(Component, Debug, Clone)]
pub struct CardShadow;

const FLIP_SECS: f32 = 0.28;
/// Base positional stiffness. Damping is derived to be slightly underdamped
/// so cards overshoot a touch and settle.
const POS_STIFFNESS: f32 = 170.0;
const POS_DAMPING_RATIO: f32 = 0.72;
const ROT_STIFFNESS: f32 = 240.0;
const ROT_DAMPING_RATIO: f32 = 0.45;
const SCALE_STIFFNESS: f32 = 330.0;
const SCALE_DAMPING_RATIO: f32 = 0.5;
/// Radians of lean per unit of horizontal speed.
const TILT_PER_SPEED: f32 = 0.0007;
const MAX_TILT: f32 = 0.5;
const SUBSTEPS: u32 = 2;

fn damping(stiffness: f32, ratio: f32) -> f32 {
    2.0 * stiffness.sqrt() * ratio
}

fn animate_motion(
    time: Res<Time>,
    mut cards: Query<(
        &mut Motion,
        &mut CardTarget,
        &mut Transform,
        Option<&mut Juice>,
        Option<&Flip>,
    )>,
) {
    let dt = time.delta_secs().min(1.0 / 30.0) / SUBSTEPS as f32;
    let mut rng = rand::rng();
    for (mut m, mut target, mut transform, juice, flip) in &mut cards {
        target.hold = (target.hold - time.delta_secs()).max(0.0);
        for _ in 0..SUBSTEPS {
            let k = POS_STIFFNESS * target.stiffness;
            let acc = (target.pos - m.pos) * k - m.vel * damping(k, POS_DAMPING_RATIO);
            m.vel += acc * dt;
            let vel = m.vel;
            m.pos += vel * dt;

            let tilt = (-m.vel.x * TILT_PER_SPEED).clamp(-MAX_TILT, MAX_TILT);
            let rot_goal = target.rot + tilt;
            let racc = (rot_goal - m.rot) * ROT_STIFFNESS
                - m.rot_vel * damping(ROT_STIFFNESS, ROT_DAMPING_RATIO);
            m.rot_vel += racc * dt;
            let rot_vel = m.rot_vel;
            m.rot += rot_vel * dt;

            let sacc = (target.scale - m.scale) * SCALE_STIFFNESS
                - m.scale_vel * damping(SCALE_STIFFNESS, SCALE_DAMPING_RATIO);
            m.scale_vel += sacc * dt;
            let scale_vel = m.scale_vel;
            m.scale += scale_vel * dt;
        }
        m.z = target.z;
        m.lift += (target.lift - m.lift) * (1.0 - (-12.0 * time.delta_secs()).exp());

        let mut offset = Vec2::ZERO;
        if let Some(mut juice) = juice {
            if juice.shake > 0.01 {
                offset = Vec2::new(rng.random_range(-1.0..1.0), rng.random_range(-1.0..1.0))
                    * juice.shake;
            }
            juice.shake *= (-9.0 * time.delta_secs()).exp();
        }

        let squash = flip.map_or(1.0, |f| (PI * f.t).cos().abs().max(0.02));
        transform.translation = (m.pos + offset).extend(m.z);
        transform.rotation = Quat::from_rotation_z(m.rot);
        transform.scale = Vec3::new(m.scale * squash, m.scale, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_testing_respects_rotation_and_scale() {
        let size = Vec2::new(100.0, 140.0);
        let mut m = Motion::at(Vec2::new(200.0, 50.0), 1.0);
        assert!(m.contains(Vec2::new(200.0, 50.0), size));
        assert!(m.contains(Vec2::new(245.0, 115.0), size));
        assert!(!m.contains(Vec2::new(255.0, 50.0), size));
        // Rotated a quarter turn, the card is wide instead of tall.
        m.rot = std::f32::consts::FRAC_PI_2;
        assert!(m.contains(Vec2::new(265.0, 50.0), size));
        assert!(!m.contains(Vec2::new(200.0, 115.0), size));
        // Scaled down by half.
        m.rot = 0.0;
        m.scale = 0.5;
        assert!(!m.contains(Vec2::new(245.0, 50.0), size));
        assert!(m.contains(Vec2::new(220.0, 80.0), size));
    }
}

fn animate_flip(
    time: Res<Time>,
    mut cards: Query<(&mut Flip, &CardTarget)>,
    mut vis: Query<&mut Visibility>,
) {
    for (mut flip, target) in &mut cards {
        if flip.t >= 1.0 {
            if flip.showing_face != target.face_up {
                flip.t = 0.0;
            } else {
                continue;
            }
        }
        let before = flip.t;
        flip.t = (flip.t + time.delta_secs() / FLIP_SECS).min(1.0);
        if before < 0.5 && flip.t >= 0.5 {
            flip.showing_face = !flip.showing_face;
            let (show, hide) = if flip.showing_face {
                (flip.face, flip.back)
            } else {
                (flip.back, flip.face)
            };
            if let Ok(mut v) = vis.get_mut(show) {
                *v = Visibility::Inherited;
            }
            if let Ok(mut v) = vis.get_mut(hide) {
                *v = Visibility::Hidden;
            }
        }
    }
}

/// Moves each card's shadow further away (down-right, like a light source at
/// the top-left) as the card is lifted.
fn animate_shadow(
    cards: Query<(&Motion, &CardTarget, &Children)>,
    mut shadows: Query<(&mut Transform, &mut Visibility), With<CardShadow>>,
) {
    for (motion, target, children) in &cards {
        for child in children.iter() {
            if let Ok((mut t, mut vis)) = shadows.get_mut(child) {
                let offset = Vec2::new(3.0, -5.0) + Vec2::new(6.0, -11.0) * motion.lift;
                // Shadow is a child, so undo the card's rotation for a
                // consistent light direction.
                let local = Vec2::from_angle(-motion.rot).rotate(offset);
                t.translation = local.extend(t.translation.z);
                // Lifted cards cast a bigger, softer shadow.
                t.scale = Vec3::splat(1.0 + 0.06 * motion.lift);
                vis.set_if_neq(if target.shadow {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
    }
}

/// Floating text (damage numbers, toasts) that rises, pops and fades.
#[derive(Component, Debug, Clone)]
pub struct Popup {
    pub age: f32,
    pub lifetime: f32,
    pub velocity: Vec2,
    pub color: Color,
}

fn animate_popups(
    time: Res<Time>,
    mut commands: Commands,
    mut popups: Query<(Entity, &mut Popup, &mut Transform, &mut TextColor)>,
) {
    for (entity, mut popup, mut t, mut color) in &mut popups {
        popup.age += time.delta_secs();
        let k = popup.age / popup.lifetime;
        if k >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        t.translation += (popup.velocity * time.delta_secs() * (1.0 - k)).extend(0.0);
        // Overshooting pop-in, then hold.
        let pop = if k < 0.15 {
            let x = k / 0.15;
            1.0 + (1.0 - x) * 0.8 * (x * PI).sin() + (x - 1.0) * 0.6
        } else {
            1.0
        };
        t.scale = Vec3::splat(0.5 * pop.max(0.2));
        let alpha = if k > 0.7 { 1.0 - (k - 0.7) / 0.3 } else { 1.0 };
        color.0 = popup.color.with_alpha(alpha);
    }
}
