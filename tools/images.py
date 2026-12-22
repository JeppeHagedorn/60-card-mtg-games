#!/usr/bin/env python3
"""Scryfall image ids and artists for every card and token -> docs/images.json, in the printings of data/lists where given.
Run after adding a deck or a card; only missing names are looked up (delete the file to start over)."""
import json, pathlib, re, time, urllib.error, urllib.parse, urllib.request
ROOT = pathlib.Path(__file__).resolve().parent.parent
path = ROOT / "docs/images.json"
out = json.loads(path.read_text()) if path.exists() else {}

def call(url, body=None):
    time.sleep(0.12)
    H = {"User-Agent": "decktool/1.0", "Accept": "application/json", "Content-Type": "application/json"}
    try:
        return json.load(urllib.request.urlopen(urllib.request.Request(url, data=body and json.dumps(body).encode(), headers=H), timeout=60))
    except urllib.error.HTTPError as e:
        if e.code == 404: return {"data": []}
        raise

decks = [json.loads(f.read_text()) for f in (ROOT / "data/decks").glob("*.json")]
rules = json.loads((ROOT / "data/cards.json").read_text())
names = {n for d in decks for n in d["cards"]} | set(json.loads((ROOT / "data/pool.json").read_text()))
prints = {}
for f in sorted((ROOT / "data/lists").glob("*.txt")):
    for l in f.read_text().splitlines():
        m = re.match(r"\d+x? (.+?) \((\w+)\) (\S+)", l)
        if m: prints.setdefault(m[1], {"set": m[2].lower(), "collector_number": m[3]})
for ids in ({n: prints[n] for n in names if n in prints}, {n: {"name": n} for n in names}):
    todo = sorted(n for n in ids if n not in out)
    for i in range(0, len(todo), 75):
        for c in call("https://api.scryfall.com/cards/collection", {"identifiers": [ids[n] for n in todo[i:i + 75]]})["data"]:
            n = c["name"] if c["name"] in names else c["name"].split(" // ")[0]
            if n in names: out[n] = [c["id"], c.get("artist", "")]
used = json.dumps({n: rules["cards"].get(n) for n in names})
for n, t in rules["tokens"].items():
    if n in out or f'"{n}"' not in used: continue
    q = f'is:token -is:digital !"{n.split(" ")[0]}" ' + " ".join(f"t:{k}" for k in t["type"].split("— ")[-1].split())
    pt = f' pow={t["pt"][0]} tou={t["pt"][1]}' if "pt" in t else ""
    col = " c=" + (t.get("colors") or "c").lower() if "Creature" in t["type"] else ""
    for query in (q + pt + col, q + pt, q):
        r = call("https://api.scryfall.com/cards/search?" + urllib.parse.urlencode({"q": query, "order": "released"}))["data"]
        if r: out[n] = [r[0]["id"], r[0].get("artist", "")]; print("token", n, "->", r[0]["name"], query); break
path.write_text(json.dumps(dict(sorted(out.items())), separators=(",", ":"), ensure_ascii=False))
print(len(out), "images; missing:", sorted(names - set(out)))
