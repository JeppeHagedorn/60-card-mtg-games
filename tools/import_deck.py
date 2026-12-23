#!/usr/bin/env python3
"""Import a plain-text decklist: python3 tools/import_deck.py SLUG [--name "Green ramp"]

Reads data/lists/SLUG.txt ("4 Card Name (SET) 123", then optionally "SIDEBOARD:"), writes data/decks/SLUG.json and
merges the card facts (cost, type, P/T, oracle text) from Scryfall into data/oracle.json.
Card behaviour is hand-mapped in data/cards.json. The sideboard is only stored: the simulator plays single games.
"""
import argparse, json, pathlib, re, urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
ap = argparse.ArgumentParser()
ap.add_argument("slug"); ap.add_argument("--name", default=""); ap.add_argument("--tribe", default=""); ap.add_argument("--format", default="", help="the tab on the page: pauper, ... (default: beginner decks)"); ap.add_argument("--source", default="", help="who played it, where, when")
a = ap.parse_args()
main, side = {}, {}
into = main
for line in (ROOT / f"data/lists/{a.slug}.txt").read_text().splitlines():
    line = line.strip()
    if line.upper().startswith("SIDEBOARD"):
        into = side
    elif line:
        m = re.fullmatch(r"(\d+)x? (.+?)(?: \([A-Z0-9]+\) \S+)?(?: \*F\*)?", line)
        assert m, f"can't read: {line}"
        name = m[2].split(" // ")[0]
        into[name] = into.get(name, 0) + int(m[1])
total = sum(main.values())
assert total >= 60, f"{total} cards"

names = sorted({*main, *side})
req = urllib.request.Request("https://api.scryfall.com/cards/collection",
                             json.dumps({"identifiers": [{"name": n} for n in names]}).encode(),
                             {"Content-Type": "application/json", "Accept": "application/json", "User-Agent": "decktool/1.0"})
r = json.load(urllib.request.urlopen(req, timeout=60))
assert not r["not_found"], r["not_found"]
path = ROOT / "data/oracle.json"
oracle = json.loads(path.read_text()) if path.exists() else {}
found = set()
faces = []
for c in r["data"]:
    fs = c.get("card_faces", [c])
    found.add(fs[0]["name"])
    faces += fs
for c in faces:  # a double-faced card is two entries; the mapping's "back" joins them
    oracle[c["name"]] = {k: v for k, v in dict(cost=c.get("mana_cost", ""), type=c["type_line"], power=c.get("power"),
                         toughness=c.get("toughness"), loyalty=c.get("loyalty"), text=c.get("oracle_text", ""),
                         colors="".join(c.get("color_indicator", [])) or None).items() if v is not None}
assert found == set(names), found ^ set(names)
deck = dict(name=a.name or a.slug, tribe=a.tribe, cards=dict(sorted(main.items())))
if a.format:
    deck["format"] = a.format
if a.source:
    deck["source"] = a.source
if side:
    deck["sideboard"] = dict(sorted(side.items()))
(ROOT / f"data/decks/{a.slug}.json").write_text(json.dumps(deck, indent=1, ensure_ascii=False) + "\n")
path.write_text(json.dumps(dict(sorted(oracle.items())), indent=1, ensure_ascii=False) + "\n")
print(a.slug, total, "cards,", sum(side.values()), "in the sideboard")
