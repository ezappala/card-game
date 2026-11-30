# Card Game

A trading card game built with [Bevy](https://bevyengine.org/). Build 30-card decks from the full card pool (or pick a prebuilt one) and take them through a gauntlet of opponents ending in a boss.

## Requirements

- Rust **nightly**. The repository's `rust-toolchain.toml` selects it automatically if you use `rustup`.
- On Linux, the audio, input and windowing development packages. On Debian/Ubuntu:

  ```sh
  sudo apt-get install libasound2-dev libudev-dev libwayland-dev
  ```

- Optional: the [Bevy CLI](https://github.com/TheBevyFlock/bevy_cli) (`bevy`). You need it for web builds.

## Run

```sh
cargo run
```

This makes a development build with fast incremental compiles and asset hot-reloading. With the Bevy CLI installed you can also run:

| Command | What it does |
|---|---|
| `bevy run` | Development build (same as `cargo run`) |
| `bevy run --release` | Optimized build without dev tools |
| `bevy run web` | Builds for the browser and serves it locally |
| `bevy run --release web` | Optimized web build |

## Controls

- **Mouse**: drag cards from your hand onto creatures or the bench (or onto an opponent's benched creature for Taunting Horn). Click a card for its obvious play, and click the buttons to attack or end your turn.
- **Deck Builder**: click collection cards to add them, click rows in the deck list to remove them, and use Rename/Save/Back/Delete. Type the name, then press Enter.
- **P** or **Esc**: pause (during gameplay).

Saved decks live in `~/.local/share/card-game/decks.txt` on Linux (`~/Library/Application Support/card-game/` on macOS, `%APPDATA%\card-game\` on Windows, browser local storage on the web). Set `CARD_GAME_DATA_DIR` to use another directory.

## Dev shortcuts

These only work in development builds:

- `CARD_GAME_SKIP_TITLE=1 cargo run`: skip the title screen and go straight to the deck picker. Use `=decks` for the deck builder, or `=edit` for its editor.
- `CARD_GAME_AUTOPLAY=1 cargo run`: let the AI pick a prebuilt deck and play your side too.
