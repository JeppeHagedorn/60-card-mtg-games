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
- The page shows originals and adjusted decks side by side: `beginner.all` in `matrix.json` is one matrix of all 16 beginner decks; `ADJUSTED` in `app.js` pairs them (`golgari2`: strong pilot 58 to 53, fast pilot 53 to 47).
  `docs/table.js` keeps one element per card and matches it between frames by id, else by name: check new frames by stepping and by jumping.
- After a change that moves results, or for a new deck, run `duelsim hands` with all decks of that format again (it writes `data/mulligans.json`),
  and check it with `run DECK,DECK --land-count 2` (the old rule in seat 2).
- The engine comes from edh-pod-sim (commit 0cc0dd8) and has diverged; Lathliss stays as a regression test of the shared rules.
- A person's seat (`src/human.rs`): `is_human` is false in every copy, so the pilots never ask. An effect with a new choice (a target, a card,
  a mode) needs a `choose*` call next to the pilot's `pick_*`; until then the pilot picks for the person. After `halt` the game is
  over and unlogged, but code still runs until it returns: it must not panic. Tests: `a_person_can_take_a_seat` (hints and random moves).
- Reactive play, measured with `run --hold/--counter/--save` against decks without counterspells (6,000 to 8,000 games per number, +-1.2):
  mana kept for a counterspell (`hold`) 0 / 2.5 / 5 / 8: Faeries 19.7 / 28.1 / 27.3 / 27.1, `blue2` 44.0 / 51.3 / 48.8 / 46.8. Being choosy about what to
  counter (`counter`) only loses: 0.5 / 2.2 / 3.5 / 5: Faeries 28.6 / 28.1 / 24.8 / 19.7, `blue2` 51.9 / 51.3 / 45.8 / 34.6. Answering removal with a
  card from hand (`saved`): at most +0.6, within the noise. Bant's `plan` 0 / 10 / 25 / 50: 45.6 / 48.2 / 47.4 / 45.6.
- `pay` may sacrifice permanents, which moves indices in `bf`: look the index up again by id after paying (`unspent` keeps the target itself).
- Tournament lists come from MTGTop8 (`source` in the deck file). Not from MTGGoldfish: its robots.txt excludes AI use.
- `run A,B --off BITS`: the first deck plays without parts of the pilot (`on(p, bit)` in `pilot.rs`), to measure each. Gains at +-1 (12,000 games):
  6 noncreature permanents worth less in hand than in play (Golgari +9.5: its Equipment was never cast), 9 lethal burn in several spells (Burn +5),
  0 mana kept for a Ninja (Faeries +4), 3 real cost of cards that get cheaper (Terror +2.7), 8 a land found is played in the trial (Elves +2.4, Terror +1).
  10 answering a counterspell with another (Faeries +4.7 against Terror, Terror +3.5 back; `contested` is the spell it is about).
  Bits 1, 2, 4, 7, 12 (reactive play) +0.3 to +1 each, 5 and 11 neutral.
- Altar Tron (`paltar`): two Myr Retrievers and Ashnod's Altar loop (`Combo::Altar`). A round costs exactly what it gives, so the loop alone is
  unbounded casts and no mana; mana comes only with Golem Foundry in play. The pieces are found from the card data (`Card::role`), the distance
  to the loop is `altar_eta`. Weight of the plan 1 / 2 / 4 times Bant's: 36.4 / 38.5 / 38.7 against the field. Bit 13 Expedition Map before the land drop
  (`ptron` +2), 14 a Map worth more while the set is incomplete (neutral for `ptron`).
- `matrix --first K`: only the pairs of the first K decks; `hands --only DECK`: only these tables. A long run reads `data/` at the start of every part:
  give it a copy (`--root` or another directory), or an edit changes it halfway.
- `ptron` with its three Breath Weapons in the main deck for Cryogen Relic: 30.2 against 29.9, better against White, Red and Elves, worse against the blue decks and Affinity.
- With unbounded mana the strong pilot chooses without rollouts and repeats an ability 40 times at once (Bant's turn of drawing and casting its deck took
  minutes): same results (400 paired games of `bant3`: +1, -3), 4 times faster. `land_options` tries every land out for the decks with loops: once per kind.
- Pauper strong table (1,000 games per pair): measured before that change.
- Known and left: blockers aren't exchanged to stop lethal trample damage; Fireblast sometimes gives up the last two lands for a creature; no block just to trade at a high life total.
