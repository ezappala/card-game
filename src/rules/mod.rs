//! Pure game rules, independent of Bevy.
//!
//! Everything in here is plain Rust data and functions so it can be unit
//! tested and reasoned about without an ECS. The Bevy layer in
//! `crate::game` owns a [`battle::BattleState`] and drives it.

pub mod ai;
pub mod battle;
pub mod card;
pub mod deck;
pub mod element;
pub mod run;
