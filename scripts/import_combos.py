#!/usr/bin/env python3
"""Convert all 204 BSS Hive Combos from https://hive-combos.mixante.workers.dev/
into data/combos.json using our exact OddUp axial coordinate convention.

Usage:
  uv run python scripts/import_combos.py --html scripts/_mixante.html
  # or fetch live directly:
  uv run python scripts/import_combos.py --fetch
"""

from __future__ import annotations

import argparse
import json
import re
import urllib.request
from datetime import date
from pathlib import Path

SOURCE_URL = "https://hive-combos.mixante.workers.dev/"
USER_AGENT = "buttybuilder-combo-importer/0.1 (local pet project)"

# Exact mapping matching crates/bss-core/src/bee.rs
BEE_CODE: dict[str, str] = {
    "Basic": "BS",
    "Bomber": "BM",
    "Brave": "BR",
    "Bumble": "BU",
    "Cool": "CO",
    "Hasty": "HA",
    "Looker": "LK",
    "Rad": "RA",
    "Rascal": "RS",
    "Stubborn": "ST",
    "Bubble": "BB",
    "Bucko": "BK",
    "Commander": "CM",
    "Demo": "DM",
    "Exhausted": "EX",
    "Fire": "FI",
    "Frosty": "FR",
    "Honey": "HN",
    "Rage": "RG",
    "Riley": "RL",
    "Shocked": "SH",
    "Baby": "BA",
    "Carpenter": "CP",
    "Demon": "DN",
    "Diamond": "DI",
    "Lion": "LI",
    "Music": "MU",
    "Ninja": "NJ",
    "Shy": "SY",
    "Buoyant": "BY",
    "Fuzzy": "FZ",
    "Precise": "PR",
    "Spicy": "SP",
    "Tadpole": "TD",
    "Vector": "VC",
    "Bear": "BE",
    "Cobalt": "CB",
    "Crimson": "CR",
    "Digital": "DG",
    "Festive": "FE",
    "Gummy": "GM",
    "Photon": "PH",
    "Puppy": "PU",
    "Tabby": "TB",
    "Vicious": "VI",
    "Windy": "WN",
}

# Exact mapping matching crates/bss-core/src/bee.rs Mutation::from_code
MUTATION_CODE: dict[str, str] = {
    "Ability Rate": "b",
    "Attack": "a",
    "Convert Rate": "c",
    "Critical Chance": "cc",
    "Energy": "e",
    "Gather Amount": "g",
    "Instant Conversion": "ic",
    "Movespeed": "ms",
}


def slugify(name: str) -> str:
    s = name.strip().strip('"').strip("'").lower()
    s = re.sub(r"[^a-z0-9]+", "_", s)
    return s.strip("_") or "combo"


def format_reward(reward: dict | None) -> str:
    if not reward:
        return ""
    amount = reward.get("Amount")
    rtype = str(reward.get("Type", "")).strip()
    if not rtype:
        return ""
    # Split CamelCase like "JellyBeans" -> "Jelly Beans"
    nice_type = re.sub(r"(?<=[a-z])(?=[A-Z])", " ", rtype)
    return f"{amount} {nice_type}" if amount is not None else nice_type


def to_axial_oddup(c: int, r: int) -> tuple[int, int]:
    """Convert 1-based mixante (c, r) to 0-based OddUp axial (q, r_ax).
    Verified: c=1,3,5 are LOWER (row*2); c=2,4 are HIGHER (row*2+1).
    """
    col = c - 1
    row = r - 1
    return (col, row - (col // 2))


def main() -> int:
    parser = argparse.ArgumentParser(description="Import 204 BSS hive combos into data/combos.json")
    src = parser.add_mutually_exclusive_group(required=True)
    src.add_argument("--html", type=Path, help="Path to saved _mixante.html")
    src.add_argument("--fetch", action="store_true", help=f"Fetch live from {SOURCE_URL}")
    parser.add_argument("--out", type=Path, default=Path("data/combos.json"))
    args = parser.parse_args()

    if args.fetch:
        req = urllib.request.Request(SOURCE_URL, headers={"User-Agent": USER_AGENT})
        html = urllib.request.urlopen(req, timeout=30).read().decode("utf-8", errors="replace")
    else:
        html = args.html.read_text(encoding="utf-8")

    js_blocks = re.findall(r"<script[^>]*>(.*?)</script>", html, re.S)
    if not js_blocks:
        raise RuntimeError("no inline <script> found")
    js = js_blocks[0]

    m = re.search(r"const COMBOS = (\[.*?\]);\s*\n", js, re.S)
    if not m:
        raise RuntimeError("could not locate `const COMBOS = [...]`")
    raw_combos = json.loads(m.group(1))

    used_ids: set[str] = set()
    out_combos: list[dict] = []

    for rc in raw_combos:
        raw_name = str(rc["name"]).strip().strip('"')
        game_id = str(rc.get("id", "")).strip()
        cid = slugify(raw_name)
        if cid in used_ids:
            cid = f"{cid}_{game_id.lower()}"
        used_ids.add(cid)

        mut_name = rc.get("mutation")
        mut_code = None
        if mut_name:
            if mut_name not in MUTATION_CODE:
                raise ValueError(f"unknown mutation '{mut_name}' in combo '{raw_name}'")
            mut_code = MUTATION_CODE[mut_name]

        slots = rc["slots"]
        q0, r0 = to_axial_oddup(int(slots[0]["c"]), int(slots[0]["r"]))
        cells = []
        for s in slots:
            bee_name = s["bee"]
            if bee_name not in BEE_CODE:
                raise ValueError(f"unknown bee '{bee_name}' in combo '{raw_name}'")
            q, r_ax = to_axial_oddup(int(s["c"]), int(s["r"]))
            cells.append(
                {
                    "q": q - q0,
                    "r": r_ax - r0,
                    "bee": BEE_CODE[bee_name],
                    "gifted": bool(s.get("gifted", False)),
                    "mutation": mut_code,
                }
            )

        tags = ["beesmas2026"]
        if game_id:
            tags.append(game_id)
        if mut_code:
            tags.append("mutation")
        if any(c["gifted"] for c in cells):
            tags.append("gifted")

        effect = str(rc.get("effect", "")).replace("\n", " · ").strip()

        out_combos.append(
            {
                "id": cid,
                "name": raw_name,
                "tags": tags,
                "bonus": effect,
                "reward": format_reward(rc.get("reward")),
                "cells": cells,
            }
        )

    payload = {
        "schema_version": 1,
        "checked_date": date.today().isoformat(),
        "source": SOURCE_URL,
        "combos": out_combos,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    n_mut = sum(1 for c in out_combos if "mutation" in c["tags"])
    n_gifted = sum(1 for c in out_combos if "gifted" in c["tags"])
    print(f"Wrote {len(out_combos)} combos to {args.out} (gifted={n_gifted}, mutation={n_mut})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())