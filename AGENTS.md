# AGENTS.md

Guidance for coding agents working on this repository.

## What this is

A Bevy 0.20 trading card game. Pokemon TCG-style battles with player-built 30-card decks, a deck builder with saved decks, prebuilt decks, and a gauntlet of AI opponents ending in a boss, with Balatro-style card animation. Every player owns every card for now; packs, collections and trading are planned. It started from the `bevy_new_2d` template.

**The design document is the crate-level `//!` doc comment at the top of `src/lib.rs`.** It is the single source of truth for rules, run structure, architecture, animation and balance. Read it before making non-trivial changes. Update it in the same change whenever you alter any of those areas. Exact card stats belong in `src/rules/card.rs`; the doc records intent and structure.

## Commands

The toolchain is nightly (`rust-toolchain.toml`). CI (`.github/workflows/ci.yaml`) treats warnings as errors, so check with the same flags:

```sh
cargo fmt --all -- --check
RUSTFLAGS="-Dwarnings" cargo clippy --workspace --all-targets --all-features
RUSTDOCFLAGS="-Dwarnings" cargo doc --workspace --all-features --document-private-items --no-deps
cargo test
# Web build check (needs the wasm32-unknown-unknown target):
RUSTFLAGS='--cfg getrandom_backend="wasm_js"' cargo check --config 'profile.web.inherits="dev"' \
  --no-default-features --features dev --target wasm32-unknown-unknown
```

Balance reports are ignored tests that play AI-vs-AI games:

```sh
cargo test balance_report -- --ignored --nocapture   # prebuilt decks vs encounters and each other
cargo test run_report -- --ignored --nocapture       # whole gauntlets, with loss reasons
cargo test resolve_sweep -- --ignored --nocapture    # encounter difficulty vs resolve
```

After changing cards, encounters, prebuilt decks or the AI, rerun them and update the numbers in the `lib.rs` doc.

## Layout

```text
src/rules/   Pure game logic. No Bevy imports. Unit tested.
  element.rs   Elements, cost payment (can_pay / missing).
  card.rs      CardId enum -> &'static CardDef (card_ids!/creature!/trainer!/atk! macros), save keys.
  battle.rs    BattleState, Action, Event, validation and resolution.
  deck.rs      Deck rules (30 cards, 3 copies), prebuilt decks, save-file text format.
  ai.rs        Greedy opponent plus balance reports.
  run.rs       Gauntlet encounters, RunState.
src/save.rs  Platform storage: data-dir file on native, localStorage on web.
src/game/    Bevy presentation of the card table, deck picker and deck builder.
  mod.rs       Plugin, RunPhase sub-state, Run resource, camera, TableSet ordering.
  library.rs   DeckLibrary resource (saved decks), DeckRef.
  shelf.rs     Paged shelf of deck boxes, shared by the deck picker and builder.
  gauntlet.rs  Deck picker, opponent preview, victory/defeat screens.
  builder.rs   Deck builder (Screen::Decks): shelf and editor views.
  board.rs     Battle resource; input -> Action; AI pacing; events -> juice.
  layout.rs    BattleState -> CardTarget per card; drop/click -> Action mapping.
  anim.rs      Springs, flips, juice, shadows, popups, depth-sort workaround.
  backdrop.rs  Turn-reactive table background (bright on your turn, dim on the AI's).
  card_view.rs Card entity spawning (face, back, procedural critter art).
  input.rs     Pointer hover/drag/click hit-testing.
  buttons.rs   In-world buttons.
  hud.rs       Stats, resolve pips, attack/end-turn buttons, log, hints.
  shapes.rs    Procedural textures (rounded rect, circle, shadow, glow).
  style.rs     Palette, sizes, text helpers.
src/screens, src/menus, src/theme, audio.rs, asset_tracking.rs, dev_tools.rs
             Template code: splash/title/loading screens, menus, UI widgets.
```

## Architectural rules

- **`src/rules` must stay Bevy-free.** It is plain Rust so it can be tested directly.
- **Only `BattleState::apply` mutates a battle.** `legal_actions()` is derived from `validate()`, so the UI, AI and rules can't disagree. New actions need both validation and resolution, plus tests.
- **Never set a card's `Transform` directly.** Layout writes a `CardTarget` every frame from the `BattleState`; `Motion` springs toward it. Rule changes then animate automatically. Use rule `Event`s only for extra feedback (juice, popups, sounds).
- **Every physical card has a stable `CardUid` for the whole battle**, mapped to exactly one entity in `Battle::entities`.
- **Z conventions:** local z offsets inside a card stay in `0.0..1.0`, and card root z values differ by at least 1. Zone z bases are in `layout.rs`. Hover is 850, drag 900, HUD 940-950, popups 980. The camera clips at ±1000.
- **Everything in battle is in world space** in a fixed 1280x720 design space (`style::DESIGN_SIZE`, camera `ScalingMode::AutoMin`). Battle doesn't use Bevy UI; menus do.
- **System order:** `TableSet` chains `Input -> Logic -> Layout -> Animate -> Visuals` inside `AppSystems::Update`, gated by `PausableSystems` and `Screen::Gameplay` or `Screen::Decks`.
- **Dev-only behavior** goes behind `#[cfg(feature = "dev")]` (see `dev_tools.rs`: `CARD_GAME_SKIP_TITLE=1|decks|edit`, `CARD_GAME_AUTOPLAY`).
- **Saved decks** are identified by `CardId::key()` (the card's name, lowercased, alphanumerics only). Renaming a card drops it from players' saved decks.

## Bevy 0.20 notes

- The skills in `.agents/skills/` describe **Bevy 0.19**. Some APIs differ in 0.20. When in doubt, read the actual source in `~/.cargo/registry/src/*/bevy_*-0.20.1/`. Differences hit so far:
  - Picking events are `PointerClick`, `PointerOver` and so on, not `Pointer<Click>`.
  - Events are `Message`/`MessageWriter`.
  - `Text2dShadow` is in `bevy::sprite`; `TextBounds` and `FontSize` are in `bevy::text`.
  - `TextFont::font_size` is a `FontSize` (for example `FontSize::Px(..)`).
  - `Extent3d`/`TextureFormat` live in `bevy::render::render_resource`; `RenderAssetUsages` lives in `bevy::asset`.
- **Sprite depth-sorting bug.** In 0.20, `Sprite`s render as retained `Mesh2d`s whose transparent sort key only updates on re-specialization, not when z changes; `Text2d` sorts fresh every frame. `anim.rs::refresh_depth_sorting` marks `Mesh2d` changed on a card's descendants when its z changes. Keep it, and add a `SortedZ` component to any new entity tree whose z moves. Symptom if it breaks: cards lose their text after moving between zones.
- **Avoid writing `Sprite` every frame.** Each change re-resolves the sprite material. Use `set_if_neq`, or only write on change.
- **World-space text** is rasterized at 2x size with a 0.5 scale (`style::text2d`) so zoomed cards stay crisp. Use the helpers rather than spawning `Text2d` directly.
- Template code uses `bsn!` scenes; the card table mostly uses plain bundles with `ChildOf`, because it needs entity ids back. Both are fine.

## Adding content

**A new card:**
1. Add a `Variant => STATIC_NAME` line to the `card_ids!` list in `card.rs` (this generates `CardId`, `CardId::ALL` and `CardId::def()`).
2. Define the `static` with the `creature!`, `trainer!` and `atk!` macros (or a plain `CardDef` for energy).
3. If it introduces a new effect, add the effect variant (with `describe`/`short` text) and handle it in `battle.rs` (validation and resolution; damage modifiers go in `attack_preview`), `ai.rs` (`useful_trainer`, `side_effect_value`), `card_view.rs` (trainer glyph) and `board.rs` (feedback).

Existing tests check that evolution lines, energy lookups and save keys are consistent. Card names must stay unique, because save keys come from names.

**A new encounter or prebuilt deck:** edit `ENCOUNTERS` in `run.rs` or `PREBUILT` in `deck.rs`. Decks are `(count, CardId)` lists. Tests enforce that each is a legal 30-card deck and contains what its evolutions evolve from.

**Rule changes:** watch for loops. `ai_battles_terminate` plays every prebuilt deck against every encounter to catch deadlocks and illegal AI actions. Test fixtures need enough cards: players draw 7 and then 1 per turn, and an empty deck at draw time loses.

## Verifying visually

Run with `CARD_GAME_SKIP_TITLE=1 CARD_GAME_AUTOPLAY=1 cargo run` to watch full runs hands-free, and screenshot the window. On the maintainer's Hyprland desktop:

```sh
hyprctl clients -j    # find the "Card Game" window geometry
grim -g "X,Y WxH" shot.png
```

Cursor warps (`hyprctl dispatch movecursor`) do **not** reach the game window, so hover and drag can't be exercised that way. Cover input logic with unit tests (see `layout.rs` and `anim.rs` tests) and ask the user to playtest.

Stop the game with `pkill -x card-game`. Don't use `pkill -f`: it matches your own shell command.
