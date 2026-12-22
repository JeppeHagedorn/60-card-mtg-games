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
- Tried without gain: a penalty for having less mana than the hand needs; other life weights than 4.2.
- The engine comes from edh-pod-sim (commit 0cc0dd8) and has diverged; Lathliss stays as a regression test of the shared rules.
