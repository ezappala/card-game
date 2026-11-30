//! Colors, sizes and text helpers shared by the card table.

use bevy::{
    prelude::*,
    sprite::Anchor,
    text::{FontSize, TextBounds},
};

use crate::rules::element::Element;

/// Card size in world units at scale 1.
pub const CARD_SIZE: Vec2 = Vec2::new(100.0, 140.0);

/// The table is designed for this resolution; the camera scales it to fit.
pub const DESIGN_SIZE: Vec2 = Vec2::new(1280.0, 720.0);

/// Table colors on the player's turn: bright and saturated, dark enough that
/// the pale card bodies and HUD text still stand out.
pub const TABLE_PLAYER: Color = Color::srgb(0.04, 0.42, 0.48);
pub const GLOW_PLAYER: Color = Color::srgb(0.45, 1.00, 0.85);
/// Table colors on the AI's turn: dull and desaturated.
pub const TABLE_AI: Color = Color::srgb(0.15, 0.16, 0.19);
pub const GLOW_AI: Color = Color::srgb(0.45, 0.48, 0.55);
pub const INK: Color = Color::srgb(0.10, 0.09, 0.12);
pub const INK_SOFT: Color = Color::srgb(0.28, 0.26, 0.30);
pub const PAPER: Color = Color::srgb(0.96, 0.94, 0.88);
pub const GOLD: Color = Color::srgb(0.98, 0.78, 0.24);
pub const DANGER: Color = Color::srgb(0.93, 0.27, 0.25);
pub const HEAL: Color = Color::srgb(0.40, 0.85, 0.45);
/// Special-condition badges (poison, stun).
pub const STATUS: Color = Color::srgb(0.52, 0.25, 0.68);
pub const SHADOW: Color = Color::srgba(0.0, 0.0, 0.0, 0.45);
pub const BACK_OUTER: Color = Color::srgb(0.16, 0.13, 0.30);
pub const BACK_INNER: Color = Color::srgb(0.36, 0.25, 0.58);
pub const BUTTON: Color = Color::srgb(0.85, 0.33, 0.25);
pub const BUTTON_ALT: Color = Color::srgb(0.24, 0.48, 0.80);
pub const BUTTON_DISABLED: Color = Color::srgb(0.30, 0.32, 0.34);

/// The (frame, body, art) colors for an element.
pub fn element_colors(element: Element) -> (Color, Color, Color) {
    match element {
        Element::Fire => (
            Color::srgb(0.62, 0.17, 0.10),
            Color::srgb(0.99, 0.80, 0.66),
            Color::srgb(0.95, 0.45, 0.25),
        ),
        Element::Water => (
            Color::srgb(0.11, 0.27, 0.55),
            Color::srgb(0.74, 0.86, 0.98),
            Color::srgb(0.30, 0.56, 0.90),
        ),
        Element::Grass => (
            Color::srgb(0.14, 0.40, 0.17),
            Color::srgb(0.80, 0.93, 0.70),
            Color::srgb(0.38, 0.72, 0.33),
        ),
        Element::Lightning => (
            Color::srgb(0.58, 0.45, 0.05),
            Color::srgb(0.99, 0.95, 0.66),
            Color::srgb(0.97, 0.82, 0.20),
        ),
        Element::Earth => (
            Color::srgb(0.38, 0.24, 0.13),
            Color::srgb(0.90, 0.80, 0.68),
            Color::srgb(0.68, 0.48, 0.30),
        ),
        Element::Neutral => (
            Color::srgb(0.30, 0.30, 0.33),
            Color::srgb(0.92, 0.91, 0.88),
            Color::srgb(0.66, 0.65, 0.66),
        ),
    }
}

/// Text in world space. Glyphs are rasterized at twice the requested size and
/// the entity is scaled by one half, so text stays crisp when a card is
/// zoomed in for inspection.
pub fn text2d(
    text: impl Into<String>,
    size: f32,
    color: Color,
    anchor: Anchor,
    pos: Vec3,
) -> impl Bundle {
    (
        Text2d::new(text),
        TextFont {
            font_size: FontSize::Px(size * 2.0),
            ..default()
        },
        TextColor(color),
        anchor,
        Transform::from_translation(pos).with_scale(Vec3::splat(0.5)),
    )
}

/// Like [`text2d`] but wrapped to `width` world units and center-justified.
pub fn text2d_wrapped(
    text: impl Into<String>,
    size: f32,
    color: Color,
    width: f32,
    pos: Vec3,
) -> impl Bundle {
    (
        text2d(text, size, color, Anchor::TOP_CENTER, pos),
        TextLayout::justify(Justify::Center),
        // Bounds are in the entity's local (pre-scale) space.
        TextBounds::new_horizontal(width * 2.0),
    )
}
