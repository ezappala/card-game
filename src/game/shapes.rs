//! Procedurally generated textures, so the prototype needs no art assets.
//!
//! - A white rounded rectangle, drawn 9-sliced so one texture serves every
//!   rectangle size (cards, buttons, panels) with crisp corners.
//! - A white anti-aliased circle (cost pips, resolve pips, critter art).
//! - A soft blurred rounded rectangle used for drop shadows.
//! - A soft radial glow (the table backdrop's pools of light).

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    sprite::{BorderRect, SliceScaleMode, TextureSlicer},
};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Shapes>();
}

/// Size of the rounded-rect texture and its corner radius, in pixels.
const RECT_SIZE: u32 = 64;
const RECT_RADIUS: f32 = 12.0;
const SHADOW_SIZE: u32 = 96;
const SHADOW_BLUR: f32 = 16.0;
const CIRCLE_SIZE: u32 = 64;
const GLOW_SIZE: u32 = 128;

#[derive(Resource, Clone)]
pub struct Shapes {
    pub rounded: Handle<Image>,
    pub circle: Handle<Image>,
    pub shadow: Handle<Image>,
    pub glow: Handle<Image>,
}

impl FromWorld for Shapes {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        let rounded = images.add(sdf_image(RECT_SIZE, |p, half| {
            coverage(rounded_rect_sdf(p, half, RECT_RADIUS))
        }));
        let circle = images.add(sdf_image(CIRCLE_SIZE, |p, half| {
            coverage(p.length() - half.x + 1.0)
        }));
        let shadow = images.add(sdf_image(SHADOW_SIZE, |p, half| {
            let d = rounded_rect_sdf(p, half - SHADOW_BLUR, RECT_RADIUS);
            // Smooth falloff over the blur radius.
            let t = (1.0 - (d + SHADOW_BLUR * 0.25) / SHADOW_BLUR).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }));
        let glow = images.add(sdf_image(GLOW_SIZE, |p, half| {
            // Smooth falloff from full at the center to nothing at the rim.
            let t = (1.0 - p.length() / half.x).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }));
        Self {
            rounded,
            circle,
            shadow,
            glow,
        }
    }
}

impl Shapes {
    /// A sprite of the given size and color with rounded corners.
    pub fn rect(&self, size: Vec2, color: Color) -> Sprite {
        Sprite {
            image: self.rounded.clone(),
            color,
            custom_size: Some(size),
            image_mode: SpriteImageMode::Sliced(TextureSlicer {
                border: BorderRect::all(RECT_RADIUS + 2.0),
                center_scale_mode: SliceScaleMode::Stretch,
                sides_scale_mode: SliceScaleMode::Stretch,
                max_corner_scale: 1.0,
            }),
            ..default()
        }
    }

    /// A soft shadow sprite roughly matching a [`Self::rect`] of `size`.
    pub fn shadow(&self, size: Vec2, color: Color) -> Sprite {
        Sprite {
            image: self.shadow.clone(),
            color,
            custom_size: Some(size + SHADOW_BLUR * 2.0),
            image_mode: SpriteImageMode::Sliced(TextureSlicer {
                border: BorderRect::all(SHADOW_BLUR * 2.0),
                center_scale_mode: SliceScaleMode::Stretch,
                sides_scale_mode: SliceScaleMode::Stretch,
                max_corner_scale: 1.0,
            }),
            ..default()
        }
    }

    /// A soft radial glow, opaque at the center and fading to the rim.
    pub fn glow(&self, diameter: f32, color: Color) -> Sprite {
        Sprite {
            image: self.glow.clone(),
            color,
            custom_size: Some(Vec2::splat(diameter)),
            ..default()
        }
    }

    pub fn circle(&self, diameter: f32, color: Color) -> Sprite {
        Sprite {
            image: self.circle.clone(),
            color,
            custom_size: Some(Vec2::splat(diameter)),
            ..default()
        }
    }
}

fn coverage(signed_distance: f32) -> f32 {
    (0.5 - signed_distance).clamp(0.0, 1.0)
}

fn rounded_rect_sdf(p: Vec2, half: Vec2, radius: f32) -> f32 {
    let q = p.abs() - half + radius;
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - radius
}

/// Builds a white square RGBA image whose alpha is `alpha(p, half_extent)`,
/// with `p` measured from the center in pixels.
fn sdf_image(size: u32, alpha: impl Fn(Vec2, Vec2) -> f32) -> Image {
    let half = Vec2::splat(size as f32 / 2.0);
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - half;
            let a = (alpha(p, half).clamp(0.0, 1.0) * 255.0) as u8;
            data.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}
