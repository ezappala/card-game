//! # Card Game: design document
//!
//! This is a trading-card game that takes a lot of inspiration from the
//! Pokemon Trading Card Game (PTCG), but aims to improve upon its lackluster
//! rules (e.g., prize cards). It is also a deckbuilding game: *within* a
//! battle you buy cards from a shared market like Dominion, and *across*
//! battles your deck grows through a Slay the Spire-style run. The
//! presentation borrows Balatro's tactile, springy card animation.
//!
//! This comment is the single source of truth for the design. Keep it up to
//! date when rules, structure or architecture change. Exact card numbers live
//! in code ([`rules::card`]); this document records intent and structure.
//!
//! ## Contents
//!
//! 1. [Running the game](#running-the-game)
//! 2. [Rules of a battle](#rules-of-a-battle)
//! 3. [Deviations from the PTCG, and why](#deviations-from-the-ptcg-and-why)
//! 4. [Run structure](#run-structure-slay-the-spire-layer)
//! 5. [Card pool](#card-pool)
//! 6. [Architecture](#architecture)
//! 7. [Presentation and animation](#presentation-and-animation-balatro-layer)
//! 8. [Input](#input)
//! 9. [AI](#ai)
//! 10. [Balance and tooling](#balance-and-tooling)
//! 11. [Known gaps and roadmap](#known-gaps-and-roadmap)
//!
//! ## Running the game
//!
//! `cargo run` starts at the splash screen, then the title menu, then *Play*
//! starts a run. In dev builds (the default `dev_native` feature) two
//! environment switches help with testing:
//!
//! - `CARD_GAME_SKIP_TITLE=1` jumps from the title straight into a run.
//! - `CARD_GAME_AUTOPLAY=1` lets the AI play your side too, and auto-picks
//!   rewards, so whole runs can be watched or soak-tested hands-free.
//!
//! `P`/`Esc` pauses (template behavior). The backquote key toggles the UI
//! debug overlay in dev builds.
//!
//! ## Rules of a battle
//!
//! Two players: you (always player 0, always first) and an AI opponent.
//!
//! ### Zones
//!
//! Each player has a **deck**, **hand**, **discard pile**, a **played** area
//! (trainers played and cards pitched this turn), one **active** creature and
//! up to [`BENCH_SIZE`](rules::battle::BENCH_SIZE) (3) **benched** creatures.
//! Energy cards attach to creatures; evolution cards stack on top of the
//! creature they evolve from. Both players share a **market**: a face-up row
//! of [`MARKET_SIZE`](rules::battle::MARKET_SIZE) (5) cards refilled from a
//! shuffled market deck.
//!
//! ### Winning: resolve instead of prize cards
//!
//! Each player has **resolve**. When one of your creatures is knocked out
//! (damage >= its HP) you lose resolve equal to its knockout value: 1 for a
//! basic, 2 for a stage 1. At 0 resolve you lose. You also lose if your active
//! creature is knocked out and you have no benched creature to promote. You
//! start every battle with [`STARTING_RESOLVE`](rules::battle::STARTING_RESOLVE)
//! (5); opponents' resolve is set per encounter (3 / 4 / 4).
//!
//! ### Setup
//!
//! Each player shuffles their deck, then reveals from the top until a basic
//! creature is found; it becomes the active creature (**no mulligans**). The
//! market deck is shuffled and five cards are turned face up. Each player
//! draws [`HAND_SIZE`](rules::battle::HAND_SIZE) (5).
//!
//! ### A turn
//!
//! During your turn you may, in any order and as often as allowed:
//!
//! - **Bench** a basic creature from hand (bench has 3 slots).
//! - **Evolve** a creature with a stage-1 card from hand. Not on the turn the
//!   creature entered play or last evolved. Damage carries over.
//! - **Attach one energy** card from hand to any of your creatures (once per
//!   turn).
//! - **Play trainers**: any number of *Items*, at most one *Supporter*.
//! - **Pitch** any card from hand into the played area for 1 coin
//!   ([`PITCH_VALUE`](rules::card::PITCH_VALUE)).
//! - **Buy** a face-up market card if you have enough coins. Bought cards go
//!   to your discard pile (Dominion-style), so you'll draw them later this
//!   battle, and they join your run deck if you win.
//! - **Retreat** once per turn: discard energy equal to the active creature's
//!   retreat cost and swap it with a benched creature.
//! - **Attack** with your active creature if its attached energy pays the
//!   attack's cost. **Attacking ends your turn.** The first player can't
//!   attack on turn 1.
//! - **End turn.**
//!
//! **Cleanup** (end of every turn, Dominion-style): your played area and your
//! entire remaining hand go to the discard pile, coins reset to 0, and you
//! draw 5. Whenever you need to draw from an empty deck, shuffle your discard
//! pile into a new deck. You therefore never deck out, and unused cards are
//! wasted, which is what makes pitching leftovers for coins attractive.
//!
//! If your active creature is knocked out and you still have benched
//! creatures, you must **promote** one before doing anything else.
//!
//! ### Energy and costs
//!
//! Attack costs are lists of elemental pips. Typed pips must be paid by
//! energy of that element; *Neutral* (colorless) pips by any energy
//! ([`rules::element::can_pay`]). Energy is not spent by attacking (as in the
//! PTCG); some attacks discard energy as an effect.
//!
//! ### Elements, weakness and resistance
//!
//! Elements: Fire, Water, Grass, Lightning, Earth, and Neutral. Each creature
//! card may list a weakness (attacks of that element deal **x2**) and a
//! resistance (attacks of that element deal **-20**,
//! [`RESISTANCE_REDUCTION`](rules::card::RESISTANCE_REDUCTION)). Bench damage
//! ignores both. The designed cycle is:
//!
//! ```text
//! Fire -> Grass -> Earth -> Lightning -> Water -> Fire     (A -> B: A hits B for x2)
//! Neutral creatures are weak to Earth.
//! ```
//!
//! ### Attack effects
//!
//! Discard N energy from the attacker, heal the attacker, draw cards, **bank**
//! coins (added at the start of your next turn, since attacking ends this
//! one), and damage every enemy benched creature.
//!
//! ### Trainer effects
//!
//! Heal a creature, draw cards, gain coins, switch active with bench for free,
//! discard an energy from the opponent's active, gain coins and draw, and
//! attach energy from your discard pile.
//!
//! ### Turn limit
//!
//! A safety valve: after [`MAX_TURNS`](rules::battle::MAX_TURNS) (80) turns the
//! player with more resolve wins (ties go to the opponent). It should never
//! matter in practice.
//!
//! ## Deviations from the PTCG, and why
//!
//! | PTCG rule | Here | Why |
//! |---|---|---|
//! | 6 prize cards, take 1-2 per KO | **Resolve** pool, lose 1-2 per KO | Prize cards can lock key cards away at random. Resolve keeps the "bigger creatures are worth more" pacing without the luck. |
//! | Mulligan until you have a basic | Reveal to the first basic; it starts active | Mulligans are slow and swingy. |
//! | Keep your hand; draw 1 per turn | **Discard hand, draw 5** at cleanup | The deckbuilder core loop: every turn is a fresh hand and every card in the deck matters. |
//! | Deck out = loss | Discard reshuffles into deck | Decks are small and cycle; deck size is a strategy choice, not a clock. |
//! | Fixed 60-card decks | Start with 12-13 cards, grow during a run | Deckbuilding is the progression. |
//! | No in-game economy | **Pitch** for coins, **buy** from a shared market | Gives every dead card a use and creates a tempo-vs-growth trade-off. |
//! | Trainers go to discard immediately | Trainers and pitched cards sit in a **played** area until cleanup | Prevents infinite draw loops in thin decks (a draw card could otherwise reshuffle and redraw itself). Same reason Dominion has an in-play area. |
//! | Special conditions, abilities, tools, stadiums, stage 2 | Not yet | Barebones scope; see roadmap. |
//!
//! Kept from the PTCG: active plus bench, one energy attachment per turn, one
//! supporter per turn, typed and colorless costs, weakness and resistance,
//! evolution timing, retreat costs, attacking ends the turn, first player
//! can't attack on turn 1.
//!
//! ## Run structure (Slay the Spire layer)
//!
//! A run ([`rules::run::RunState`]) is a fixed sequence of
//! [`ENCOUNTERS`](rules::run::ENCOUNTERS):
//!
//! | # | Opponent | Deck | Resolve | Role |
//! |---|---|---|---|---|
//! | 1 | Grove Keeper | Grass | 3 | Tutorial fight, weak to your Fire |
//! | 2 | Storm Tinkerer | Lightning + Neutral | 4 | Neutral matchup, coin tricks, Sabotage |
//! | 3 | Tide Warden | Water + Neutral | 4 | Boss; hits your Fire for double |
//!
//! You start with a Fire starter deck (13 cards: 3 Emberkit, Blazefang,
//! Scamperpup, 6 Fire Energy, Potion, Coin Purse).
//!
//! After each **victory**:
//! 1. every card you **bought** during that battle is added to your deck, and
//! 2. you **draft** one of three random non-energy cards, or **skip** to keep
//!    the deck lean.
//!
//! A **defeat** ends the run. Beating all three encounters wins it. The boss is
//! designed as a deckbuilding check: a pure Fire deck is weak to it, so you
//! are nudged to draft and buy Lightning creatures and energy along the way.
//!
//! Opponents use fixed decks each battle; what they buy in the market does not
//! persist.
//!
//! ## Card pool
//!
//! 25 designs ([`rules::card::CardId`]): 12 creatures (a basic and stage-1
//! line for each of the five elements, plus two Neutral basics), 5 basic
//! energies, and 8 trainers (5 items, 3 supporters). Every card has a market
//! **cost** (1-6 coins).
//!
//! Design roles:
//! - Basics (60-80 HP) have a cheap poke and a 2-energy attack.
//! - Stage 1s (100-140 HP) have a mid attack and a 3-4 energy finisher, often
//!   with a drawback (discarding energy) or splash (bench damage).
//! - Neutral creatures fit any deck but have no type advantage.
//! - Economy cards (Coin Purse, Merchant, Voltwisp's *Spark Hunt*,
//!   Hoardling's *Pickpocket*) convert tempo into deck growth.
//!
//! The market pool for each battle contains 2 copies of every creature and
//! trainer and 3 of every energy ([`rules::run::market_pool`]).
//!
//! ## Architecture
//!
//! ```text
//! src/
//!   rules/        Pure game logic, no Bevy. Unit tested.
//!     element.rs    Elements and cost payment.
//!     card.rs       Static card database (CardId -> &'static CardDef).
//!     battle.rs     BattleState: zones, Action validation/resolution, Events.
//!     ai.rs         Greedy one-action-at-a-time opponent, balance reports.
//!     run.rs        Encounters, starter deck, market pool, RunState.
//!   game/         Bevy presentation of the card table.
//!     mod.rs        Plugin, RunPhase sub-state, Run resource, camera.
//!     backdrop.rs   Turn-reactive table background.
//!     board.rs      Battle resource; input -> Action; AI pacing; event juice.
//!     layout.rs     BattleState -> CardTarget for every card; drop mapping.
//!     anim.rs       Springs, flips, juice, shadows, popups.
//!     card_view.rs  Spawning card visuals (face, back, procedural art).
//!     input.rs      Pointer hover/drag/click on cards.
//!     buttons.rs    In-world buttons.
//!     hud.rs        Stats, resolve pips, attack/end-turn buttons, log, hints.
//!     reward.rs     Reward draft, victory and defeat screens.
//!     shapes.rs     Procedural textures (rounded rect, circle, shadow, glow).
//!     style.rs      Palette, sizes, text helpers.
//!   screens/ menus/ theme/ audio.rs asset_tracking.rs dev_tools.rs
//!                 From the bevy_new_2d template (splash, title, loading,
//!                 pause/settings/credits menus, UI widgets).
//! ```
//!
//! ### Rules / presentation split
//!
//! [`rules::battle::BattleState`] is the authoritative model. The only way to
//! change it is [`BattleState::apply`](rules::battle::BattleState::apply),
//! which validates an [`Action`](rules::battle::Action) for whoever must act
//! ([`BattleState::actor`](rules::battle::BattleState::actor)) and returns the
//! [`Event`](rules::battle::Event)s that happened. `legal_actions()` is
//! derived from the same validation, so the AI and the UI can never disagree
//! with the rules. Each physical card has a stable
//! [`CardUid`](rules::battle::CardUid) for the whole battle, which the
//! presentation maps to exactly one entity.
//!
//! The presentation never mirrors game state into components. Every frame,
//! layout reads the `BattleState` and computes where each `CardUid` should be.
//! Cards then animate there, so any rules change automatically produces the
//! right motion (draws, plays, KOs, reshuffles, purchases). Events are used
//! only for extra feedback: lunges, shakes, popups and sounds.
//!
//! ### State machine
//!
//! `Screen::Gameplay` (template) hosts a `RunPhase` sub-state: `Battle`,
//! `Reward`, `Victory`, `Defeat`. Entering `Gameplay` creates a fresh `Run`
//! (random seed). Entering `Battle` builds a `BattleState` for the current
//! floor and spawns one entity per card. Entities are scoped with
//! `DespawnOnExit`.
//!
//! ### System ordering
//!
//! Inside `AppSystems::Update`, the table runs a chained `TableSet`:
//! `Input` (buttons, then card picking) -> `Logic` (input to actions, AI,
//! phase transitions) -> `Layout` (write targets) -> `Animate` (springs, depth
//! refresh, flips, shadows, popups) -> `Visuals` (feedback from events, HUD
//! text, damage badges). Everything is in `PausableSystems`.
//!
//! ## Presentation and animation (Balatro layer)
//!
//! All coordinates are in a fixed 1280x720 design space; the camera uses
//! `ScalingMode::AutoMin` so the table scales to any window. The table, cards,
//! HUD and buttons all live in world space (no Bevy UI during battle) so they
//! share one coordinate system and one pointer path. The template's Bevy UI is
//! still used for menus.
//!
//! ### Motion model
//!
//! Layout writes a `CardTarget` (position, rotation, scale, z, face up/down,
//! lift, shadow, interactivity). `Motion` chases it with damped springs:
//!
//! - **Position**: stiffness 170, damping ratio 0.72 (slight overshoot).
//!   Dragged cards use 3.5x stiffness so they stick to the cursor.
//! - **Rotation**: stiffness 240, damping ratio 0.45 (wobbly), with a goal of
//!   `target.rot + lean`, where lean = `-velocity.x * 0.0007` clamped to
//!   +/-0.5 rad. Cards lean into the direction they travel.
//! - **Scale**: stiffness 330, damping ratio 0.5, so impulses pop and settle.
//! - Two substeps per frame, `dt` clamped to 1/30 s for stability.
//!
//! ### Juice
//!
//! - `juice_up`: scale-velocity impulse plus a random rotational kick, used on
//!   hover, play, attach, buy, evolve (bigger) and KO (biggest).
//! - **Lunge**: attacks add a velocity impulse toward the defender; the spring
//!   pulls the card back.
//! - **Shake**: decaying random offset on damage (scaled by damage) and KOs.
//! - **Flip**: face-up/down changes squash the card's x-scale with
//!   `|cos(pi*t)|` over 0.28 s, swapping face and back at the midpoint.
//! - **Stagger**: cards arriving in a hand or discard pile together wait
//!   0.02 + 0.07 * index seconds, so draws look dealt one by one.
//! - **Idle sway**: hand cards gently bob and rotate; reward cards float.
//! - **Hover**: hand cards lift, grow 1.22x and tilt toward the cursor; other
//!   cards zoom to readable size (clamped on screen). Shadows grow and offset
//!   with lift.
//! - **Drop targets** pulse while a card that could legally go there is
//!   dragged (or while you must promote).
//! - **Popups**: damage ("-40 WEAK!"), heals, coins, attack names, turn
//!   banners and rule-violation toasts rise, pop and fade.
//! - Resolve pips shrink when lost; the last one throbs when low.
//!
//! ### Turn-reactive backdrop
//!
//! The table background shows whose turn it is, so it reads at a glance.
//! Whenever the human must act (including promoting after a KO), the table is
//! a bright, saturated teal with soft glows pooled along the bottom edge,
//! drifting and breathing briskly. On the AI's turn it fades to a dull slate,
//! the glows slide up to the top edge and their motion slows to a crawl. The
//! mood eases over about half a second (the glows visibly sweep across the
//! table), and the start of your turn adds a brief flash. Outside battle the
//! table stays bright, except on the defeat screen. The bright teal is kept
//! dark enough that pale card bodies and HUD text keep strong contrast.
//!
//! ### Card visuals
//!
//! No art assets: `shapes.rs` generates a 9-sliced rounded rectangle, a circle,
//! a soft shadow and a radial glow at startup. Creatures get a procedural critter portrait
//! made of circles (varied per design, bigger with a crest when evolved).
//! Energies show their element letter and trainers an effect glyph. Text is
//! rasterized at 2x and scaled by 0.5 so zoomed cards stay crisp. Local z
//! offsets within a card stay inside 0..1, and every card's root z differs by
//! at least 1 so cards never interleave.
//!
//! ### Bevy 0.20 depth-sorting workaround
//!
//! In Bevy 0.20, `Sprite`s render as retained `Mesh2d`s whose
//! transparent-phase sort key is captured when they are (re)specialized, not
//! when their transform changes. `Text2d` is still sorted fresh every frame.
//! Without a workaround, a card whose z decreases (hand -> bench) keeps
//! drawing its body at the old depth, on top of its own text. `anim.rs`
//! (`refresh_depth_sorting`) marks `Mesh2d` changed on a card's descendants
//! whenever its z changes, forcing a re-queue. Avoid rewriting sprite
//! components every frame (it churns materials). Remove the workaround if a
//! later Bevy fixes this.
//!
//! ## Input
//!
//! Cards are hit-tested against their *animated* transform (rotation and
//! scale aware); the topmost by z wins, and buttons take precedence.
//!
//! - **Drag a hand card** onto: a creature (energy attaches, an evolution
//!   evolves, targeted trainers target it), the bench row (basics), the market
//!   (**pitch any card**), or anywhere on the board (untargeted trainers).
//!   Illegal drops spring back with a toast explaining the rule.
//! - **Click a hand card** for its obvious play (bench a basic, evolve or
//!   attach to the active, play a trainer).
//! - **Click a market card** to buy it.
//! - **Drag a benched creature onto your active** to retreat, or to promote
//!   after a KO (clicking a benched creature also promotes).
//! - **Buttons**: one per attack of your active (shows effective damage after
//!   weakness/resistance, `!` when hitting a weakness) and End Turn.
//!
//! A contextual hint line suggests the next sensible step.
//!
//! ## AI
//!
//! [`rules::ai::choose_action`] picks one action at a time, so the
//! presentation can pace it (0.3-1.4 s between actions, 1 s before its first).
//! Priorities: promote the healthiest creature when forced; evolve (active
//! first); bench basics; attach energy where it fills a missing pip (active
//! preferred); play useful trainers; pitch leftovers while saving for the
//! priciest market card that fits its deck's elements, then buy it; retreat a
//! nearly-dead active; attack with the best effective damage; end turn.
//!
//! ## Balance and tooling
//!
//! Two ignored tests simulate games with the AI on both sides:
//!
//! - `cargo test balance_report -- --ignored --nocapture`: win rate of the
//!   starter deck vs each encounter in isolation.
//! - `cargo test run_report -- --ignored --nocapture`: whole runs with deck
//!   growth, plus loss reasons.
//!
//! Current full-run numbers for the greedy AI as the player (it never adapts
//! its deck to the boss): beats Grove Keeper ~82%, Storm Tinkerer ~40%, Tide
//! Warden ~8% of runs. Nearly all losses are by resolve. A human who drafts
//! and buys toward the boss's weakness should do considerably better. Tuning
//! knobs: encounter resolve, encounter decks, starter energy density,
//! knockout values, market pool and costs.
//!
//! An `ai_mirror_matches_terminate` test plays AI-vs-AI battles for every
//! encounter and seed set to ensure the rules never deadlock (it caught an
//! infinite draw loop that motivated the played area).
//!
//! ## Known gaps and roadmap
//!
//! - Live pointer interaction (drag, hover) is unit tested but has only been
//!   eyeballed via autoplay; it needs hands-on playtesting.
//! - No special conditions (burn, poison, sleep), abilities, tools, stadiums
//!   or stage 2 evolutions yet.
//! - No card removal (StS "smith/remove") and no branching map, shops or
//!   events between battles.
//! - Opponents always use fixed decks; the human always goes first.
//! - Only one starter (Fire). Multiple starters would make the boss matchup a
//!   choice rather than a fixed lesson.
//! - Card text is small at 1280x720; hover zoom compensates. A real font and
//!   card art would help.
//! - Sound reuses the template's button sounds; music is the template track.
//! - `Retain` (keep a card through cleanup) is a natural keyword to add,
//!   given the discard-hand cleanup.

mod asset_tracking;
mod audio;
#[cfg(feature = "dev")]
mod dev_tools;
mod game;
mod menus;
pub mod rules;
mod save;
mod screens;
mod theme;

use bevy::{asset::AssetMetaCheck, prelude::*};
pub struct AppPlugin;

impl Plugin for AppPlugin {
    fn build(&self, app: &mut App) {
        // Add Bevy plugins.
        app.add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    // Wasm builds will check for meta files (that don't exist) if this isn't set.
                    // This causes errors and even panics on web build on itch.
                    // See https://github.com/bevyengine/bevy_github_ci_template/issues/48.
                    meta_check: AssetMetaCheck::Never,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Window {
                        title: "Card Game".to_string(),
                        fit_canvas_to_parent: true,
                        ..default()
                    }
                    .into(),
                    ..default()
                }),
        );

        // Add other plugins.
        app.add_plugins((
            asset_tracking::plugin,
            audio::plugin,
            #[cfg(feature = "dev")]
            dev_tools::plugin,
            game::plugin,
            menus::plugin,
            screens::plugin,
            theme::plugin,
        ));

        // Order new `AppSystems` variants by adding them here:
        app.configure_sets(
            Update,
            (
                AppSystems::TickTimers,
                AppSystems::RecordInput,
                AppSystems::Update,
            )
                .chain(),
        );

        // Set up the `Pause` state.
        app.init_state::<Pause>();
        app.configure_sets(Update, PausableSystems.run_if(in_state(Pause(false))));

        // Spawn the main camera.
        app.add_systems(Startup, spawn_camera.spawn());
    }
}

/// High-level groupings of systems for the app in the `Update` schedule.
/// When adding a new variant, make sure to order it in the `configure_sets`
/// call above.
#[derive(SystemSet, Debug, Clone, Copy, Eq, PartialEq, Hash, PartialOrd, Ord)]
enum AppSystems {
    /// Tick timers.
    TickTimers,
    /// Record player input.
    RecordInput,
    /// Do everything else (consider splitting this into further variants).
    Update,
}

/// Whether or not the game is paused.
#[derive(States, Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
struct Pause(pub bool);

/// A system set for systems that shouldn't run while the game is paused.
#[derive(SystemSet, Copy, Clone, Eq, PartialEq, Hash, Debug)]
struct PausableSystems;

fn spawn_camera() -> impl Scene {
    bsn! {
        #Camera
        Camera2d
    }
}
