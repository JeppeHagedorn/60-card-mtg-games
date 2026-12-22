# 60-card-mtg-games

Simulates duels between 60-card Magic decks, to see how a set of beginner decks fares against each other.
Written in Rust; the engine is adapted from a Commander pod simulator.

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
target/release/duelsim cards bant                                  # what is exact and what is approximated
cargo test --release
```
Both decks are on the play equally often. The same seed always gives the same game.

Add a deck: put the list in `data/lists/SLUG.txt`, run `python3 tools/import_deck.py SLUG --name "..."` (card facts from
Scryfall), then describe its new cards in `data/cards.json`. Sideboards are stored but not used.

## Results
Win % of the row deck, default pilot, 4,000 games per pair (±1.5 points):

| | green | red | white | black | blue | golgari | orzhov | izzet | bant | mean |
|---|---|---|---|---|---|---|---|---|---|---|
| green | - | 57 | 29 | 28 | 61 | 53 | 50 | 66 | 64 | 51 |
| red | 43 | - | 32 | 35 | 56 | 56 | 39 | 51 | 54 | 46 |
| white | 71 | 68 | - | 60 | 79 | 78 | 64 | 75 | 81 | 72 |
| black | 72 | 65 | 40 | - | 65 | 65 | 57 | 59 | 81 | 63 |
| blue | 39 | 44 | 21 | 36 | - | 53 | 41 | 58 | 63 | 44 |
| golgari | 47 | 44 | 22 | 35 | 47 | - | 45 | 47 | 75 | 45 |
| orzhov | 50 | 62 | 36 | 43 | 59 | 55 | - | 55 | 64 | 53 |
| izzet | 34 | 49 | 25 | 41 | 43 | 53 | 45 | - | 65 | 44 |
| bant | 36 | 46 | 19 | 19 | 37 | 25 | 36 | 35 | - | 32 |

This measures how well each deck does with a simple pilot, not how strong it is in good hands.

<!-- monte carlo results -->

## How it works
- `data/oracle.json`: card facts. `data/cards.json`: what each card does, as data; `note` says where that differs from the
  real card. Keywords and basic lands are read from the oracle text.
- `src/db.rs` parses both (an unknown word is an error; its enums are the vocabulary), `src/game.rs` has the rules,
  `src/combo.rs` the loops, `src/pilot.rs` the decisions.
- The pilot has no deck-specific code. It tries each legal play on a copy of the game and keeps the best score (board,
  mana, cards, life, minus the opponent's and the damage it is exposed to). Copies draw random cards, so it sees neither
  the library order nor the opponent's hand.
- Loops are recognised and resolved in one step, and can be countered: two copy effects with a third (Izzet), Freed from
  the Real on something that makes two or more mana, or on Doorkeeper with unbounded mana, and Whispers of the Muse with buyback.

## What it leaves out
- No full stack: a spell can be countered once, then resolves. Nothing is cast in response to removal.
- Instants are cast in your own main phase, as combat tricks after blocks, as counterspells, or at the opponent's end step.
- The pilot looks only one play ahead. It doesn't plan towards a combo or play around cards, and it never bluffs.
- Single games only, no sideboarding.
