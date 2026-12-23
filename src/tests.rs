//! Rules tests on hand-made positions. Player 0 is active, in the first main phase, with an empty hand.
use crate::combo::Combo;
use crate::db::*;
use crate::game::*;
use std::sync::OnceLock;

fn db() -> &'static Db {
    static D: OnceLock<Db> = OnceLock::new();
    D.get_or_init(|| Db::load(".", &["lathliss".to_string()]).unwrap())
}
const DECKS: [&str; 22] = ["bant", "black", "blue", "golgari", "green", "izzet", "orzhov", "red", "white", "white2", "blue2", "ptron", "pblack",
    "pwhite", "pburn", "paffinity", "pelves", "pfaeries", "pterror", "prally", "pbogles", "paltar"];
fn db60() -> &'static Db {
    static D: OnceLock<Db> = OnceLock::new();
    D.get_or_init(|| Db::load(".", &DECKS.map(String::from)).unwrap())
}
fn set() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(|| Settings::default())
}
struct T(Game);
impl T {
    fn new() -> T {
        let mut g = Game::new(db(), set(), &[0, 0, 0, 0], 7);
        g.turn = 1;
        g.pl[0].land_drops = 1;
        T(g)
    }
    /// a 60-card duel: player 0 with the first deck
    fn duel(a: &str, b: &str) -> T {
        let id = |n: &str| DECKS.iter().position(|d| *d == n).unwrap();
        let mut g = Game::new(db60(), set(), &[id(a), id(b)], 7);
        g.turn = 1;
        g.pl[0].land_drops = 1;
        T(g)
    }
    fn gy(&mut self, p: u8, name: &str) {
        let c = self.c(name);
        self.0.pl[p as usize].gy.push(c);
    }
    fn aim(&mut self, id: u32) {
        assert!(self.0.legal(0, Action::Aim(From::Hand(0), id)), "not castable");
        self.0.act(0, Action::Aim(From::Hand(0), id));
    }
    fn use_act(&mut self, id: u32, k: u8) {
        assert!(self.0.legal(0, Action::Ability(id, k)), "not usable");
        self.0.act(0, Action::Ability(id, k));
    }
    fn at(&self, id: u32) -> &Perm {
        &self.0.bf[self.0.idx(id).unwrap()]
    }
    fn c(&self, n: &str) -> CardId {
        *self.0.db.index.get(n).unwrap_or_else(|| panic!("{n}"))
    }
    /// n permanents, no longer summoning sick, enter triggers dropped
    fn put(&mut self, p: u8, name: &str, n: usize) -> u32 {
        let c = self.c(name);
        let mut id = 0;
        for _ in 0..n {
            id = self.0.enter(c, p, p, 1, false, false, None);
            self.0.drop_triggers();
            let i = self.0.idx(id).unwrap();
            self.0.bf[i].sick = false;
            self.0.bf[i].tapped = false;
        }
        self.0.refresh();
        id
    }
    fn hand(&mut self, p: u8, name: &str) {
        let c = self.c(name);
        self.0.pl[p as usize].hand.push(c);
    }
    fn cast(&mut self, x: i32) {
        assert!(self.0.legal(0, Action::Cast(From::Hand(0), x)), "not castable");
        self.0.act(0, Action::Cast(From::Hand(0), x));
    }
    fn n(&self, p: u8, name: &str) -> usize {
        self.0.bf.iter().filter(|m| m.ctrl == p && m.card == self.c(name)).count()
    }
    fn pt(&self, id: u32) -> (i32, i32) {
        let m = &self.0.bf[self.0.idx(id).unwrap()];
        (m.p, m.t)
    }
    fn untapped(&self, p: u8) -> usize {
        self.0.bf.iter().filter(|m| m.ctrl == p && !m.tapped).count()
    }
    fn hit(&mut self, att: &[(u32, u8)]) {
        self.0.phase = Phase::Combat;
        self.0.combats(Some(att.to_vec()));
    }
    fn life(&self, p: usize) -> i32 {
        self.0.pl[p].life
    }
}

#[test]
fn lathliss_makes_a_token_for_nontoken_dragons_only() {
    let mut t = T::new();
    t.put(0, "Lathliss, Dragon Queen", 1);
    t.put(0, "Mountain", 5);
    t.hand(0, "Rapacious Dragon");
    t.cast(0);
    assert_eq!(t.n(0, "Dragon 5/5"), 1);
    assert_eq!(t.n(0, "Treasure"), 2);
}
#[test]
fn colourless_mana_pays_generic_only() {
    let mut t = T::new();
    t.put(0, "Sol Ring", 1);
    t.put(0, "Mountain", 1);
    t.hand(0, "Leyline Tyrant"); // 2RR
    assert!(!t.0.legal(0, Action::Cast(From::Hand(0), 0)));
    t.put(0, "Mountain", 1);
    t.cast(0);
    assert_eq!(t.n(0, "Leyline Tyrant"), 1);
    assert_eq!(t.untapped(0), 1);
}
#[test]
fn treasure_is_used_last_and_goes_away() {
    let mut t = T::new();
    t.put(0, "Mountain", 1);
    t.put(0, "Treasure", 2);
    t.hand(0, "Dragonlord's Servant");
    t.cast(0);
    assert_eq!(t.n(0, "Treasure"), 1);
}
#[test]
fn cost_reductions_stack_but_not_below_the_coloured_part() {
    let mut t = T::new();
    t.put(0, "Dragonspeaker Shaman", 1);
    t.put(0, "Dragonlord's Servant", 1);
    let (c, f) = (t.c("Thunderbreak Regent"), From::Hand(0));
    assert_eq!(t.0.spell_cost(0, c, f, 0).mv(), 2);
    assert_eq!(t.0.spell_cost(0, t.c("Anger"), f, 0).mv(), 4);
    assert_eq!(t.0.spell_cost(1, c, f, 0).mv(), 4);
}
#[test]
fn restricted_mana() {
    let mut t = T::new();
    t.put(0, "Haven of the Spirit Dragon", 1);
    t.hand(0, "Lightning Bolt");
    assert!(!t.0.legal(0, Action::Cast(From::Hand(0), 0)));
    t.0.pl[0].hand.clear();
    t.put(0, "Mountain", 1);
    t.hand(0, "Shivan Devastator");
    t.cast(1);
    assert_eq!(t.0.bf.last().map(|m| (m.p, m.t)), Some((1, 1)));
}
#[test]
fn commander_tax_and_return_to_the_command_zone() {
    let mut t = T::new();
    t.put(0, "Mountain", 8);
    let a = Action::Cast(From::Cmd, 0);
    assert!(t.0.legal(0, a));
    t.0.act(0, a);
    assert!(!t.0.pl[0].cmd_zone);
    t.hand(0, "Lightning Bolt");
    let i = t.0.bf.iter().position(|m| m.card == t.c("Lathliss, Dragon Queen")).unwrap();
    t.0.bf[i].dmg = 6;
    t.0.settle();
    assert!(t.0.pl[0].cmd_zone && t.0.pl[0].gy.is_empty());
    assert_eq!(t.0.spell_cost(0, t.c("Lathliss, Dragon Queen"), From::Cmd, 0).mv(), 8);
}
#[test]
fn twenty_one_commander_damage_kills() {
    let mut t = T::new();
    let l = t.put(0, "Lathliss, Dragon Queen", 1);
    t.0.pl[1].cmd_dmg[0] = 15;
    t.hit(&[(l, 1)]);
    assert_eq!(t.life(1), 34);
    assert!(!t.0.pl[1].alive);
}
#[test]
fn anthem_and_blasphemous_act() {
    let mut t = T::new();
    t.put(0, "Crucible of Fire", 1);
    let d = t.put(0, "Thunderbreak Regent", 1);
    let o = t.put(1, "Thunderbreak Regent", 1);
    assert_eq!((t.pt(d), t.pt(o)), ((7, 7), (4, 4)));
    assert_eq!(t.0.spell_cost(0, t.c("Blasphemous Act"), From::Hand(0), 0).mv(), 7);
    t.put(0, "Mountain", 7);
    t.hand(0, "Blasphemous Act");
    t.cast(0);
    assert_eq!(t.n(0, "Thunderbreak Regent") + t.n(1, "Thunderbreak Regent"), 0);
}
#[test]
fn magmaquake_spares_flyers() {
    let mut t = T::new();
    t.put(1, "Nogi, Draco-Zealot", 1);
    t.put(1, "Leyline Tyrant", 1);
    t.put(0, "Mountain", 6);
    t.hand(0, "Magmaquake");
    t.cast(4);
    assert_eq!((t.n(1, "Nogi, Draco-Zealot"), t.n(1, "Leyline Tyrant")), (0, 1));
}
#[test]
fn anger_in_the_graveyard_gives_haste_with_a_mountain() {
    let mut t = T::new();
    let c = t.c("Anger");
    t.0.pl[0].gy.push(c);
    let d = t.put(0, "Thunderbreak Regent", 1);
    assert_eq!(t.0.bf[t.0.idx(d).unwrap()].kw & HASTE, 0);
    t.put(0, "Mountain", 1);
    assert_ne!(t.0.bf[t.0.idx(d).unwrap()].kw & HASTE, 0);
}
#[test]
fn flying_and_double_strike() {
    let mut t = T::new();
    let v = t.put(0, "Terror of Mount Velus", 1);
    t.put(1, "Nogi, Draco-Zealot", 1);
    t.hit(&[(v, 1)]);
    assert_eq!(t.life(1), 30);
}
/// A deathtouch blocker doesn't stop the trample damage: 12/12 blocked by a 1/1 deals 11.
#[test]
fn trample_over_a_deathtouch_blocker() {
    let mut t = T::duel("green", "black");
    let a = t.put(0, "Ghalta, Primal Hunger", 1);
    let b = t.put(1, "Typhoid Rats", 1);
    let i = t.0.idx(a).unwrap();
    t.0.bf[i].attacking = Some(1);
    t.0.combat_damage(&[(a, 1, vec![b])]);
    t.0.settle();
    assert_eq!(t.life(1), 9);
    assert_eq!((t.n(0, "Ghalta, Primal Hunger"), t.n(1, "Typhoid Rats")), (0, 0));
}
#[test]
fn trample_deathtouch_lifelink() {
    let mut t = T::new();
    let a = t.put(0, "Atsushi, the Blazing Sky", 1); // 4/4 flying, trample
    let e = t.put(0, "Basilisk Collar", 1);
    let i = t.0.idx(e).unwrap();
    t.0.bf[i].attached = a;
    t.0.refresh();
    let b = t.put(1, "Dragon 6/6", 1);
    let i = t.0.idx(a).unwrap();
    t.0.bf[i].attacking = Some(1);
    t.0.combat_damage(&[(a, 1, vec![b])]);
    assert_eq!(t.life(1), 37); // 1 deathtouch damage is lethal, 3 tramples over
    assert_eq!(t.life(0), 44);
    assert_eq!(t.n(1, "Dragon 6/6"), 0);
}
#[test]
fn atsushi_dies() {
    let mut t = T::new();
    let a = t.put(0, "Atsushi, the Blazing Sky", 1);
    let i = t.0.idx(a).unwrap();
    t.0.bf[i].dmg = 4;
    t.0.settle();
    assert!(t.n(0, "Treasure") == 3 || t.0.pl[0].exile.len() == 2);
}
#[test]
fn scourge_of_the_throne_attacks_twice_once() {
    let mut t = T::new();
    let s = t.put(0, "Scourge of the Throne", 1);
    t.hit(&[(s, 1)]);
    // 6 (dethrone counter), then a second combat; whoever has the most life then gives a second counter
    let dealt: i32 = (1..4).map(|p| 40 - t.life(p)).sum();
    assert!(dealt == 12 || dealt == 13, "{dealt}");
}
#[test]
fn scourge_needs_the_most_life() {
    let mut t = T::new();
    let s = t.put(0, "Scourge of the Throne", 1);
    t.0.pl[1].life = 39;
    t.hit(&[(s, 1)]);
    assert_eq!(t.life(1), 34);
}
#[test]
fn myriad_hits_everyone_and_leaves() {
    let mut t = T::new();
    t.put(0, "Lathliss, Dragon Queen", 1); // the copies are tokens: no Dragons from her
    let g = t.put(0, "Goldlust Triad", 1);
    t.hit(&[(g, 2)]);
    assert_eq!((t.life(1), t.life(2), t.life(3)), (36, 36, 36));
    assert_eq!((t.n(0, "Goldlust Triad"), t.n(0, "Treasure"), t.n(0, "Dragon 5/5")), (1, 3, 0));
}
#[test]
fn utvara_makes_a_token_per_dragon() {
    let mut t = T::new();
    let u = t.put(0, "Utvara Hellkite", 1);
    let d = t.put(0, "Leyline Tyrant", 1);
    t.hit(&[(u, 1), (d, 1)]);
    assert_eq!(t.n(0, "Dragon 6/6"), 2);
    assert_eq!(t.life(1), 30);
}
#[test]
fn scourge_of_valkas_counts_itself() {
    let mut t = T::new();
    t.put(0, "Leyline Tyrant", 1);
    t.put(0, "Mountain", 5);
    t.hand(0, "Scourge of Valkas");
    t.cast(0);
    assert_eq!((1..4).map(|p| 40 - t.life(p)).sum::<i32>(), 2);
}
#[test]
fn celebration() {
    let mut t = T::new();
    let g = t.put(0, "Goddric, Cloaked Reveler", 1);
    t.0.pl[0].entered = 0;
    t.0.refresh();
    assert_eq!(t.pt(g), (3, 3));
    t.0.pl[0].entered = 2;
    t.0.refresh();
    let m = &t.0.bf[t.0.idx(g).unwrap()];
    assert_eq!((m.p, m.kw & FLYING, m.subs & sub_bit("Dragon") != 0), (4, FLYING, true));
}
#[test]
fn cursed_mirror_copies_for_a_turn() {
    let mut t = T::new();
    t.put(1, "Rapacious Dragon", 1);
    t.put(0, "Mountain", 3);
    t.hand(0, "Cursed Mirror");
    t.cast(0);
    assert_eq!((t.n(0, "Rapacious Dragon"), t.n(0, "Treasure")), (1, 2));
    assert_ne!(t.0.bf.iter().find(|m| m.ctrl == 0 && m.orig.is_some()).unwrap().kw & HASTE, 0);
    t.0.end_turn();
    assert_eq!((t.n(0, "Rapacious Dragon"), t.n(0, "Cursed Mirror")), (0, 1));
}
#[test]
fn spit_flame_comes_back() {
    let mut t = T::new();
    let c = t.c("Spit Flame");
    t.0.pl[0].gy.push(c);
    t.put(0, "Mountain", 5);
    t.hand(0, "Thunderbreak Regent");
    t.cast(0);
    assert_eq!(t.0.pl[0].hand, vec![c]);
    assert_eq!(t.untapped(0), 1); // the Regent
}
#[test]
fn leyline_tyrant_keeps_red_mana() {
    let mut t = T::new();
    t.put(0, "Leyline Tyrant", 1);
    t.put(0, "Mountain", 3);
    t.0.end_turn();
    assert_eq!(t.0.pl[0].pool[3], 3);
    t.0.active = 0;
    t.0.begin_turn();
    assert_eq!(t.0.mana_available(0), 6);
}
#[test]
fn mana_geyser_counts_opponents_tapped_lands() {
    let mut t = T::new();
    for p in 0..3 { t.put(p, "Mountain", 5); }
    for m in &mut t.0.bf { if m.ctrl == 1 { m.tapped = true } }
    t.hand(0, "Mana Geyser");
    t.cast(0);
    assert_eq!(t.0.pl[0].pool[3], 5);
}
#[test]
fn thunderbreak_regent_punishes_targeting() {
    let mut t = T::new();
    t.put(1, "Thunderbreak Regent", 1);
    t.put(0, "Mountain", 3);
    t.hand(0, "Spit Flame");
    t.cast(0);
    assert_eq!((t.life(0), t.n(1, "Thunderbreak Regent")), (37, 0));
}
#[test]
fn breaching_dragonstorm_returns() {
    let mut t = T::new();
    t.put(0, "Breaching Dragonstorm", 1);
    t.put(0, "Mountain", 4);
    t.hand(0, "Thunderbreak Regent");
    t.cast(0);
    assert_eq!(t.0.pl[0].hand, vec![t.c("Breaching Dragonstorm")]);
}
#[test]
fn legend_rule() {
    let mut t = T::new();
    t.put(0, "Nogi, Draco-Zealot", 2);
    t.0.settle();
    assert_eq!((t.n(0, "Nogi, Draco-Zealot"), t.0.pl[0].gy.len()), (1, 1));
}
#[test]
fn temple_needs_five_lands() {
    let mut t = T::new();
    t.put(0, "Temple of the False God", 1);
    t.put(0, "Mountain", 3);
    assert_eq!(t.0.mana_available(0), 3);
    t.put(0, "Mountain", 1);
    assert_eq!(t.0.mana_available(0), 6);
}
#[test]
fn monarch_draws_and_changes_hands() {
    let mut t = T::new();
    t.0.monarch = Some(1);
    let d = t.put(0, "Leyline Tyrant", 1);
    t.hit(&[(d, 1)]);
    assert_eq!(t.0.monarch, Some(0));
    t.0.end_turn();
    assert_eq!(t.0.pl[0].hand.len(), 1);
}
/// No card is ever lost or duplicated, and nothing the pilot tries leaks into the real game.
#[test]
fn cards_are_conserved_and_games_repeat() {
    for seed in 0..60 {
        let play = || {
            let mut g = Game::new(db(), set(), &[0, 0, 0, 0], seed);
            g.mulligans();
            let mut trail = vec![];
            while !g.over && g.turn < 200 {
                g.begin_turn();
                g.finish_turn();
                for p in 0..4u8 {
                    let q = &g.pl[p as usize];
                    if !q.alive { continue }
                    let bf = g.bf.iter().filter(|m| m.owner == p && !g.def(m.orig.unwrap_or(m.card)).token && !m.myriad).count();
                    let hid = g.bf.iter().filter(|m| m.owner == p && m.hidden.is_some()).count();
                    let known = bf + hid + q.hand.len() + q.library.len() + q.gy.len() + q.exile.len() + q.cmd_zone as usize;
                    trail.push((known, q.life));
                    // cards exiled for good (unplayed impulse draws, Breaching Dragonstorm) are the only leak
                    assert!(known <= 100, "seed {seed} turn {}: {known} cards", g.turn);
                }
            }
            assert!(g.over, "seed {seed} never ends");
            trail
        };
        assert_eq!(play(), play());
    }
}

// ---- 60-card decks
#[test]
fn every_card_is_mapped_and_every_deck_has_sixty() {
    assert!(db60().unmapped.is_empty(), "{:?}", db60().unmapped);
    for d in &db60().decks { assert_eq!(d.cards.len(), if d.slug == "prally" { 61 } else { 60 }, "{}", d.slug) }
}
#[test]
fn duel_setup() {
    let mut t = T::duel("green", "red");
    assert_eq!((t.life(0), t.0.pl[0].cmd_zone), (20, false));
    t.0.turn = 0;
    t.0.begin_turn();
    assert_eq!(t.0.pl[0].hand.len(), 0); // no draw on the play
    t.0.end_turn();
    t.0.begin_turn();
    assert_eq!(t.0.pl[1].hand.len(), 1);
}
#[test]
fn ghalta_costs_less_by_total_power() {
    let mut t = T::duel("green", "red");
    t.put(0, "Kalonian Tusker", 2);
    t.put(1, "Festival Crasher", 1);
    assert_eq!(t.0.spell_cost(0, t.c("Ghalta, Primal Hunger"), From::Hand(0), 0).mv(), 6);
}
#[test]
fn power_and_toughness_equal_to_a_count() {
    let mut t = T::duel("green", "white");
    let d = t.put(0, "Drove of Elves", 1);
    t.put(0, "Wild Growth", 1);
    t.put(0, "Forest", 1); // colourless
    let c = t.put(1, "Crusader of Odric", 1);
    t.put(1, "Fencing Ace", 1);
    assert_eq!((t.pt(d), t.pt(c)), ((2, 2), (2, 2)));
    let mut t = T::duel("black", "white");
    t.gy(0, "Typhoid Rats");
    t.gy(0, "Swamp");
    let r = t.put(0, "Revenant", 1);
    assert_eq!(t.pt(r), (1, 1));
}
#[test]
fn wild_growth_gives_mana_at_once_only_with_an_untapped_land() {
    let mut t = T::duel("green", "red");
    t.put(0, "Forest", 1);
    t.hand(0, "Wild Growth");
    t.cast(0);
    assert_eq!(t.0.mana_available(0), 0);
    let mut t = T::duel("green", "red");
    t.put(0, "Forest", 2);
    t.hand(0, "Wild Growth");
    t.cast(0);
    assert_eq!(t.0.mana_available(0), 2);
}
#[test]
fn wood_elves_fetch_an_untapped_forest_and_explore_gives_a_land_drop() {
    let mut t = T::duel("green", "red");
    t.put(0, "Forest", 3);
    t.hand(0, "Wood Elves");
    t.cast(0);
    assert_eq!((t.n(0, "Forest"), t.0.mana_available(0)), (4, 1));
    t.put(0, "Forest", 1);
    t.hand(0, "Explore");
    t.cast(0);
    assert_eq!(t.0.pl[0].land_drops, 2);
}
#[test]
fn prey_upon_fights() {
    let mut t = T::duel("green", "red");
    let k = t.put(0, "Kalonian Tusker", 1);
    t.put(1, "Festival Crasher", 1);
    t.put(0, "Forest", 1);
    t.hand(0, "Prey Upon");
    t.cast(0);
    assert_eq!((t.n(1, "Festival Crasher"), t.at(k).dmg), (0, 1));
}
#[test]
fn giant_growth_saves_a_blocked_attacker_and_wears_off() {
    let mut t = T::duel("green", "white");
    let k = t.put(0, "Kalonian Tusker", 1);
    let b = t.put(1, "Knight-Captain of Eos", 1);
    let c = t.put(1, "Veteran Swordsmith", 1);
    t.put(0, "Forest", 1);
    t.hand(0, "Giant Growth");
    let i = t.0.idx(k).unwrap();
    t.0.bf[i].attacking = Some(1);
    t.0.phase = Phase::Combat;
    let blocks = [(k, 1, vec![b, c])];
    t.0.combat_tricks(0, &blocks);
    t.0.combat_damage(&blocks);
    assert_eq!((t.pt(k), t.n(1, "Knight-Captain of Eos"), t.n(1, "Veteran Swordsmith")), ((6, 6), 0, 0));
    t.0.end_turn();
    assert_eq!(t.pt(k), (3, 3));
}
#[test]
fn tricks_wait_for_combat() {
    let mut t = T::duel("green", "red");
    t.put(0, "Kalonian Tusker", 1);
    t.put(0, "Forest", 1);
    t.hand(0, "Giant Growth");
    t.0.main_phase();
    assert_eq!(t.0.pl[0].hand.len(), 1);
}
#[test]
fn spitfire_counts_burn_but_not_combat_damage() {
    let mut t = T::duel("red", "green");
    let s = t.put(0, "Chandra's Spitfire", 1);
    t.put(0, "Mountain", 2);
    t.hand(0, "Lightning Strike");
    t.cast(0);
    assert_eq!((t.pt(s), t.life(1)), ((4, 3), 17));
    t.hit(&[(s, 1)]);
    assert_eq!((t.pt(s), t.life(1)), ((4, 3), 13));
}
#[test]
fn spark_elemental_dies_at_the_end_step() {
    let mut t = T::duel("red", "green");
    t.put(0, "Spark Elemental", 1);
    t.0.end_turn();
    assert_eq!((t.n(0, "Spark Elemental"), t.0.pl[0].gy.len()), (0, 1));
}
#[test]
fn stolen_creatures_attack_and_go_home() {
    let mut t = T::duel("red", "green");
    let k = t.put(1, "Kalonian Tusker", 1);
    t.put(0, "Mountain", 3);
    t.hand(0, "Traitorous Blood");
    t.aim(k);
    assert_eq!(t.n(0, "Kalonian Tusker"), 1);
    t.hit(&[(k, 1)]);
    assert_eq!(t.life(1), 17);
    t.0.end_turn();
    assert_eq!(t.n(1, "Kalonian Tusker"), 1);
    // sacrificed while stolen, it goes to its owner's graveyard
    let mut t = T::duel("red", "green");
    let k = t.put(1, "Kalonian Tusker", 1);
    t.put(0, "Mountain", 4);
    t.hand(0, "Traitorous Blood");
    t.aim(k);
    t.hand(0, "Collateral Damage");
    t.aim(k);
    assert_eq!((t.life(1), t.0.pl[1].gy.len()), (17, 1));
}
#[test]
fn twinferno_copies_a_burn_spell() {
    let mut t = T::duel("red", "green");
    t.put(0, "Mountain", 4);
    t.hand(0, "Twinferno");
    t.hand(0, "Lightning Strike");
    let a = Action::Double(From::Hand(0), From::Hand(1));
    assert!(t.0.legal(0, a));
    t.0.act(0, a);
    assert_eq!((t.life(1), t.0.pl[0].gy.len(), t.0.pl[0].copies), (14, 2, 0));
}
#[test]
fn auras_fall_off_and_pacifism_stops_a_creature() {
    let mut t = T::duel("white", "green");
    let k = t.put(1, "Kalonian Tusker", 1);
    t.put(0, "Plains", 2);
    t.hand(0, "Pacifism");
    t.aim(k);
    assert_eq!(t.at(k).kw & (CANT_ATTACK | CANT_BLOCK), CANT_ATTACK | CANT_BLOCK);
    let i = t.0.idx(k).unwrap();
    t.0.bf[i].dmg = 3;
    t.0.settle();
    assert_eq!((t.n(0, "Pacifism"), t.0.pl[0].gy.len()), (0, 1));
    // hexproof
    let d = t.put(1, "Drove of Elves", 1);
    t.put(0, "Plains", 2);
    t.hand(0, "Pacifism");
    assert!(!t.0.legal(0, Action::Aim(From::Hand(0), d)));
}
#[test]
fn other_soldiers_only() {
    let mut t = T::duel("white", "green");
    let a = t.put(0, "Veteran Swordsmith", 1);
    let b = t.put(0, "Soldier 1/1", 1);
    assert_eq!((t.pt(a), t.pt(b)), ((3, 2), (2, 1)));
}
#[test]
fn fog_stops_combat_damage() {
    let mut t = T::duel("green", "white");
    let k = t.put(0, "Archweaver", 3);
    t.put(1, "Knight-Captain of Eos", 1);
    t.put(1, "Soldier 1/1", 1);
    t.put(1, "Plains", 1);
    t.0.pl[1].life = 5;
    t.hit(&[(k, 1), (k - 1, 1), (k - 2, 1)]);
    assert_eq!((t.life(1), t.n(1, "Soldier 1/1")), (5, 0));
}
#[test]
fn terror_tide_counts_permanent_cards() {
    let mut t = T::duel("black", "green");
    for c in ["Swamp", "Typhoid Rats", "Cast Down", "Distress", "Swamp"] { t.gy(0, c) }
    t.put(1, "Kalonian Tusker", 1);
    let a = t.put(1, "Archweaver", 1);
    t.put(0, "Swamp", 4);
    t.hand(0, "Terror Tide");
    t.cast(0);
    assert_eq!((t.n(1, "Kalonian Tusker"), t.pt(a)), (0, (2, 2)));
    t.0.end_turn();
    assert_eq!(t.pt(a), (5, 5));
}
#[test]
fn ever_after_returns_two_and_goes_to_the_bottom() {
    let mut t = T::duel("black", "green");
    for c in ["Doom Whisperer", "Typhoid Rats", "Vampire Nighthawk"] { t.gy(0, c) }
    t.put(0, "Swamp", 6);
    t.hand(0, "Ever After");
    t.cast(0);
    assert_eq!((t.n(0, "Doom Whisperer"), t.n(0, "Vampire Nighthawk"), t.0.pl[0].gy.len()), (1, 1, 1));
    assert_eq!(t.0.pl[0].library[0], t.c("Ever After"));
}
#[test]
fn skeleton_returns_tapped() {
    let mut t = T::duel("black", "green");
    t.gy(0, "Reassembling Skeleton");
    t.put(0, "Swamp", 2);
    let a = Action::GyAbility(0, 0);
    assert!(t.0.legal(0, a));
    t.0.act(0, a);
    assert!(t.0.bf.last().unwrap().tapped && t.0.pl[0].gy.is_empty());
}
#[test]
fn assassin_kills_tapped_creatures_only() {
    let mut t = T::duel("black", "green");
    let r = t.put(0, "Royal Assassin", 1);
    let k = t.put(1, "Kalonian Tusker", 1);
    t.put(1, "Archweaver", 1);
    let i = t.0.idx(k).unwrap();
    t.0.bf[i].tapped = true;
    t.use_act(r, 0);
    assert_eq!((t.n(1, "Kalonian Tusker"), t.n(1, "Archweaver")), (0, 1));
}
#[test]
fn cast_down_spares_legends() {
    let mut t = T::duel("black", "green");
    t.put(1, "Ghalta, Primal Hunger", 1);
    t.put(1, "Elvish Mystic", 1);
    t.put(0, "Swamp", 2);
    t.hand(0, "Cast Down");
    t.cast(0);
    assert_eq!((t.n(1, "Ghalta, Primal Hunger"), t.n(1, "Elvish Mystic")), (1, 0));
}
#[test]
fn essence_scatter_counters_a_creature() {
    let mut t = T::duel("green", "blue");
    t.put(1, "Island", 2);
    t.hand(1, "Essence Scatter");
    t.put(0, "Forest", 7);
    t.hand(0, "Archweaver");
    t.cast(0);
    assert_eq!((t.n(0, "Archweaver"), t.0.pl[0].gy.len(), t.0.pl[1].gy.len()), (0, 1, 1));
}
#[test]
fn syncopate_taxes_and_exiles() {
    // three lands left over: X = 4 is needed, five Islands give it, four don't
    for (islands, countered) in [(5, true), (4, false)] {
        let mut t = T::duel("green", "blue");
        t.put(1, "Island", islands);
        t.hand(1, "Syncopate");
        t.put(0, "Forest", 10);
        t.hand(0, "Archweaver");
        t.cast(0);
        assert_eq!((t.n(0, "Archweaver") == 0, t.0.pl[0].gone.len()), (countered, countered as usize));
    }
}
#[test]
fn trial_copies_do_not_see_a_counterspell() {
    let mut t = T::duel("green", "blue");
    t.put(1, "Island", 2);
    t.hand(1, "Essence Scatter");
    t.put(0, "Forest", 7);
    t.hand(0, "Archweaver");
    let mut g = t.0.probe();
    g.act(0, Action::Cast(From::Hand(0), 1));
    assert_eq!(g.bf.iter().filter(|m| m.card == t.c("Archweaver")).count(), 1);
}
#[test]
fn bear_dies_when_targeted() {
    let mut t = T::duel("white", "blue");
    let b = t.put(1, "Phantasmal Bear", 1);
    t.put(0, "Plains", 2);
    t.hand(0, "Pacifism");
    t.aim(b);
    assert_eq!((t.n(1, "Phantasmal Bear"), t.n(0, "Pacifism")), (0, 0));
}
#[test]
fn engulf_the_shore_counts_islands() {
    let mut t = T::duel("blue", "green");
    t.put(0, "Island", 4);
    t.put(1, "Kalonian Tusker", 1);
    t.put(1, "Archweaver", 1);
    t.hand(0, "Engulf the Shore");
    t.cast(0);
    assert_eq!((t.n(1, "Kalonian Tusker"), t.n(1, "Archweaver"), t.0.pl[1].hand.len()), (0, 1, 1));
}
#[test]
fn treasure_cruise_delves() {
    let mut t = T::duel("blue", "green");
    for _ in 0..5 { t.gy(0, "Island") }
    t.put(0, "Island", 3);
    t.hand(0, "Treasure Cruise");
    t.cast(0);
    assert_eq!((t.0.pl[0].hand.len(), t.0.pl[0].gy.len(), t.0.pl[0].gone.len()), (3, 1, 5));
}
#[test]
fn hedron_alignment_wins_with_a_copy_in_every_zone() {
    let mut t = T::duel("blue", "green");
    t.put(0, "Hedron Alignment", 1);
    t.put(0, "Island", 4);
    for c in ["Hedron Alignment", "Hedron Alignment", "Syncopate"] { t.hand(0, c) }
    // countering a copy with X = 0 exiles it
    let a = Action::SelfCounter(0, 2);
    assert!(t.0.legal(0, a));
    t.0.act(0, a);
    assert_eq!(t.0.zones(0, t.c("Hedron Alignment")), 3);
    t.0.begin_turn();
    assert!(!t.0.over);
    t.gy(0, "Hedron Alignment");
    t.0.begin_turn();
    assert!(t.0.over && t.0.pl[0].alive && !t.0.pl[1].alive);
}
#[test]
fn planeswalkers() {
    let mut t = T::duel("green", "blue");
    let j = t.put(1, "Jace, Unraveler of Secrets", 1);
    let k = t.put(0, "Kalonian Tusker", 1);
    assert_eq!(t.at(j).charge, 5);
    t.0.phase = Phase::Combat;
    t.0.combats(Some(vec![(k, 1 + PW)]));
    assert_eq!((t.at(j).charge, t.life(1)), (2, 20));
    let mut t = T::duel("blue", "green");
    let j = t.put(0, "Jace, Unraveler of Secrets", 1);
    t.use_act(j, 0);
    assert_eq!((t.at(j).charge, t.0.pl[0].hand.len()), (6, 1));
    assert!(!t.0.legal(0, Action::Ability(j, 1))); // once per turn
    t.put(0, "Jace, Unraveler of Secrets", 1);
    t.0.settle();
    assert_eq!(t.n(0, "Jace, Unraveler of Secrets"), 1); // legend rule
}
#[test]
fn infect_and_counters() {
    let mut t = T::duel("golgari", "green");
    t.put(0, "Hapatra, Vizier of Poisons", 1);
    let i = t.put(0, "Flesh-Eater Imp", 1);
    t.hit(&[(i, 1)]);
    assert_eq!((t.life(1), t.0.pl[1].poison), (20, 2));
    // damage to a creature: -1/-1 counters, which Hapatra sees
    let k = t.put(1, "Archweaver", 1);
    let n = t.0.idx(i).unwrap();
    t.0.bf[n].attacking = Some(1);
    t.0.combat_damage(&[(i, 1, vec![k])]);
    assert_eq!((t.pt(k), t.n(0, "Snake 1/1")), ((3, 3), 1));
    t.0.pl[1].poison = 10;
    t.0.settle();
    assert!(t.0.over);
}
#[test]
fn channeler_initiate_turns_counters_into_mana() {
    let mut t = T::duel("golgari", "green");
    t.put(0, "Forest", 2);
    t.hand(0, "Channeler Initiate");
    t.cast(0);
    let i = t.0.bf.len() - 1;
    assert_eq!((t.0.bf[i].p, t.0.bf[i].t), (0, 1));
    t.0.bf[i].sick = false;
    t.hand(0, "Vector Asp");
    t.cast(0);
    assert_eq!((t.0.bf[i].p, t.0.bf[i].t, t.0.mana_available(0)), (1, 2, 0));
}
#[test]
fn regeneration_and_putrefy() {
    let mut t = T::duel("golgari", "golgari");
    let l = t.put(0, "Lotleth Troll", 1);
    t.put(0, "Swamp", 1);
    t.use_act(l, 1);
    let i = t.0.idx(l).unwrap();
    t.0.bf[i].dmg = 5;
    t.0.settle();
    assert!(t.at(l).tapped && t.at(l).dmg == 0);
    let l = t.put(1, "Lotleth Troll", 1);
    let i = t.0.idx(l).unwrap();
    t.0.bf[i].shield = 1;
    t.put(0, "Swamp", 2);
    t.put(0, "Forest", 1);
    t.hand(0, "Putrefy");
    t.cast(0);
    assert_eq!(t.n(1, "Lotleth Troll"), 0);
}
#[test]
fn scope_and_wilds_put_lands_onto_the_battlefield() {
    let mut t = T::duel("golgari", "green");
    let w = t.put(0, "Evolving Wilds", 1);
    t.put(0, "Forest", 1);
    t.use_act(w, 0);
    assert_eq!((t.n(0, "Swamp"), t.n(0, "Evolving Wilds")), (1, 0)); // the colour that is missing
    let a = t.put(0, "Vector Asp", 1);
    let s = t.put(0, "Explorer's Scope", 1);
    let i = t.0.idx(s).unwrap();
    t.0.bf[i].attached = a;
    let f = t.c("Forest");
    t.0.pl[0].library.push(f);
    t.hit(&[(a, 1)]);
    assert_eq!(t.n(0, "Forest"), 2);
}
#[test]
fn artists_drain_for_each_death() {
    let mut t = T::duel("orzhov", "green");
    t.put(0, "Vengeful Bloodwitch", 2);
    for m in &mut t.0.bf { m.dmg = 1 }
    t.0.settle();
    // both see both deaths
    assert_eq!((t.life(0), t.life(1)), (24, 16));
}
#[test]
fn guildmage_doubles_the_drain_and_the_wall_grows() {
    let mut t = T::duel("orzhov", "green");
    let g = t.put(0, "Vizkopa Guildmage", 1);
    let w = t.put(0, "Wall of Limbs", 1);
    t.put(0, "Swamp", 2);
    t.put(0, "Plains", 1);
    t.use_act(g, 1);
    t.0.gain(0, 3);
    t.0.settle();
    assert_eq!((t.life(0), t.life(1), t.pt(w)), (23, 17, (1, 4)));
}
#[test]
fn evangel_transforms_and_dies_as_itself() {
    let mut t = T::duel("orzhov", "green");
    let e = t.put(0, "Pious Evangel", 1);
    t.put(0, "Plains", 3);
    t.use_act(e, 0);
    assert_eq!((t.n(0, "Wayward Disciple"), t.pt(e), t.n(0, "Plains")), (1, (2, 4), 2));
    let i = t.0.idx(e).unwrap();
    t.0.bf[i].dmg = 4;
    t.0.settle();
    assert_eq!((t.life(1), *t.0.pl[0].gy.last().unwrap()), (19, t.c("Pious Evangel")));
}
#[test]
fn bounce_lands_give_one_of_each_colour() {
    let mut t = T::duel("orzhov", "green");
    t.put(0, "Swamp", 1);
    t.hand(0, "Orzhov Basilica");
    t.0.act(0, Action::Land(From::Hand(0)));
    assert_eq!((t.n(0, "Swamp"), t.0.pl[0].hand.len()), (0, 1));
    t.0.bf[0].tapped = false;
    t.0.pl[0].hand.clear();
    t.hand(0, "Cartel Aristocrat"); // WB
    t.cast(0);
    assert_eq!(t.n(0, "Cartel Aristocrat"), 1);
}
#[test]
fn bounce_lands_wait_for_the_mana_and_do_not_replace_each_other() {
    let mut t = T::duel("orzhov", "green");
    t.put(0, "Swamp", 1);
    t.put(0, "Plains", 1);
    t.hand(0, "Orzhov Basilica");
    t.hand(0, "Cartel Aristocrat");
    t.0.main_phase();
    assert_eq!((t.n(0, "Cartel Aristocrat"), t.n(0, "Orzhov Basilica"), t.0.pl[0].hand.len()), (1, 1, 1));
    let mut t = T::duel("orzhov", "green");
    t.put(0, "Orzhov Basilica", 1);
    t.hand(0, "Orzhov Basilica");
    t.hand(0, "Plains");
    t.0.main_phase();
    assert_eq!((t.n(0, "Orzhov Basilica"), t.n(0, "Plains")), (1, 1));
}
#[test]
fn ascension_copies_spells_and_flashback_exiles() {
    let mut t = T::duel("izzet", "green");
    let a = t.put(0, "Pyromancer Ascension", 1);
    let i = t.0.idx(a).unwrap();
    t.0.bf[i].charge = 2;
    t.put(0, "Island", 1);
    t.hand(0, "Consider");
    t.cast(0);
    assert_eq!(t.0.pl[0].hand.len(), 2);
    t.gy(0, "Glacial Dragonhunt");
    t.put(0, "Haughty Djinn", 1); // {1} less, and 1 power to tap for harmonize ({4}{U}{R})
    let k = t.0.pl[0].gy.iter().position(|&c| c == t.c("Glacial Dragonhunt")).unwrap();
    let p = t.pt(t.0.bf.last().unwrap().id).0;
    assert_eq!(t.0.spell_cost(0, t.c("Glacial Dragonhunt"), From::Gy(k), 0).mv(), 5 - p);
    t.put(0, "Mountain", 3);
    t.put(0, "Island", 2);
    t.0.act(0, Action::Cast(From::Gy(k), 1));
    assert!(t.0.pl[0].gone.contains(&t.c("Glacial Dragonhunt")));
}
#[test]
fn copy_loop_needs_its_pieces() {
    let setup = |ral: bool, cards: &[&str], lands: usize| {
        let mut t = T::duel("izzet", "blue");
        if ral { t.put(0, "Ral, Storm Conduit", 1); }
        t.put(0, "Mountain", lands);
        t.put(0, "Island", 1);
        for c in cards { t.hand(0, c) }
        t
    };
    let ready = |t: &T| t.0.legal(0, Action::Combo(Combo::CopyLoop));
    let two = ["Galvanic Iteration", "Increasing Vengeance"];
    assert!(ready(&setup(true, &two, 3))); // Ral's -2, UR + RR
    assert!(!ready(&setup(true, &two, 2)));
    assert!(!ready(&setup(false, &two, 3)));
    assert!(!ready(&setup(true, &["Increasing Vengeance"], 5)));
    let mut t = setup(true, &two, 3);
    t.0.act(0, Action::Combo(Combo::CopyLoop));
    assert!(t.0.over && t.0.pl[0].alive);
    // a counterspell stops it
    let mut t = setup(true, &two, 3);
    t.put(1, "Island", 3);
    t.hand(1, "Dissipate");
    t.0.act(0, Action::Combo(Combo::CopyLoop));
    assert!(!t.0.over && t.0.pl[0].hand.is_empty());
}
#[test]
fn axebane_guardian_counts_defenders() {
    let mut t = T::duel("bant", "red");
    t.put(0, "Axebane Guardian", 1);
    t.put(0, "Doorkeeper", 2);
    assert_eq!(t.0.mana_available(0), 3);
    t.hand(0, "Wall of Resurgence"); // {2}{W}
    t.cast(0);
    assert_eq!(t.n(0, "Wall of Resurgence"), 1);
}
#[test]
fn freed_from_the_real_loops() {
    let freed = |t: &mut T, on: u32| {
        let f = t.put(0, "Freed from the Real", 1);
        let i = t.0.idx(f).unwrap();
        t.0.bf[i].attached = on;
        t.0.refresh();
    };
    let inf = Action::Combo(Combo::InfiniteMana);
    let mut t = T::duel("bant", "red");
    let a = t.put(0, "Axebane Guardian", 1);
    freed(&mut t, a);
    assert!(!t.0.legal(0, inf)); // one defender: one mana, no profit
    let d = t.put(0, "Doorkeeper", 1);
    assert!(t.0.legal(0, inf));
    freed(&mut t, d);
    assert!(!t.0.legal(0, Action::Combo(Combo::MillOut)));
    t.0.act(0, inf);
    t.0.act(0, Action::Combo(Combo::MillOut));
    assert!(t.0.pl[1].library.is_empty() && !t.0.over);
    t.0.end_turn();
    t.0.begin_turn();
    assert!(t.0.over && t.0.pl[0].alive);
    // a bounce land: only its other colour is unbounded
    let mut t = T::duel("bant", "red");
    let c = t.put(0, "Azorius Chancery", 1);
    freed(&mut t, c);
    assert!(t.0.legal(0, inf));
    t.0.act(0, inf);
    assert!(t.0.pl[0].pool[0] > 1000 && t.0.pl[0].pool[1] == 0);
}
#[test]
fn awakened_lands_are_creatures_with_haste() {
    let mut t = T::duel("bant", "red");
    t.put(0, "Plains", 3);
    t.hand(0, "Wall of Resurgence");
    t.cast(0);
    let m = t.0.bf.iter().find(|m| m.awake).expect("no land awakened");
    assert_eq!((m.p, m.t, m.kw & HASTE), (3, 3, HASTE));
}
#[test]
fn assault_formation() {
    let mut t = T::duel("bant", "red");
    let d = t.put(0, "Doorkeeper", 1);
    let f = t.put(0, "Assault Formation", 1);
    t.put(0, "Forest", 1);
    assert!(!t.0.can_attack(t.at(d)));
    t.use_act(f, 0);
    assert!(t.0.can_attack(t.at(d)));
    t.hit(&[(d, 1)]);
    assert_eq!(t.life(1), 16);
}
/// Nothing is lost or duplicated in the 60-card games either, and they repeat.
#[test]
fn sixty_cards_stay_sixty() {
    for a in 0..9 {
        for b in 0..9 {
            for seed in 0..4 { conserved(a, b, seed) }
        }
    }
}
#[test]
fn pauper_games_conserve_their_cards_and_repeat() {
    for a in 11..22 { for b in 11..22 { for seed in 0..2 { conserved(a, b, seed) } } }
}
fn conserved(a: usize, b: usize, seed: u64) {
                let play = || {
                    let mut g = Game::new(db60(), set(), &[a, b], seed);
                    g.mulligans();
                    while !g.over && g.turn < 200 {
                        g.begin_turn();
                        g.finish_turn();
                        for p in 0..2u8 {
                            let q = &g.pl[p as usize];
                            if g.over { continue }
                            let bf = g.bf.iter().filter(|m| m.owner == p && !g.def(m.front.unwrap_or(m.card)).token).count();
                            let away = g.phased.iter().filter(|x| x.1.owner == p && !g.def(x.1.card).token).count();
                            let n = bf + away + q.hand.len() + q.library.len() + q.gy.len() + q.gone.len() + q.exile.len();
                            assert_eq!(n, g.deck(p).cards.len(), "{} - {}, seed {seed}, turn {}", DECKS[a], DECKS[b], g.turn);
                        }
                    }
                    assert!(g.over);
                    (g.turn, g.pl[0].life, g.pl[1].life)
                };
                assert_eq!(play(), play());
}

#[test]
fn the_web_interface_plays_the_same_games() {
    use serde_json::Value;
    let ask = |q: &str| serde_json::from_str::<Value>(&crate::web::answer(q)).unwrap();
    let m = ask(r#"{"cmd": "meta"}"#);
    assert_eq!(m["decks"].as_array().unwrap().len(), 26);
    let r = ask(r#"{"cmd": "run", "decks": ["green", "red"], "seed": 1, "n": 20}"#);
    assert_eq!(r["wins"][0].as_u64().unwrap() + r["wins"][1].as_u64().unwrap() + r["open"].as_u64().unwrap(), 20);
    // the same deck as a list of cards gives the same games
    let list = m["decks"][0]["cards"].to_string();
    assert_eq!(r, ask(&format!(r#"{{"cmd": "run", "decks": [{{"cards": {list}}}, "red"], "seed": 1, "n": 20}}"#)));
    // each replay ends as in the statistics
    let mut won = 0;
    for s in 1..=20 {
        let w = ask(&format!(r#"{{"cmd": "watch", "decks": ["green", "red"], "seed": {s}}}"#));
        assert!(w["frames"].as_array().unwrap().len() > 10);
        // a blocker names an attacker of the same frame
        for f in w["frames"].as_array().unwrap() {
            let bf = f[1]["bf"].as_array().unwrap();
            for m in bf.iter().filter(|m| !m["blocking"].is_null()) { assert!(bf.iter().any(|a| a["id"] == m["blocking"] && a["attacking"] == true)) }
        }
        if w["winner"].as_u64() == Some(if w["first"] == true { 0 } else { 1 }) { won += 1 }
    }
    assert_eq!(won, r["wins"][0].as_u64().unwrap());
    assert!(ask(r#"{"cmd": "run", "decks": [{"cards": {"Forest": 3}}, "red"]}"#)["error"].is_string());
}

/// Opening hands are judged by lands and castable cheap spells, not by lands alone, and each deck by its own table.
#[test]
fn mulligans() {
    let t = T::duel("black", "white");
    let hand = |v: &[(&str, usize)]| v.iter().flat_map(|&(n, k)| vec![t.c(n); k]).collect::<Vec<_>>();
    let keeps = |v: &[(&str, usize)], down: usize| t.0.keeps(0, &hand(v), down);
    assert!(!keeps(&[("Swamp", 5), ("Ever After", 1)], 1), "five lands and a six-mana spell");
    assert!(!keeps(&[("Swamp", 6), ("Sign in Blood", 1)], 0));
    assert!(!keeps(&[("Swamp", 7)], 0));
    assert!(keeps(&[("Swamp", 3), ("Sign in Blood", 4)], 0));
    assert!(!t.0.keeps(1, &hand(&[("Swamp", 1), ("Sign in Blood", 6)]), 0), "one land in a deck without mana creatures");
    // spells the lands can't cast don't count
    assert_eq!(t.0.hand_shape(&hand(&[("Plains", 3), ("Sign in Blood", 2)])), (3, 0));
    assert_eq!(t.0.hand_shape(&hand(&[("Swamp", 3), ("Sign in Blood", 2)])), (3, 2));
    // all nine decks have a table, and a pod deck falls back to the rule of thumb
    assert!(db60().decks.iter().all(|d| d.keep.is_some()) && db().decks[0].keep.is_none());
    for down in 0..=3 {
        let mut t = T::duel("black", "white");
        t.0.mulligan(0, Some(down));
        let q = &t.0.pl[0];
        assert_eq!((q.hand.len(), q.library.len()), (7 - down, 53 + down));
        // surplus lands go to the bottom first
        assert!(t.0.hand_shape(&q.hand).0 <= 3 || q.library[..down].iter().all(|&c| t.0.def(c).types & LAND != 0));
    }
}

/// Protection from a colour: no damage from it, no blocks by it, and no spells of a deck that has only that colour.
#[test]
fn protection_from_a_colour() {
    let mut t = T::duel("white", "golgari");
    let ace = t.put(0, "Fencing Ace", 1);
    let green = t.put(1, "Channeler Initiate", 1);
    let black = t.put(1, "Flesh-Eater Imp", 1);
    let ward = t.put(0, "Pentarch Ward", 1);
    let w = t.0.idx(ward).unwrap();
    t.0.bf[w].attached = ace;
    t.0.bf[w].chosen = 1 << 4; // green
    t.0.refresh();
    let i = t.0.idx(ace).unwrap();
    let (g, b) = (t.0.view(t.0.idx(green).unwrap()), t.0.view(t.0.idx(black).unwrap()));
    t.0.dmg_perm(i, 1, &g);
    assert_eq!(t.0.bf[i].dmg, 0);
    t.0.dmg_perm(i, 1, &b);
    // infect: a -1/-1 counter
    assert_eq!(t.0.bf[i].counters, -1);
    assert!(t.0.targetable(i, 1), "a deck of two colours has other spells");
    let mut t = T::duel("white", "green");
    let ace = t.put(0, "Fencing Ace", 1);
    let ward = t.put(0, "Pentarch Ward", 1);
    let w = t.0.idx(ward).unwrap();
    (t.0.bf[w].attached, t.0.bf[w].chosen) = (ace, t.0.pick_colour(0));
    t.0.refresh();
    assert_eq!(t.0.bf[w].chosen, 1 << 4);
    assert!(!t.0.targetable(t.0.idx(ace).unwrap(), 1));
}
#[test]
fn new_deck_cards() {
    let mut t = T::duel("white2", "black");
    // Darien: a Soldier for each damage
    t.put(0, "Darien, King of Kjeldor", 1);
    let v = t.0.view(0);
    t.0.dmg_player(0, 3, &v, true);
    t.0.settle();
    assert_eq!(t.0.bf.iter().filter(|m| m.ctrl == 0 && t.0.def(m.card).token).count(), 3);
}
#[test]
fn nonblack_means_not_black() {
    let mut t = T::duel("green", "black");
    let (g, b) = (t.put(0, "Kalonian Tusker", 1), t.put(1, "Typhoid Rats", 1));
    let f = crate::db::Filter::try_from("creature nonblack".to_string()).unwrap();
    let fits = |id| t.0.fits(&f, &t.0.view(t.0.idx(id).unwrap()), 0, 0);
    assert!(fits(g) && !fits(b));
}
/// Cards from the maybeboards that no deck plays.
#[test]
fn pool_cards() {
    let read = |f: &str| std::fs::read_to_string(format!("data/{f}.json")).unwrap();
    let list = r#"{"cards": {"Frogify": 20, "Vampire Nighthawk": 10, "Garruk's Packleader": 10, "Wall of Frost": 20}}"#.to_string();
    let db = Box::leak(Box::new(Db::parse(&read("oracle"), &read("cards"), &[("x".into(), list)]).unwrap()));
    let mut t = T(Game::new(db, set(), &[0, 0], 7));
    let imp = t.put(1, "Vampire Nighthawk", 1);
    let f = t.put(0, "Frogify", 1);
    let f = t.0.idx(f).unwrap();
    t.0.bf[f].attached = imp;
    t.0.refresh();
    let m = t.at(imp);
    assert_eq!((m.p, m.t, m.kw & (FLYING | DEATHTOUCH | LIFELINK)), (1, 1, 0));
    // what Wall of Frost blocks stays tapped once
    let mut t = T(Game::new(db, set(), &[0, 0], 7));
    t.put(0, "Wall of Frost", 1);
    let a = t.put(1, "Garruk's Packleader", 1);
    t.0.active = 1;
    t.0.combat(&[(a, 0)]);
    assert_eq!(t.0.pl[0].life, 20);
    t.0.begin_turn();
    assert!(t.at(a).tapped);
    t.0.begin_turn();
    assert!(!t.at(a).tapped);
}

/// Plays a whole game from the first deck's seat; `pick` answers each decision. Returns the last answer and the moves.
#[cfg(test)]
fn sit(decks: [&str; 2], seed: u64, mc: u32, mut pick: impl FnMut(&serde_json::Value) -> serde_json::Value) -> (serde_json::Value, Vec<serde_json::Value>) {
    use serde_json::{json, Value};
    let mut moves: Vec<Value> = vec![];
    let mut before = json!([]);
    loop {
        let q = json!({"cmd": "play", "decks": decks, "seed": seed, "mc": mc, "moves": moves});
        let r: Value = serde_json::from_str(&crate::web::answer(&q.to_string())).unwrap();
        assert!(r["error"].is_null(), "{decks:?} {seed}: {}", r["error"]);
        // what was shown stays as it was: the game goes on from there
        let log = r["log"].as_array().unwrap();
        let old: &Vec<Value> = before.as_array().unwrap();
        assert!(log.len() >= old.len() && log[..old.len()] == old[..], "{decks:?} {seed}: the past changed at move {}", moves.len());
        before = r["log"].clone();
        // no card appears or disappears, whatever is being decided (one may be on the stack)
        let f = &r["frames"].as_array().unwrap().last().unwrap()[1];
        for p in 0..2 {
            let q = &f["pl"][p];
            let n = q["library"].as_u64().unwrap() as usize + ["hand", "gy", "exile"].iter().map(|z| q[*z].as_array().unwrap().len()).sum::<usize>()
                + f["bf"].as_array().unwrap().iter().filter(|m| m["token"] == false && m["ctrl"] == p as u64).count();
            assert!(n <= 62, "{n} cards");
        }
        if r["ask"].is_null() { return (r, moves) }
        assert!(moves.len() < 3000, "{decks:?} {seed}: no end");
        moves.push(pick(&r["ask"]));
    }
}

#[test]
fn a_person_can_take_a_seat() {
    use serde_json::{json, Value};
    let hint = |a: &Value| match a["ask"].as_str().unwrap() { "attack" => json!({"attack": a["hint"]}), "block" => json!({"block": a["hint"]}), _ => json!({"act": a["hint"]}) };
    let decks = ["green", "red", "white", "black", "blue", "golgari", "orzhov", "izzet", "bant", "ptron", "pblack", "pwhite", "pburn", "paffinity", "pelves", "pfaeries", "pterror", "prally", "pbogles", "paltar"];
    for (i, d) in decks.iter().enumerate() {
        // both on the play and on the draw
        for seed in [i as u64 + 1, i as u64 + 2] {
            let (r, _) = sit([d, decks[(i + 3) % decks.len()]], seed, 0, hint);
            assert!(!r["winner"].is_null() || r["turns"].as_u64().unwrap() >= 199);
        }
        // anything goes: whatever is offered must be possible
        let mut rng = Rng(i as u64 + 77);
        sit([d, decks[(i + 5) % decks.len()]], i as u64 + 1, 0, |a| {
            let list = |v: &Value| v.as_array().unwrap().clone();
            match a["ask"].as_str().unwrap() {
                "attack" => json!({"attack": list(&a["can"]).iter().filter(|_| rng.below(2) == 0).map(|c| json!([c, a["player"]])).collect::<Vec<_>>()}),
                "block" => json!({"block": list(&a["attackers"]).iter().filter_map(|x| x[1].as_array().unwrap().first().map(|b| json!([b, x[0]]))).collect::<Vec<_>>()}),
                _ => json!({"act": rng.below(list(&a["choices"]).len())}),
            }
        });
    }
}

#[test]
fn moves_already_thought_out_are_kept() {
    use serde_json::{json, Value};
    let hint = |a: &Value| match a["ask"].as_str().unwrap() { "attack" => json!({"attack": a["hint"]}), "block" => json!({"block": a["hint"]}), _ => json!({"act": a["hint"]}) };
    let (r, moves) = sit(["red", "green"], 3, 4, hint);
    // the same game without what was remembered on the way
    crate::web::answer(r#"{"cmd": "play", "decks": ["blue", "green"], "seed": 1, "moves": []}"#);
    let q = json!({"cmd": "play", "decks": ["red", "green"], "seed": 3, "mc": 4, "moves": moves});
    assert_eq!(r, serde_json::from_str::<Value>(&crate::web::answer(&q.to_string())).unwrap());
}

// ---- Pauper: Tron and mono-black
fn tron() -> T { T::duel("ptron", "pblack") }
#[test]
fn urza_lands_give_seven_together() {
    let mut t = tron();
    t.put(0, "Urza's Mine", 1);
    t.put(0, "Urza's Tower", 2);
    assert_eq!(t.0.mana_available(0), 3);
    t.put(0, "Urza's Power Plant", 1);
    assert_eq!(t.0.mana_available(0), 2 + 2 + 3 + 3);
}
#[test]
fn a_filter_changes_the_colour_and_adds_no_mana() {
    let mut t = tron();
    t.put(0, "Urza's Mine", 2);
    t.hand(0, "Crop Rotation");
    assert!(!t.0.legal(0, Action::Cast(From::Hand(0), 0)), "no green");
    let p = t.put(0, "Prophetic Prism", 1);
    assert_eq!(t.0.mana_available(0), 2);
    t.0.pl[0].hand.clear();
    t.hand(0, "Mysidian Elder");
    assert!(!t.0.legal(0, Action::Cast(From::Hand(0), 0)), "three mana from two lands");
    t.put(0, "Urza's Mine", 1);
    t.cast(0);
    assert!(t.at(p).tapped);
    assert_eq!(t.n(0, "Wizard 0/1"), 1);
}
#[test]
fn a_filter_land_does_not_pay_for_itself() {
    let mut t = tron();
    t.put(0, "Conduit Pylons", 1);
    t.hand(0, "Crop Rotation");
    assert!(!t.0.legal(0, Action::Cast(From::Hand(0), 0)));
    t.put(0, "Urza's Mine", 1);
    assert!(t.0.legal(0, Action::Cast(From::Hand(0), 0)));
}
#[test]
fn barrels_filter_once_a_turn_without_tapping() {
    let mut t = tron();
    t.put(0, "Urza's Mine", 4);
    let b = t.put(0, "Barrels of Blasting Jelly", 1);
    t.hand(0, "Crop Rotation");
    t.hand(0, "Crop Rotation");
    t.cast(0);
    assert!(!t.at(b).tapped);
    assert!(!t.0.legal(0, Action::Cast(From::Hand(0), 0)), "once each turn");
}
#[test]
fn noncreature_spells_ping_with_the_wizard_and_the_rod() {
    let mut t = tron();
    t.put(0, "Urza's Mine", 1);
    t.put(0, "Swamp", 2);
    t.put(0, "Mountain", 0);
    t.put(0, "Wizard 0/1", 1);
    t.hand(0, "Black Mage's Rod");
    t.cast(0);
    // the Rod sees no spell of its own, but it brings a Hero
    assert_eq!((t.life(1), t.n(0, "Hero 1/1")), (19, 1));
    let hero = t.0.bf.iter().find(|m| m.card == t.c("Hero 1/1")).unwrap().id;
    assert_eq!(t.pt(hero), (2, 1));
    t.hand(0, "Candy Trail");
    t.cast(0);
    assert_eq!(t.life(1), 17);
}
#[test]
fn flicker_repeats_enter_and_leave_triggers() {
    let mut t = tron();
    t.put(0, "Island", 3);
    let (r, i) = (t.put(0, "Cryogen Relic", 1), t.put(0, "Prophetic Prism", 1));
    t.hand(0, "Ghostly Flicker");
    t.cast(0);
    // the Relic draws for leaving and for entering, the Prism for entering (or two lands come back untapped)
    assert_eq!(t.0.pl[0].hand.len(), 3);
    assert!(t.0.idx(r).is_none() && t.0.idx(i).is_none() && t.n(0, "Cryogen Relic") == 1);
}
#[test]
fn lembas_goes_back_into_the_library() {
    let mut t = tron();
    t.put(0, "Island", 2);
    let l = t.put(0, "Lembas", 1);
    let n = t.0.pl[0].library.len();
    t.use_act(l, 0);
    assert_eq!((t.0.pl[0].library.len(), t.0.pl[0].gy.len(), t.life(0)), (n + 1, 0, 23));
}
#[test]
fn map_and_rotation_find_the_missing_urza_land() {
    let mut t = tron();
    t.put(0, "Urza's Mine", 2);
    t.put(0, "Urza's Tower", 1);
    let m = t.put(0, "Expedition Map", 1);
    t.use_act(m, 0);
    assert_eq!(t.0.pl[0].hand, vec![t.c("Urza's Power Plant")]);
}
#[test]
fn a_wurm_in_the_graveyard_gives_life_once() {
    let mut t = tron();
    t.put(0, "Conduit Pylons", 1);
    t.put(0, "Urza's Mine", 3);
    t.gy(0, "Bramble Wurm");
    t.0.act(0, Action::GyAbility(0, 0));
    assert_eq!((t.life(0), t.0.pl[0].gy.len(), t.0.pl[0].gone.len()), (25, 0, 1));
}
#[test]
fn merchant_counts_devotion_with_itself() {
    let mut t = T::duel("pblack", "ptron");
    t.put(0, "Swamp", 5);
    t.put(0, "Cuombajj Witches", 1);
    t.put(0, "Pestilence", 1);
    t.hand(0, "Gray Merchant of Asphodel");
    t.cast(0);
    assert_eq!((t.life(0), t.life(1)), (26, 14));
}
#[test]
fn defile_shrinks_by_swamps() {
    let mut t = T::duel("pblack", "ptron");
    t.put(0, "Swamp", 5);
    t.put(0, "Barren Moor", 2);
    let w = t.put(1, "Bramble Wurm", 1);
    t.hand(0, "Defile");
    t.cast(0);
    assert_eq!(t.pt(w), (2, 1));
}
#[test]
fn snuff_out_costs_life_with_a_swamp() {
    let mut t = T::duel("pblack", "ptron");
    t.put(1, "Bramble Wurm", 1);
    t.hand(0, "Snuff Out");
    assert!(!t.0.legal(0, Action::Cast(From::Hand(0), LIFE)));
    let s = t.put(0, "Swamp", 1);
    t.cast(LIFE);
    assert_eq!((t.life(0), t.n(1, "Bramble Wurm"), t.at(s).tapped), (16, 0, false));
}
#[test]
fn oubliette_keeps_a_creature_away_and_gives_it_back() {
    let mut t = T::duel("pblack", "ptron");
    t.put(0, "Swamp", 3);
    t.put(1, "Mysidian Elder", 1);
    t.hand(0, "Oubliette");
    t.cast(0);
    assert_eq!((t.n(1, "Mysidian Elder"), t.0.phased.len()), (0, 1));
    let o = t.0.bf.iter().find(|m| m.card == t.c("Oubliette")).unwrap().id;
    let c = t.c("Giant's Boulder");
    let b = t.0.enter(c, 1, 1, 0, false, false, None);
    t.0.settle();
    let _ = (o, b);
    t.put(1, "Urza's Mine", 7);
    t.0.act(1, Action::Ability(b, 0));
    assert_eq!((t.n(0, "Oubliette"), t.n(1, "Mysidian Elder"), t.0.phased.len()), (0, 1, 0));
    // phasing in is not entering
    assert_eq!(t.n(1, "Wizard 0/1"), 0);
}
#[test]
fn shadow_only_meets_shadow() {
    let mut t = T::duel("pblack", "ptron");
    let (s, w) = (t.put(0, "Dauthi Slayer", 1), t.put(1, "Mysidian Elder", 1));
    let z = t.put(0, "Chittering Rats", 1);
    let (a, b) = (t.at(s).kw, t.at(z).kw);
    assert!(!t.0.can_block(t.at(w), a) && t.0.can_block(t.at(w), b) && !t.0.can_block(t.at(s), b));
    // and it has to attack
    let mut o = vec![];
    t.0.force(&mut o);
    assert_eq!(o, vec![(s, 1)]);
}
#[test]
fn the_troll_needs_three_blockers() {
    let mut t = T::duel("pblack", "ptron");
    let k = t.put(0, "Troll of Khazad-dûm", 1);
    t.0.pl[1].life = 6;
    t.put(1, "Mysidian Elder", 2);
    let mut b = vec![(k, 1, vec![])];
    t.0.choose_blocks(1, &mut b);
    assert!(b[0].2.is_empty());
    t.put(1, "Mysidian Elder", 1);
    t.0.choose_blocks(1, &mut b);
    assert_eq!(b[0].2.len(), 3);
}
#[test]
fn swampcycling_finds_a_swamp() {
    let mut t = T::duel("pblack", "ptron");
    t.put(0, "Swamp", 1);
    t.hand(0, "Troll of Khazad-dûm");
    t.0.act(0, Action::Cycle(0));
    assert_eq!(t.0.pl[0].hand, vec![t.c("Swamp")]);
}
#[test]
fn rats_put_a_card_on_top() {
    let mut t = T::duel("pblack", "ptron");
    t.put(0, "Swamp", 3);
    t.0.pl[1].hand.clear();
    t.hand(1, "Bramble Wurm");
    t.hand(0, "Chittering Rats");
    t.cast(0);
    assert_eq!((t.0.pl[1].hand.len(), *t.0.pl[1].library.last().unwrap()), (0, t.c("Bramble Wurm")));
}
#[test]
fn witches_let_the_opponent_choose_too() {
    let mut t = T::duel("pblack", "ptron");
    let w = t.put(0, "Cuombajj Witches", 1);
    t.put(1, "Hero 1/1", 1);
    t.use_act(w, 0);
    assert_eq!(t.n(1, "Hero 1/1"), 0);
    // theirs goes to player 0 or the Witches
    assert!(t.life(0) == 19 || t.at(w).dmg == 1);
}
#[test]
fn pestilence_hits_everything_and_goes_without_creatures() {
    let mut t = T::duel("pblack", "ptron");
    t.put(0, "Swamp", 2);
    t.put(1, "Mysidian Elder", 1);
    let p = t.put(0, "Pestilence", 1);
    t.0.act(0, Action::Repeat(p, 0, 2));
    assert_eq!((t.life(0), t.life(1), t.n(1, "Mysidian Elder")), (18, 18, 1));
    t.0.end_turn();
    assert_eq!(t.n(0, "Pestilence"), 1);
    let mut t = T::duel("pblack", "ptron");
    t.put(0, "Pestilence", 1);
    t.0.end_turn();
    assert_eq!(t.n(0, "Pestilence"), 0);
}
#[test]
fn a_spellbomb_draws_for_black_mana() {
    let mut t = T::duel("pblack", "ptron");
    let s = t.put(0, "Nihil Spellbomb", 1);
    t.put(0, "Swamp", 1);
    t.gy(1, "Bramble Wurm");
    t.use_act(s, 0);
    assert_eq!((t.0.pl[1].gy.len(), t.0.pl[0].hand.len()), (0, 1));
}
#[test]
fn insight_eats_an_artifact_and_comes_back() {
    let mut t = tron();
    t.put(0, "Swamp", 7);
    t.put(0, "Expedition Map", 2);
    t.hand(0, "Eviscerator's Insight");
    t.cast(0);
    let k = t.0.pl[0].gy.iter().position(|&c| c == t.c("Eviscerator's Insight")).unwrap();
    assert!(t.0.legal(0, Action::Cast(From::Gy(k), 0)));
    t.0.act(0, Action::Cast(From::Gy(k), 0));
    assert_eq!((t.n(0, "Expedition Map"), t.0.pl[0].hand.len()), (0, 4));
}

// ---- the Pauper field
fn alt(k: i32) -> i32 { crate::game::ALT - k }

#[test]
fn fireblast_for_two_mountains_and_lava_dart_from_the_graveyard() {
    let mut t = T::duel("pburn", "pfaeries");
    t.put(0, "Mountain", 3);
    t.hand(0, "Fireblast");
    assert!(!t.0.legal(0, Action::Cast(From::Hand(0), 0)));
    t.cast(alt(0));
    assert_eq!((t.n(0, "Mountain"), t.life(1)), (1, 16));
    t.gy(0, "Lava Dart");
    let k = t.0.pl[0].gy.len() - 1;
    let a = Action::Cast(From::Gy(k), alt(0));
    assert!(t.0.legal(0, a));
    t.0.act(0, a);
    assert_eq!((t.n(0, "Mountain"), t.life(1)), (0, 15));
    let dart = t.c("Lava Dart");
    assert!(t.0.pl[0].gone.contains(&dart) && !t.0.pl[0].gy.contains(&dart));
}
#[test]
fn a_kicked_bushwhacker_helps_the_team() {
    let mut t = T::duel("prally", "pfaeries");
    let g = t.put(0, "Goblin Tomb Raider", 1);
    t.put(0, "Mountain", 4);
    let base = t.pt(g).0;
    t.hand(0, "Goblin Bushwhacker");
    t.cast(0);
    assert_eq!(t.pt(g).0, base);
    t.hand(0, "Goblin Bushwhacker");
    t.cast(alt(0));
    assert_eq!(t.pt(g).0, base + 1);
    assert_eq!(t.untapped(0), 4, "three creatures, one land: one mana, then one and the kicker");
}
#[test]
fn ramosian_rally_taps_a_creature_instead_of_paying() {
    let mut t = T::duel("pwhite", "pfaeries");
    t.put(0, "Plains", 1);
    let a = t.put(0, "Novice Inspector", 2);
    t.hand(0, "Ramosian Rally");
    let was = t.pt(a);
    t.cast(alt(0));
    assert_eq!(t.pt(a), (was.0 + 1, was.1 + 1));
    assert_eq!(t.untapped(0), 2, "one creature tapped, the Plains not");
}
#[test]
fn a_plotted_spell_is_free_on_a_later_turn_only() {
    let mut t = T::duel("pburn", "pfaeries");
    t.put(0, "Mountain", 2);
    t.hand(0, "Highway Robbery");
    t.cast(alt(0));
    assert_eq!((t.untapped(0), t.0.pl[0].exile.len()), (0, 1));
    assert!(!t.0.legal(0, Action::Cast(From::Exile(0), 0)));
    t.0.turn += 2;
    assert!(t.0.legal(0, Action::Cast(From::Exile(0), 0)));
}
#[test]
fn escape_needs_three_other_cards() {
    let mut t = T::duel("pterror", "pwhite");
    t.put(0, "Island", 3);
    let x = t.put(1, "Novice Inspector", 1);
    t.gy(0, "Sleep of the Dead");
    t.gy(0, "Island");
    t.gy(0, "Island");
    let a = Action::Cast(From::Gy(0), alt(0));
    assert!(!t.0.legal(0, a));
    t.gy(0, "Island");
    assert!(t.0.legal(0, a));
    t.0.act(0, a);
    assert!(t.at(x).tapped);
    assert_eq!(t.0.pl[0].gone.len(), 3);
}
#[test]
fn an_omen_is_shuffled_in_and_finds_a_land() {
    let mut t = T::duel("pelves", "pwhite");
    t.put(0, "Forest", 1);
    let n = t.0.pl[0].library.len();
    t.hand(0, "Sagu Wildling");
    t.cast(alt(0));
    assert_eq!((t.n(0, "Sagu Wildling"), t.0.pl[0].hand.len(), t.0.pl[0].library.len()), (0, 1, n));
}
#[test]
fn a_ninja_takes_the_place_of_an_unblocked_attacker() {
    let mut t = T::duel("pfaeries", "pwhite");
    t.put(0, "Island", 2);
    let s = t.put(0, "Faerie Seer", 1);
    t.hand(0, "Ninja of the Deep Hours");
    t.hit(&[(s, 1)]);
    assert_eq!((t.n(0, "Ninja of the Deep Hours"), t.n(0, "Faerie Seer"), t.life(1)), (1, 0, 18));
    assert!(t.0.pl[0].hand.contains(&t.c("Faerie Seer")));
    assert_eq!(t.untapped(0), 0, "it is attacking, so tapped");
}
#[test]
fn madness_and_the_third_card_of_the_turn() {
    let mut t = T::duel("pburn", "pfaeries");
    t.put(0, "Mountain", 3);
    t.gy(0, "Sneaky Snacker");
    t.hand(0, "Grab the Prize");
    t.hand(0, "Fiery Temper");
    // the discarded Temper is cast for {R}; two cards drawn are not enough for the Snacker
    t.cast(0);
    assert_eq!((t.life(1), t.untapped(0), t.n(0, "Sneaky Snacker")), (15, 0, 0));
    t.0.draw(0, 1);
    t.0.settle();
    assert_eq!(t.n(0, "Sneaky Snacker"), 1);
}
#[test]
fn ward_must_be_paid() {
    let mut t = T::duel("pfaeries", "pterror");
    let x = t.put(1, "Tolarian Terror", 1);
    t.put(0, "Swamp", 1);
    t.put(0, "Contaminated Aquifer", 1);
    t.hand(0, "Cast Down");
    assert!(!t.0.legal(0, Action::Aim(From::Hand(0), x)));
    t.put(0, "Swamp", 2);
    t.cast(0);
    assert_eq!((t.n(1, "Tolarian Terror"), t.untapped(0)), (0, 0));
}
#[test]
fn a_bestowed_hydra_becomes_a_creature_again() {
    let mut t = T::duel("pelves", "pwhite");
    let e = t.put(0, "Llanowar Elves", 1);
    t.put(0, "Forest", 5);
    t.hand(0, "Nyxborn Hydra");
    let a = Action::Bestow(From::Hand(0), e, 3);
    assert!(t.0.legal(0, a));
    t.0.act(0, a);
    let was = t.pt(e);
    assert!(was.0 >= 4, "{was:?}");
    let i = t.0.idx(e).unwrap();
    t.0.leave(i, crate::db::How::Destroy);
    t.0.settle();
    let h = t.0.bf.iter().find(|m| m.card == t.c("Nyxborn Hydra")).unwrap();
    assert!(t.0.ty(h) & CREATURE != 0 && h.attached == 0 && h.p >= 3);
}
#[test]
fn the_initiative_goes_through_the_rooms_and_to_whoever_hits() {
    let mut t = T::duel("pelves", "pwhite");
    t.put(0, "Forest", 5);
    t.hand(0, "Avenging Hunter");
    t.cast(0);
    assert_eq!(t.0.initiative, Some(0));
    assert_eq!(t.0.pl[0].hand.len(), 1, "the first room finds a basic land");
    let a = t.put(1, "Novice Inspector", 1);
    t.0.active = 1;
    t.hit(&[(a, 0)]);
    if t.life(0) < 20 { assert_eq!(t.0.initiative, Some(1)) }
}
#[test]
fn auras_count_and_flyers_or_haste_are_needed_to_block() {
    let mut t = T::duel("pbogles", "pfaeries");
    let b = t.put(0, "Slippery Bogle", 1);
    t.put(0, "Forest", 6);
    t.hand(0, "Rancor");
    t.aim(b);
    assert_eq!(t.pt(b), (3, 1));
    t.hand(0, "Ancestral Mask");
    t.aim(b);
    assert_eq!(t.pt(b), (5, 3));
    let l = t.put(0, "Silhana Ledgewalker", 1);
    let (g, f) = (t.put(1, "Thorn of the Black Rose", 1), t.put(1, "Faerie Seer", 1));
    assert!(!t.0.can_block(t.at(g), t.at(l).kw));
    assert!(t.0.can_block(t.at(f), t.at(l).kw));
    // hexproof
    assert!(!t.0.targetable(t.0.idx(b).unwrap(), 1) && t.0.targetable(t.0.idx(b).unwrap(), 0));
}
#[test]
fn spellstutter_sprite_counters_what_the_faeries_allow() {
    for (card, hit) in [("Lightning Bolt", true), ("Highway Robbery", false)] {
        let mut t = T::duel("pburn", "pfaeries");
        t.put(0, "Mountain", 3);
        t.put(1, "Island", 2);
        t.hand(1, "Spellstutter Sprite");
        t.hand(0, card);
        let v = t.0.card_view(t.c(card), 0);
        let sprite = t.c("Spellstutter Sprite");
        assert!(t.0.counterspell(sprite).is_some_and(|(_, body)| body));
        t.0.set = Box::leak(Box::new(Settings { counter: -99.0, ..Settings::default() }));
        let gone = t.0.countered(0, v.card, 0, 0).is_some();
        assert_eq!((gone, t.n(1, "Spellstutter Sprite")), (hit, hit as usize), "{card}");
    }
}
#[test]
fn quirion_ranger_once_a_turn() {
    let mut t = T::duel("pelves", "pwhite");
    let r = t.put(0, "Quirion Ranger", 1);
    t.put(0, "Forest", 2);
    let e = t.put(0, "Llanowar Elves", 1);
    let i = t.0.idx(e).unwrap();
    t.0.bf[i].tapped = true;
    t.use_act(r, 0);
    assert!(!t.at(e).tapped);
    assert_eq!((t.n(0, "Forest"), t.0.pl[0].hand.len()), (1, 1));
    assert!(!t.0.legal(0, Action::Ability(r, 0)));
}
#[test]
fn small_effects_of_the_field() {
    // Lead the Stampede takes every creature; the pile of five is gone from the library
    let mut t = T::duel("pelves", "pwhite");
    t.put(0, "Forest", 3);
    let (elf, land) = (t.c("Llanowar Elves"), t.c("Forest"));
    t.0.pl[0].library = vec![land, land, elf, land, elf, elf, land];
    t.hand(0, "Lead the Stampede");
    t.cast(0);
    assert_eq!((t.0.pl[0].hand.len(), t.0.pl[0].library.len()), (3, 4));
    // Deem Inferior: second from the top
    let mut t = T::duel("pterror", "pwhite");
    t.put(0, "Island", 6);
    t.put(1, "Search Party Captain", 1);
    t.hand(0, "Deem Inferior");
    t.cast(0);
    let l = &t.0.pl[1].library;
    assert_eq!((t.n(1, "Search Party Captain"), l[l.len() - 2]), (0, t.c("Search Party Captain")));
    // Brainstorm: three drawn, two put back
    let n = t.0.pl[0].library.len();
    t.put(0, "Island", 1);
    t.hand(0, "Brainstorm");
    t.cast(0);
    assert_eq!((t.0.pl[0].hand.len(), t.0.pl[0].library.len()), (1, n - 1));
    // Reckoner's Bargain: life for the mana value of the sacrifice
    let mut t = T::duel("paffinity", "pwhite");
    t.put(0, "Vault of Whispers", 2);
    let m = t.put(0, "Myr Enforcer", 1);
    t.hand(0, "Reckoner's Bargain");
    t.aim(m);
    assert_eq!((t.life(0), t.0.pl[0].hand.len()), (27, 2));
    // Dispatch: exiles with three artifacts, else taps
    for (n, left) in [(2, 1), (3, 0)] {
        let mut t = T::duel("pwhite", "pelves");
        t.put(0, "Plains", 1);
        t.put(0, "Ancient Den", n);
        let x = t.put(1, "Generous Ent", 1);
        t.hand(0, "Dispatch");
        t.cast(0);
        assert_eq!(t.n(1, "Generous Ent"), left);
        if left == 1 { assert!(t.at(x).tapped) }
    }
    // Snuff Out: 4 life with a Swamp
    let mut t = T::duel("pfaeries", "pwhite");
    t.put(0, "Contaminated Aquifer", 1);
    t.put(1, "Search Party Captain", 1);
    t.hand(0, "Snuff Out");
    t.cast(LIFE);
    assert_eq!((t.life(0), t.n(1, "Search Party Captain")), (16, 0));
}
#[test]
fn an_instant_answers_removal() {
    // Giant Growth saves a 3/3 from Lightning Bolt, not from Cast Down
    let mut t = T::duel("red", "green");
    let k = t.put(1, "Kalonian Tusker", 1);
    t.put(1, "Forest", 1);
    t.hand(1, "Giant Growth");
    let v = t.0.card_view(t.c("Chandra's Spitfire"), 0);
    assert!(!t.0.saved(k, 0, &v, Some(2)), "it survives anyway");
    assert_eq!(t.0.pl[1].hand.len(), 1);
    assert!(!t.0.saved(k, 0, &v, None), "no help against destruction");
    assert_eq!(t.0.pl[1].hand.len(), 1);
    assert!(!t.0.saved(k, 0, &v, Some(3)), "the damage is still dealt");
    assert_eq!((t.0.pl[1].hand.len(), t.pt(k)), (0, (6, 6)));
    // Apostle's Blessing: the spell has no legal target any more
    let mut t = T::duel("pblack", "pterror");
    let k = t.put(1, "Cryptic Serpent", 1);
    t.put(0, "Swamp", 4);
    t.put(1, "Island", 2);
    t.hand(1, "Apostle's Blessing");
    let v = t.0.card_view(t.c("Gray Merchant of Asphodel"), 0);
    assert!(t.0.saved(k, 0, &v, None));
    assert_eq!((t.life(1), t.at(k).tkw >> PROT & 31), (18, 4), "2 life; from black");
    // copies don't know the hand
    let mut t = T::duel("pblack", "pterror");
    let k = t.put(1, "Cryptic Serpent", 1);
    t.put(1, "Island", 2);
    t.hand(1, "Apostle's Blessing");
    let v = t.0.card_view(t.c("Gray Merchant of Asphodel"), 0);
    let mut g = t.0.probe();
    assert!(!g.saved(k, 0, &v, None));
}

#[test]
fn mana_never_costs_the_creature_it_is_paid_for() {
    // the attacker that a Ninja replaces gives mana when sacrificed
    let mut t = T::duel("pelves", "pfaeries");
    let e = t.put(0, "Eldrazi Spawn 0/1", 1);
    t.put(0, "Island", 1);
    t.0.unblocked = vec![e];
    t.hand(0, "Ninja of the Deep Hours");
    assert!(!t.0.legal(0, Action::Ninja(0, e)));
    // another one may go, although that moves everything on the table
    let mut t = T::duel("pelves", "pfaeries");
    t.put(0, "Eldrazi Spawn 0/1", 1);
    t.put(0, "Island", 1);
    let e = t.put(0, "Faerie Seer", 1);
    t.0.unblocked = vec![e];
    t.hand(0, "Ninja of the Deep Hours");
    t.0.act(0, Action::Ninja(0, e));
    assert_eq!((t.n(0, "Ninja of the Deep Hours"), t.n(0, "Faerie Seer"), t.n(0, "Eldrazi Spawn 0/1")), (1, 0, 0));
}

// ---- found by the audit of the Pauper decks
#[test]
fn a_block_saves_only_what_a_trampler_does_not_carry_through() {
    let mut t = T::duel("pbogles", "pwhite");
    let b = t.put(0, "Slippery Bogle", 1);
    t.put(1, "Novice Inspector", 1);
    for n in ["Rancor", "Ancestral Mask", "Ancestral Mask"] {
        t.put(0, "Forest", 3);
        t.hand(0, n);
        t.aim(b);
    }
    assert!(t.at(b).p >= 7);
    let blocks = |t: &T| { let mut v = vec![(b, 1u8, vec![])]; t.0.choose_blocks(1, &mut v); v[0].2.len() };
    assert_eq!(blocks(&t), 0, "at 20 life the block is a wasted creature");
    // the two toughness it absorbs keep the player alive
    t.0.pl[1].life = t.at(b).p;
    assert_eq!(blocks(&t), 1);
}
#[test]
fn blocks_keep_the_initiative() {
    let mut t = T::duel("paffinity", "pelves");
    let a = t.put(0, "Myr Enforcer", 1);
    t.put(1, "Avenging Hunter", 1);
    let blocks = |t: &T| { let mut v = vec![(a, 1u8, vec![])]; t.0.choose_blocks(1, &mut v); v[0].2.len() };
    t.0.initiative = Some(1);
    assert_eq!(blocks(&t), 1);
}
#[test]
fn removal_sees_what_an_aura_does() {
    let mut t = T::duel("pelves", "pbogles");
    let b = t.put(1, "Slippery Bogle", 1);
    t.put(1, "Utopia Sprawl", 1);
    // with these the Mask gives +6/+6
    t.put(1, "Abundant Growth", 2);
    let m = t.put(1, "Ancestral Mask", 1);
    let i = t.0.idx(m).unwrap();
    t.0.bf[i].attached = b;
    t.0.refresh();
    t.put(0, "Forest", 2);
    t.gy(0, "Llanowar Elves");
    t.hand(0, "Masked Vandal");
    t.cast(0);
    assert_eq!((t.n(1, "Ancestral Mask"), t.n(1, "Utopia Sprawl")), (0, 1));
}
#[test]
fn krark_clan_shaman_several_times_at_once() {
    let mut t = T::duel("paffinity", "pelves");
    let k = t.put(0, "Krark-Clan Shaman", 1);
    t.put(0, "Ichor Wellspring", 3);
    t.put(1, "Masked Vandal", 1); // 1/3
    t.put(1, "Avenging Hunter", 1); // 5/4
    assert!(!t.0.legal(0, Action::Repeat(k, 0, 4)));
    t.0.act(0, Action::Repeat(k, 0, 3));
    assert_eq!((t.n(1, "Masked Vandal"), t.n(1, "Avenging Hunter"), t.n(0, "Krark-Clan Shaman"), t.n(0, "Ichor Wellspring")), (0, 1, 0, 0));
}
#[test]
fn mana_of_the_right_colour_is_kept_and_does_not_outlive_the_phase() {
    let mut t = T::duel("prally", "pwhite");
    t.0.pl[0].pool = [0, 0, 0, 1, 1, 0];
    t.hand(0, "Gingerbrute");
    t.hand(0, "Lightning Bolt");
    t.cast(0);
    assert_eq!(t.0.pl[0].pool, [0, 0, 0, 1, 0, 0]);
    t.0.empty_pools();
    assert_eq!(t.0.pl[0].pool, [0; 6]);
}
#[test]
fn an_exiled_card_lasts_until_the_end_of_the_next_turn() {
    let mut t = T::duel("prally", "pwhite");
    let c = t.put(0, "Clockwork Percussionist", 2);
    let kill = |t: &mut T, id| { let i = t.0.idx(id).unwrap(); t.0.leave(i, crate::db::How::Destroy); t.0.settle() };
    // on the opponent's turn: through the next one; on one's own: through the one after the opponent's
    t.0.active = 1;
    kill(&mut t, c);
    assert_eq!(t.0.pl[0].exile[0].until, t.0.turn + 1);
    t.0.active = 0;
    let id = t.0.bf.iter().find(|m| m.ctrl == 0).unwrap().id;
    kill(&mut t, id);
    assert_eq!(t.0.pl[0].exile[1].until, t.0.turn + 2);
}
#[test]
fn quirion_ranger_does_not_untap_an_opposing_creature() {
    let mut t = T::duel("pelves", "pwhite");
    let r = t.put(0, "Quirion Ranger", 1);
    t.put(0, "Forest", 1);
    let x = t.put(1, "Novice Inspector", 1);
    let i = t.0.idx(x).unwrap();
    t.0.bf[i].tapped = true;
    t.use_act(r, 0);
    assert!(t.at(x).tapped);
}
#[test]
fn the_narrowest_counterspell_is_used() {
    let mut t = T::duel("pburn", "pfaeries");
    t.put(1, "Island", 3);
    t.hand(1, "Counterspell");
    t.hand(1, "Dispel");
    let bolt = t.c("Lightning Bolt");
    t.0.set = Box::leak(Box::new(Settings { counter: -99.0, ..Settings::default() }));
    assert!(t.0.countered(0, bolt, 0, 0).is_some());
    assert_eq!(t.0.pl[1].hand, vec![t.c("Counterspell")]);
    // and against a deck without instants it is worth nothing
    assert_eq!(T::duel("pelves", "pfaeries").0.reach(1, t.c("Dispel")), 0.0);
}
#[test]
fn burn_that_kills_together_goes_to_the_face() {
    let mut t = T::duel("pburn", "pwhite");
    t.0.pl[1].life = 9;
    t.put(1, "Leonardo, Big Brother", 1);
    t.put(0, "Mountain", 3);
    t.hand(0, "Lightning Bolt");
    t.hand(0, "Lava Dart");
    t.hand(0, "Fireblast");
    t.0.pl[0].land_drops = 0;
    // Bolt 3, Dart 1, Fireblast 4 for two Mountains, Dart again for the third
    t.0.main_phase();
    assert!(t.0.over);
}
#[test]
fn a_ninja_waits_for_the_attack() {
    let mut t = T::duel("pfaeries", "pwhite");
    t.put(0, "Island", 4);
    t.put(0, "Faerie Seer", 1);
    t.hand(0, "Ninja of the Deep Hours");
    t.0.pl[0].land_drops = 0;
    t.0.finish_turn();
    assert_eq!((t.n(0, "Ninja of the Deep Hours"), t.life(1)), (1, 18));
}

#[test]
fn enough_toughness_stops_a_lethal_trampler() {
    let mut t = T::duel("pbogles", "pfaeries");
    let a = t.put(0, "Slippery Bogle", 1);
    for n in ["Rancor", "Ancestral Mask", "Ancestral Mask"] {
        t.put(0, "Forest", 3);
        t.hand(0, n);
        t.aim(a);
    }
    t.put(1, "Faerie Seer", 1); // 1/1
    t.put(1, "Augur of Bolas", 1); // 1/3
    // either alone lets too much through
    t.0.pl[1].life = t.at(a).p - 3;
    let mut v = vec![(a, 1u8, vec![])];
    t.0.choose_blocks(1, &mut v);
    assert_eq!(v[0].2.len(), 2);
    // here the Augur alone is enough
    t.0.pl[1].life = t.at(a).p - 2;
    let mut v = vec![(a, 1u8, vec![])];
    t.0.choose_blocks(1, &mut v);
    assert_eq!(v[0].2.len(), 1);
}
#[test]
fn a_counterspell_is_answered_with_another() {
    let mut t = T::duel("pterror", "pfaeries");
    t.put(0, "Island", 9);
    t.hand(0, "Tolarian Terror");
    t.hand(0, "Dispel");
    t.put(1, "Island", 2);
    t.hand(1, "Counterspell");
    let h = t.0.pl[0].hand.iter().position(|&c| c == t.c("Tolarian Terror")).unwrap();
    t.0.act(0, Action::Cast(From::Hand(h), 0));
    assert_eq!((t.n(0, "Tolarian Terror"), t.0.pl[0].hand.len(), t.0.pl[1].hand.len()), (1, 0, 0));
}
#[test]
fn mana_is_kept_for_a_playable_exiled_card() {
    let mut t = T::duel("prally", "pwhite");
    t.0.pl[0].pool = [0, 0, 0, 1, 1, 0];
    t.hand(0, "Gingerbrute");
    let card = t.c("Lightning Bolt");
    let until = t.0.turn;
    t.0.pl[0].exile.push(Playable { card, until, burn: 0, after: 0, free: false });
    t.cast(0);
    assert_eq!(t.0.pl[0].pool, [0, 0, 0, 1, 0, 0]);
}
#[test]
fn a_spell_with_a_limit_counters_first() {
    let mut t = T::duel("pburn", "pfaeries");
    t.put(1, "Island", 4);
    t.hand(1, "Counterspell");
    t.hand(1, "Spellstutter Sprite");
    let bolt = t.c("Lightning Bolt");
    t.0.set = Box::leak(Box::new(Settings { counter: -99.0, ..Settings::default() }));
    assert!(t.0.countered(0, bolt, 0, 0).is_some());
    assert_eq!(t.0.pl[1].hand, vec![t.c("Counterspell")]);
}

#[test]
fn two_galvanic_blasts_kill_together() {
    let mut t = T::duel("prally", "pwhite");
    t.0.pl[1].life = 4;
    t.put(1, "Leonardo, Big Brother", 1);
    t.put(0, "Mountain", 2);
    t.hand(0, "Galvanic Blast");
    t.hand(0, "Galvanic Blast");
    t.0.pl[0].land_drops = 0;
    t.0.main_phase();
    assert!(t.0.over);
}

#[test]
fn a_treasure_is_not_sacrificed_for_mana_and_as_a_cost() {
    let mut t = T::duel("paffinity", "pwhite");
    let m = t.put(0, "Makeshift Munitions", 1);
    // Treasures come from the deck's own cards; an Eldrazi Spawn or any other token of that kind would do as well
    let tok = |t: &mut T| { let c = t.c("Treasure"); t.0.enter(c, 0, 0, 0, false, false, None); };
    tok(&mut t);
    assert!(!t.0.legal(0, Action::Ability(m, 0)));
    tok(&mut t);
    assert!(t.0.legal(0, Action::Ability(m, 0)));
    t.use_act(m, 0);
    assert_eq!((t.n(0, "Treasure"), t.life(1)), (0, 19));
}

// ---- Altar Tron
#[test]
fn retriever_returns_another_artifact() {
    let mut t = T::duel("paltar", "pwhite");
    let a = t.put(0, "Ashnod's Altar", 1);
    t.put(0, "Myr Retriever", 1);
    // alone in the graveyard it can't return itself
    t.use_act(a, 0);
    assert_eq!((t.0.pl[0].pool[5], t.0.pl[0].hand.len(), t.0.pl[0].gy.len()), (2, 0, 1));
    // but it can return the other one
    t.put(0, "Myr Retriever", 1);
    t.use_act(a, 0);
    assert_eq!((t.0.pl[0].pool[5], t.0.pl[0].hand.len(), t.0.pl[0].gy.len()), (4, 1, 1));
}
#[test]
fn retrievers_that_die_together_return_each_other() {
    let mut t = T::duel("paltar", "pwhite");
    t.put(0, "Myr Retriever", 2);
    for m in &mut t.0.bf { m.dmg = 1 }
    t.0.settle();
    assert_eq!((t.0.pl[0].hand.len(), t.0.pl[0].gy.len()), (2, 0));
}
#[test]
fn a_storm_spell_comes_last() {
    let mut t = T::duel("paltar", "pwhite");
    t.put(0, "Forest", 3);
    t.hand(0, "Weather the Storm");
    t.hand(0, "Candy Trail");
    let (storm, trail) = (Action::Cast(From::Hand(0), 1), Action::Cast(From::Hand(1), 1));
    let r = [(3.0, storm), (1.0, trail)];
    assert_eq!(t.0.before_storm(0, storm, &r), Some(trail));
    assert_eq!(t.0.before_storm(0, trail, &r), None);
    // not if the storm spell could no longer be paid for
    t.0.bf[0].tapped = true;
    assert_eq!(t.0.before_storm(0, storm, &r), None);
}
#[test]
fn golem_foundry_counts_artifact_spells() {
    let mut t = T::duel("paltar", "pwhite");
    let f = t.put(0, "Golem Foundry", 1);
    t.put(0, "Forest", 9);
    for _ in 0..3 { t.hand(0, "Candy Trail"); t.cast(1) }
    t.hand(0, "Malevolent Rumble"); // not an artifact
    t.cast(1);
    assert_eq!(t.at(f).charge, 3);
    t.use_act(f, 0);
    assert_eq!((t.at(f).charge, t.n(0, "Golem 3/3")), (0, 1));
    assert!(!t.0.legal(0, Action::Ability(f, 0)));
}
#[test]
fn storm_copies_for_every_earlier_spell() {
    let mut t = T::duel("paltar", "pfaeries");
    t.put(0, "Forest", 5);
    for _ in 0..3 { t.hand(0, "Candy Trail"); t.cast(1) }
    t.hand(0, "Weather the Storm");
    t.cast(1);
    assert_eq!(t.0.pl[0].life, 20 + 4 * 3);
    // counterspells stop the spell but not its copies, and count as spells themselves only if they came before
    let mut t = T::duel("paltar", "pfaeries");
    t.put(0, "Forest", 3);
    t.0.pl[1].hand.clear();
    t.hand(0, "Candy Trail");
    t.cast(1);
    t.put(1, "Island", 2);
    t.hand(1, "Counterspell");
    t.hand(0, "Weather the Storm");
    t.0.looping = true; // the opponent counters whatever it can
    t.cast(1);
    t.0.looping = false;
    assert_eq!((t.0.pl[0].life, t.0.pl[1].hand.len()), (23, 0));
}
#[test]
fn refractor_filters_any_number_of_times_for_two() {
    let mut t = T::duel("paltar", "pwhite");
    t.put(0, "Energy Refractor", 1);
    t.put(0, "Conduit Pylons", 3);
    t.hand(0, "Weather the Storm"); // {1}{G}: one for {1}, two through the Refractor or one more through a Pylons
    assert!(t.0.legal(0, Action::Cast(From::Hand(0), 1)));
    let mut t = T::duel("paltar", "pwhite");
    let r = t.put(0, "Energy Refractor", 1);
    let i = t.0.idx(r).unwrap();
    t.0.bf[i].tapped = true; // it doesn't tap
    t.put(0, "Urza's Mine", 2);
    t.hand(0, "Weather the Storm");
    assert!(!t.0.legal(0, Action::Cast(From::Hand(0), 1))); // needs three
    t.put(0, "Urza's Mine", 1);
    t.cast(1);
    assert_eq!(t.0.mana_available(0), 0);
}
#[test]
fn altar_loop() {
    let run = Action::Combo(Combo::Altar);
    let pay = Action::Combo(Combo::AltarPays);
    // one Retriever is not enough
    let mut t = T::duel("paltar", "pfaeries");
    t.put(0, "Ashnod's Altar", 1);
    t.put(0, "Myr Retriever", 1);
    assert!(!t.0.legal(0, run));
    // the second may be in play, in hand or in the graveyard
    for place in 0..3 {
        let mut t = T::duel("paltar", "pfaeries");
        t.0.pl[1].hand.clear();
        t.put(0, "Ashnod's Altar", 1);
        t.put(0, "Myr Retriever", 1);
        match place { 0 => { t.put(0, "Myr Retriever", 1); } 1 => t.hand(0, "Myr Retriever"), _ => t.gy(0, "Myr Retriever") }
        assert!(t.0.legal(0, run) && !t.0.legal(0, pay));
        t.0.act(0, run);
        assert!(t.0.pl[0].looped && !t.0.pl[0].infinite, "place {place}");
        // a round pays for itself and no more (with both in play the first one is a mana ahead)
        assert_eq!(t.0.pl[0].pool[5], if place == 0 { 2 } else { 0 });
        assert!(!t.0.legal(0, run) && !t.0.legal(0, pay)); // nothing to use it for yet
        let c = t.c("Myr Retriever");
        let q = &t.0.pl[0];
        assert_eq!(t.n(0, "Myr Retriever") + q.hand.iter().chain(&q.gy).filter(|&&x| x == c).count(), 2);
        // a Foundry, paid for with real mana
        t.0.pl[0].hand.clear();
        t.hand(0, "Golem Foundry");
        assert!(!t.0.legal(0, Action::Cast(From::Hand(0), 1)));
        t.put(0, "Conduit Pylons", 3);
        t.cast(1);
        assert!(t.0.legal(0, pay));
        t.0.act(0, pay);
        assert!(t.n(0, "Golem 3/3") >= 10 && !t.0.over && t.0.pl[0].infinite && t.0.pl[0].pool[5] > 1000);
        assert!(!t.0.legal(0, pay));
    }
    // with the Foundry in play from the start
    let mut t = T::duel("paltar", "pfaeries");
    t.0.pl[1].hand.clear();
    t.put(0, "Ashnod's Altar", 1);
    t.put(0, "Myr Retriever", 2);
    t.put(0, "Golem Foundry", 1);
    t.0.act(0, run);
    assert!(t.0.pl[0].infinite);
    t.0.end_turn();
    assert_eq!(t.0.pl[0].pool, [0; 6]);
    // Pactdoll Terror wins at once
    let mut t = T::duel("paltar", "pfaeries");
    t.0.pl[1].hand.clear();
    t.put(0, "Ashnod's Altar", 1);
    t.put(0, "Myr Retriever", 2);
    t.put(0, "Pactdoll Terror", 1);
    t.0.act(0, run);
    t.0.act(0, pay);
    assert!(t.0.over && t.0.pl[0].alive);
}
#[test]
fn a_counterspell_stops_the_altar_loop() {
    let mut t = T::duel("paltar", "pfaeries");
    t.0.pl[1].hand.clear();
    t.put(0, "Ashnod's Altar", 1);
    t.put(0, "Myr Retriever", 1);
    t.gy(0, "Myr Retriever");
    t.put(1, "Island", 2);
    t.hand(1, "Counterspell");
    t.0.act(0, Action::Combo(Combo::Altar));
    assert!(!t.0.pl[0].infinite && t.0.pl[1].hand.is_empty());
    assert_eq!((t.n(0, "Myr Retriever"), t.0.pl[0].gy.len()), (0, 2));
    assert!(!t.0.legal(0, Action::Combo(Combo::Altar)));
}
#[test]
fn a_spawn_aimed_at_is_not_spent_for_mana() {
    let mut t = T::duel("paltar", "pwhite");
    let s = t.put(0, "Eldrazi Spawn 0/1", 1);
    t.put(0, "Conduit Pylons", 2); // {1}{B} through a filter takes both, and a third mana
    t.hand(0, "Eviscerator's Insight");
    assert!(!t.0.legal(0, Action::Aim(From::Hand(0), s)));
    t.put(0, "Conduit Pylons", 1);
    t.aim(s);
    assert_eq!((t.n(0, "Eldrazi Spawn 0/1"), t.0.pl[0].hand.len()), (0, 2));
}
#[test]
fn the_map_is_used_before_the_land() {
    let mut t = T::duel("paltar", "pwhite");
    t.0.pl[1].hand.clear();
    t.put(0, "Expedition Map", 1);
    t.put(0, "Urza's Mine", 1);
    t.put(0, "Urza's Tower", 1);
    t.hand(0, "Forest");
    t.0.main_phase();
    assert_eq!((t.n(0, "Urza's Power Plant"), t.n(0, "Forest")), (1, 0));
}
