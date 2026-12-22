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
`python3 -m http.server -d docs`. `docs/matrix.json` holds the results shown there.

Both decks are on the play equally often. The same seed always gives the same game.

Add a deck: put the list in `data/lists/SLUG.txt`, run `python3 tools/import_deck.py SLUG --name "..."` (card facts from
Scryfall), then describe its new cards in `data/cards.json`. Sideboards are stored but not used.

## Results
Win % of the row deck, default pilot, 4,000 games per pair (±1.5 points):

| | green | red | white | black | blue | golgari | orzhov | izzet | bant | mean |
|---|---|---|---|---|---|---|---|---|---|---|
| green | - | 57 | 33 | 32 | 62 | 57 | 55 | 64 | 62 | 53 |
| red | 43 | - | 36 | 39 | 58 | 62 | 42 | 53 | 56 | 48 |
| white | 67 | 64 | - | 60 | 77 | 79 | 65 | 75 | 77 | 71 |
| black | 68 | 61 | 40 | - | 64 | 67 | 57 | 56 | 79 | 62 |
| blue | 38 | 42 | 23 | 36 | - | 55 | 41 | 55 | 62 | 44 |
| golgari | 43 | 38 | 21 | 33 | 45 | - | 42 | 43 | 72 | 42 |
| orzhov | 45 | 58 | 35 | 43 | 59 | 58 | - | 54 | 62 | 52 |
| izzet | 36 | 47 | 25 | 44 | 45 | 57 | 46 | - | 64 | 46 |
| bant | 38 | 44 | 23 | 21 | 38 | 28 | 38 | 36 | - | 33 |

This measures how well each deck does with a simple pilot, not how strong it is in good hands.

Both sides with Monte Carlo (`--mc 16`), 60 games per pair (±13 points per matchup, about ±4.5 on the mean):

| | green | red | white | black | blue | golgari | orzhov | izzet | bant | mean |
|---|---|---|---|---|---|---|---|---|---|---|
| green | - | 42 | 33 | 27 | 57 | 33 | 50 | 60 | 73 | 47 |
| red | 58 | - | 33 | 37 | 65 | 40 | 45 | 40 | 55 | 47 |
| white | 67 | 67 | - | 53 | 80 | 62 | 65 | 57 | 80 | 66 |
| black | 73 | 63 | 47 | - | 50 | 43 | 50 | 33 | 83 | 55 |
| blue | 43 | 35 | 20 | 50 | - | 40 | 35 | 35 | 53 | 39 |
| golgari | 67 | 60 | 38 | 57 | 60 | - | 63 | 43 | 72 | 58 |
| orzhov | 50 | 55 | 35 | 50 | 65 | 37 | - | 40 | 70 | 50 |
| izzet | 40 | 60 | 43 | 67 | 65 | 57 | 60 | - | 65 | 57 |
| bant | 27 | 45 | 20 | 17 | 47 | 28 | 30 | 35 | - | 31 |

Monte Carlo beats the default pilot in mirrors (150 games, ±8): green 62%, white 69%, blue 61%, izzet 58%, bant 55%.
With it Golgari and Izzet gain about 12 points and White and Black lose 6-8, but White stays first and Bant last.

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
  `src/combo.rs` the loops and how close a deck is to one, `src/web.rs` the web page's interface, `src/pilot.rs` the decisions.
- The pilot has no deck-specific code. It tries each legal play on a copy of the game and keeps the best score (board,
  mana, cards, life, minus the opponent's and the damage it is exposed to). Copies draw random cards, so it sees neither
  the library order nor the opponent's hand.
- Loops are recognised and resolved in one step, and can be countered: two copy effects with a third (Izzet), Freed from
  the Real on something that makes two or more mana, or on Doorkeeper with unbounded mana, and Whispers of the Muse with buyback.

## What it leaves out
- No full stack: a spell can be countered once, then resolves. Nothing is cast in response to removal.
- Instants are cast in your own main phase, as combat tricks after blocks, as counterspells, or at the opponent's end step.
- The pilot looks only one play ahead. It values the pieces of a combo by how close they are to working (Bant's untap
  loops, Hedron Alignment), but doesn't plan several turns, play around cards or bluff.
- Single games only, no sideboarding.
