#!/usr/bin/env python3
"""Puts one version number behind the name of every file the page loads (?v=...), so that a browser never mixes files of
two versions from its cache. Run after any change in docs/ (tools/build_site.sh does)."""
import hashlib, pathlib, re
D = pathlib.Path(__file__).resolve().parent.parent / "docs"
code = [D / f for f in ("index.html", "app.js", "seat.js", "table.js", "worker.js")]
data = [D / f for f in ("style.css", "engine.wasm", "images.json", "matrix.json")]
NAMES = "|".join(re.escape(f.name) for f in code[1:] + data)
text = {f: re.sub(r"\?v=\w+", "", f.read_text()) for f in code}
v = hashlib.sha256(b"".join([t.encode() for t in text.values()] + [f.read_bytes() for f in data])).hexdigest()[:10]
for f, t in text.items():
    f.write_text(re.sub(rf'(["\'](?:\./)?(?:{NAMES}))(["\'])', rf"\1?v={v}\2", t))
print("version", v)
