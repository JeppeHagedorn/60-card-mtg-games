# 60-card-mtg-games

Simulates duels between 60-card Magic decks, to see how a set of beginner decks fares against each other.
Written in Rust; the engine is adapted from a Commander pod simulator.

**[Try it in the browser](https://jeppehagedorn.github.io/60-card-mtg-games/)**: run matchups, edit the decks, step through games.

| slug | deck | cards approximated / different cards |
|---|---|---|
| `green` | #1 ramp | 2 / 13 |
| `red` | #2 aggro and burn | 3 / 13 |
| `white` | #3 go wide | 3 / 14 |
| `black` | #4 recursion and control | 4 / 15 |
| `blue` | #5 control, Hedron Alignment | 3 / 14 |
| `golgari` | #6 voltron and infect | 4 / 17 |
| `orzhov` | #7 aristocrats | 4 / 16 |
| `izzet` | #8 spellslinger, copy loops | 5 / 14 |
| `bant` | #9 defenders, Freed from the Real loops | 6 / 16 |

Pauper, a tab of its own on the page: two own decks and nine lists from tournaments in December 2026 (via MTGTop8).

| slug | deck | cards approximated / different cards | win %, fast / strong pilot | list |
|---|---|---|---|---|
| `prally` | Red: hasty attackers | 1 / 14 | 73 / 67 | Selickij Nikita, 3rd-4th, New Year Tournament 2026, 21 Dec 2026 |
| `pbogles` | Bogles: hexproof and Auras | 3 / 16 | 69 / 70 | QueMario, 2nd, MTGO Challenge 32, 13 Dec 2026 |
| `pwhite` | White: weenies | 2 / 13 | 66 / 66 | Akileo, 1st, Challenger #5 (Infinity420), 21 Dec 2026 |
| `pburn` | Burn: madness | 0 / 12 | 56 / 58 | Edoardonessi, 2nd, IPT The Event Before Christmas, 20 Dec 2026 |
| `pelves` | Elves: mana and big creatures | 4 / 15 | 50 / 50 | Raffaele Squeglia, 1st, LPCaserta Road to Paupergeddon, 21 Dec 2026 |
| `paffinity` | Affinity: Grixis artifacts | 2 / 19 | 47 / 51 | Lorenzo Bachiorri, 1st, IPT The Event Before Christmas, 20 Dec 2026 |
| `paltar` | Altar Tron: Retriever loop | 1 / 22 | 43 / 45 | Jakub Puzio, 1st of 1269, Paupergeddon Winter 2026, 4 Dec 2026 |
| `pterror` | Terror: blue spells and serpents | 3 / 15 | 42 / 38 | Zinov'ev Egor, 2nd, New Year Tournament 2026, 21 Dec 2026 |
| `pfaeries` | Faeries: blue-black control | 2 / 22 | 36 / 37 | BrentJ, 2nd, MTGO Challenge 16, 22 Dec 2026 |
| `pblack` | Black: devotion | 3 / 18 | 36 / 38 | own list |
| `ptron` | Tron: pingers | 3 / 22 | 31 / 31 | own list |

Win %: the average against the others with the default pilot (2,000 games per pair, ±2.2 each) and with Monte Carlo (1,000 per pair, ±3 each). Fast attackers do better here than in
tournaments and the blue decks worse: the pilots look a play or a few turns ahead, which is enough to attack and not to play a reactive game.
Faeries is among the most played decks in real life and near the bottom here. `paltar` won a tournament of 1,269 players and is below average here: against the fast decks it often dies before its loop is ready. Single games, without sideboards. Not included: the combo decks (Balustrade
Spy, Ruby Storm), whose winning turn is a long chain that this pilot wouldn't find. `prally` has 61 cards, as registered.

Variants: `white2` (White as listed on TappedOut), `white3` and `black2` (softer), `blue2`, `bant2` and `bant3` (stronger); see "A fairer field".

## Use
```
cargo build --release
target/release/duelsim matrix green,red,white,black,blue -n 4000   # every deck against every other
target/release/duelsim matrix green,red -n 100 --mc 16             # both sides play with Monte Carlo (slow)
target/release/duelsim run izzet,bant -n 4000                      # one matchup, more detail
target/release/duelsim watch blue,white --seed 5                   # one game, play by play
target/release/duelsim hands green,red,white,black,blue,golgari,orzhov,izzet,bant   # which opening hands to keep (6 min)
target/release/duelsim cards bant                                  # what is exact and what is approximated
cargo test --release
```
The web page is in `docs/` (plain HTML and JavaScript). `tools/build_site.sh` compiles the engine for it, `docs/engine.wasm`,
with the cards and decks inside: run it after changing the engine, a card or a deck. To look at it locally:
`python3 -m http.server -d docs`. `docs/matrix.json` holds the results shown there,
`docs/images.json` the Scryfall ids of the card images (`python3 tools/images.py` after adding a card; the images themselves load from Scryfall).
`docs/table.js` is the card table on which a game plays out; its look and playback come from edh-pod-sim's page.

**Take a seat**: you play the deck at the bottom, the engine the other one. You decide on mulligans, plays, targets, attacks,
blocks, tricks after blocks, instants at the end of the other turn and counterspells; the engine taps your mana and handles some
"may" triggers. `src/human.rs` holds no game: every request plays the game again from its number with your moves so far and stops
at your next decision, which makes undo free. `docs/seat.js` shows the decision.

Both decks are on the play equally often. The same seed always gives the same game.

Add a deck: put the list in `data/lists/SLUG.txt`, run `python3 tools/import_deck.py SLUG --name "..."` (card facts from
Scryfall; `--format pauper` puts it on that tab, `--source` says where the list is from), then describe its new cards in `data/cards.json`. A new format also needs a line in
`FORMATS` in `docs/app.js` and its results under its name in `docs/matrix.json`. Sideboards are stored but not used.

## Results
Win % of the row deck, default pilot, 3,000 games per pair (±1.8 points):

| | green | red | white | black | blue | golgari | orzhov | izzet | bant | mean |
|---|---|---|---|---|---|---|---|---|---|---|
| green | - | 59 | 31 | 28 | 62 | 48 | 52 | 67 | 62 | 51 |
| red | 41 | - | 33 | 39 | 58 | 54 | 40 | 54 | 55 | 47 |
| white | 69 | 67 | - | 62 | 78 | 68 | 61 | 76 | 75 | 69 |
| black | 72 | 61 | 38 | - | 61 | 55 | 56 | 58 | 81 | 60 |
| blue | 38 | 42 | 22 | 39 | - | 40 | 41 | 57 | 60 | 42 |
| golgari | 52 | 46 | 32 | 45 | 60 | - | 56 | 51 | 79 | 53 |
| orzhov | 48 | 60 | 39 | 44 | 59 | 44 | - | 54 | 60 | 51 |
| izzet | 33 | 46 | 24 | 42 | 43 | 49 | 46 | - | 63 | 43 |
| bant | 38 | 45 | 25 | 19 | 40 | 21 | 40 | 37 | - | 33 |

This measures how well each deck does with a simple pilot, not how strong it is in good hands.

Both sides with Monte Carlo (`--mc 16`), at least 400 games per pair (±5 points per matchup, about ±1.7 on the mean):

| | green | red | white | black | blue | golgari | orzhov | izzet | bant | mean |
|---|---|---|---|---|---|---|---|---|---|---|
| green | - | 48 | 31 | 24 | 62 | 43 | 44 | 63 | 62 | 47 |
| red | 52 | - | 39 | 48 | 66 | 54 | 48 | 46 | 58 | 51 |
| white | 69 | 61 | - | 62 | 74 | 57 | 54 | 66 | 70 | 64 |
| black | 76 | 52 | 38 | - | 52 | 48 | 45 | 43 | 80 | 54 |
| blue | 38 | 34 | 26 | 48 | - | 36 | 40 | 40 | 56 | 40 |
| golgari | 57 | 46 | 43 | 52 | 64 | - | 62 | 50 | 79 | 57 |
| orzhov | 56 | 52 | 46 | 55 | 60 | 38 | - | 41 | 58 | 51 |
| izzet | 37 | 54 | 34 | 57 | 60 | 50 | 59 | - | 68 | 52 |
| bant | 38 | 42 | 30 | 20 | 44 | 21 | 42 | 32 | - | 34 |

Monte Carlo beats the default pilot in mirrors (150 games, ±8, before the mulligan tables): green 62%, white 69%, blue 61%, izzet 58%, bant 55%.
With it Izzet gains about 9 points, Red 5 and Golgari 4; Black, White and Green lose 4-6, but White stays first and Bant last.

### A fairer field
`white3` is White's TappedOut list with 2 Angelic Gift for 2 Veteran Swordsmith. `black2` has 2 Gorging Vulture
and 2 Raise Dead for 2 Vampire Nighthawk and 2 Royal Assassin. `blue2` has 2 Cryptic Serpent for 2 Jalum Tome.
`bant2` has 3 Wall of Blossoms and 3 Wall of Omens for 3 Portcullis Vine and 3 Jeskai Barricade; `bant3` also has
4 Hover Barrier for 2 Resolute Watchdog and 2 Scatter to the Winds. Tables with `bant3`; all variants are in `docs/matrix.json`.
Default pilot, 3,000 games per pair (±1.8 points):

| | green | red | white3 | black2 | blue2 | golgari | orzhov | izzet | bant3 | mean |
|---|---|---|---|---|---|---|---|---|---|---|
| green | - | 59 | 51 | 38 | 53 | 48 | 52 | 67 | 52 | 52 |
| red | 41 | - | 48 | 41 | 52 | 54 | 40 | 54 | 44 | 47 |
| white3 | 49 | 52 | - | 57 | 52 | 55 | 53 | 62 | 54 | 54 |
| black2 | 62 | 59 | 43 | - | 46 | 53 | 36 | 53 | 55 | 51 |
| blue2 | 47 | 48 | 48 | 54 | - | 46 | 45 | 64 | 53 | 50 |
| golgari | 52 | 46 | 45 | 47 | 54 | - | 56 | 51 | 68 | 52 |
| orzhov | 48 | 60 | 47 | 64 | 55 | 44 | - | 54 | 52 | 53 |
| izzet | 33 | 46 | 38 | 47 | 36 | 49 | 46 | - | 57 | 44 |
| bant3 | 48 | 56 | 46 | 45 | 47 | 32 | 48 | 43 | - | 46 |

The same with Monte Carlo on both sides, at least 400 games per pair (±5 points):

| | green | red | white3 | black2 | blue2 | golgari | orzhov | izzet | bant3 | mean |
|---|---|---|---|---|---|---|---|---|---|---|
| green | - | 48 | 46 | 30 | 51 | 43 | 44 | 63 | 44 | 46 |
| red | 52 | - | 52 | 46 | 58 | 54 | 48 | 46 | 46 | 50 |
| white3 | 54 | 48 | - | 49 | 50 | 44 | 50 | 50 | 46 | 49 |
| black2 | 70 | 54 | 51 | - | 49 | 48 | 31 | 44 | 56 | 50 |
| blue2 | 49 | 42 | 50 | 51 | - | 35 | 42 | 51 | 47 | 46 |
| golgari | 57 | 46 | 56 | 52 | 65 | - | 62 | 50 | 68 | 57 |
| orzhov | 56 | 52 | 50 | 69 | 58 | 38 | - | 41 | 49 | 52 |
| izzet | 37 | 54 | 50 | 56 | 49 | 50 | 59 | - | 58 | 52 |
| bant3 | 56 | 54 | 54 | 44 | 53 | 32 | 51 | 42 | - | 48 |

`data/pool.json` lists more cards from the maybeboards that are described and can be tried on the web page.

## How it works
- Mulligans (London): each deck has a table of what keeping a hand is worth against another mulligan, by cards in hand, lands,
  castable spells of three mana or less, and who starts. `duelsim hands` measures it: every kind of hand is dealt about equally
  often and played out, and the value of a mulligan is worked back from four cards, which are always kept (the idea is
  from Gex-solver). A hand with one land or with five or more must be clearly better, by 2 points. Against keeping any hand with
  two to five lands this wins 53.4% of mirrors for Green and 52.7% for Red, and makes no measurable difference for the others
  (16,000 games each, ±0.8). An edited deck uses the table of the deck it shares most cards with.
- `data/oracle.json`: card facts. `data/cards.json`: what each card does, as data; `note` says where that differs from the
  real card. Keywords and basic lands are read from the oracle text.
- `src/db.rs` parses both (an unknown word is an error; its enums are the vocabulary), `src/game.rs` has the rules,
  `src/combo.rs` the loops and how close a deck is to one, `src/web.rs` the web page's interface, `src/human.rs` a person's seat, `src/pilot.rs` the decisions.
- The pilot has no deck-specific code. It tries each legal play on a copy of the game and keeps the best score (board,
  mana, cards, life, minus the opponent's and the damage it is exposed to). Copies draw random cards, so it sees neither
  the library order nor the opponent's hand.
- Loops are recognised and resolved in one step, and can be countered: two copy effects with a third (Izzet), Freed from
  the Real on something that makes two or more mana, or on Doorkeeper with unbounded mana, and Whispers of the Muse with buyback.

## What it leaves out
- No full stack: a spell can be countered once, then resolves. The one other response: an instant from hand that saves a creature from removal or damage.
- Instants are cast in your own main phase, as combat tricks after blocks, as counterspells, or at the opponent's end step.
- The pilot looks only one play ahead. It values the pieces of a combo by how close they are to working (Bant's untap
  loops, Hedron Alignment), but doesn't play around cards or bluff.
  Only the Monte Carlo pilot plays the next turns out, for its plays and for which land to play first.
- Protection from a colour stops damage and blocks, but targeting only from a deck of just that colour.
- Single games only, no sideboarding.
