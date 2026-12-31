# buttybuilder

[Русская версия](README.ru.md)

A mathematical hive optimizer and planner for **Bee Swarm Simulator** (Beesmas 2026):
5×10 `OddUp` hexagonal grid, `u64` bitboard solver in Rust, accurate Royal Jelly odds and escalating Slot-Swapper pricing, all **204 Hive Combos**, a token-efficient DSL for LLMs, and a single-file portable web UI.

## Features

- **Exact `u64` Bitboard Solver (`bss-core`)**
  - True flat-top axial hex geometry (`OddUp`, verified against the in-game hive).
  - Strictly non-overlapping Hive Combos — no bee is ever shared between two combos.
  - Auto-preserves already active combos (unless you explicitly mark a slot for removal).
  - Joint optimization for **target combos + minimum bee counts + forced removals**.
  - Slot-Swapper cycle math (length-*k* cycles cost *k − 1* swappers) + automatic RJ cycle breaking when rolling is cheaper than spending a swapper.
  - Value-aware **auto-replace** suggestions (`Rare` / `Epic` / `Legendary`) that protect Event, Common, gifted, and mutated bees by default.
  - Every generated plan is verified by a step-by-step simulator before output.
- **Single Portable Executable (`bss-server`)**
  - Built frontend and default data are embedded right into the binary — download, run, and it opens `http://127.0.0.1:8787` in your browser.
  - Optional external `data/economy.json` and `data/combos.json` next to the binary override embedded defaults.
  - Pass `--no-open` to skip launching the browser.
- **Modern Interactive Web UI (`web/`)**
  - Drag-paint with **LMB**, erase with **RMB**, toggle gifted with **Shift+LMB**.
  - Live non-overlapping combo detection with glowing outer contours.
  - Step-by-step plan playback with curved motion-blur swap animations and **Auto-play**.
  - LocalStorage autosave, named build presets, and JSON import/export.
- **LLM-Friendly CLI (`bss-cli`)**
  - Ultra-compact `H1:` hive notation and `SW` / `RJ` / `MT` plan DSL (~130 tokens for a full 50-bee hive).
  - Subcommands: `bees`, `combos`, `scan`, `solve`, `verify`, `stdio` (Stockfish-style loop).

## Quick Start (Prebuilt Binary)

1. Download `buttybuilder-windows-x86_64.exe` (or the Linux binary) from the [Releases](../../releases) page.
2. Run it — your browser will open automatically at `http://127.0.0.1:8787`.

## Build from Source

```bash
# 1. Build frontend (embedded into bss-server at compile time)
cd web
npm ci
npm run build
cd ..

# 2. Run tests & build release binaries
cargo test --workspace
cargo build --release -p bss-server -p bss-cli
```

## CLI Examples

```bash
bss-cli bees
bss-cli combos
bss-cli scan --hive "H1:..."
bss-cli solve --hive "H1:..." --combos leafy_landmines,explosively_cool --bees MU:2 --remove c1r1 --replace c2r1,c3r1 --format dsl
bss-cli stdio
```

## Refreshing Data

```bash
uv run python scripts/fetch_bee_icons.py
uv run python scripts/import_combos.py --fetch
```

## Credits

- **Hive Combo data**: [hive-combos.mixante.workers.dev](https://hive-combos.mixante.workers.dev/)
- **Bee icons**: [Bee Swarm Simulator Wiki (Fandom)](https://bee-swarm-simulator.fandom.com/)
- *Bee Swarm Simulator* is created by Onett. This is a non-commercial fan project.

## License

[MIT](LICENSE)