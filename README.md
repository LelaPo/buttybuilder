# buttybuilder

Оптимизатор улья для **Bee Swarm Simulator** (Beesmas 2026):
5×10 гекс-сетка (`OddUp`), `u64` bitboard-движок на Rust, точная экономика Royal Jelly и Slot-Swapper, **все 204 Hive Combos**, компактный текстовый протокол (DSL) для нейросетей и self-hosted веб-интерфейс.

## Структура

- `crates/bss-core` — ядро: осевые координаты гексов, битовые маски, 46 пчёл, 8 мутаций, каталог комбо, экономика, branch-and-bound солвер и симулятор-верификатор.
- `crates/bss-cli` — Stockfish-подобный CLI (`bees`, `combos`, `scan`, `solve`, `verify`, `stdio`) с форматами `dsl` / `human` / `json`.
- `crates/bss-server` — Axum API + раздача UI на `http://127.0.0.1:8787`.
- `web/` — Vite + Svelte 5 + TypeScript (SVG-шестиугольники, обрезанные по сотам иконки, контуры комбо, пошаговый плеер).
- `data/` — версионируемые `economy.json` и `combos.json`.
- `scripts/` — Python-утилиты `fetch_bee_icons.py` (92 PNG) и `import_combos.py` (204 комбо).

## Запуск

```powershell
# Собрать UI (один раз или после правок web/)
cd web
npm install
npm run build
cd ..

# Запустить сервер -> http://127.0.0.1:8787
cargo run -p bss-server --release
```

## CLI (в том числе для LLM)

```powershell
cargo run -p bss-cli -- bees
cargo run -p bss-cli -- scan --hive "H1:..."
cargo run -p bss-cli -- solve --hive "H1:..." --combos leafy_landmines,explosively_cool --bees MU:2 --remove c1r1 --replace c2r1,c3r1 --format dsl
cargo run -p bss-cli -- stdio
```

## Тесты и обновление данных

```powershell
cargo test --workspace
uv run python scripts/fetch_bee_icons.py
uv run python scripts/import_combos.py --fetch
```

## Источники данных

- Hive Combos: https://hive-combos.mixante.workers.dev/
- Иконки пчёл: Bee Swarm Simulator Wiki (Fandom)