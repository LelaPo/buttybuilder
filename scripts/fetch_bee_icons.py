#!/usr/bin/env python3
"""Download all 46 BSS bee icons (normal + gifted) from the Fandom Wiki API.

Output:
  web/public/bees/<CODE>.png
  web/public/bees/<CODE>_gifted.png

Run from repo root:
  uv run python scripts/fetch_bee_icons.py
  uv run python scripts/fetch_bee_icons.py --force
"""

from __future__ import annotations

import argparse
import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

API_URL = "https://bee-swarm-simulator.fandom.com/api.php"
USER_AGENT = "buttybuilder-icon-fetcher/0.1 (local pet project)"

# Exact mapping matching crates/bss-core/src/bee.rs
BEES: list[tuple[str, str]] = [
    # Common (1)
    ("BS", "Basic"),
    # Rare (9)
    ("BM", "Bomber"),
    ("BR", "Brave"),
    ("BU", "Bumble"),
    ("CO", "Cool"),
    ("HA", "Hasty"),
    ("LK", "Looker"),
    ("RA", "Rad"),
    ("RS", "Rascal"),
    ("ST", "Stubborn"),
    # Epic (11)
    ("BB", "Bubble"),
    ("BK", "Bucko"),
    ("CM", "Commander"),
    ("DM", "Demo"),
    ("EX", "Exhausted"),
    ("FI", "Fire"),
    ("FR", "Frosty"),
    ("HN", "Honey"),
    ("RG", "Rage"),
    ("RL", "Riley"),
    ("SH", "Shocked"),
    # Legendary (8)
    ("BA", "Baby"),
    ("CP", "Carpenter"),
    ("DN", "Demon"),
    ("DI", "Diamond"),
    ("LI", "Lion"),
    ("MU", "Music"),
    ("NJ", "Ninja"),
    ("SY", "Shy"),
    # Mythic (6)
    ("BY", "Buoyant"),
    ("FZ", "Fuzzy"),
    ("PR", "Precise"),
    ("SP", "Spicy"),
    ("TD", "Tadpole"),
    ("VC", "Vector"),
    # Event (11)
    ("BE", "Bear"),
    ("CB", "Cobalt"),
    ("CR", "Crimson"),
    ("DG", "Digital"),
    ("FE", "Festive"),
    ("GM", "Gummy"),
    ("PH", "Photon"),
    ("PU", "Puppy"),
    ("TB", "Tabby"),
    ("VI", "Vicious"),
    ("WN", "Windy"),
]


def normal_candidates(name: str) -> list[str]:
    return [
        f"File:{name}Icon.png",
        f"File:{name}BeeIcon.png",
        f"File:{name}_Icon.png",
        f"File:{name}_Bee.png",
    ]


def gifted_candidates(name: str) -> list[str]:
    return [
        f"File:{name}IconGifted.png",
        f"File:{name}GiftedIcon.png",
        f"File:{name}Icon_Gifted.png",
        f"File:Gifted{name}Icon.png",
        f"File:Gifted_{name}_Icon.png",
        f"File:Gifted_{name}_Bee.png",
    ]


def fetch_json(params: dict[str, str]) -> dict:
    url = f"{API_URL}?{urllib.parse.urlencode(params)}"
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.loads(resp.read().decode("utf-8"))


def resolve_urls(titles: list[str]) -> dict[str, str]:
    """Query MediaWiki imageinfo in batches of 40 and return {canonical_or_requested_title: url}."""
    found: dict[str, str] = {}
    batch_size = 40
    for i in range(0, len(titles), batch_size):
        chunk = titles[i : i + batch_size]
        data = fetch_json(
            {
                "action": "query",
                "titles": "|".join(chunk),
                "prop": "imageinfo",
                "iiprop": "url",
                "iiurlwidth": "128",
                "format": "json",
            }
        )
        query = data.get("query", {})
        norm_map = {
            n["to"]: n["from"] for n in query.get("normalized", [])
        }
        pages = query.get("pages", {})
        for page in pages.values():
            if "missing" in page:
                continue
            ii = page.get("imageinfo")
            if not ii:
                continue
            info = ii[0]
            url = info.get("thumburl") or info.get("url")
            if not url:
                continue
            title = page["title"]
            found[title] = url
            if title in norm_map:
                found[norm_map[title]] = url
        time.sleep(0.15)
    return found


def download_file(url: str, dest: Path) -> None:
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=30) as resp:
        raw = resp.read()
    if len(raw) < 100 or not raw.startswith(b"\x89PNG"):
        # Fandom sometimes serves WebP unless png format is requested; accept valid image bytes anyway.
        if len(raw) < 100:
            raise ValueError(f"suspiciously small response ({len(raw)} bytes)")
    dest.write_bytes(raw)


def main() -> int:
    parser = argparse.ArgumentParser(description="Fetch BSS bee PNG icons from Fandom Wiki")
    parser.add_argument(
        "--out",
        type=Path,
        default=Path("web/public/bees"),
        help="Output directory (default: web/public/bees)",
    )
    parser.add_argument(
        "--force",
        action="store_true",
        help="Re-download files even if they already exist",
    )
    args = parser.parse_args()

    out_dir: Path = args.out
    out_dir.mkdir(parents=True, exist_ok=True)

    all_titles: list[str] = []
    for _, name in BEES:
        all_titles.extend(normal_candidates(name))
        all_titles.extend(gifted_candidates(name))
    # Deduplicate preserving order
    unique_titles = list(dict.fromkeys(all_titles))

    print(f"Querying wiki API for {len(BEES)} bees ({len(unique_titles)} candidate titles)...")
    try:
        resolved = resolve_urls(unique_titles)
    except urllib.error.URLError as exc:
        print(f"ERR wiki API request failed: {exc}", file=sys.stderr)
        return 1

    print(f"Resolved {len(resolved)} matching image URLs.")

    downloaded = 0
    skipped = 0
    missing: list[str] = []

    for code, name in BEES:
        for is_gifted, cands in [
            (False, normal_candidates(name)),
            (True, gifted_candidates(name)),
        ]:
            suffix = "_gifted" if is_gifted else ""
            dest = out_dir / f"{code}{suffix}.png"
            if dest.exists() and not args.force:
                skipped += 1
                continue

            url = None
            for title in cands:
                if title in resolved:
                    url = resolved[title]
                    break

            if not url:
                missing.append(f"{code}{suffix} ({name})")
                continue

            try:
                download_file(url, dest)
                downloaded += 1
                print(f"  OK  {dest.name} <- {name}{' (Gifted)' if is_gifted else ''}")
            except Exception as exc:
                missing.append(f"{code}{suffix} ({name}: {exc})")
            time.sleep(0.05)

    print(f"\nDone: downloaded={downloaded}, skipped={skipped}, missing={len(missing)}")
    if missing:
        print("Missing icons (UI falls back to text/normal icon):")
        for item in missing:
            print(f"  - {item}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())