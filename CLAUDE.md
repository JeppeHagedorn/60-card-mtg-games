# Developer notes
- See README.md for the design. Tests: `cargo test --release` (rules on hand-made positions, 60 cards conserved, repeatability).
- New deck: `data/lists/SLUG.txt`, then `python3 tools/import_deck.py SLUG --name ...`, map its cards in `data/cards.json`;
  `duelsim cards SLUG` lists what is missing. Look at the oracle text in `data/oracle.json`; never map from memory.
  Every deviation goes in the card's `note`.
- A rule that any card needs goes in the engine generally (an `Fx`, `Ev`, `Cond`...), with a test.
- Copies made to try something (`probe`, `determinized`) must set `hidden`: they draw random cards, never the real ones,
  and must not see an opponent's counterspell.
- Pilot changes: measure them on thousands of games, in mirrors (`--flat`, `--life-a` are the pattern) or against the
  previous binary on the same seeds. Read games with `watch` first: that is how most pilot bugs were found.
- Tried without gain: a penalty for having less mana than the hand needs; other life weights than 4.2; valuing Hedron
  Alignment's zones or Jalum Tome more (Blue loses more: it must first survive);
  a fixed preference for playing bounce lands early (Orzhov loses 2 points); the turns-until-the-loop estimate in `combo_eta`
  is neutral for the default pilot.
- Maybeboard cards no deck plays: `data/pool.json` (they need `oracle.json` and `cards.json` entries).
- The page: `tools/build_site.sh` after any change to `src/` or `data/`, then check it in a browser. New deck: also add it to
  `DECKS` in `src/web.rs` and to `docs/matrix.json`, and run `tools/images.py`.
- After any change in `docs/` run `python3 tools/stamp.py`: every file is loaded with `?v=...`, or browsers mix cached old files with new ones.
- Formats are tabs: `"format"` in the deck file (none: beginner), `FORMATS` in `app.js`, one key each in `matrix.json`. Slugs without hyphens (the URL).
- The page shows originals and adjusted decks side by side: `beginner.all` in `matrix.json` is one matrix of all 15 beginner decks; `ADJUSTED` in `app.js` pairs them.
  `docs/table.js` keeps one element per card and matches it between frames by id, else by name: check new frames by stepping and by jumping.
- After a change that moves results, or for a new deck, run `duelsim hands` with all decks of that format again (it writes `data/mulligans.json`),
  and check it with `run DECK,DECK --land-count 2` (the old rule in seat 2).
- The engine comes from edh-pod-sim (commit 0cc0dd8) and has diverged; Lathliss stays as a regression test of the shared rules.
- A person's seat (`src/human.rs`): `is_human` is false in every copy, so the pilots never ask. An effect with a new choice (a target, a card,
  a mode) needs a `choose*` call next to the pilot's `pick_*`; until then the pilot picks for the person. After `halt` the game is
  over and unlogged, but code still runs until it returns: it must not panic. Tests: `a_person_can_take_a_seat` (hints and random moves).
