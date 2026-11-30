# Card Game

A trading-card deckbuilder built with [Bevy](https://bevyengine.org/).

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

- **Mouse**: drag cards from your hand onto creatures, the bench or the market. Click market cards to buy them, and click the buttons to attack or end your turn.
- **P** or **Esc**: pause.

## Dev shortcuts

These only work in development builds:

- `CARD_GAME_SKIP_TITLE=1 cargo run`: skip the title screen and start a run immediately.
- `CARD_GAME_AUTOPLAY=1 cargo run`: let the AI play your side too, including reward picks.
