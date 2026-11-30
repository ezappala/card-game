//! # Card Game: design document
//!
//! This is a trading card game that takes a lot of inspiration from the
//! Pokemon Trading Card Game (PTCG), but aims to improve upon its lackluster
//! rules (e.g., prize cards). Players build their own 30-card decks from a
//! shared card pool and take them through a gauntlet of AI opponents ending
//! in a boss. The presentation borrows Balatro's tactile, springy card
//! animation.
//!
//! The long-term direction is a "real" TCG: opening packs, a personal
//! collection, trading and sharing cards. For now every player owns every
//! card in unlimited supply; the deck rules are the only limit.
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
//! 4. [Decks](#decks)
//! 5. [The gauntlet](#the-gauntlet)
//! 6. [Card pool](#card-pool)
//! 7. [Architecture](#architecture)
//! 8. [Presentation and animation](#presentation-and-animation-balatro-layer)
//! 9. [Input](#input)
//! 10. [AI](#ai)
//! 11. [Balance and tooling](#balance-and-tooling)
//! 12. [Known gaps and roadmap](#known-gaps-and-roadmap)
//!
//! ## Running the game
//!
//! `cargo run` starts at the splash screen, then the title menu. *Play*
//! opens the deck picker and then the gauntlet; *Deck Builder* opens the deck
//! builder. In dev builds (the default `dev_native` feature) environment
//! switches help with testing:
//!
//! - `CARD_GAME_SKIP_TITLE=1` jumps from the title straight to the deck
//!   picker. `=decks` opens the deck builder instead, and `=edit` opens the
//!   deck editor on a copy of a prebuilt deck (useful for screenshots, since
//!   clicks can't be scripted).
//! - `CARD_GAME_AUTOPLAY=1` picks a random prebuilt deck, lets the AI play
//!   your side too and clicks through the between-battle screens, so whole
//!   gauntlets can be watched or soak-tested hands-free.
//!
//! In every build, `CARD_GAME_DATA_DIR` overrides where saved decks live
//! (see [Saving](#saving)); point it at a scratch directory when testing.
//!
//! `P`/`Esc` pauses during gameplay (template behavior). The backquote key
//! toggles the UI debug overlay in dev builds.
//!
//! ## Rules of a battle
//!
//! Two players: you (always player 0) and an AI opponent. Who goes first is
//! decided at random (seeded, so battles replay deterministically).
//!
//! ### Zones
//!
//! Each player has a **deck**, **hand**, **discard pile**, a **played** area
//! (trainers played this turn, shown on the table until the turn ends), one
//! **active** creature and up to [`BENCH_SIZE`](rules::battle::BENCH_SIZE)
//! (3) **benched** creatures. Energy cards attach to creatures; evolution
//! cards stack on top of the creature they evolve from.
//!
//! ### Winning: resolve instead of prize cards
//!
//! Each player has **resolve**. When one of your creatures is knocked out
//! (damage >= its HP) you lose resolve equal to its knockout value: 1 for a
//! basic, 2 for a stage 1, 3 for a stage 2. You lose when:
//!
//! - your resolve reaches 0,
//! - your active creature is knocked out and you have no benched creature to
//!   promote, or
//! - you must draw at the start of your turn and your deck is empty.
//!
//! You start every battle with [`STARTING_RESOLVE`](rules::battle::STARTING_RESOLVE)
//! (5); opponents' resolve is set per encounter (3 to 6).
//!
//! ### Setup
//!
//! Each player shuffles their deck, then reveals from the top until a basic
//! creature is found; it becomes the active creature (**no mulligans**). Each
//! player then draws [`HAND_SIZE`](rules::battle::HAND_SIZE) (7).
//!
//! ### A turn
//!
//! Draw a card (every turn, including the first player's first). Then, in any
//! order and as often as allowed:
//!
//! - **Bench** a basic creature from hand (bench has 3 slots).
//! - **Evolve** a creature with a card from hand that evolves from it (basic
//!   to stage 1, stage 1 to stage 2). Not during either player's first turn,
//!   and not on the turn the creature entered play or last evolved. Damage
//!   carries over; special conditions are removed.
//! - **Attach one energy** card from hand to any of your creatures (once per
//!   turn).
//! - **Play trainers**: any number of *Items*, at most one *Supporter*.
//! - **Retreat** once per turn: discard energy equal to the active creature's
//!   retreat cost and swap it with a benched creature.
//! - **Attack** with your active creature if its attached energy pays the
//!   attack's cost. **Attacking ends your turn.** The first player can't
//!   attack on turn 1.
//! - **End turn.**
//!
//! Your hand is kept between turns and has no size limit. At the end of your
//! turn your played trainers go to the discard pile, and poison ticks on your
//! active creature.
//!
//! If your active creature is knocked out and you still have benched
//! creatures, you must **promote** one before anything else happens. If both
//! players must promote (recoil plus a knockout), they do so in order.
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
//! Neutral creatures are weak to Earth (Wanderwing, a flyer, to Lightning).
//! ```
//!
//! Neutral creatures never hit a weakness, so they get somewhat more raw
//! damage for their cost than typed ones.
//!
//! ### Special conditions
//!
//! Only the active creature can have them, and they're removed when it moves
//! to the bench (retreat, Switch, Taunting Horn), evolves, or is cured
//! (Remedy). There are no coin flips.
//!
//! - **Poisoned**: takes [`POISON_DAMAGE`](rules::battle::POISON_DAMAGE)
//!   (20) at the end of its owner's turn, until removed.
//! - **Stunned**: can't attack during its owner's next turn (it may still
//!   retreat). Wears off at the end of that turn.
//!
//! ### Attack effects
//!
//! Discard N energy from the attacker, heal the attacker, draw cards, damage
//! every enemy benched creature, poison, stun, recoil (the attacker takes
//! damage), +N per energy on the attacker, +N if the defender is already
//! damaged, attach energy from your discard pile to the attacker, and discard
//! energy from the defender. Damage bonuses apply before weakness and
//! resistance. [`BattleState::attack_preview`](rules::battle::BattleState::attack_preview)
//! computes final damage for resolution, the AI and the attack buttons alike.
//!
//! ### Trainer effects
//!
//! Heal a creature; cure and heal; heal every creature; draw; shuffle your
//! hand into your deck and draw 5; switch your active with a benched creature;
//! pull an opponent's benched creature into their active spot; discard an
//! energy from the opponent's active; attach energy from your discard pile;
//! search your deck for a basic creature, an evolution of a chosen creature,
//! or basic energy; +20 damage this turn; put a basic creature from your
//! discard pile onto your bench. Searches take the first match from the top
//! of the deck (there's no card picker yet) and then shuffle. A trainer whose
//! effect would do nothing (healing an undamaged creature, searching for a
//! card that isn't there) can't be played.
//!
//! ### Turn limit
//!
//! A safety valve: after [`MAX_TURNS`](rules::battle::MAX_TURNS) (80) turns the
//! player with more resolve wins (ties go to the opponent). It never triggers
//! in AI simulations.
//!
//! ## Deviations from the PTCG, and why
//!
//! | PTCG rule | Here | Why |
//! |---|---|---|
//! | 6 prize cards, take 1-2 per KO | **Resolve** pool, lose 1-3 per KO | Prize cards can lock key cards away at random. Resolve keeps the "bigger creatures are worth more" pacing without the luck. |
//! | Mulligan until you have a basic | Reveal to the first basic; it starts active | Mulligans are slow and swingy. |
//! | 60-card decks, 4 copies, 7-card hand | **30-card** decks, **3 copies**, 7-card hand | Shorter games and smaller decks to build; the same proportions as the PTCG. |
//! | Bench of 5 | Bench of 3 | Fits the table layout; keeps boards readable. |
//! | Coin flips (paralysis, sleep, confusion) | Deterministic **stun** and **poison** only | Fewer feel-bad random swings, in the same spirit as resolve. |
//! | Searches let you pick any matching card | Take the first match from the top | No card-picker UI yet. |
//! | Abilities, tools, stadiums, special energy | Not yet | Barebones scope; see roadmap. |
//!
//! Kept from the PTCG: active plus bench, draw a card per turn, decking out
//! loses, one energy attachment per turn, one supporter per turn, typed and
//! colorless costs, weakness and resistance, basic/stage 1/stage 2
//! evolution and its timing rules, retreat costs, attacking ends the turn,
//! the first player can't attack on turn 1.
//!
//! ## Decks
//!
//! A legal deck ([`rules::deck::Deck`]) has exactly
//! [`DECK_SIZE`](rules::deck::DECK_SIZE) (30) cards, at most
//! [`MAX_COPIES`](rules::deck::MAX_COPIES) (3) of any card except basic
//! energy (unlimited), and at least one basic creature. Decks are stored
//! sorted in collection order; a deck's *cover* (shown on its box) is its
//! highest-stage creature.
//!
//! ### Prebuilt decks
//!
//! Six decks ([`rules::deck::PREBUILT`]) are available to everyone, to play
//! as-is or to copy and edit. They double as test decks for the balance
//! reports. Each is built around one element with full evolution lines:
//!
//! | Deck | Element | Plan |
//! |---|---|---|
//! | Blaze Rush | Fire | Hit hard and fast; burn energy for big attacks. |
//! | Tidal Guard | Water | Stun, heal, strip the foe's energy. |
//! | Overgrowth | Grass | Poison, then finish damaged targets; outlast. |
//! | Storm Surge | Lightning | Fragile; stuns and scales with energy. |
//! | Bedrock | Earth | Huge health and brutal finishers. |
//! | Wild Pack | Neutral | Runs on any energy; no weakness to exploit, few to fear. |
//!
//! ### The deck builder
//!
//! *Deck Builder* on the title screen opens a shelf of deck boxes: *New
//! deck*, your saved decks, then the prebuilt decks (which open as an unsaved
//! copy). The editor shows the whole collection on the left, filterable by
//! element, trainers or energy and paged 21 at a time; clicking a card adds a
//! copy. The deck list on the right shows each card's count; clicking a row
//! removes a copy. The panel shows what's still needed for the deck to be
//! legal. *Rename* types a new name (Enter or Done to finish), *Save* writes
//! it, *Back* returns to the shelf (asking for a second click if there are
//! unsaved changes) and *Delete* removes a saved deck (also a second click).
//! Decks that aren't legal yet can still be saved, but can't be picked for
//! the gauntlet.
//!
//! ### Saving
//!
//! Saved decks are plain text ([`rules::deck::to_text`]), one block per deck
//! listing `count key` lines, where the key is the card's name lowercased
//! with only letters and digits ([`CardId::key`](rules::card::CardId::key)).
//! Unknown cards are skipped when loading. **Renaming a card drops it from
//! saved decks**; add a key alias if that ever matters. Native builds write
//! `decks.txt` in `$XDG_DATA_HOME/card-game` (or `~/.local/share/card-game`,
//! `~/Library/Application Support/card-game` on macOS, `%APPDATA%\card-game`
//! on Windows), via a temp file and rename. Web builds use `localStorage`
//! (`card-game/decks.txt`). See `save.rs`.
//!
//! ## The gauntlet
//!
//! *Play* opens the deck picker: every legal deck (yours first, then the
//! prebuilt ones) as a box. The chosen deck is used, unchanged, for a fixed
//! ladder of [`ENCOUNTERS`](rules::run::ENCOUNTERS) ([`rules::run::RunState`]):
//!
//! | # | Opponent | Deck | Resolve | Role |
//! |---|---|---|---|---|
//! | 1 | Grove Keeper | Grass + a little Neutral, no stage 2 | 3 | Gentle opener |
//! | 2 | Cinder Duelist | Fire, two stage-2 lines | 4 | Big hits, burns energy |
//! | 3 | Storm Tinkerer | Lightning + Neutral | 4 | Stuns, Sabotage |
//! | 4 | Quarry Baron | Earth + Grizzlord | 5 | Walls of HP, Battle Cry |
//! | 5 | The Tempest Queen (boss) | Water + Lightning | 6 | Covers its own weaknesses |
//!
//! Before each battle an interlude screen previews the opponent (cover card,
//! flavor text with a hint at its weakness, resolve). Winning moves to the
//! next opponent; beating the boss clears the gauntlet. Losing offers
//! **Retry battle** (same opponent, new shuffle), **Change deck** (back to the
//! picker, starting over) or the title screen. Opponent decks are ordinary
//! legal decks, so they could be offered as prebuilt decks later.
//!
//! Because weakness doubles damage, a mono-element deck has some lopsided
//! matchups somewhere on the ladder. That is intended: it rewards building
//! decks with a second element or answers to the boss's two types.
//!
//! ## Card pool
//!
//! 55 designs ([`rules::card::CardId`]):
//!
//! - **35 creatures.** Each element has a basic -> stage 1 -> stage 2 line, a
//!   basic -> stage 1 line and a big basic (100-120 HP, slow, worth only 1
//!   resolve). Neutral has a basic -> stage 1 line and three basics.
//! - **5 basic energies.**
//! - **15 trainers**: 10 items (Potion, Remedy, Quick Draw, Switch, Sabotage,
//!   Trail Map, Growth Charm, Energy Pouch, Battle Cry, Second Wind) and 5
//!   supporters (Field Researcher, Fresh Start, Taunting Horn, Energy
//!   Recycler, Field Medic).
//!
//! Design roles:
//! - Basics (50-80 HP) have a cheap poke and a 2-energy attack.
//! - Stage 1s (90-120 HP) have a mid attack and a 3-4 energy finisher, often
//!   with a drawback (discarding energy, recoil) or a rider (bench damage,
//!   poison, stun).
//! - Stage 2s (140-180 HP) hit for 140-160 with 4 energy, but cost 3 resolve
//!   when knocked out.
//! - Element identities: Fire burns its own energy for damage; Water heals,
//!   stuns and strips energy; Grass poisons and heals; Lightning is fragile,
//!   stuns and scales with energy; Earth is tanky with finishers; Neutral
//!   fits anywhere.
//!
//! Cards are defined with the `card_ids!`, `creature!`, `trainer!` and `atk!`
//! macros in `card.rs`; adding a card is one line in the id list plus its
//! `static`.
//!
//! ## Architecture
//!
//! ```text
//! src/
//!   rules/        Pure game logic, no Bevy. Unit tested.
//!     element.rs    Elements and cost payment.
//!     card.rs       Static card database (CardId -> &'static CardDef), save keys.
//!     battle.rs     BattleState: zones, Action validation/resolution, Events.
//!     deck.rs       Deck rules, prebuilt decks, save-file text format.
//!     ai.rs         Greedy one-action-at-a-time opponent, balance reports.
//!     run.rs        Gauntlet encounters and RunState.
//!   save.rs       Platform storage (file on native, localStorage on web).
//!   game/         Bevy presentation of the card table.
//!     mod.rs        Plugin, RunPhase sub-state, Run resource, camera, TableSet.
//!     library.rs    DeckLibrary resource (saved decks), DeckRef.
//!     shelf.rs      Paged shelf of deck boxes (deck picker, builder list).
//!     gauntlet.rs   Deck picker, opponent preview, victory and defeat screens.
//!     builder.rs    Deck builder screen (Screen::Decks): shelf and editor.
//!     backdrop.rs   Turn-reactive table background.
//!     board.rs      Battle resource; input -> Action; AI pacing; event juice.
//!     layout.rs     BattleState -> CardTarget for every card; drop mapping.
//!     anim.rs       Springs, flips, juice, shadows, popups.
//!     card_view.rs  Spawning card visuals (face, back, procedural art, badges).
//!     input.rs      Pointer hover/drag/click on cards.
//!     buttons.rs    In-world buttons.
//!     hud.rs        Stats, resolve pips, attack/end-turn buttons, log, hints.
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
//! right motion (draws, plays, KOs, searches, shuffles). Events are used only
//! for extra feedback: lunges, shakes, popups and sounds.
//!
//! ### State machine
//!
//! `Screen` (template, plus `Decks`): `Splash -> Title -> (Loading) ->
//! Gameplay | Decks`. The loading screen continues to `AfterLoading` if set
//! (the deck builder), otherwise gameplay.
//!
//! `Screen::Gameplay` hosts a `RunPhase` sub-state: `ChooseDeck -> Interlude
//! -> Battle -> (Interlude -> Battle)* -> Victory | Defeat`. Choosing a deck
//! inserts the `Run` resource. Entering `Battle` builds a `BattleState` for
//! the current floor and spawns one entity per card. `Screen::Decks` hosts a
//! `BuilderPhase` sub-state: `Shelf | Edit`. Entities are scoped with
//! `DespawnOnExit`. The `DeckLibrary` resource is loaded at startup and
//! written whenever the player saves or deletes.
//!
//! ### System ordering
//!
//! Inside `AppSystems::Update`, the table runs a chained `TableSet`:
//! `Input` (buttons, then card picking) -> `Logic` (input to actions, AI,
//! phase transitions, deck editing) -> `Layout` (write targets) -> `Animate`
//! (springs, depth refresh, flips, shadows, popups) -> `Visuals` (feedback
//! from events, HUD text, badges). It runs during `Screen::Gameplay` and
//! `Screen::Decks`, inside `PausableSystems`.
//!
//! ## Presentation and animation (Balatro layer)
//!
//! All coordinates are in a fixed 1280x720 design space; the camera uses
//! `ScalingMode::AutoMin` so the table scales to any window. The table, cards,
//! HUD, buttons, deck picker and deck builder all live in world space (no
//! Bevy UI) so they share one coordinate system and one pointer path. The
//! template's Bevy UI is still used for the title and pause menus.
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
//!   hover, play, attach, search, evolve (bigger), adding a card to a deck,
//!   and KO (biggest).
//! - **Lunge**: attacks add a velocity impulse toward the defender; the spring
//!   pulls the card back.
//! - **Shake**: decaying random offset on damage (scaled by damage), status
//!   conditions and KOs.
//! - **Flip**: face-up/down changes squash the card's x-scale with
//!   `|cos(pi*t)|` over 0.28 s, swapping face and back at the midpoint.
//! - **Stagger**: cards arriving in a hand or discard pile together wait
//!   0.02 + 0.07 * index seconds, so draws look dealt one by one. Deck boxes
//!   and collection pages deal in the same way.
//! - **Idle sway**: hand cards gently bob and rotate; deck boxes, collection
//!   cards and the opponent preview float.
//! - **Hover**: hand cards lift, grow 1.22x and tilt toward the cursor; other
//!   cards zoom to readable size (clamped on screen). Shadows grow and offset
//!   with lift.
//! - **Drop targets** pulse while a card that could legally go there is
//!   dragged (including the opponent's bench for Taunting Horn), or while you
//!   must promote.
//! - **Popups**: damage ("-40 WEAK!"), heals, "Poisoned!"/"Stunned!", "Found
//!   X", attack names, turn banners, the reason a battle ended and
//!   rule-violation toasts rise, pop and fade.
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
//! table), and the start of your turn adds a brief flash. Outside battle
//! (including the deck builder) the table stays bright, except on the defeat
//! screen. The bright teal is kept dark enough that pale card bodies and HUD
//! text keep strong contrast.
//!
//! ### Card visuals
//!
//! No art assets: `shapes.rs` generates a 9-sliced rounded rectangle, a circle,
//! a soft shadow and a radial glow at startup. Creatures get a procedural
//! critter portrait made of circles (varied per design, bigger per stage: a
//! gold crest for stage 1, a three-point crown for stage 2). Energies show
//! their element letter and trainers an effect glyph. Creatures in play show
//! a red damage badge and a purple status badge (PSN, STUN). Text is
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
//! In battle:
//!
//! - **Drag a hand card** onto: a creature (energy attaches, an evolution
//!   evolves, targeted trainers target it), the bench row (basics), an
//!   opponent's benched creature (Taunting Horn), or anywhere on the board
//!   (untargeted trainers). Illegal drops spring back with a toast explaining
//!   the rule.
//! - **Click a hand card** for its obvious play (bench a basic, evolve or
//!   attach to the active, play a trainer).
//! - **Drag a benched creature onto your active** to retreat, or to promote
//!   after a KO (clicking a benched creature also promotes).
//! - **Buttons**: one per attack of your active (shows final damage from
//!   [`attack_preview`](rules::battle::BattleState::attack_preview), `!` when
//!   hitting a weakness) and End Turn.
//!
//! A contextual hint line suggests the next sensible step.
//!
//! Elsewhere, deck boxes and collection cards are clicked, the deck list's
//! rows are buttons, and the deck name is typed via `KeyboardInput` messages
//! while renaming.
//!
//! ## AI
//!
//! [`rules::ai::choose_action`] picks one action at a time, so the
//! presentation can pace it (0.65-1.4 s between actions, 1 s before its
//! first). Priorities: promote the healthiest creature when forced; evolve
//! (active first); bench basics; attach energy where it fills a missing pip
//! (active preferred); play trainers that help now (heal at 30+ damage, cure
//! conditions, draw only while 6+ cards would remain in the deck, pull a
//! weaker benched foe forward when it can attack, Battle Cry right before an
//! attack); retreat a stunned or nearly dead active; attack, preferring the
//! knockout with the mildest drawback, otherwise damage plus a rough value
//! for side effects (discarding energy costs ~25 damage per energy, poison
//! and stun are worth ~25); end turn.
//!
//! ## Balance and tooling
//!
//! Three ignored tests simulate games with the AI on both sides:
//!
//! - `cargo test balance_report -- --ignored --nocapture`: win rate of each
//!   prebuilt deck against each encounter, then prebuilt vs prebuilt.
//! - `cargo test run_report -- --ignored --nocapture`: whole gauntlets per
//!   prebuilt deck (no retries), with loss reasons.
//! - `cargo test resolve_sweep -- --ignored --nocapture`: pooled win rate of
//!   the prebuilt decks against each encounter at resolve 2-8, for tuning.
//!
//! Current numbers for the greedy AI as the player, pooled over the prebuilt
//! decks: it beats Grove Keeper ~77% of the time, Cinder Duelist ~67%, Storm
//! Tinkerer ~52%, Quarry Baron ~52% and the Tempest Queen ~53%, with wide
//! per-deck spread from type matchups (6% to 99%). Whole gauntlets without
//! retries are cleared 0-9% of the time; the game offers retries and a human
//! plays far better than the greedy AI. Games last about 12 turns (6 each).
//! About 76% end by resolve, 23% because a player ran out of creatures, and
//! 1-2% by decking out. Wild Pack is the weakest prebuilt deck.
//!
//! Resolve is a weak difficulty knob, because many games end by bench-out
//! first; deck contents matter far more. Tuning knobs: encounter decks and
//! resolve, opening hand size, knockout values, weakness multiplier, card
//! stats.
//!
//! `ai_battles_terminate` plays every prebuilt deck against every encounter
//! to check that the rules never deadlock and the AI never picks an illegal
//! action. Prebuilt and encounter decks are tested to be legal and to include
//! what their evolutions evolve from.
//!
//! ## Known gaps and roadmap
//!
//! - **Collection and packs**: every card is unlimited for now. Next steps
//!   are a per-player collection (owned counts limiting deck building), card
//!   rarities, pack opening, and trading/sharing (deck codes from the text
//!   format would be an easy first step).
//! - Searches take the first match; a card picker would let players choose.
//! - Live pointer interaction (drag, hover, clicking in the deck builder,
//!   typing names) is unit tested where possible but needs hands-on
//!   playtesting.
//! - No abilities, tools, stadiums or special energy yet.
//! - Opponents use fixed decks; the gauntlet is a fixed ladder; your deck is
//!   locked for the whole gauntlet.
//! - The bench is 3 slots; with stage 2 lines that's tight. Revisit with the
//!   table layout.
//! - Card text is small at 1280x720; hover zoom compensates. A real font and
//!   card art would help.
//! - Sound reuses the template's button sounds; music is the template track.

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
