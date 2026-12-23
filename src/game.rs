//! Game state and rules: mana, casting, triggers, effects, combat, turns. Decisions live in pilot.rs.
//!
//! Simplifications (README, "What the engine leaves out"): no real stack (a spell resolves after each opponent had
//! one chance to counter it; triggers resolve in order), targets are picked on resolution.
use crate::db::*;

#[derive(Clone)]
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() as u128 * n as u128) >> 64) as usize
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

#[derive(Clone)]
pub struct Perm {
    pub id: u32,
    pub card: CardId,
    pub owner: u8,
    pub ctrl: u8,
    pub tapped: bool,
    pub sick: bool,
    pub counters: i32,
    pub charge: i32,
    pub dmg: i32,
    pub deathtouched: bool,
    pub attached: u32,
    pub attacking: Option<u8>,
    pub attacked: bool,
    /// the planeswalker it attacks (0: the player)
    pub at_pw: u32,
    /// under another player's control until end of turn: whose it is
    pub stolen: Option<u8>,
    pub loy_used: bool,
    /// skips its next untap
    pub frozen: bool,
    /// an Aura's chosen colour, as a mask
    pub chosen: u8,
    pub guard: bool,
    /// must attack on its controller's next turn
    pub goad: bool,
    pub awake: bool,
    /// regeneration shields
    pub shield: i32,
    /// transformed: the front face
    pub front: Option<CardId>,
    pub myriad: bool,
    pub hidden: Option<CardId>,
    /// Cursed Mirror: the real card, back at end of turn
    pub orig: Option<CardId>,
    // until end of turn
    pub tp: i32,
    pub tt: i32,
    pub tkw: Keys,
    pub tbase: Option<[i32; 2]>,
    pub tsub: u128,
    // derived (refresh)
    pub p: i32,
    pub t: i32,
    pub kw: Keys,
    pub subs: u128,
}

/// What filters and triggers see of a card or permanent; a snapshot outlives the permanent.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub id: u32,
    pub card: CardId,
    pub ctrl: u8,
    pub types: u8,
    pub subs: u128,
    pub kw: Keys,
    pub colors: u8,
    pub p: i32,
    pub t: i32,
    pub mv: i32,
    pub token: bool,
    pub legendary: bool,
    pub basic: bool,
    pub tapped: bool,
    pub attacking: bool,
    pub ready: bool,
    pub counters: i32,
    pub commander: bool,
}

#[derive(Clone)]
pub struct Playable {
    pub card: CardId,
    /// playable while `turn <= until`
    pub until: u32,
    pub burn: i32,
    /// not before this turn
    pub after: u32,
    /// plotted: costs nothing
    pub free: bool,
}

#[derive(Clone)]
pub struct Player {
    /// parts of the pilot switched off, for comparisons
    pub off: u32,
    /// for each counterspell in the deck: the share of the opponents' spells it can counter
    pub reach: std::sync::Arc<[(CardId, f32)]>,
    pub deck: u8,
    pub alive: bool,
    pub life: i32,
    pub hand: Vec<CardId>,
    pub library: Vec<CardId>, // top = end
    pub gy: Vec<CardId>,
    /// exiled for good
    pub gone: Vec<CardId>,
    pub poison: i32,
    /// this many cards on top of the library are known (after scry)
    pub known: usize,
    pub spells: i32,
    /// cards drawn, and creatures attacked with, this turn
    pub drawn: i32,
    pub attackers: i32,
    pub energy: i32,
    /// the room of the Undercity (0: outside)
    pub room: usize,
    /// lingering "copy your next instant or sorcery"
    pub copies: i32,
    /// unbounded mana this turn (a combo)
    pub infinite: bool,
    /// the Altar loop runs this turn: unbounded casts and deaths
    pub looped: bool,
    /// Vizkopa Guildmage: opponents lose the life this player gains
    pub drain: i32,
    pub emblem: bool,
    /// Assault Formation is out
    pub tdmg: bool,
    /// the pilot's weight of life (see pilot.rs)
    pub lw: f32,
    pub exile: Vec<Playable>,
    pub pool: [i32; 6],
    pub land_drops: i32,
    pub cmd_zone: bool,
    pub tax: i32,
    pub cmd_dmg: [i32; 4],
    pub dmg_turn: i32,
    pub entered: i32,
    pub gy_cards: bool,
    pub out_turn: u32,
    /// the pilot looks at one card at a time (for comparison)
    pub greedy: bool,
    /// values every card in hand alike (for comparison)
    pub flat: bool,
    /// Keeps any hand with two to five lands (the old rule, to compare with).
    pub land_count: bool,
}

#[derive(Clone)]
struct Pending {
    src: View,
    ctrl: u8,
    idx: u8,
    it: View,
    that: u8,
    x: i32,
}

pub struct Ctx {
    pub ctrl: u8,
    pub src: View,
    pub it: View,
    pub that: u8,
    pub x: i32,
    pub used: Vec<u32>,
    /// chosen target (0: the pilot picks on resolution)
    pub tgt: u32,
}

/// `Cast` with this in place of X: with buyback.
pub const BUYBACK: i32 = 2;
/// `Cast` with this in place of X: for life instead of mana.
pub const LIFE: i32 = 3;
/// `Cast` with this, or that much less for the next ones, in place of X: the card's other ways to cast it (`alt`).
pub const ALT: i32 = -10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Hand(usize),
    Cmd,
    Exile(usize),
    Top,
    /// flashback
    Gy(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pass,
    Land(From),
    /// x, or the first chapter of a read-ahead Saga
    Cast(From, i32),
    Ability(u32, u8),
    /// the same several times
    Repeat(u32, u8, u8),
    Equip(u32, u32),
    /// an ability with this target
    AbilityAt(u32, u8, u32),
    /// as an Aura on this creature, with X
    Bestow(From, u32, i32),
    /// this card from hand in place of this unblocked attacker
    Ninja(usize, u32),
    Cycle(usize),
    /// cast with this permanent as the target, or as the sacrifice
    Aim(From, u32),
    /// an ability of a card in the graveyard
    GyAbility(usize, u8),
    /// cast the first card and counter it with the second, to exile it (Hedron Alignment)
    SelfCounter(usize, usize),
    /// the first spell makes a copy of the second
    Double(From, From),
    /// a loop: see combo.rs
    Combo(crate::combo::Combo),
}

/// Added to a player's number in an attack: their planeswalker.
pub const PW: u8 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Main1,
    Combat,
    Main2,
}

/// Counted for the reports.
#[derive(Clone, Default)]
pub struct Stats {
    /// won by a card's effect or by poison
    pub alt_win: bool,
    pub mana_spent: [i32; 4],
    pub cards_drawn: [i32; 4],
    pub dmg_dealt: [i32; 4],
    pub cmd_cast: [u32; 4], // turn first cast
}

pub struct Settings {
    /// how much more a strong opponent's resources count than a weak one's (0: all alike)
    pub focus: f32,
    /// 60-card games: what life is worth to the pilot, 3.0 in Commander
    pub life_w: f32,
    /// what an assembled combo is worth to the pilot; the pieces count by how close they are
    pub plan: f32,
    /// a combo one turn further away is worth this share
    pub delay: f32,
    /// mana kept for a counterspell in hand
    pub hold: f32,
    /// a spell that costs less than this is not worth a counterspell
    pub counter: f32,
    /// creatures worth less are not saved from removal with a card from hand
    pub save: f32,
    /// likewise for a card wanted in every zone
    pub wish: f32,
    pub max_turns: u32,
}
impl Default for Settings {
    fn default() -> Settings {
        Settings { focus: 1.5, life_w: 4.2, plan: 25.0, delay: 0.9, hold: 2.5, counter: 2.2, save: 4.0, wish: 1.0, max_turns: 200 }
    }
}

#[derive(Clone)]
pub struct Game {
    pub db: &'static Db,
    pub set: &'static Settings,
    pub rng: Rng,
    pub pl: Vec<Player>,
    pub bf: Vec<Perm>,
    pub turn: u32, // counts every player's turn
    pub active: u8,
    pub phase: Phase,
    pub monarch: Option<u8>,
    pub initiative: Option<u8>,
    /// after blocks: the unblocked attackers, and who took whose place (ninjutsu)
    pub unblocked: Vec<u32>,
    pub ninjas: Vec<(u32, u32)>,
    pub extra_combat: i32,
    pub next_id: u32,
    pub depth: u8,
    /// copies: the library order and opponents' hands aren't known, so cards are drawn at random
    pub hidden: bool,
    /// the land chosen for this turn, not played yet
    pub land: Option<CardId>,
    queue: Vec<Pending>,
    pub log: Option<Vec<String>>,
    /// with a log: the table after each play (and how many lines the log had)
    pub frames: Vec<(usize, serde_json::Value)>,
    /// a person in one of the seats (None in copies)
    pub human: Option<Box<crate::human::Human>>,
    pub stats: Stats,
    pub mc: Option<crate::pilot::Mc>,
    pub over: bool,
    /// Monte Carlo passed in the second main phase: nothing more this turn
    pub passed: bool,
    pub aim: u32,
    /// all damage goes to the opponent: a sequence that kills
    pub face: bool,
    /// the spell that counterspells are being cast over: caster, card, X, target
    pub contested: Option<(u8, CardId, i32, u32)>,
    pub fizzled: bool,
    /// phased out, each with the permanent that keeps it away
    pub phased: Vec<(u32, Perm)>,
    /// what counterspells cost more right now
    surcharge: i32,
    /// a loop is on the stack: whoever can counter a part of it does
    pub looping: bool,
    /// permanents whose card has left the graveyard by a trigger while their own still waits
    regrown: Vec<u32>,
    pub died: i32,
    pub fog: bool,
    pub lw: f32,
}

#[macro_export]
macro_rules! say { ($g:expr, $($a:tt)*) => { if $g.log.is_some() { let s = format!($($a)*); $g.log.as_mut().unwrap().push(s); } } }

pub fn matches(f: &Filter, v: &View, me: u8, me_id: u32, tribe: u128) -> bool {
    f.0.is_empty() || f.0.iter().any(|f| {
        (f.types == 0 || f.types & v.types == f.types)
            && f.not_types & v.types == 0
            && (f.sub == 0 || f.sub & v.subs != 0)
            && f.not_sub & v.subs == 0
            && f.kw & v.kw == f.kw
            && f.not_kw & v.kw == 0
            && match f.who { Who::Any => true, Who::You => v.ctrl == me, Who::Opp => v.ctrl != me }
            && !(f.other && v.id == me_id)
            && f.token.map_or(true, |t| t == v.token)
            && (!f.basic || v.basic)
            && f.legendary.map_or(true, |t| t == v.legendary)
            && f.tapped.map_or(true, |t| t == v.tapped)
            && (!f.attacking || v.attacking)
            && (!f.ready || v.ready)
            && (!f.commander || v.commander)
            && (!f.tribe || tribe & v.subs != 0)
            && (!f.counters || v.counters > 0)
            && (f.colors == 0 || f.colors & v.colors != 0)
            && f.not_colors & v.colors == 0
            && (!f.colorless || v.colors == 0)
            && (f.pow.0..=f.pow.1).contains(&v.p)
            && (f.tough.0..=f.tough.1).contains(&v.t)
            && (f.mv.0..=f.mv.1).contains(&v.mv)
    })
}

struct Source {
    i: usize,
    mask: u8,
    n: i32,
    sac: bool,
    creature: bool,
    haste: bool,
    both: bool,
    /// one of several units of the same source
    unit: bool,
}

impl Game {
    pub fn new(db: &'static Db, set: &'static Settings, decks: &[usize], seed: u64) -> Game {
        let mut rng = Rng(seed.wrapping_mul(0x2545F4914F6CDD1D) ^ 0xA5A5);
        let pl = decks.iter().map(|&d| {
            let dk = &db.decks[d];
            let mut library = dk.cards.clone();
            rng.shuffle(&mut library);
            Player {
                deck: d as u8, alive: true, life: if dk.commander.is_some() { 40 } else { 20 }, hand: vec![], library, gy: vec![], gone: vec![], poison: 0, known: 0, spells: 0, drawn: 0, attackers: 0, energy: 0, room: 0, copies: 0, infinite: false, looped: false, drain: 0, emblem: false, tdmg: false,
                lw: if dk.commander.is_some() { 3.0 } else { set.life_w }, exile: vec![], pool: [0; 6],
                land_drops: 0, cmd_zone: dk.commander.is_some(), tax: 0, cmd_dmg: [0; 4], dmg_turn: 0, entered: 0,
                gy_cards: dk.cards.iter().any(|&c| db.cards[c as usize].gy), out_turn: 0, greedy: false, flat: false, land_count: false, off: 0, reach: std::sync::Arc::from([]),
            }
        }).collect();
        let mut g = Game {
            db, set, rng, pl, bf: vec![], turn: 0, active: 0, phase: Phase::Main1, monarch: None, initiative: None, unblocked: vec![], ninjas: vec![], extra_combat: 0,
            next_id: 1, depth: 0, hidden: false, land: None, queue: vec![], log: None, frames: vec![], human: None, stats: Stats::default(), mc: None, over: false, passed: false,
            aim: 0, face: false, contested: None, phased: vec![], surcharge: 0, fizzled: false, looping: false, regrown: vec![], died: 0, fog: false, lw: 3.0,
        };
        for p in 0..decks.len() as u8 {
            let mut of: Vec<(CardId, f32)> = vec![];
            for &c in &g.deck(p).cards {
                let Some((Fx::Counter { f, .. }, _)) = g.counterspell(c) else { continue };
                if of.iter().any(|x| x.0 == c) { continue }
                let theirs: Vec<CardId> = g.opps(p).iter().flat_map(|&q| g.deck(q).cards.iter().copied()).filter(|&x| g.def(x).types & LAND == 0).collect();
                let hit = theirs.iter().filter(|&&x| g.fits(f, &g.card_view(x, 1 - p.min(1)), p, 0)).count();
                of.push((c, hit as f32 / theirs.len().max(1) as f32));
            }
            g.pl[p as usize].reach = of.into();
        }
        g
    }
    /// A copy without the log.
    pub fn shallow(&self) -> Game {
        Game {
            db: self.db, set: self.set, rng: self.rng.clone(), pl: self.pl.clone(), bf: self.bf.clone(), turn: self.turn,
            active: self.active, phase: self.phase, monarch: self.monarch, initiative: self.initiative, unblocked: self.unblocked.clone(), ninjas: self.ninjas.clone(), extra_combat: self.extra_combat, next_id: self.next_id,
            depth: self.depth, hidden: self.hidden, land: self.land, queue: self.queue.clone(), log: None, frames: vec![], human: None, stats: self.stats.clone(), mc: self.mc,
            over: self.over, passed: self.passed, aim: self.aim, face: self.face, contested: None, phased: self.phased.clone(), surcharge: self.surcharge, fizzled: self.fizzled, looping: self.looping, regrown: self.regrown.clone(), died: self.died, fog: self.fog, lw: self.lw,
        }
    }
    pub fn def(&self, c: CardId) -> &'static Card {
        &self.db.cards[c as usize]
    }
    /// Card types on the battlefield: an awakened land is a creature too.
    pub fn ty(&self, m: &Perm) -> u8 {
        let d = self.def(m.card);
        if m.attached != 0 && d.r.bestow.is_some() { return d.types & !CREATURE }
        d.types | if m.awake { CREATURE } else { 0 }
    }
    pub fn name(&self, p: u8) -> String {
        format!("P{} {}", p + 1, self.db.decks[self.pl[p as usize].deck as usize].slug)
    }
    pub fn deck(&self, p: u8) -> &'static Deck {
        &self.db.decks[self.pl[p as usize].deck as usize]
    }
    pub fn opps(&self, p: u8) -> Vec<u8> {
        // in turn order after p
        let n = self.pl.len() as u8;
        (1..n).map(|k| (p + k) % n).filter(|&q| self.pl[q as usize].alive).collect()
    }
    pub fn view(&self, i: usize) -> View {
        let m = &self.bf[i];
        let d = self.def(m.card);
        View { id: m.id, card: m.card, ctrl: m.ctrl, types: self.ty(m), subs: m.subs, kw: m.kw, colors: d.colors, p: m.p,
               t: m.t, mv: d.mv, token: d.token || m.myriad, legendary: d.legendary, basic: d.basic, tapped: m.tapped, attacking: m.attacking.is_some(), ready: !m.tapped && (!m.sick || m.kw & HASTE != 0),
               counters: m.counters, commander: self.is_commander(m) }
    }
    pub fn card_view(&self, c: CardId, p: u8) -> View {
        let d = self.def(c);
        View { id: 0, card: c, ctrl: p, types: d.types, subs: d.subs, kw: d.kw, colors: d.colors, p: d.p, t: d.t,
               mv: d.mv, token: false, legendary: d.legendary, basic: d.basic, tapped: false, attacking: false, ready: false, counters: 0, commander: self.deck(p).commander == Some(c) }
    }
    pub fn is_commander(&self, m: &Perm) -> bool {
        !m.myriad && m.orig.is_none() && self.deck(m.owner).commander == Some(m.card)
    }
    pub fn idx(&self, id: u32) -> Option<usize> {
        self.bf.iter().position(|m| m.id == id)
    }
    pub fn fits(&self, f: &Filter, v: &View, me: u8, me_id: u32) -> bool {
        matches(f, v, me, me_id, self.deck(me).tribe)
    }
    pub fn count(&self, f: &Filter, me: u8, me_id: u32) -> i32 {
        (0..self.bf.len()).filter(|&i| self.fits(f, &self.view(i), me, me_id)).count() as i32
    }

    // ---- numbers and conditions
    pub fn num(&self, n: &Num, c: &Ctx) -> i32 {
        match n {
            Num::Lit(k) => *k,
            Num::X => c.x,
            Num::Count(f) => self.count(f, c.ctrl, c.src.id),
            Num::GyCount(f) => self.pl[c.ctrl as usize].gy.iter().filter(|&&k| self.fits(f, &self.card_view(k, c.ctrl), c.ctrl, 0)).count() as i32,
            Num::MaxPower => self.bf.iter().filter(|m| m.ctrl == c.ctrl && self.ty(m) & CREATURE != 0).map(|m| m.p).max().unwrap_or(0).max(0),
            Num::ItPower => self.idx(c.it.id).map_or(c.it.p, |i| self.bf[i].p).max(0),
            Num::ItTough => self.idx(c.it.id).map_or(c.it.t, |i| self.bf[i].t).max(0),
            Num::SrcPower => self.idx(c.src.id).map_or(c.src.p, |i| self.bf[i].p).max(0),
            Num::OppTappedLands => self.bf.iter().filter(|m| m.ctrl != c.ctrl && m.tapped && self.ty(m) & LAND != 0).count() as i32,
            Num::Life => self.pl[c.ctrl as usize].life,
            Num::Drawn => self.pl[c.ctrl as usize].drawn,
            Num::Attackers => self.pl[c.ctrl as usize].attackers,
            Num::ItMv => c.it.mv,
            Num::Hand => self.pl[c.ctrl as usize].hand.len() as i32,
            Num::AttackPower => self.bf.iter().filter(|m| m.ctrl == c.ctrl && m.attacking.is_some()).map(|m| m.p).sum(),
            Num::Neg(k) => -self.num(k, c),
            Num::Died => self.died,
            Num::Devotion(k) => self.bf.iter().filter(|m| m.ctrl == c.ctrl).map(|m| { let q = &self.def(m.card).cost; q.c[*k as usize] as i32 + if q.hm >> k & 1 == 1 { q.h as i32 } else { 0 } }).sum(),
            Num::SumPower(f) => (0..self.bf.len()).filter(|&i| self.fits(f, &self.view(i), c.ctrl, c.src.id)).map(|i| self.bf[i].p).sum(),
            Num::Half(k) => self.num(k, c) / 2,
        }
    }
    pub fn cond(&self, k: &Cond, c: &Ctx) -> bool {
        let me = c.ctrl;
        match k {
            Cond::Ge(n, k) => self.num(n, c) >= *k,
            Cond::Le(n, k) => self.num(n, c) <= *k,
            Cond::Monarch => self.monarch == Some(me),
            Cond::Commander => self.bf.iter().any(|m| m.ctrl == me && m.owner == me && self.is_commander(m)),
            Cond::Celebration => self.pl[me as usize].entered >= 2,
            Cond::Behold(f) => self.count(f, me, c.src.id) > 0
                || self.pl[me as usize].hand.iter().any(|&h| self.fits(f, &self.card_view(h, me), me, 0)),
            Cond::MostLife => self.most_life(c.that),
            Cond::FirstAttack => self.most_life(c.that) && self.idx(c.src.id).map_or(false, |i| !self.bf[i].attacked),
            Cond::AllZones => self.zones(me, c.src.card) == 4,
            Cond::Attached => self.idx(c.src.id).map_or(false, |i| self.bf[i].attached != 0),
            Cond::Both(a, b) => self.cond(a, c) && self.cond(b, c),
            Cond::It(f) => self.fits(f, &c.it, me, 0),
            Cond::NameInGy => self.pl[me as usize].gy.contains(&c.it.card),
            Cond::OppDamaged(n) => (0..self.pl.len()).any(|q| q as u8 != me && self.pl[q].dmg_turn >= *n),
        }
    }
    /// In how many of exile, hand, graveyard and battlefield p has this card.
    pub fn zones(&self, p: u8, card: CardId) -> usize {
        let q = &self.pl[p as usize];
        q.gone.contains(&card) as usize + q.hand.contains(&card) as usize + q.gy.contains(&card) as usize
            + self.bf.iter().any(|m| m.owner == p && m.ctrl == p && m.card == card) as usize
    }
    /// A view that only says "this player" (upkeep triggers).
    fn player_view(&self, p: u8) -> View {
        View { commander: false, ..self.card_view(self.deck(p).cards[0], p) }
    }
    fn most_life(&self, q: u8) -> bool {
        let l = self.pl[q as usize].life;
        self.pl.iter().all(|p| !p.alive || p.life <= l)
    }
    pub fn ctx(&self, ctrl: u8, src: View) -> Ctx {
        Ctx { ctrl, src, it: src, that: ctrl, x: 0, used: vec![], tgt: 0 }
    }

    // ---- derived characteristics
    pub fn refresh(&mut self) {
        let mut statics: Vec<(u8, u32, i32, &'static Static)> = vec![];
        for i in 0..self.bf.len() {
            let (card, ctrl, id) = (self.bf[i].card, self.bf[i].ctrl, self.bf[i].id);
            let d = self.def(card);
            let m = &self.bf[i];
            let (mut base, mut subs, mut kw) = (m.tbase.unwrap_or([d.p, d.t]), d.subs | m.tsub, d.kw | m.tkw);
            let (mut p, mut t) = (m.counters + m.tp, m.counters + m.tt);
            if let Some(n) = &d.r.cda {
                let n = self.num(n, &self.ctx(ctrl, self.view(i)));
                base = [n, n];
            }
            if let Some(n) = &d.r.cda_p { base[0] = self.num(n, &self.ctx(ctrl, self.view(i))) }
            if m.awake { kw |= HASTE }
            if m.goad { kw |= MUST_ATTACK }
            for s in &d.r.stat {
                if s.zone != Zone::Battlefield { continue }
                if let Some(k) = &s.cond {
                    let v = self.view(i);
                    if !self.cond(k, &self.ctx(ctrl, v)) { continue }
                }
                let n = s.n.as_ref().map_or(1, |n| self.num(n, &self.ctx(ctrl, self.view(i))));
                if s.f.is_some() {
                    statics.push((ctrl, id, n, s));
                } else {
                    p += n * s.p;
                    t += n * s.t;
                    kw |= s.kw.0;
                    if let Some(b) = s.base { base = b }
                    if !s.sub.is_empty() { subs |= sub_bit(&s.sub) }
                }
            }
            let m = &mut self.bf[i];
            m.p = base[0] + p;
            m.t = base[1] + t;
            m.kw = kw;
            m.subs = subs;
        }
        for q in 0..self.pl.len() {
            if !self.pl[q].gy_cards || !self.pl[q].alive { continue }
            for k in 0..self.pl[q].gy.len() {
                let c = self.pl[q].gy[k];
                for s in &self.def(c).r.stat {
                    let v = self.card_view(c, q as u8);
                    if s.zone == Zone::Graveyard && s.cond.as_ref().map_or(true, |k| self.cond(k, &self.ctx(q as u8, v))) {
                        statics.push((q as u8, 0, 1, s));
                    }
                }
            }
        }
        for (ctrl, id, n, s) in statics {
            for i in 0..self.bf.len() {
                if self.ty(&self.bf[i]) & CREATURE != 0 && self.fits(s.f.as_ref().unwrap(), &self.view(i), ctrl, id) {
                    self.bf[i].p += n * s.p;
                    self.bf[i].t += n * s.t;
                    self.bf[i].kw |= s.kw.0;
                }
            }
        }
        for i in 0..self.bf.len() {
            let Some(e) = &self.def(self.bf[i].card).r.equip else { continue };
            match self.idx(self.bf[i].attached) {
                Some(j) if self.bf[j].ctrl == self.bf[i].ctrl => {
                    self.bf[j].p += e.p;
                    self.bf[j].t += e.t;
                    self.bf[j].kw |= e.kw.0;
                }
                _ => self.bf[i].attached = 0,
            }
        }
        for i in 0..self.bf.len() {
            let Some(e) = &self.def(self.bf[i].card).r.aura else { continue };
            match self.idx(self.bf[i].attached) {
                Some(j) => {
                    if let Some(b) = e.base {
                        let d = self.def(self.bf[j].card);
                        // variable power and toughness count as printed 0/0 here
                        let own = self.bf[j].tbase.unwrap_or([d.p, d.t]);
                        let cda = d.r.cda.as_ref().map(|n| self.num(n, &self.ctx(self.bf[j].ctrl, self.view(j))));
                        self.bf[j].p += b[0] - cda.unwrap_or(own[0]);
                        self.bf[j].t += b[1] - cda.unwrap_or(own[1]);
                        self.bf[j].kw &= !d.kw;
                    }
                    self.bf[j].kw |= (self.bf[i].chosen as Keys) << PROT;
                    let n = e.n.as_ref().map_or(1, |n| self.num(n, &self.ctx(self.bf[i].ctrl, self.view(i))));
                    self.bf[j].p += n * e.p;
                    self.bf[j].t += n * e.t;
                    self.bf[j].kw |= e.kw.0;
                }
                None => self.bf[i].attached = 0,
            }
        }
        for i in 0..self.bf.len() {
            let d = self.def(self.bf[i].card);
            if d.r.bestow.is_none() || self.bf[i].attached == 0 { continue }
            match self.idx(self.bf[i].attached) {
                Some(j) => {
                    let n = self.bf[i].counters;
                    self.bf[j].p += n;
                    self.bf[j].t += n;
                    self.bf[j].kw |= d.kw;
                }
                None => self.bf[i].attached = 0,
            }
        }
        for q in 0..self.pl.len() as u8 {
            self.pl[q as usize].tdmg = self.bf.iter().any(|m| m.ctrl == q && self.def(m.card).r.toughness_dmg);
            if !self.pl[q as usize].tdmg { continue }
            for i in 0..self.bf.len() { if self.bf[i].ctrl == q { self.bf[i].p = self.bf[i].t } }
        }
    }

    // ---- mana
    /// `spell`: what the mana is for (None: abilities).
    /// A shortcut for the conditions of the Urza lands: are all three in the deck, and all in play?
    pub fn whole_set(&self, p: u8) -> (bool, bool) {
        let s = &self.deck(p).set;
        (s.len() == 3, s.len() == 3 && s.iter().all(|&c| self.bf.iter().any(|m| m.ctrl == p && m.card == c)))
    }
    fn sources(&self, p: u8, spell: Option<&View>, skip: u32) -> Vec<Source> {
        let mut out = vec![];
        let id_mask = self.deck(p).colors;
        let (set3, whole) = self.whole_set(p);
        for (i, m) in self.bf.iter().enumerate() {
            if m.ctrl != p || m.tapped || m.id == skip { continue }
            let d = self.def(m.card);
            if d.r.mana.is_empty() { continue }
            let creature = d.types & CREATURE != 0;
            // (a Spawn is sacrificed for its mana without tapping)
            if creature && m.sick && m.kw & HASTE == 0 && !d.r.mana.iter().all(|a| a.sac) { continue }
            let (mut mask, mut n, mut sac, mut haste, mut both, mut unit) = (0u8, 0, false, false, false, false);
            for a in &d.r.mana {
                if a.filter { continue }
                if let Some(f) = &a.only {
                    if !spell.map_or(false, |v| self.fits(f, v, p, 0)) { continue }
                }
                if let Some(k) = &a.cond {
                    if !(if d.r.set && set3 { whole } else { self.cond(k, &self.ctx(p, self.view(i))) }) { continue }
                }
                if a.uncounter && m.counters >= 0 { continue }
                both |= a.both;
                mask |= match a.c.as_str() {
                    "any" => id_mask,
                    "C" => 32,
                    c => c.chars().fold(0, |k, c| k | 1 << COLORS.iter().position(|x| c == *x).unwrap()),
                };
                n = n.max(a.n);
                if let Some(k) = &a.count {
                    n = self.num(k, &self.ctx(p, self.view(i)));
                    unit = true;
                }
                sac = a.sac;
                haste |= a.haste.as_ref().map_or(false, |f| spell.map_or(false, |v| self.fits(f, v, p, 0)));
            }
            if mask == 0 { continue }
            if unit { for _ in 0..n { out.push(Source { i, mask, n: 1, sac, creature, haste, both, unit }) } }
            else { out.push(Source { i, mask, n, sac, creature, haste, both, unit }) }
        }
        out
    }
    pub fn mana_available(&self, p: u8) -> i32 {
        self.sources(p, None, 0).iter().map(|s| s.n).sum::<i32>() + self.pl[p as usize].pool.iter().sum::<i32>()
    }
    /// Permanents that can turn a mana into another colour: which, and the colours. The most convenient first.
    /// (the mana it costs, and if it can be used again)
    fn filters(&self, p: u8, skip: u32) -> Vec<(usize, u8, i32)> {
        let mut out: Vec<(u8, usize, u8, i32)> = vec![];
        for (i, m) in self.bf.iter().enumerate() {
            if m.ctrl != p || m.id == skip { continue }
            let d = self.def(m.card);
            for a in d.r.mana.iter().filter(|a| a.filter) {
                if a.often == 0 && (a.untapped && m.loy_used || !a.untapped && (m.tapped || d.types & CREATURE != 0 && m.sick && m.kw & HASTE == 0)) { continue }
                let mask = if a.c == "any" { self.deck(p).colors } else { a.c.chars().fold(0, |k, c| k | 1 << COLORS.iter().position(|x| c == *x).unwrap()) };
                out.push((if a.often > 0 { 3 } else if a.untapped { 0 } else if d.types & LAND == 0 { 1 } else { 2 }, i, mask, a.often));
            }
        }
        out.sort();
        out.into_iter().map(|x| (x.1, x.2, x.3)).collect()
    }
    /// Which sources pay `cost`, the pool afterwards, haste, and the filters used.
    fn plan(&self, p: u8, cost: &Cost, spell: Option<&View>, skip: u32) -> Option<(Vec<usize>, [i32; 6], bool, Vec<usize>)> {
        let mut src = self.sources(p, spell, skip);
        let mut pool = self.pl[p as usize].pool;
        if src.iter().map(|s| s.n).sum::<i32>() + pool.iter().sum::<i32>() < cost.mv() { return None }
        // colourless first, lands before creatures, Treasures last
        src.sort_by_key(|s| (s.sac, s.mask & 31 != 0 && s.mask.count_ones() > 1, s.creature, s.n, !s.haste));
        let mut used = vec![];
        let mut haste = false;
        let (mut filters, mut turned): (Option<Vec<(usize, u8, i32)>>, Vec<usize>) = (None, vec![]);
        let mut dear = 0;
        for c in 0..5 {
            for _ in 0..cost.c[c] {
                if pool[c] > 0 {
                    pool[c] -= 1;
                    continue;
                }
                let Some(k) = src.iter().position(|s| s.mask >> c & 1 == 1) else {
                    // any mana, through a filter
                    let f = filters.get_or_insert_with(|| self.filters(p, skip));
                    let k = f.iter().position(|x| x.1 >> c & 1 == 1 && !used.contains(&x.0))?;
                    if f[k].2 > 0 { dear += f[k].2; continue }
                    let i = f.remove(k).0;
                    src.retain(|s| s.i != i);
                    turned.push(i);
                    continue;
                };
                let s = src.remove(k);
                // a bounce land's other mana is the other colour
                let rest = if s.both { (s.mask & 31 & !(1 << c)).trailing_zeros() as usize } else { c };
                pool[rest] += s.n - 1;
                haste |= s.haste;
                used.push(s.i);
            }
        }
        for _ in 0..cost.h {
            if let Some(c) = (0..5).find(|&c| cost.hm >> c & 1 == 1 && pool[c] > 0) {
                pool[c] -= 1;
                continue;
            }
            let k = src.iter().position(|s| s.mask & cost.hm != 0)?;
            let s = src.remove(k);
            pool[(s.mask & cost.hm).trailing_zeros() as usize] += s.n - 1;
            haste |= s.haste;
            used.push(s.i);
        }
        let mut g = cost.g as i32 + turned.len() as i32 + dear;
        // the pool first, keeping nothing back
        let mut order = [5, 0, 1, 2, 3, 4];
        if g > 0 && pool[..5].iter().filter(|&&n| n > 0).count() > 1 {
            // the colours that the hand needs least go first
            let q = &self.pl[p as usize];
            let need = |c: usize| q.hand.iter().copied().chain(q.exile.iter().filter(|e| e.until >= self.turn && e.after <= self.turn).map(|e| e.card)).map(|x| self.def(x).cost.c[c] as i32).sum::<i32>();
            order[1..].sort_by_key(|&c| need(c));
        }
        for c in order {
            let k = pool[c].min(g);
            pool[c] -= k;
            g -= k;
        }
        let part = |used: &[usize], s: &Source| s.unit && used.contains(&s.i);
        src.sort_by_key(|s| (!part(&used, s), s.sac, s.mask & 31 != 0, s.creature, -s.n, !s.haste));
        for s in src {
            if g <= 0 {
                // what is left of a source that gives several mana
                if s.unit && used.contains(&s.i) { pool[s.mask.trailing_zeros() as usize] += 1 }
                continue;
            }
            haste |= s.haste;
            used.push(s.i);
            let c = if s.mask & 31 == 0 { 5 } else { s.mask.trailing_zeros() as usize };
            pool[c] += (s.n - g).max(0);
            g -= s.n;
        }
        (g <= 0).then_some((used, pool, haste, turned))
    }
    pub fn can_pay(&self, p: u8, cost: &Cost, spell: Option<&View>, skip: u32) -> bool {
        self.plan(p, cost, spell, skip).is_some()
    }
    /// Pays (panics if it can't); true if the spell gains haste from the mana.
    pub fn pay(&mut self, p: u8, cost: &Cost, spell: Option<&View>, skip: u32) -> bool {
        let (used, pool, haste, turned) = self.plan(p, cost, spell, skip).expect("pay: checked by can_pay");
        self.stats.mana_spent[p as usize] += cost.mv();
        self.pl[p as usize].pool = pool;
        for i in turned {
            if self.def(self.bf[i].card).r.mana.iter().any(|a| a.untapped) { self.bf[i].loy_used = true } else { self.bf[i].tapped = true }
        }
        let mut gone = vec![];
        for i in used {
            if self.bf[i].tapped { continue }
            self.bf[i].tapped = true;
            for a in &self.def(self.bf[i].card).r.mana { self.bf[i].counters += a.uncounter as i32 }
            if self.def(self.bf[i].card).r.mana.iter().any(|a| a.sac) { gone.push(self.bf[i].id) }
        }
        self.bf.retain(|m| !gone.contains(&m.id));
        haste
    }
    pub fn from_card(&self, p: u8, f: From) -> Option<CardId> {
        let q = &self.pl[p as usize];
        match f {
            From::Hand(i) => q.hand.get(i).copied(),
            From::Cmd => if q.cmd_zone { self.deck(p).commander } else { None },
            From::Exile(i) => q.exile.get(i).filter(|e| e.until >= self.turn && e.after <= self.turn).map(|e| e.card),
            From::Top => q.library.last().copied(),
            From::Gy(i) => q.gy.get(i).copied().filter(|&c| self.from_gy(c)),
        }
    }
    /// Can it be cast from the graveyard?
    pub fn from_gy(&self, c: CardId) -> bool {
        let r = &self.def(c).r;
        r.flashback.is_some() || r.alt.iter().any(|a| a.zone == Zone::Graveyard)
    }
    /// The other way to cast a card that this X stands for.
    pub fn alt(&self, card: CardId, x: i32) -> Option<&'static Alt> {
        if x > ALT { None } else { self.def(card).r.alt.get((ALT - x) as usize) }
    }
    pub fn spell_cost(&self, p: u8, card: CardId, from: From, x: i32) -> Cost {
        let d = self.def(card);
        let v = self.card_view(card, p);
        let mut cost = d.cost;
        if let From::Exile(i) = from { if self.pl[p as usize].exile.get(i).map_or(false, |e| e.free) { return Cost::default() } }
        if let (From::Gy(_), Some(f)) = (from, &d.r.flashback) { cost = *f }
        if let Some(a) = self.alt(card, x) { cost = a.cost }
        let mut g = cost.g as i32 + cost.x as i32 * x.max(0);
        if from == From::Cmd { g += self.pl[p as usize].tax }
        for m in &self.bf {
            if m.ctrl != p { continue }
            if let Some(l) = &self.def(m.card).r.less {
                if self.fits(&l.f, &v, p, m.id) { g -= l.n }
            }
        }
        if let Some(n) = &d.r.less_self { g -= self.num(n, &self.ctx(p, v)) }
        if self.surcharge > 0 && d.r.spell.iter().any(|f| matches!(f, Fx::Counter { .. })) { g += self.surcharge }
        if d.r.harmonize && matches!(from, From::Gy(_)) { g -= self.helper(p).map_or(0, |i| self.bf[i].p.max(0)) }
        if d.r.delve { g -= self.delve(p, card, g) }
        cost.g = g.clamp(0, 200) as u8;
        cost.x = 0;
        cost
    }
    /// How many cards to exile from the graveyard for a delve spell with this much generic mana to pay.
    fn delve(&self, p: u8, _card: CardId, g: i32) -> i32 {
        (self.pl[p as usize].gy.len() as i32).min(g.max(0))
    }
    /// The creature to tap for a harmonize cost.
    fn helper(&self, p: u8) -> Option<usize> {
        (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && !self.bf[i].tapped && self.ty(&self.bf[i]) & CREATURE != 0).max_by_key(|&i| self.bf[i].p)
    }
    /// The largest X payable.
    pub fn max_x(&self, p: u8, card: CardId, from: From) -> i32 {
        let v = self.card_view(card, p);
        if self.pl[p as usize].infinite && self.can_pay(p, &self.spell_cost(p, card, from, 2000), Some(&v), 0) { return 2000 }
        let mut x = 0;
        while x < 60 && self.can_pay(p, &self.spell_cost(p, card, from, x + 1), Some(&v), 0) { x += 1 }
        x
    }

    // ---- zones
    fn pop_top(&mut self, p: u8) -> Option<CardId> {
        let n = self.pl[p as usize].library.len();
        if n == 0 { return None }
        let known = self.pl[p as usize].known;
        self.pl[p as usize].known = known.saturating_sub(1);
        if self.hidden && known == 0 {
            let k = self.rng.below(n);
            self.pl[p as usize].library.swap(k, n - 1);
        }
        self.pl[p as usize].library.pop()
    }
    fn to_bottom(&mut self, p: u8, mut cards: Vec<CardId>) {
        self.rng.shuffle(&mut cards);
        cards.append(&mut self.pl[p as usize].library);
        self.pl[p as usize].library = cards;
    }
    pub fn draw(&mut self, p: u8, n: i32) {
        for _ in 0..n {
            match self.pop_top(p) {
                Some(c) => {
                    self.pl[p as usize].hand.push(c);
                    self.stats.cards_drawn[p as usize] += 1;
                    self.pl[p as usize].drawn += 1;
                    if self.pl[p as usize].drawn == 3 { self.emit(Ev::DrawThird, self.player_view(p), p) }
                }
                None => {
                    say!(self, "{} draws from an empty library", self.name(p));
                    self.pl[p as usize].life = -999;
                    return;
                }
            }
        }
    }
    fn discard_worst(&mut self, p: u8) -> Option<CardId> {
        let i = self.worst_card(p)?;
        let h = self.pl[p as usize].hand.clone();
        let i = self.choose_card(p, "Discard a card", None, &h, (0..h.len()).collect(), Some(i))?;
        let c = self.pl[p as usize].hand.remove(i);
        say!(self, "    {} discards {}", self.name(p), self.def(c).name);
        self.discarded(p, c);
        Some(c)
    }
    /// A card from p's hand goes to the graveyard; with madness it can be cast instead.
    fn discarded(&mut self, p: u8, card: CardId) {
        self.pl[p as usize].gy.push(card);
        let v = self.card_view(card, p);
        self.emit(Ev::Discard, v, p);
        let Some(cost) = &self.def(card).r.madness else { return };
        if self.over || !self.can_pay(p, cost, Some(&v), 0) { return }
        let of = ["Cast it for its madness cost", "Leave it in the graveyard"].map(|s| crate::human::Pick::Text(s.into()));
        if self.choose(p, format!("You discard {}", self.def(card).name), Some(card), &of, 0) != 0 || self.over { return }
        self.pay(p, cost, Some(&v), 0);
        let q = &mut self.pl[p as usize];
        let k = q.gy.iter().rposition(|&c| c == card).unwrap();
        q.gy.remove(k);
        q.spells += 1;
        say!(self, "  cast {} with madness", self.def(card).name);
        let fate = self.countered(p, card, 0, 0);
        self.emit(Ev::Cast, v, p);
        match fate {
            None => self.resolve_aimed(p, card, 0, false, 0, None),
            Some(true) => self.pl[p as usize].gone.push(card),
            Some(false) => self.pl[p as usize].gy.push(card),
        }
    }
    pub fn enter(&mut self, card: CardId, owner: u8, ctrl: u8, x: i32, tapped: bool, haste: bool, attacking: Option<u8>) -> u32 {
        self.enter_as(card, owner, ctrl, x, tapped, haste, attacking, false)
    }
    #[allow(clippy::too_many_arguments)]
    fn enter_as(&mut self, card: CardId, owner: u8, ctrl: u8, x: i32, tapped: bool, haste: bool, attacking: Option<u8>, myriad: bool) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let mut def = self.def(card);
        let mut m = Perm {
            id, card, owner, ctrl, tapped: tapped || def.r.tapped, sick: true, counters: 0, charge: 0, dmg: 0,
            deathtouched: false, attached: 0, attacking, attacked: false, at_pw: 0, stolen: None, loy_used: false, frozen: false, chosen: 0, guard: false, goad: false, awake: false,
            shield: 0, front: None, myriad, hidden: None, orig: None, tp: 0,
            tt: 0, tkw: if haste { HASTE } else { 0 }, tbase: None, tsub: 0, p: 0, t: 0, kw: 0, subs: 0,
        };
        if def.r.copy_eot {
            let best = (0..self.bf.len()).filter(|&i| self.ty(&self.bf[i]) & CREATURE != 0 && !self.def(self.bf[i].card).legendary)
                .max_by(|&a, &b| self.creature_value(a).total_cmp(&self.creature_value(b)));
            if let Some(i) = best {
                m.orig = Some(card);
                m.card = self.bf[i].card;
                m.tkw |= HASTE;
                say!(self, "    {} copies {}", def.name, self.def(m.card).name);
                def = self.def(m.card);
            }
        }
        if let Some(k) = &def.r.tapped_if {
            if self.cond(k, &self.ctx(ctrl, self.card_view(card, ctrl))) { m.tapped = true }
        }
        m.charge = def.loyalty;
        self.bf.push(m);
        self.refresh();
        let i = self.bf.len() - 1;
        let v = self.view(i);
        if let Some(n) = &def.r.counters {
            let mut c = self.ctx(ctrl, v);
            c.x = x;
            self.bf[i].counters += self.num(n, &c);
        }
        if def.types & CREATURE != 0 {
            for j in 0..i {
                if self.bf[j].ctrl != ctrl { continue }
                if let Some(w) = &self.def(self.bf[j].card).r.enter_with {
                    if self.fits(&w.f, &v, ctrl, self.bf[j].id) { self.bf[i].counters += w.n }
                }
            }
        }
        if def.types & LAND == 0 { self.pl[ctrl as usize].entered += 1 }
        if !def.r.chapters.is_empty() { self.bf[i].charge = x.max(1) }
        self.refresh();
        let v = self.view(i);
        self.emit_n(Ev::EnterSelf, v, ctrl, x);
        self.emit(Ev::Enter, v, ctrl);
        if !def.r.chapters.is_empty() { self.chapter(id) }
        id
    }
    /// Runs the Saga's current chapter; sacrifices it after the last.
    fn chapter(&mut self, id: u32) {
        let Some(i) = self.idx(id) else { return };
        let def = self.def(self.bf[i].card);
        let (n, v, ctrl) = (self.bf[i].charge as usize, self.view(i), self.bf[i].ctrl);
        if let Some(fx) = def.r.chapters.get(n - 1) {
            say!(self, "    {} chapter {n}", def.name);
            let mut c = self.ctx(ctrl, v);
            self.run(fx, &mut c);
        }
        if n >= def.r.chapters.len() {
            if let Some(i) = self.idx(id) { self.leave(i, How::Destroy) }
        }
    }
    /// Takes a permanent off the battlefield; `Destroy` = to the graveyard (dies).
    pub fn leave(&mut self, i: usize, how: How) {
        let v = self.view(i);
        if how == How::Destroy && v.types & CREATURE != 0 {
            self.died += 1;
            self.emit(Ev::DieSelf, v, v.ctrl);
            self.emit(Ev::Die, v, v.ctrl);
        }
        self.left(v, how == How::Destroy);
        let Some(i) = self.idx(v.id) else { return };
        let m = self.bf.remove(i);
        self.put(&m, how);
    }
    /// What happens whenever a permanent leaves, just before it is gone.
    fn left(&mut self, v: View, grave: bool) {
        let mask = self.def(v.card).trig_mask;
        if mask & 1 << Ev::LeaveSelf as u32 != 0 { self.emit(Ev::LeaveSelf, v, v.ctrl) }
        if grave && mask & 1 << Ev::GraveSelf as u32 != 0 { self.emit(Ev::GraveSelf, v, v.ctrl) }
        while let Some(k) = self.phased.iter().position(|x| x.0 == v.id) {
            let m = self.phased.remove(k).1;
            say!(self, "    {} is back", self.def(m.card).name);
            self.bf.push(m);
        }
    }
    /// Exiles these and returns them under p's control.
    pub fn blink(&mut self, p: u8, ids: &[u32]) {
        let mut back = vec![];
        for &id in ids {
            let Some(i) = self.idx(id) else { continue };
            let m = &self.bf[i];
            let (card, owner, token) = (m.orig.or(m.front).unwrap_or(m.card), m.owner, self.def(m.card).token);
            self.leave(i, How::Exile);
            if token { continue }
            let q = &mut self.pl[owner as usize].gone;
            if let Some(k) = q.iter().rposition(|&c| c == card) { q.remove(k); back.push((card, owner)) }
        }
        for (card, owner) in back {
            say!(self, "    {} leaves and returns", self.def(card).name);
            self.enter(card, owner, p, 0, false, false, None);
        }
    }
    fn put(&mut self, m: &Perm, how: How) {
        let card = m.orig.or(m.front).unwrap_or(m.card);
        let o = m.owner as usize;
        if self.def(card).token || m.myriad { return }
        if self.is_commander(m) {
            self.pl[o].cmd_zone = true;
            return;
        }
        match how {
            How::Destroy => self.pl[o].gy.push(card),
            How::Bounce => self.pl[o].hand.push(card),
            How::Exile => self.pl[o].gone.push(card),
            How::Warp => {
                let k = self.rng.below(self.pl[o].library.len() + 1);
                self.pl[o].library.insert(k, card);
            }
            How::Tuck => {
                let q = &mut self.pl[o];
                let k = q.library.len().saturating_sub(1);
                q.library.insert(k, card);
                if q.known > 0 { q.known += 1 }
            }
        }
    }

    // ---- triggers
    pub fn emit(&mut self, ev: Ev, it: View, that: u8) {
        self.emit_n(ev, it, that, 0)
    }
    fn emit_n(&mut self, ev: Ev, it: View, that: u8, x: i32) {
        let bit = 1u32 << ev as u32;
        let equipped = ev == Ev::AttackEquipped;
        let own = matches!(ev, Ev::EnterSelf | Ev::DieSelf | Ev::AttackSelf | Ev::HitSelf | Ev::TargetedSelf | Ev::LeaveSelf | Ev::GraveSelf);
        let mine = matches!(ev, Ev::Upkeep | Ev::Wither | Ev::GainLife | Ev::Discard | Ev::Hurt | Ev::DrawThird);
        for i in 0..self.bf.len() {
            let (card, id, ctrl) = (self.bf[i].card, self.bf[i].id, self.bf[i].ctrl);
            let d = self.def(card);
            if d.trig_mask & bit == 0 || (equipped && self.bf[i].attached != it.id) || (own && id != it.id) || (mine && ctrl != that) { continue }
            for (k, t) in d.r.trig.iter().enumerate() {
                if t.on != ev || t.zone != Zone::Battlefield || !(own || self.fits(&t.f, &it, ctrl, id)) { continue }
                let src = self.view(i);
                // "attacks for the first time" is only true now
                if let Some(c) = &t.cond {
                    let mut k = self.ctx(ctrl, src);
                    (k.it, k.that, k.x) = (it, that, x);
                    if !self.cond(c, &k) { continue }
                }
                self.queue.push(Pending { src, ctrl, idx: k as u8, it, that, x });
            }
        }
        for q in 0..self.pl.len() {
            if !self.pl[q].gy_cards || !self.pl[q].alive || (mine && q as u8 != that) { continue }
            for j in 0..self.pl[q].gy.len() {
                let c = self.pl[q].gy[j];
                for (k, t) in self.def(c).r.trig.iter().enumerate() {
                    if t.zone == Zone::Graveyard && t.on == ev && self.fits(&t.f, &it, q as u8, 0) {
                        self.queue.push(Pending { src: self.card_view(c, q as u8), ctrl: q as u8, idx: k as u8, it, that, x });
                    }
                }
            }
        }
    }
    /// State-based actions and triggers until nothing is left to do.
    pub fn settle(&mut self) {
        let mut n = 0;
        loop {
            self.refresh();
            // again while permanents leave: an Aura without its creature, a creature without its lord
            loop {
                let n = self.bf.len();
                self.state_based();
                if self.over || self.bf.len() == n { break }
                self.refresh();
            }
            if self.over { self.queue.clear(); return }
            if self.queue.is_empty() { return }
            n += 1;
            if n > 2000 {
                say!(self, "!! trigger limit reached");
                self.queue.clear();
                return;
            }
            let q = self.queue.remove(0);
            if !self.pl[q.ctrl as usize].alive { continue }
            let t = &self.def(q.src.card).r.trig[q.idx as usize];
            let mut c = Ctx { ctrl: q.ctrl, src: q.src, it: q.it, that: q.that, x: q.x, used: vec![], tgt: 0 };
            if let Some(k) = &t.cond {
                if !matches!(k, Cond::FirstAttack | Cond::MostLife) && !self.cond(k, &c) { continue }
            }
            if let Some(cost) = &t.pay {
                if !self.can_pay(q.ctrl, cost, None, 0) { continue }
                self.pay(q.ctrl, cost, None, 0);
            }
            say!(self, "    {} triggers", self.def(q.src.card).name);
            self.run(&t.fx, &mut c);
        }
    }
    #[cfg(test)]
    pub fn drop_triggers(&mut self) {
        self.queue.clear();
    }
    fn state_based(&mut self) {
        // legend rule: keep the newest
        for i in (0..self.bf.len()).rev() {
            let m = &self.bf[i];
            if self.def(m.card).legendary && !m.myriad
                && self.bf[i + 1..].iter().any(|o| o.card == m.card && o.ctrl == m.ctrl && !o.myriad) {
                self.leave(i, How::Destroy);
            }
        }
        for i in (0..self.bf.len()).rev() {
            let d = self.def(self.bf[i].card);
            if (d.r.aura.is_some() && self.bf[i].attached == 0) || (d.types & PLANESWALKER != 0 && self.bf[i].charge <= 0) {
                self.leave(i, How::Destroy)
            }
        }
        for i in 0..self.bf.len() {
            let m = &self.bf[i];
            if m.shield > 0 && m.t > 0 && m.kw & INDESTRUCTIBLE == 0 && (m.deathtouched || m.dmg >= m.t) { self.regenerate(i) }
        }
        let dying: Vec<u32> = self.bf.iter().filter(|m| self.ty(m) & CREATURE != 0
            && (m.t <= 0 || (m.kw & INDESTRUCTIBLE == 0 && (m.deathtouched || m.dmg >= m.t)))).map(|m| m.id).collect();
        if !dying.is_empty() {
            for &id in &dying {
                let i = self.idx(id).unwrap();
                let v = self.view(i);
                say!(self, "    {} ({}) dies", self.def(v.card).name, self.name(v.ctrl));
                self.died += 1;
                self.emit(Ev::DieSelf, v, v.ctrl);
                self.emit(Ev::Die, v, v.ctrl);
                self.left(v, true);
            }
            for id in dying {
                let i = self.idx(id).unwrap();
                let m = self.bf.remove(i);
                self.put(&m, How::Destroy);
            }
            self.refresh();
        }
        for p in 0..self.pl.len() {
            if self.pl[p].alive && (self.pl[p].life <= 0 || self.pl[p].poison >= 10 || self.pl[p].cmd_dmg.iter().any(|&d| d >= 21)) {
                say!(self, "*** {} is out", self.name(p as u8));
                if self.pl[p].poison >= 10 { self.stats.alt_win = true }
                self.pl[p].alive = false;
                self.pl[p].out_turn = self.turn;
                self.bf.retain(|m| m.owner != p as u8 && m.ctrl != p as u8);
                if self.monarch == Some(p as u8) {
                    self.monarch = if self.active != p as u8 { Some(self.active) } else { self.opps(p as u8).first().copied() };
                }
            }
        }
        if self.pl.iter().filter(|p| p.alive).count() <= 1 { self.over = true }
    }
    fn regenerate(&mut self, i: usize) {
        say!(self, "    {} regenerates", self.def(self.bf[i].card).name);
        let m = &mut self.bf[i];
        m.shield -= 1;
        m.dmg = 0;
        m.deathtouched = false;
        m.tapped = true;
        m.attacking = None;
    }
    pub fn gain(&mut self, p: u8, n: i32) {
        if n <= 0 { return }
        self.pl[p as usize].life += n;
        self.emit_n(Ev::GainLife, self.player_view(p), p, n);
        let k = self.pl[p as usize].drain;
        if k > 0 { for q in self.opps(p) { self.pl[q as usize].life -= k * n } }
    }
    fn wither(&mut self, i: usize, n: i32, by: u8) {
        self.bf[i].counters -= n;
        let v = self.view(i);
        self.emit_n(Ev::Wither, v, by, n);
    }
    pub fn dmg_player(&mut self, q: u8, n: i32, src: &View, combat: bool) {
        if n <= 0 || !self.pl[q as usize].alive { return }
        if src.kw & INFECT != 0 { self.pl[q as usize].poison += n } else { self.pl[q as usize].life -= n }
        self.pl[q as usize].dmg_turn += n;
        self.emit_n(Ev::Hurt, *src, q, n);
        if !combat { self.emit(Ev::Burned, View { ctrl: q, ..*src }, q) }
        self.stats.dmg_dealt[src.ctrl as usize] += n;
        if combat && src.commander { self.pl[q as usize].cmd_dmg[src.ctrl as usize] += n }
        if src.kw & LIFELINK != 0 { self.gain(src.ctrl, n) }
        if combat && self.monarch == Some(q) { self.set_monarch(src.ctrl) }
        if combat && self.initiative == Some(q) && src.ctrl != q { self.take_initiative(src.ctrl) }
    }
    pub fn dmg_perm(&mut self, i: usize, n: i32, src: &View) {
        if n <= 0 || self.bf[i].kw >> PROT & src.colors as Keys != 0 { return }
        if self.ty(&self.bf[i]) & PLANESWALKER != 0 {
            self.bf[i].charge -= n;
            if src.kw & LIFELINK != 0 { self.gain(src.ctrl, n) }
            return;
        }
        if src.kw & INFECT != 0 { self.wither(i, n, src.ctrl) } else { self.bf[i].dmg += n }
        self.bf[i].deathtouched |= src.kw & DEATHTOUCH != 0;
        if src.kw & LIFELINK != 0 { self.gain(src.ctrl, n) }
    }
    pub fn set_monarch(&mut self, p: u8) {
        if self.monarch != Some(p) { say!(self, "    {} becomes the monarch", self.name(p)) }
        self.monarch = Some(p);
    }

    pub fn take_initiative(&mut self, p: u8) {
        if self.initiative != Some(p) { say!(self, "    {} takes the initiative", self.name(p)) }
        self.initiative = Some(p);
        self.venture(p);
    }
    /// Into the next room of the Undercity.
    fn venture(&mut self, p: u8) {
        let rooms = undercity();
        let at = self.pl[p as usize].room;
        let next: &[usize] = if rooms[at].next.is_empty() { &[1] } else { &rooms[at].next };
        // the card shown with its choices
        let about = self.db.index.get("Avenging Hunter").copied().unwrap_or(self.deck(p).cards[0]);
        let src = View { commander: false, ..self.card_view(about, p) };
        let best = if next.len() == 1 || self.depth >= 2 { 0 } else {
            let w = self.weights(p);
            let v: Vec<f32> = next.iter().map(|&k| {
                let mut g = self.probe();
                let mut c = g.ctx(p, src);
                g.run(&rooms[k].fx, &mut c);
                g.settle();
                g.score(p, &w)
            }).collect();
            (0..v.len()).fold(0, |b, k| if v[k] > v[b] { k } else { b })
        };
        let of: Vec<_> = next.iter().map(|&k| crate::human::Pick::Text(rooms[k].name.clone())).collect();
        let k = next[self.choose(p, "Which room of the Undercity?", Some(about), &of, best)];
        self.pl[p as usize].room = k;
        say!(self, "    {} enters {}", self.name(p), rooms[k].name);
        let mut c = self.ctx(p, src);
        self.run(&rooms[k].fx, &mut c);
    }

    // ---- effects
    fn each(&self, f: &Filter, c: &Ctx) -> Vec<u32> {
        (0..self.bf.len()).filter(|&i| self.fits(f, &self.view(i), c.ctrl, c.src.id)).map(|i| self.bf[i].id).collect()
    }
    fn players(&self, s: &Sel, c: &Ctx) -> Vec<u8> {
        match s {
            Sel::Opps => self.opps(c.ctrl),
            Sel::Players => (0..self.pl.len() as u8).filter(|&q| self.pl[q as usize].alive).collect(),
            Sel::ThatPlayer => vec![c.that],
            _ => vec![c.ctrl],
        }
    }
    /// A creature that something is about to happen to can't be sacrificed for the mana that pays for it (Eldrazi Spawn).
    fn unspent(&self, id: u32) -> u32 {
        if self.idx(id).map_or(false, |i| self.def(self.bf[i].card).r.mana.iter().any(|a| a.sac)) { id } else { 0 }
    }
    /// Pays for the ward of what is targeted (`targetable` has checked that it can be).
    fn ward(&mut self, i: usize, by: u8) {
        let n = self.def(self.bf[i].card).r.ward;
        let k = Cost { g: n as u8, ..Default::default() };
        if n > 0 && self.bf[i].ctrl != by && self.can_pay(by, &k, None, 0) {
            say!(self, "    pays {n} for ward");
            self.pay(by, &k, None, 0);
        }
    }
    /// `by` is about to damage (`n`), shrink (`-n`) or remove (`None`) this creature of another player, who may answer with an instant from hand.
    /// Says whether the creature got away. Copies made to try a play don't know the other hand.
    pub fn saved(&mut self, id: u32, by: u8, src: &View, n: Option<i32>) -> bool {
        let Some(i) = self.idx(id) else { return false };
        let q = self.bf[i].ctrl;
        if q == by || self.depth > 0 || self.over || self.ty(&self.bf[i]) & CREATURE == 0 { return false }
        let m = &self.bf[i];
        let left = m.t - m.dmg;
        if n.map_or(false, |n| n.abs() < left && !(n > 0 && src.kw & DEATHTOUCH != 0)) { return false }
        if !self.is_human(q) && self.creature_value(i) < self.set.save { return false }
        let colours = self.def(src.card).colors;
        let works = |g: &Game, c: CardId| {
            let d = g.def(c);
            d.types & INSTANT != 0 && d.r.spell.iter().any(|f| match f {
                Fx::Protect { to: Sel::Target(f) } => colours != 0 && g.fits(f, &g.view(i), q, 0),
                Fx::Blink { n, f } => !g.def(g.bf[i].card).token && g.fits(f, &g.view(i), q, 0)
                    && g.bf.iter().enumerate().filter(|(k, m)| m.ctrl == q && g.fits(f, &g.view(*k), q, 0)).count() >= *n,
                Fx::Pump { t: Num::Lit(t), to: Sel::Target(f), .. } => n.map_or(false, |n| left + t > n.abs() && (n < 0 || src.kw & DEATHTOUCH == 0)) && g.fits(f, &g.view(i), q, 0),
                _ => false,
            })
        };
        let mut asked = vec![];
        for h in 0..self.pl[q as usize].hand.len() {
            let c = self.pl[q as usize].hand[h];
            let a = Action::Cast(From::Hand(h), 0);
            if asked.contains(&c) || !works(self, c) || !self.legal(q, a) { continue }
            // (not with the mana of the creature it is to save)
            if self.unspent(id) != 0 && !self.can_pay(q, &self.cast_cost(q, c, From::Hand(h), 0, a), Some(&self.card_view(c, q)), id) { continue }
            asked.push(c);
            if self.is_human(q) {
                let of = [crate::human::Pick::Text("Let it happen".into()), crate::human::Pick::Text(format!("Cast {}", self.def(c).name))];
                let what = format!("{} is about to hit your {}", self.def(src.card).name, self.def(self.bf[i].card).name);
                if self.choose(q, what, Some(src.card), &of, 1) == 0 || self.over { continue }
            }
            say!(self, "  {} responds:", self.name(q));
            let old = self.bf[i].tkw >> PROT & 31;
            self.aim = id;
            self.act(q, a);
            self.aim = 0;
            if self.over { return true }
            let Some(i) = self.idx(id) else { return true };
            // the pilot names the colour of the spell it answers
            if !self.is_human(q) && self.bf[i].tkw >> PROT & 31 != old {
                self.bf[i].tkw = self.bf[i].tkw & !(31 << PROT) | (old | colours as Keys) << PROT;
            }
            self.refresh();
            let Some(i) = self.idx(id) else { return true };
            let away = self.bf[i].tkw >> PROT & 31 & colours as Keys != 0;
            if away { say!(self, "    {} is out of reach", self.def(self.bf[i].card).name) }
            return away;
        }
        false
    }
    fn target_event(&mut self, i: usize, by: u8) {
        let id = self.bf[i].id;
        self.ward(i, by);
        // paying may have sacrificed something
        let Some(i) = self.idx(id) else { return };
        if self.bf[i].ctrl != by {
            let v = self.view(i);
            self.emit(Ev::Targeted, v, by);
            self.emit(Ev::TargetedSelf, v, by);
        }
    }
    pub fn run(&mut self, fxs: &'static [Fx], c: &mut Ctx) {
        for fx in fxs {
            if self.over { return }
            self.apply(fx, c);
            self.refresh();
        }
    }
    fn apply(&mut self, fx: &'static Fx, c: &mut Ctx) {
        let me = c.ctrl;
        match fx {
            Fx::Damage { n, to, theirs: true } => {
                let n = self.num(n, c);
                let Some(&q) = self.opps(me).first() else { return };
                let mut by = self.ctx(q, c.src);
                match self.damage_target(to, n, &by) {
                    Some(crate::pilot::Target::Player(q)) => { say!(self, "    {n} damage to {}", self.name(q)); self.dmg_player(q, n, &c.src, false) }
                    Some(crate::pilot::Target::Perm(i)) => { say!(self, "    {n} damage to {} ({})", self.def(self.bf[i].card).name, self.name(self.bf[i].ctrl)); by.used.push(self.bf[i].id); self.dmg_perm(i, n, &c.src) }
                    None => {}
                }
            }
            Fx::Damage { n, to, .. } => {
                let n = self.num(n, c);
                match to {
                    Sel::Opps | Sel::Players | Sel::You | Sel::ThatPlayer => {
                        for q in self.players(to, c) { self.dmg_player(q, n, &c.src, false) }
                    }
                    Sel::Each(f) => for id in self.each(f, c) {
                        let i = self.idx(id).unwrap();
                        self.dmg_perm(i, n, &c.src);
                    },
                    _ => match self.damage_target(to, n, c) {
                        Some(crate::pilot::Target::Player(q)) => {
                            say!(self, "    {n} damage to {}", self.name(q));
                            self.dmg_player(q, n, &c.src, false)
                        }
                        Some(crate::pilot::Target::Perm(i)) => {
                            let id = self.bf[i].id;
                            if self.saved(id, me, &c.src, Some(n)) { c.used.push(id); return }
                            let Some(i) = self.idx(id) else { return };
                            say!(self, "    {n} damage to {} ({})", self.def(self.bf[i].card).name, self.name(self.bf[i].ctrl));
                            c.used.push(self.bf[i].id);
                            self.dmg_perm(i, n, &c.src);
                            self.target_event(i, me);
                        }
                        None => {}
                    },
                }
            }
            Fx::Remove { how, to, max_t, no_regen } => {
                let max_t = max_t.as_ref().map_or(i32::MAX, |n| self.num(n, c));
                let ids: Vec<u32> = match to {
                    Sel::Src => vec![c.src.id],
                    Sel::It => vec![c.it.id],
                    Sel::Each(f) => self.each(f, c).into_iter().filter(|&id| self.bf[self.idx(id).unwrap()].t <= max_t).collect(),
                    _ => {
                        let t = self.pick_removal_target(to, *how, c);
                        let all = if self.is_human(me) { self.removal_targets(to, *how, c) } else { vec![] };
                        self.choose_perm(me, "Choose a target", c.src.card, all, t).map(|i| self.bf[i].id).into_iter().collect()
                    }
                };
                for id in ids {
                    if matches!(to, Sel::Target(_)) {
                        if self.saved(id, me, &c.src, None) { continue }
                        if let Some(i) = self.idx(id) { self.target_event(i, me) }
                    }
                    let Some(i) = self.idx(id) else { continue };
                    if *how == How::Destroy && self.bf[i].kw & INDESTRUCTIBLE != 0 { continue }
                    if *how == How::Destroy && !no_regen && self.bf[i].shield > 0 { self.regenerate(i); continue }
                    let (card, owner) = (self.bf[i].orig.unwrap_or(self.bf[i].card), self.bf[i].owner);
                    say!(self, "    {:?} {} ({})", how, self.def(card).name, self.name(owner));
                    self.leave(i, *how);
                    if *how == How::Warp {
                        if let Some(top) = self.pop_top(owner) {
                            if self.def(top).types & PERMANENT != 0 {
                                say!(self, "    {} gets {}", self.name(owner), self.def(top).name);
                                self.enter(top, owner, owner, 0, false, false, None);
                            } else {
                                self.pl[owner as usize].library.push(top);
                            }
                        }
                    }
                }
            }
            Fx::Draw { n, who } => {
                let n = self.num(n, c);
                for q in self.players(who, c) { self.draw(q, n) }
            }
            Fx::Rummage { discard, draw } => {
                let mut k = 0;
                while k < *discard && self.wants_rummage(me, *draw) && self.discard_worst(me).is_some() { k += 1 }
                if k > 0 { self.draw(me, *draw) }
            }
            Fx::Wheel => {
                let mut k = 0;
                while self.wants_rummage(me, 1) && self.discard_worst(me).is_some() { k += 1 }
                self.draw(me, k);
            }
            Fx::Token { name, n, tapped, attach } => {
                let n = self.num(n, c);
                let card = self.db.index[name];
                if n > 0 { say!(self, "    {} makes {n} {name}", self.name(me)) }
                for _ in 0..n.min(200) {
                    let id = self.enter(card, me, me, 0, *tapped, false, None);
                    if *attach { if let Some(i) = self.idx(c.src.id) { self.bf[i].attached = id } }
                }
            }
            Fx::Counters { n, to } => {
                let n = self.num(n, c);
                for id in self.target_perms(to, c) {
                    if let Some(i) = self.idx(id) { self.bf[i].counters += n }
                }
            }
            Fx::Charge { n } => {
                let n = self.num(n, c);
                if let Some(i) = self.idx(c.src.id) { self.bf[i].charge += n }
            }
            Fx::Pump { p, t, kw, to } => {
                let (p, t) = (self.num(p, c), self.num(t, c));
                let ids = match to {
                    Sel::Target(f) if t < 0 && c.tgt == 0 => {
                        let best = self.pick_shrink(f, -t, c);
                        let all = (0..self.bf.len()).filter(|&i| self.targetable(i, me) && self.fits(f, &self.view(i), me, c.src.id)).collect();
                        let i = self.choose_perm(me, "Choose a target", c.src.card, all, best);
                        if let Some(i) = i { say!(self, "    {p}/{t} on {}", self.def(self.bf[i].card).name); }
                        let id = i.map(|i| self.bf[i].id);
                        if let Some(i) = i { self.ward(i, me) }
                        id.filter(|&id| !self.saved(id, me, &c.src, Some(t))).into_iter().collect()
                    }
                    _ => self.target_perms(to, c),
                };
                for id in ids {
                    if let Some(i) = self.idx(id) {
                        self.bf[i].tp += p;
                        self.bf[i].tt += t;
                        self.bf[i].tkw |= kw.0;
                    }
                }
            }
            Fx::Become { pt, sub, kw } => if let Some(i) = self.idx(c.src.id) {
                self.bf[i].tbase = pt.or(self.bf[i].tbase);
                self.bf[i].tsub |= sub_bit(sub);
                self.bf[i].tkw |= kw.0;
            },
            Fx::Life { n, who } => {
                let n = self.num(n, c);
                for q in self.players(who, c) { if n > 0 { self.gain(q, n) } else { self.pl[q as usize].life += n } }
            }
            Fx::Impulse { n, until, burn } => {
                let n = self.num(n, c);
                // "until your next turn's end" = this player's next turn in the rotation
                let until = self.turn + if *until == Until::Eot { 0 } else {
                    // on another player's turn it comes sooner
                    let order = [vec![self.active], self.opps(self.active)].concat();
                    match order.iter().position(|&q| q == me) { Some(k) if k > 0 => k as u32, _ => self.pl.iter().filter(|p| p.alive).count() as u32 }
                };
                for _ in 0..n {
                    let Some(card) = self.pop_top(me) else { break };
                    say!(self, "    exiles {} (playable)", self.def(card).name);
                    self.pl[me as usize].exile.push(Playable { card, until, burn: *burn, after: 0, free: false });
                }
            }
            Fx::ExtraCombat => {
                say!(self, "    an additional combat phase");
                for m in &mut self.bf { if m.attacking.is_some() { m.tapped = false } }
                self.extra_combat += 1;
            }
            Fx::Dig { n, f, gy, take } => {
                let mut seen: Vec<CardId> = (0..*n).filter_map(|_| self.pop_top(me)).collect();
                for _ in 0..*take {
                    let all: Vec<usize> = (0..seen.len()).filter(|&k| self.fits(f, &self.card_view(seen[k], me), me, 0)).collect();
                    let best = all.iter().copied().max_by(|&a, &b| self.want(me, seen[a]).total_cmp(&self.want(me, seen[b])));
                    // all of them: nothing to choose
                    let best = if *take as usize >= all.len() { best } else { self.choose_card(me, "Take a card", Some(c.src.card), &seen, all, best) };
                    let Some(k) = best else { break };
                    let card = seen.remove(k);
                    say!(self, "    finds {}", self.def(card).name);
                    self.pl[me as usize].hand.push(card);
                }
                for _ in 0..*gy {
                    let Some(k) = self.to_graveyard(me, &seen) else { break };
                    let card = seen.remove(k);
                    self.pl[me as usize].gy.push(card);
                }
                self.to_bottom(me, seen);
            }
            Fx::Regrow { f, other, random } => {
                let gy = &self.pl[me as usize].gy;
                let not = if *other && !self.regrown.contains(&c.src.id) { gy.iter().rposition(|&x| x == c.src.card) } else { None };
                let all: Vec<usize> = (0..gy.len()).filter(|&k| Some(k) != not && self.fits(f, &self.card_view(gy[k], me), me, 0)).collect();
                let best = match self.deck(me).altar {
                    _ if *random => if all.is_empty() { None } else { Some(all[self.rng.below(all.len())]) },
                    // the loop goes on
                    Some((_, r)) if self.looping && all.iter().any(|&k| gy[k] == r) => all.iter().copied().find(|&k| gy[k] == r),
                    Some(_) => all.iter().copied().max_by(|&a, &b| self.want(me, gy[a]).total_cmp(&self.want(me, gy[b]))),
                    None => all.iter().copied().max_by_key(|&k| self.def(gy[k]).mv),
                };
                let sure = *random || self.looping && best.map_or(false, |k| self.deck(me).altar.map_or(false, |x| x.1 == gy[k]));
                let best = if sure { best } else { self.from_graveyard(me, f, c.src.card, best, not) };
                if let Some(k) = best {
                    let card = self.pl[me as usize].gy.remove(k);
                    say!(self, "    returns {} to hand", self.def(card).name);
                    self.pl[me as usize].hand.push(card);
                    // two that died together return each other
                    if *other && card == c.src.card {
                        if let Some(id) = self.queue.iter().find(|x| x.src.card == card && x.src.id != c.src.id && x.ctrl == me).map(|x| x.src.id) { self.regrown.push(id) }
                    }
                }
            }
            Fx::RegrowSelf => if let Some(k) = self.pl[me as usize].gy.iter().position(|&x| x == c.src.card) {
                self.pl[me as usize].gy.remove(k);
                self.pl[me as usize].hand.push(c.src.card);
            },
            Fx::Monarch => self.set_monarch(me),
            Fx::FreeCast { max, discover } => {
                let mut rest = vec![];
                while let Some(card) = self.pop_top(me) {
                    let d = self.def(card);
                    if d.types & LAND != 0 || (*discover && d.mv > *max) {
                        rest.push(card);
                        continue;
                    }
                    if d.mv <= *max && self.wants_free(me, card) {
                        self.resolve_spell(me, card, 0, false);
                    } else {
                        say!(self, "    {} to hand", d.name);
                        self.pl[me as usize].hand.push(card);
                    }
                    if *discover {
                        for _ in 0..(*max - d.mv).max(0) { self.enter(self.db.treasure, me, me, 0, true, false, None); }
                    }
                    break;
                }
                // Breaching Dragonstorm leaves the skipped cards in exile, discover puts them on the bottom
                if *discover { self.to_bottom(me, rest) }
            }
            Fx::AddMana { n, c: col } => {
                let n = self.num(n, c);
                let k = COLORS.iter().position(|x| x == col).unwrap_or(5);
                say!(self, "    adds {n} {col}");
                self.pl[me as usize].pool[k] += n;
            }
            Fx::CheatAttacking { f } => {
                let h = &self.pl[me as usize].hand;
                let best = (0..h.len()).filter(|&k| self.fits(f, &self.card_view(h[k], me), me, 0) && self.def(h[k]).cost.x == 0)
                    .max_by_key(|&k| self.def(h[k]).mv);
                if let Some(k) = best {
                    let card = self.pl[me as usize].hand.remove(k);
                    say!(self, "    puts {} onto the battlefield attacking", self.def(card).name);
                    self.enter(card, me, me, 0, true, false, Some(c.that));
                }
            }
            Fx::Hideaway { n } => {
                let mut seen: Vec<CardId> = (0..*n).filter_map(|_| self.pop_top(me)).collect();
                if let Some(k) = (0..seen.len()).max_by_key(|&k| self.def(seen[k]).mv) {
                    let card = seen.remove(k);
                    if let Some(i) = self.idx(c.src.id) { self.bf[i].hidden = Some(card) }
                }
                self.to_bottom(me, seen);
            }
            Fx::PlayHidden => if let Some(card) = self.idx(c.src.id).and_then(|i| self.bf[i].hidden.take()) {
                if self.def(card).types & LAND != 0 { self.enter(card, me, me, 0, false, false, None); }
                else { self.resolve_spell(me, card, 0, false) }
            },
            Fx::Ignite => {
                let best = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == me && self.ty(&self.bf[i]) & CREATURE != 0).max_by_key(|&i| self.bf[i].p);
                if let Some(i) = best {
                    let v = self.view(i);
                    for j in 0..self.bf.len() {
                        if j != i && self.ty(&self.bf[j]) & CREATURE != 0 { self.dmg_perm(j, v.p, &v) }
                    }
                    for q in self.opps(me) { self.dmg_player(q, v.p, &v, false) }
                }
            }
            Fx::PayRedDamage => {
                let mut n = 0;
                while self.can_pay(me, &Cost { c: [0, 0, 0, n + 1, 0], ..Default::default() }, None, 0) && n < 60 { n += 1 }
                if n > 0 && self.pick_damage_target(&Sel::AnyTarget, n as i32, c).is_some() {
                    self.pay(me, &Cost { c: [0, 0, 0, n, 0], ..Default::default() }, None, 0);
                    match self.pick_damage_target(&Sel::AnyTarget, n as i32, c).unwrap() {
                        crate::pilot::Target::Player(q) => self.dmg_player(q, n as i32, &c.src, false),
                        crate::pilot::Target::Perm(i) => self.dmg_perm(i, n as i32, &c.src),
                    }
                }
            }
            Fx::Choose { of } => {
                let k = self.pick_mode(of, c);
                let k = self.choose_mode(me, c.src.card, of, k);
                self.run(&of[k], c);
            }
            Fx::Counter { .. } => {} // only in the counter window (cast)
            Fx::LandDrop { n } => self.pl[me as usize].land_drops += n,
            Fx::Fight { p, t } => if let Some((mut a, mut b)) = self.pick_fight(me, *p, *t) {
                if self.is_human(me) {
                    let of = |g: &Game, own: bool| (0..g.bf.len()).filter(|&i| g.ty(&g.bf[i]) & CREATURE != 0 && (g.bf[i].ctrl == me) == own && g.targetable(i, me)).collect::<Vec<_>>();
                    a = self.choose_perm(me, "Your creature that fights", c.src.card, of(self, true), Some(a)).unwrap();
                    b = self.choose_perm(me, "Which creature does it fight?", c.src.card, of(self, false), Some(b)).unwrap();
                }
                self.bf[a].tp += p;
                self.bf[a].tt += t;
                let ids = (self.bf[a].id, self.bf[b].id);
                self.target_event(b, me);
                self.refresh();
                let (Some(a), Some(b)) = (self.idx(ids.0), self.idx(ids.1)) else { return };
                let (x, y) = (self.view(a), self.view(b));
                say!(self, "    {} fights {}", self.def(x.card).name, self.def(y.card).name);
                self.dmg_perm(b, x.p, &x);
                self.dmg_perm(a, y.p, &y);
            },
            Fx::Blink { n, f } => {
                let mut ids = self.pick_blink(f, *n, c);
                // "two target": both or none
                if ids.len() < *n { return }
                if c.tgt != 0 && !ids.contains(&c.tgt) { ids.pop(); ids.push(c.tgt) }
                if self.is_human(me) {
                    let hint = std::mem::take(&mut ids);
                    for h in hint {
                        let all: Vec<usize> = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == me && !ids.contains(&self.bf[i].id) && self.fits(f, &self.view(i), me, 0)).collect();
                        let k = self.choose_perm(me, "What leaves and returns?", c.src.card, all, self.idx(h)).unwrap();
                        ids.push(self.bf[k].id);
                    }
                }
                self.blink(me, &ids);
            }
            Fx::Stun { to } => for id in self.target_perms(to, c) {
                if let Some(i) = self.idx(id) { say!(self, "    {} stays tapped", self.def(self.bf[i].card).name); self.bf[i].frozen = true }
            },
            Fx::ExileGy { who } => for q in self.players(who, c) {
                let q = &mut self.pl[q as usize];
                let mut gy = std::mem::take(&mut q.gy);
                q.gone.append(&mut gy);
            },
            Fx::ExileCard => {
                let Some(q) = self.opps(me).into_iter().find(|&q| !self.pl[q as usize].gy.is_empty()) else { return };
                let gy = self.pl[q as usize].gy.clone();
                let v = |k: usize| { let d = self.def(gy[k]); if d.r.flashback.is_some() || d.gy || d.r.act.iter().any(|a| a.zone == Zone::Graveyard) { 9 } else { d.mv * (d.types & CREATURE != 0) as i32 } };
                let best = (0..gy.len()).max_by_key(|&k| v(k));
                let k = self.choose_card(me, "Exile a card", Some(c.src.card), &gy, (0..gy.len()).collect(), best).unwrap();
                let q = &mut self.pl[q as usize];
                let card = q.gy.remove(k);
                q.gone.push(card);
            }
            Fx::TopDeck => {
                let Some(q) = self.opps(me).into_iter().find(|&q| !self.pl[q as usize].hand.is_empty()) else { return };
                let h = self.pl[q as usize].hand.clone();
                // a trial copy doesn't know the hand
                let k = if self.depth > 0 { self.rng.below(h.len()) } else { self.worst_card(q).unwrap() };
                let k = self.choose_card(q, "Put a card on top of your library", Some(c.src.card), &h, (0..h.len()).collect(), Some(k)).unwrap();
                say!(self, "    {} puts a card on top of the library", self.name(q));
                let q = &mut self.pl[q as usize];
                let card = q.hand.remove(k);
                q.library.push(card);
                q.known += 1;
            }
            Fx::Phase { f } => {
                let all: Vec<usize> = (0..self.bf.len()).filter(|&i| self.targetable(i, me) && self.fits(f, &self.view(i), me, c.src.id)).collect();
                let v = |i: usize| self.perm_value(i) * if self.bf[i].ctrl == me { -1.0 } else { 1.0 };
                let best = all.iter().copied().max_by(|&a, &b| v(a).total_cmp(&v(b)));
                let Some(i) = self.choose_perm(me, "Choose a target", c.src.card, all, best) else { return };
                // if the source is already gone nothing happens
                if self.idx(c.src.id).is_none() { return }
                let id = self.bf[i].id;
                say!(self, "    {} is out of the game while {} stays", self.def(self.bf[i].card).name, self.def(c.src.card).name);
                self.bf[i].tapped = true;
                while let Some(k) = self.bf.iter().position(|m| m.id == id || m.attached == id) {
                    let mut m = self.bf.remove(k);
                    m.attacking = None;
                    m.sick = false;
                    self.phased.push((c.src.id, m));
                }
            }
            Fx::Edict { greatest } => for q in self.opps(me) {
                let mut all: Vec<usize> = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == q && self.ty(&self.bf[i]) & CREATURE != 0).collect();
                let top = all.iter().map(|&i| self.bf[i].p).max();
                if *greatest { all.retain(|&i| Some(self.bf[i].p) == top) }
                let Some(s) = all.iter().copied().min_by(|&a, &b| self.spare(a).total_cmp(&self.spare(b))) else { continue };
                let i = self.choose_perm(q, "What do you sacrifice?", c.src.card, all, Some(s)).unwrap();
                say!(self, "    {} sacrifices {}", self.name(q), self.def(self.bf[i].card).name);
                self.leave(i, How::Destroy);
            },
            Fx::SacSelf => if let Some(i) = self.idx(c.src.id) { self.leave(i, How::Destroy) },
            Fx::ExileSelf | Fx::ShuffleSelf => {
                let q = &mut self.pl[me as usize];
                if let Some(k) = q.gy.iter().rposition(|&x| x == c.src.card) {
                    q.gy.remove(k);
                    if matches!(fx, Fx::ExileSelf) { q.gone.push(c.src.card) } else {
                        q.library.push(c.src.card);
                        q.known = 0;
                        self.rng.shuffle(&mut self.pl[me as usize].library);
                    }
                }
            }
            Fx::Fetch { f, tapped, hand, same } => self.fetch(f, *tapped, *hand, *same, c),
            Fx::Steal { to, kw } => for id in self.target_perms(to, c) {
                let i = self.idx(id).unwrap();
                let id = self.bf[i].id;
                self.target_event(i, me);
                let Some(i) = self.idx(id) else { return };
                let m = &mut self.bf[i];
                if m.ctrl != me && m.stolen.is_none() { m.stolen = Some(m.ctrl) }
                m.ctrl = me;
                m.tapped = false;
                m.tkw |= kw.0;
                say!(self, "    {} takes {}", self.name(me), self.def(self.bf[i].card).name);
            },
            Fx::Mill { n, who } => {
                let n = self.num(n, c);
                for q in self.players(who, c) {
                    for _ in 0..n {
                        let Some(card) = self.pop_top(q) else { break };
                        say!(self, "    {} mills {}", self.name(q), self.def(card).name);
                        self.pl[q as usize].gy.push(card);
                    }
                }
            }
            Fx::DiscardThen { f, then } => {
                let h = &self.pl[me as usize].hand;
                let best = (0..h.len()).filter(|&k| self.fits(f, &self.card_view(h[k], me), me, 0)).min_by(|&a, &b| self.want(me, h[a]).total_cmp(&self.want(me, h[b])));
                let best = self.from_hand(me, f, c.src.card, best);
                if let Some(k) = best {
                    let card = self.pl[me as usize].hand.remove(k);
                    say!(self, "    {} discards {}", self.name(me), self.def(card).name);
                    self.discarded(me, card);
                    self.run(then, c);
                }
            }
            Fx::Linger => self.pl[me as usize].copies += 1,
            Fx::TopLand => if let Some(card) = self.pop_top(me) {
                if self.def(card).types & LAND != 0 {
                    say!(self, "    puts {} onto the battlefield", self.def(card).name);
                    self.enter(card, me, me, 0, true, false, None);
                } else {
                    let q = &mut self.pl[me as usize];
                    q.library.push(card);
                    q.known += 1;
                }
            },
            Fx::Guard => if let Some(i) = self.idx(c.src.id) { self.bf[i].guard = true },
            Fx::Lose => self.pl[c.that as usize].life = -999,
            Fx::Awaken => {
                // the land with the most mana: that is the one Freed from the Real wants
                let l = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == me && self.ty(&self.bf[i]) & LAND != 0 && !self.bf[i].awake)
                    .max_by_key(|&i| (self.def(self.bf[i].card).r.mana.iter().map(|a| a.n).max(), self.bf[i].tapped));
                let all = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == me && self.ty(&self.bf[i]) & LAND != 0 && !self.bf[i].awake).collect();
                let l = self.choose_perm(me, "Which land becomes a creature?", c.src.card, all, l);
                if let Some(i) = l {
                    say!(self, "    awakens {}", self.def(self.bf[i].card).name);
                    self.bf[i].awake = true;
                    self.bf[i].counters += 3;
                }
            }
            Fx::Strip { f } => {
                let w = self.weights(me);
                let Some(q) = self.opps(me).into_iter().max_by(|&a, &b| w[a as usize].total_cmp(&w[b as usize])) else { return };
                let h = &self.pl[q as usize].hand;
                // a trial copy doesn't know the hand: any card
                let k = if h.is_empty() { None } else if self.depth > 0 { let n = h.len(); Some(self.rng.below(n)) }
                    else { (0..h.len()).filter(|&k| self.fits(f, &self.card_view(h[k], q), me, 0)).max_by(|&a, &b| self.want(q, h[a]).total_cmp(&self.want(q, h[b]))) };
                let theirs = self.pl[q as usize].hand.clone();
                let all = (0..theirs.len()).filter(|&k| self.is_human(me) && self.fits(f, &self.card_view(theirs[k], q), me, 0)).collect();
                let k = self.choose_card(me, "Your opponent discards", Some(c.src.card), &theirs, all, k);
                if let Some(k) = k {
                    let card = self.pl[q as usize].hand.remove(k);
                    say!(self, "    {} discards {}", self.name(q), self.def(card).name);
                    self.discarded(q, card);
                }
            }
            Fx::Discard { n } => for _ in 0..*n { self.discard_worst(me); },
            Fx::Scry { n, gy } => {
                let seen: Vec<CardId> = (0..*n).filter_map(|_| self.pop_top(me)).collect();
                let (mut keep, mut away) = (vec![], vec![]);
                let usual = if self.depth > 0 { 0.0 } else { self.typical(me) };
                for k in seen {
                    let stay = self.depth > 0 || self.want(me, k) >= if self.on(me, 7) { usual - 0.3 } else { 1.0 };
                    let to = if *gy { "To the graveyard" } else { "To the bottom" };
                    let of = [crate::human::Pick::Text("Keep on top".into()), crate::human::Pick::Text(to.into())];
                    if self.choose(me, format!("On top: {}", self.def(k).name), Some(k), &of, !stay as usize) == 0 { keep.push(k) } else { away.push(k) }
                }
                say!(self, "    keeps {} on top, {} away", keep.len(), away.len());
                if *gy { self.pl[me as usize].gy.extend(away) } else { self.to_bottom(me, away) }
                let q = &mut self.pl[me as usize];
                q.known += keep.len();
                q.library.extend(keep);
            }
            Fx::Reanimate { n, f } => for _ in 0..*n {
                let gy = &self.pl[me as usize].gy;
                let best = (0..gy.len()).filter(|&k| self.fits(f, &self.card_view(gy[k], me), me, 0)).max_by_key(|&k| self.def(gy[k]).mv);
                let Some(k) = self.from_graveyard(me, f, c.src.card, best, None) else { break };
                let card = self.pl[me as usize].gy.remove(k);
                say!(self, "    {} returns", self.def(card).name);
                self.enter(card, me, me, 0, false, false, None);
            },
            Fx::ReturnSelf => if let Some(k) = self.pl[me as usize].gy.iter().position(|&x| x == c.src.card) {
                self.pl[me as usize].gy.remove(k);
                self.enter(c.src.card, me, me, 0, true, false, None);
            },
            Fx::Fog => self.fog = true,
            Fx::Win => {
                say!(self, "*** {} wins with {}", self.name(me), self.def(c.src.card).name);
                self.stats.alt_win = true;
                for q in self.opps(me) { self.pl[q as usize].alive = false }
                self.over = true;
            }
            Fx::Wither { n, to } => {
                let n = self.num(n, c);
                let id = match to { Sel::Target(f) => {
                    let t = self.pick_wither(f, n, c).and_then(|id| self.idx(id));
                    let all = (0..self.bf.len()).filter(|&i| self.targetable(i, me) && self.fits(f, &self.view(i), me, c.src.id)).collect();
                    self.choose_perm(me, "Where do the -1/-1 counters go?", c.src.card, all, t).map(|i| self.bf[i].id)
                } _ => self.sel_perms(to, c).first().copied() };
                if let Some(i) = id.and_then(|id| self.idx(id)) {
                    say!(self, "    {n} -1/-1 on {}", self.def(self.bf[i].card).name);
                    let id = self.bf[i].id;
                    self.target_event(i, me);
                    if let Some(i) = self.idx(id) { self.wither(i, n, me) }
                }
            }
            Fx::Regen => if let Some(i) = self.idx(c.src.id) { self.bf[i].shield += 1 },
            Fx::Poison { n } => self.pl[me as usize].poison += n,
            Fx::BounceLand => {
                // a tapped one, never itself if there is another
                let l = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == me && self.ty(&self.bf[i]) & LAND != 0)
                    .max_by_key(|&i| (self.bf[i].id != c.src.id, !self.bf[i].awake, self.def(self.bf[i].card).r.mana.iter().all(|a| !a.both), self.bf[i].tapped));
                let all = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == me && self.ty(&self.bf[i]) & LAND != 0).collect();
                let l = self.choose_perm(me, "Return a land to your hand", c.src.card, all, l);
                if let Some(i) = l { self.leave(i, How::Bounce) }
            }
            Fx::Transform => if let Some(i) = self.idx(c.src.id) {
                let m = &self.bf[i];
                let (front, back) = (m.card, self.def(m.card).back);
                say!(self, "    {} becomes {}", self.def(front).name, self.def(back).name);
                self.bf[i].front = Some(front);
                self.bf[i].card = back;
            },
            Fx::GainDrain => self.pl[me as usize].drain += 1,
            Fx::Emblem => self.pl[me as usize].emblem = true,
            Fx::When { cond, then, other } => { let ok = self.cond(cond, c); self.run(if ok { then } else { other }, c) }
            Fx::Tap { to, stun } => for id in self.target_perms(to, c) {
                let Some(i) = self.idx(id) else { continue };
                say!(self, "    taps {}", self.def(self.bf[i].card).name);
                self.bf[i].tapped = true;
                self.bf[i].frozen |= stun;
            },
            Fx::Untap { to } => {
                let all: Vec<usize> = match to { Sel::Target(f) => (0..self.bf.len()).filter(|&i| self.targetable(i, me) && self.fits(f, &self.view(i), me, c.src.id)).collect(), _ => self.sel_perms(to, c).into_iter().filter_map(|id| self.idx(id)).collect() };
                // the one that gives most mana, or else blocks best
                let v = |i: usize| if self.bf[i].ctrl != me { if self.bf[i].tapped { -1.0 - self.creature_value(i) } else { -1.0 } } else if !self.bf[i].tapped { 0.0 } else { 3.0 * self.mana_at(&self.bf[i]) as f32 * (!self.bf[i].sick || self.bf[i].kw & HASTE != 0) as u8 as f32 + self.creature_value(i) };
                let best = all.iter().copied().max_by(|&a, &b| v(a).total_cmp(&v(b)));
                if let Some(i) = self.choose_perm(me, "What untaps?", c.src.card, all, best) {
                    say!(self, "    untaps {}", self.def(self.bf[i].card).name);
                    self.bf[i].tapped = false;
                }
            }
            Fx::Roll { sides, le, then } => {
                let (k, n) = (self.rng.below(*sides as usize) as i32 + 1, self.num(le, c));
                say!(self, "    rolls {k} (up to {n} counts)");
                if k <= n { self.run(then, c) }
            }
            Fx::PutBack { n } => for _ in 0..*n {
                let Some(k) = self.worst_card(me) else { break };
                let h = self.pl[me as usize].hand.clone();
                let k = self.choose_card(me, "Put a card on top of your library", Some(c.src.card), &h, (0..h.len()).collect(), Some(k)).unwrap();
                let q = &mut self.pl[me as usize];
                let card = q.hand.remove(k);
                q.library.push(card);
                q.known += 1;
            },
            Fx::Ponder { n } => {
                let mut seen: Vec<CardId> = (0..*n).filter_map(|_| self.pop_top(me)).collect();
                seen.sort_by(|&a, &b| self.want(me, a).total_cmp(&self.want(me, b)));
                let bad = seen.last().map_or(false, |&k| self.want(me, k) < if self.on(me, 7) && self.depth == 0 { self.typical(me) } else { 1.3 });
                let names: Vec<&str> = seen.iter().rev().map(|&k| self.def(k).name.as_str()).collect();
                let of = ["Put them back in an order", "Shuffle"].map(|s| crate::human::Pick::Text(s.into()));
                if self.choose(me, format!("On top: {}", names.join(", ")), Some(c.src.card), &of, bad as usize) == 1 {
                    say!(self, "    shuffles");
                    self.pl[me as usize].library.append(&mut seen);
                    self.shuffle_library(me);
                    return;
                }
                let mut order = vec![];
                while !seen.is_empty() {
                    let top = seen.len() - 1;
                    let k = self.choose_card(me, if order.is_empty() { "Which card goes on top?" } else { "And below it?" }, Some(c.src.card), &seen, (0..=top).collect(), Some(top)).unwrap();
                    order.push(seen.remove(k));
                }
                let q = &mut self.pl[me as usize];
                q.known += order.len();
                q.library.extend(order.into_iter().rev());
            }
            Fx::OppDiscard => for q in self.opps(me) {
                let n = self.pl[q as usize].hand.len();
                if n == 0 { self.draw(me, 1) }
                // a trial copy doesn't know the hand
                else if self.depth > 0 { let k = self.rng.below(n); let card = self.pl[q as usize].hand.remove(k); self.discarded(q, card) }
                else { self.discard_worst(q); }
            },
            Fx::SacThen { f, then } => {
                if !self.has_sacrifice(me, &Some(f.clone()), c.src.id, 1) { return }
                let id = self.sacrifice_for(me, f, c.src.id, c.src.card);
                let i = self.idx(id).unwrap();
                say!(self, "    sacrifices {}", self.def(self.bf[i].card).name);
                self.leave(i, How::Destroy);
                self.run(then, c);
            }
            Fx::ExileThen { f, then } => {
                let gy = self.pl[me as usize].gy.clone();
                let all: Vec<usize> = (0..gy.len()).filter(|&k| self.fits(f, &self.card_view(gy[k], me), me, 0)).collect();
                let best = all.iter().copied().min_by_key(|&k| self.def(gy[k]).mv);
                let Some(k) = self.choose_card(me, "Exile a card", Some(c.src.card), &gy, all, best) else { return };
                let q = &mut self.pl[me as usize];
                let card = q.gy.remove(k);
                q.gone.push(card);
                self.run(then, c);
            }
            Fx::ShuffleGy => {
                let q = &mut self.pl[me as usize];
                q.library.append(&mut q.gy);
                self.shuffle_library(me);
            }
            Fx::Energy { n } => self.pl[me as usize].energy += n,
            Fx::Attach { to } => {
                let id = match to {
                    Sel::Target(f) if !self.is_human(me) => (0..self.bf.len()).filter(|&i| self.targetable(i, me) && self.fits(f, &self.view(i), me, c.src.id))
                        .max_by(|&a, &b| (self.can_attack(&self.bf[a]), self.creature_value(a)).partial_cmp(&(self.can_attack(&self.bf[b]), self.creature_value(b))).unwrap()).map(|i| self.bf[i].id),
                    _ => self.target_perms(to, c).first().copied(),
                };
                if let (Some(id), Some(i)) = (id, self.idx(c.src.id)) { self.bf[i].attached = id }
            }
            Fx::Protect { to } => for id in self.target_perms(to, c) {
                let b = self.pick_colour(me);
                let of: Vec<_> = ["White", "Blue", "Black", "Red", "Green"].iter().map(|s| crate::human::Pick::Text(s.to_string())).collect();
                let k = self.choose(me, "Protection from", Some(c.src.card), &of, b.trailing_zeros() as usize);
                if let Some(i) = self.idx(id) { self.bf[i].tkw |= 1 << (PROT as usize + k) }
            },
            Fx::Initiative => self.take_initiative(me),
            Fx::Goad { to } => for id in self.target_perms(to, c) {
                if let Some(i) = self.idx(id) { say!(self, "    goads {}", self.def(self.bf[i].card).name); self.bf[i].goad = true }
            },
            Fx::Throne => {
                let mut seen: Vec<CardId> = (0..10).filter_map(|_| self.pop_top(me)).collect();
                let all: Vec<usize> = (0..seen.len()).filter(|&k| self.def(seen[k]).types & CREATURE != 0).collect();
                let best = all.iter().copied().max_by_key(|&k| self.def(seen[k]).mv);
                let k = self.choose_card(me, "Onto the battlefield", Some(c.src.card), &seen, all, best);
                let card = k.map(|k| seen.remove(k));
                self.pl[me as usize].library.append(&mut seen);
                self.shuffle_library(me);
                let Some(card) = card else { return };
                say!(self, "    puts {} onto the battlefield", self.def(card).name);
                let id = self.enter(card, me, me, 0, false, false, None);
                if let Some(i) = self.idx(id) { self.bf[i].counters += 3; self.bf[i].tkw |= HEXPROOF }
            }
        }
    }
    fn shuffle_library(&mut self, p: u8) {
        let mut lib = std::mem::take(&mut self.pl[p as usize].library);
        self.rng.shuffle(&mut lib);
        self.pl[p as usize].library = lib;
        self.pl[p as usize].known = 0;
    }
    /// A matching card from the library onto the battlefield or to hand.
    fn fetch(&mut self, f: &Filter, tapped: bool, hand: bool, same: bool, c: &mut Ctx) {
        let me = c.ctrl;
        let l = &self.pl[me as usize].library;
        // the one there are fewest of on the battlefield
        let have = |k: usize| self.bf.iter().filter(|m| m.ctrl == me && m.card == l[k]).count();
        let all: Vec<usize> = (0..l.len()).filter(|&k| (!same || l[k] == c.src.card) && self.fits(f, &self.card_view(l[k], me), me, 0)).collect();
        // of lands that belong together the missing one, then the one that gives most
        let set = &self.deck(me).set;
        let rank = |k: usize| if !set.contains(&l[k]) { 0 } else if have(k) == 0 && !self.pl[me as usize].hand.contains(&l[k]) { -9 } else { -self.def(l[k]).r.mana.iter().map(|a| a.n).max().unwrap_or(0) };
        let best = all.iter().copied().min_by_key(|&k| (rank(k), have(k)));
        // the piece that the loop lacks
        let best = if self.deck(me).altar.is_some() && best.map_or(false, |k| rank(k) == 0) { all.iter().copied().max_by(|&a, &b| self.want(me, l[a]).total_cmp(&self.want(me, l[b]))) } else { best };
        let zone = if self.is_human(me) { l.clone() } else { vec![] };
        if let Some(k) = self.choose_card(me, "Search for a card", Some(c.src.card), &zone, all, best) {
            let card = self.pl[me as usize].library.remove(k);
            self.shuffle_library(me);
            say!(self, "    fetches {}", self.def(card).name);
            if hand { self.pl[me as usize].hand.push(card) } else { self.enter(card, me, me, 0, tapped, false, None); }
        }
    }
    fn damage_target(&mut self, to: &Sel, n: i32, c: &Ctx) -> Option<crate::pilot::Target> {
        use crate::{human::Pick, pilot::Target};
        let best = self.pick_damage_target(to, n, c)?;
        if !self.is_human(c.ctrl) { return Some(best) }
        let mut of: Vec<Pick> = vec![];
        if matches!(to, Sel::AnyTarget) { of.extend(self.opps(c.ctrl).into_iter().map(Pick::Player)) }
        for i in 0..self.bf.len() {
            let m = &self.bf[i];
            let kind = self.ty(m) & CREATURE != 0 || (self.ty(m) & PLANESWALKER != 0 && matches!(to, Sel::AnyTarget));
            let ok = match to {
                Sel::AnyTarget => true,
                Sel::Target(f) => self.fits(f, &self.view(i), c.ctrl, c.src.id),
                Sel::Defending(f) => m.ctrl == c.that && self.fits(f, &self.view(i), c.ctrl, c.src.id),
                _ => false,
            };
            if m.ctrl != c.ctrl && kind && ok && !c.used.contains(&m.id) && self.targetable(i, c.ctrl) { of.push(Pick::Perm(m.id)) }
        }
        let hint = of.iter().position(|o| match (o, &best) { (Pick::Player(a), Target::Player(b)) => a == b, (Pick::Perm(a), Target::Perm(i)) => *a == self.bf[*i].id, _ => false }).unwrap_or(0);
        match of[self.choose(c.ctrl, format!("{n} damage to"), Some(c.src.card), &of, hint)] {
            Pick::Player(q) => Some(Target::Player(q)),
            Pick::Perm(id) => self.idx(id).map(Target::Perm),
            _ => None,
        }
    }
    fn sacrifice_for(&mut self, p: u8, f: &Filter, id: u32, about: CardId) -> u32 {
        let s = self.pick_sacrifice(p, Some(f), id).and_then(|s| self.idx(s));
        let all = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && self.fits(f, &self.view(i), p, id)).collect();
        let i = self.choose_perm(p, "What do you sacrifice?", about, all, s).unwrap();
        self.bf[i].id
    }
    fn from_hand(&mut self, p: u8, f: &Filter, about: CardId, best: Option<usize>) -> Option<usize> {
        if !self.is_human(p) { return best }
        let h = self.pl[p as usize].hand.clone();
        let all = (0..h.len()).filter(|&k| self.fits(f, &self.card_view(h[k], p), p, 0)).collect();
        self.choose_card(p, "Discard a card", Some(about), &h, all, best)
    }
    fn from_graveyard(&mut self, p: u8, f: &Filter, about: CardId, best: Option<usize>, not: Option<usize>) -> Option<usize> {
        if !self.is_human(p) { return best }
        let h = self.pl[p as usize].gy.clone();
        let all = (0..h.len()).filter(|&k| Some(k) != not && self.fits(f, &self.card_view(h[k], p), p, 0)).collect();
        self.choose_card(p, "Return a card", Some(about), &h, all, best)
    }
    fn target_perms(&mut self, s: &Sel, c: &Ctx) -> Vec<u32> {
        let v = self.sel_perms(s, c);
        let (Sel::Target(f), 0, true) = (s, c.tgt, self.is_human(c.ctrl)) else {
            if let (Sel::Target(_), Some(i)) = (s, v.first().and_then(|&id| self.idx(id))) { self.ward(i, c.ctrl) }
            return v;
        };
        let all = (0..self.bf.len()).filter(|&i| self.targetable(i, c.ctrl) && self.fits(f, &self.view(i), c.ctrl, c.src.id)).collect();
        let hint = v.first().and_then(|&id| self.idx(id));
        self.choose_perm(c.ctrl, "Choose a target", c.src.card, all, hint).map(|i| self.bf[i].id).into_iter().collect()
    }
    fn sel_perms(&self, s: &Sel, c: &Ctx) -> Vec<u32> {
        match s {
            Sel::Src => vec![c.src.id],
            Sel::It => vec![c.it.id],
            Sel::Each(f) => self.each(f, c),
            Sel::Target(_) if c.tgt != 0 => self.idx(c.tgt).map(|_| c.tgt).into_iter().collect(),
            Sel::Target(f) => (0..self.bf.len()).filter(|&i| self.targetable(i, c.ctrl) && self.fits(f, &self.view(i), c.ctrl, c.src.id))
                .max_by(|&a, &b| self.creature_value(a).total_cmp(&self.creature_value(b))).map(|i| self.bf[i].id).into_iter().collect(),
            _ => vec![],
        }
    }

    // ---- playing cards
    fn take(&mut self, p: u8, f: From) -> CardId {
        let q = &mut self.pl[p as usize];
        match f {
            From::Hand(i) => q.hand.remove(i),
            From::Exile(i) => q.exile.remove(i).card,
            From::Gy(i) => q.gy.remove(i),
            From::Top => { q.known = q.known.saturating_sub(1); q.library.pop().unwrap() }
            From::Cmd => {
                q.cmd_zone = false;
                q.tax += 2;
                let t = self.turn;
                if self.stats.cmd_cast[p as usize] == 0 { self.stats.cmd_cast[p as usize] = t }
                self.deck(p).commander.unwrap()
            }
        }
    }
    /// The cost of a `Cast`, with buyback if it is wanted.
    pub fn cast_cost(&self, p: u8, card: CardId, f: From, x: i32, a: Action) -> Cost {
        if let (true, Action::Cast(_, LIFE)) = (self.def(card).r.life_cost.is_some(), a) { return Cost::default() }
        let x = match a { Action::Cast(_, k) if k <= ALT => k, _ => x };
        let mut k = self.spell_cost(p, card, f, x);
        if let (Some(b), Action::Cast(_, BUYBACK)) = (&self.def(card).r.buyback, a) {
            for i in 0..5 { k.c[i] += b.c[i] }
            k.g += b.g;
        }
        k
    }
    pub fn legal(&self, p: u8, a: Action) -> bool {
        match a {
            Action::Pass => true,
            Action::Land(f) => self.pl[p as usize].land_drops > 0 && self.from_card(p, f).map_or(false, |c| self.def(c).types & LAND != 0),
            Action::Cast(f, x) => {
                let Some(card) = self.from_card(p, f) else { return false };
                let d = self.def(card);
                let v = self.card_view(card, p);
                let q = &self.pl[p as usize];
                match self.alt(card, x) {
                    Some(a) => {
                        let plotted = matches!(f, From::Exile(i) if q.exile[i].free);
                        let tap = |t: &Filter| (0..self.bf.len()).any(|i| self.bf[i].ctrl == p && !self.bf[i].tapped && self.fits(t, &self.view(i), p, 0));
                        if plotted || (a.zone == Zone::Graveyard) != matches!(f, From::Gy(_)) || !self.has_sacrifice(p, &a.sac, 0, a.sac_n)
                            || !a.tap.as_ref().map_or(true, tap) || !a.cond.as_ref().map_or(true, |k| self.cond(k, &self.ctx(p, v)))
                            || q.gy.len() < a.exile_gy + matches!(f, From::Gy(_)) as usize
                            || (a.evidence > 0 && q.gy.iter().map(|&c| self.def(c).mv).sum::<i32>() < a.evidence) { return false }
                    }
                    None if x <= ALT || (matches!(f, From::Gy(_)) && d.r.flashback.is_none()) => return false,
                    None => if d.cost.ph > 0 && q.life <= 2 * d.cost.ph as i32 { return false },
                }
                let x = if d.cost.x > 0 { x } else { 0 };
                let hand = self.pl[p as usize].hand.len() as i32 - matches!(f, From::Hand(_)) as i32;
                if let (Some(l), Action::Cast(_, LIFE)) = (&d.r.life_cost, a) {
                    if self.pl[p as usize].life <= l.n || !self.cond(&l.cond, &self.ctx(p, self.card_view(card, p))) { return false }
                }
                d.types & LAND == 0 && hand >= d.r.discard_cost && self.has_sacrifice(p, &d.r.sac_cost, 0, d.r.sac_n)
                    && d.r.aura.as_ref().map_or(true, |a| (0..self.bf.len()).any(|i| self.aimable(p, i, &a.on)))
                    && {
                        let k = self.cast_cost(p, card, f, x, a);
                        let extra = if let Action::Cast(_, x) = a { self.alt(card, x) } else { None }.filter(|a| a.sac.is_some());
                        let (of, n) = extra.map_or((&d.r.sac_cost, d.r.sac_n), |a| (&a.sac, a.sac_n));
                        self.can_pay_beside(p, &k, Some(&v), 0, of, 0, n)
                    }
            }
            Action::Ability(id, k) => {
                let Some(i) = self.idx(id) else { return false };
                let m = &self.bf[i];
                let Some(a) = self.def(m.card).r.act.get(k as usize) else { return false };
                let ready = !m.tapped && !(self.ty(m) & CREATURE != 0 && m.sick && m.kw & HASTE == 0);
                if a.loyalty.map_or(false, |n| m.loy_used || m.charge + n < 0 || self.active != p || self.phase == Phase::Combat) { return false }
                if a.sorcery && (self.active != p || self.phase == Phase::Combat) { return false }
                if a.zone != Zone::Battlefield || !self.has_sacrifice(p, &a.sac_other, id, 1) || !self.has_sacrifice(p, &a.bounce, id, 1) || (a.once && m.loy_used) { return false }
                if let Some(f) = &a.discard_f {
                    if !self.pl[p as usize].hand.iter().any(|&h| self.fits(f, &self.card_view(h, p), p, 0)) { return false }
                }
                m.ctrl == p && (!a.tap || ready) && m.charge >= a.charge && self.pl[p as usize].life > a.life
                    && a.cond.as_ref().map_or(true, |k| self.cond(k, &self.ctx(p, self.view(i))))
                    && self.can_pay_beside(p, &a.cost, None, if a.tap || a.sac || a.exile { id } else { 0 }, &a.sac_other, id, 1)
            }
            Action::AbilityAt(id, k, t) => self.idx(t).map_or(false, |i| self.targetable(i, p)) && self.legal(p, Action::Ability(id, k)),
            Action::Ninja(h, id) => {
                let (Some(&card), true) = (self.pl[p as usize].hand.get(h), self.unblocked.contains(&id)) else { return false };
                self.idx(id).map_or(false, |i| self.bf[i].ctrl == p) && self.def(card).r.ninjutsu.as_ref().map_or(false, |k| self.can_pay(p, k, None, self.unspent(id)))
            }
            Action::Bestow(f, id, x) => {
                let (Some(card), Some(i)) = (self.from_card(p, f), self.idx(id)) else { return false };
                self.ty(&self.bf[i]) & CREATURE != 0 && self.targetable(i, p) && self.bestow_cost(card, x).map_or(false, |k| self.can_pay(p, &k, Some(&self.card_view(card, p)), self.unspent(id)))
            }
            Action::Repeat(id, k, n) => {
                let Some(i) = self.idx(id) else { return false };
                let mut c = self.def(self.bf[i].card).r.act[k as usize].cost;
                for x in &mut c.c { *x *= n }
                c.g *= n;
                self.legal(p, Action::Ability(id, k)) && self.can_pay_beside(p, &c, None, id, &self.def(self.bf[i].card).r.act[k as usize].sac_other, id, n as usize)
            }
            Action::Equip(e, t) => {
                let (Some(i), Some(j)) = (self.idx(e), self.idx(t)) else { return false };
                self.bf[i].ctrl == p && self.bf[j].ctrl == p && self.bf[i].attached != t
                    && self.def(self.bf[i].card).r.equip.as_ref().map_or(false, |q| self.pl[p as usize].energy >= q.energy && self.can_pay(p, &q.cost, None, self.unspent(t)))
            }
            Action::Aim(f, id) => {
                let (Some(card), Some(i)) = (self.from_card(p, f), self.idx(id)) else { return false };
                let r = &self.def(card).r;
                let ok = if let Some(s) = &r.sac_cost { self.bf[i].ctrl == p && self.fits(s, &self.view(i), p, 0) } else { self.targetable(i, p) };
                let ward = if self.bf[i].ctrl == p { 0 } else { self.def(self.bf[i].card).r.ward };
                ok && r.aura.as_ref().map_or(true, |a| self.aimable(p, i, &a.on)) && self.legal(p, Action::Cast(f, 1))
                    && (self.unspent(id) == 0 || self.can_pay(p, &self.cast_cost(p, card, f, 0, Action::Cast(f, 1)), Some(&self.card_view(card, p)), id))
                    && (ward == 0 || self.mana_available(p) >= self.spell_cost(p, card, f, 1).mv() + ward)
            }
            Action::GyAbility(k, a) => {
                let Some(&card) = self.pl[p as usize].gy.get(k) else { return false };
                self.def(card).r.act.get(a as usize).map_or(false, |a| a.zone == Zone::Graveyard && self.can_pay(p, &a.cost, None, 0))
            }
            Action::Double(a, b) => {
                // Double(x, y): x resolves first, so y is still in place when both are in hand
                let (Some(x), Some(y)) = (self.from_card(p, a), self.from_card(p, b)) else { return false };
                let (mut c, k) = (self.spell_cost(p, x, a, 0), self.spell_cost(p, y, b, 1));
                for i in 0..5 { c.c[i] += k.c[i] }
                c.g += k.g;
                a != b && self.def(y).types & (INSTANT | SORCERY) != 0 && self.legal(p, Action::Cast(b, 1)) && self.can_pay(p, &c, None, 0)
            }
            Action::Combo(k) => self.combo_ready(p, k),
            Action::SelfCounter(a, b) => {
                let h = &self.pl[p as usize].hand;
                let (Some(&x), Some(&y)) = (h.get(a), h.get(b)) else { return false };
                let ok = self.def(y).r.spell.iter().any(|fx| matches!(fx, Fx::Counter { f, exile: true, .. } if self.fits(f, &self.card_view(x, p), p, 0)));
                ok && self.can_pay(p, &self.both_costs(p, a, b), None, 0)
            }
            Action::Cycle(h) => self.pl[p as usize].hand.get(h).map_or(false, |&c| {
                self.def(c).r.cycle.as_ref().map_or(false, |k| self.can_pay(p, k, None, 0))
            }),
        }
    }
    pub fn bestow_cost(&self, card: CardId, x: i32) -> Option<Cost> {
        self.def(card).r.bestow.map(|k| Cost { g: (k.g as i32 + k.x as i32 * x).clamp(0, 200) as u8, x: 0, ..k })
    }
    fn both_costs(&self, p: u8, a: usize, b: usize) -> Cost {
        let h = &self.pl[p as usize].hand;
        let (mut x, y) = (self.spell_cost(p, h[a], From::Hand(a), 0), self.spell_cost(p, h[b], From::Hand(b), 0));
        for k in 0..5 { x.c[k] += y.c[k] }
        x.g += y.g;
        x
    }
    /// Can p pay this and still sacrifice n of these? What is sacrificed for mana can't be sacrificed again.
    fn can_pay_beside(&self, p: u8, cost: &Cost, spell: Option<&View>, skip: u32, f: &Option<Filter>, id: u32, n: usize) -> bool {
        let Some((used, ..)) = self.plan(p, cost, spell, skip) else { return false };
        let Some(f) = f else { return true };
        let spent = |i: usize| used.contains(&i) && self.def(self.bf[i].card).r.mana.iter().any(|a| a.sac);
        (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && !spent(i) && self.fits(f, &self.view(i), p, id)).count() >= n.max(1)
    }
    fn has_sacrifice(&self, p: u8, f: &Option<Filter>, id: u32, n: usize) -> bool {
        f.as_ref().map_or(true, |f| (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && self.fits(f, &self.view(i), p, id)).count() >= n.max(1))
    }
    pub fn act(&mut self, p: u8, a: Action) {
        match a {
            Action::Aim(f, id) => {
                self.aim = id;
                self.act(p, Action::Cast(f, 1));
                self.aim = 0;
                return;
            }
            Action::Double(a, b) => {
                let (x, y) = (self.from_card(p, a).unwrap(), self.from_card(p, b).unwrap());
                let cost = self.spell_cost(p, x, a, 0);
                let v = self.card_view(x, p);
                let copies = self.spell_copies(p);
                self.pay(p, &cost, Some(&v), 0);
                self.take(p, a);
                say!(self, "  cast {}", self.def(x).name);
                let fate = self.countered(p, x, 0, 0);
                self.pl[p as usize].spells += 1;
                self.emit(Ev::Cast, v, p);
                self.settle();
                let q = &mut self.pl[p as usize];
                if matches!(a, From::Gy(_)) || fate == Some(true) { q.gone.push(x) } else { q.gy.push(x) }
                if fate.is_none() {
                    self.pl[p as usize].copies += 1 + copies;
                    for _ in 0..copies { self.emit(Ev::Copy, v, p) }
                    self.settle();
                }
                if self.over { return }
                // the second card may have moved up a place
                let b = match b {
                    From::Hand(_) => self.pl[p as usize].hand.iter().position(|&c| c == y).map(From::Hand),
                    From::Gy(_) => self.pl[p as usize].gy.iter().position(|&c| c == y).map(From::Gy),
                    b => Some(b),
                };
                if let Some(b) = b { if self.legal(p, Action::Cast(b, 1)) { self.act(p, Action::Cast(b, 1)) } }
                return;
            }
            Action::Combo(k) => self.do_combo(p, k),
            Action::AbilityAt(id, k, t) => {
                self.aim = t;
                self.act(p, Action::Ability(id, k));
                self.aim = 0;
                return;
            }
            Action::Ninja(h, id) => {
                let i = self.idx(id).unwrap();
                let (q, pw, card) = (self.bf[i].attacking, self.bf[i].at_pw, self.pl[p as usize].hand[h]);
                let d = self.def(card);
                self.pay(p, d.r.ninjutsu.as_ref().unwrap(), None, self.unspent(id));
                // paying may have sacrificed something
                let i = self.idx(id).unwrap();
                say!(self, "  {} in place of {}", d.name, self.def(self.bf[i].card).name);
                self.leave(i, How::Bounce);
                self.pl[p as usize].hand.remove(h);
                self.unblocked.retain(|&x| x != id);
                if d.r.sneak {
                    let fate = self.countered(p, card, 0, 0);
                    self.pl[p as usize].spells += 1;
                    self.emit(Ev::Cast, self.card_view(card, p), p);
                    if let Some(exile) = fate {
                        let q = &mut self.pl[p as usize];
                        if exile { q.gone.push(card) } else { q.gy.push(card) }
                        self.settle();
                        return;
                    }
                }
                let new = self.enter(card, p, p, 0, true, false, q);
                if let Some(i) = self.idx(new) { self.bf[i].at_pw = pw }
                self.ninjas.push((id, new));
                self.unblocked.push(new);
            }
            Action::Bestow(f, id, x) => {
                let card = self.from_card(p, f).unwrap();
                let v = self.card_view(card, p);
                let k = self.bestow_cost(card, x).unwrap();
                self.pay(p, &k, Some(&v), self.unspent(id));
                self.take(p, f);
                say!(self, "  cast {} (X={x}) as an Aura on {}", self.def(card).name, self.def(self.bf[self.idx(id).unwrap()].card).name);
                let fate = self.countered(p, card, x, 0);
                self.pl[p as usize].spells += 1;
                self.emit(Ev::Cast, v, p);
                self.settle();
                match fate {
                    Some(true) => self.pl[p as usize].gone.push(card),
                    Some(false) => self.pl[p as usize].gy.push(card),
                    None => {
                        let new = self.enter(card, p, p, x, false, false, None);
                        // without its creature it stays a creature itself
                        if let (Some(_), Some(k)) = (self.idx(id), self.idx(new)) { self.bf[k].attached = id }
                        self.refresh();
                    }
                }
            }
            Action::Repeat(id, k, n) => {
                let v = self.view(self.idx(id).unwrap());
                let ab = &self.def(v.card).r.act[k as usize];
                if let Some(f) = &ab.sac_other {
                    // all of them in response to each other: the later ones don't need the source any more
                    say!(self, "  activate {} {n} times", self.def(v.card).name);
                    for _ in 0..n { self.pay(p, &ab.cost, None, id); }
                    for _ in 0..n {
                        let s = self.sacrifice_for(p, f, id, v.card);
                        let j = self.idx(s).unwrap();
                        say!(self, "    sacrifices {}", self.def(self.bf[j].card).name);
                        self.leave(j, How::Destroy);
                    }
                    for _ in 0..n {
                        if self.over { return }
                        let mut c = self.ctx(p, v);
                        self.run(&ab.fx, &mut c);
                        self.settle();
                    }
                    return;
                }
                for _ in 0..n {
                    if self.over || !self.legal(p, Action::Ability(id, k)) { return }
                    self.act(p, Action::Ability(id, k));
                }
                return;
            }
            Action::GyAbility(k, a) => {
                let card = self.pl[p as usize].gy[k];
                let ab = &self.def(card).r.act[a as usize];
                self.pay(p, &ab.cost, None, 0);
                say!(self, "  activate {} in the graveyard", self.def(card).name);
                let mut c = self.ctx(p, self.card_view(card, p));
                self.run(&ab.fx, &mut c);
            }
            Action::SelfCounter(a, b) => {
                let cost = self.both_costs(p, a, b);
                self.pay(p, &cost, None, 0);
                let (x, y) = (self.pl[p as usize].hand[a], self.pl[p as usize].hand[b]);
                let h = &mut self.pl[p as usize].hand;
                h.remove(a.max(b));
                h.remove(a.min(b));
                say!(self, "  cast {} and exile it with {}", self.def(x).name, self.def(y).name);
                self.pl[p as usize].gone.push(x);
                self.pl[p as usize].gy.push(y);
                self.pl[p as usize].spells += 2;
                for k in [x, y] { self.emit(Ev::Cast, self.card_view(k, p), p) }
            }
            Action::Pass => {}
            Action::Land(f) => {
                self.pl[p as usize].land_drops -= 1;
                let card = self.take(p, f);
                say!(self, "  land: {}", self.def(card).name);
                self.enter(card, p, p, 0, false, false, None);
            }
            Action::Cast(f, x) => {
                let card = self.from_card(p, f).unwrap();
                let d = self.def(card);
                let v = self.card_view(card, p);
                let cost = self.cast_cost(p, card, f, if d.cost.x > 0 { x } else { 0 }, a);
                let bought = d.r.buyback.is_some() && x == BUYBACK;
                let delved = if d.r.delve { d.cost.g as i32 - cost.g as i32 } else { 0 };
                if d.r.harmonize && matches!(f, From::Gy(_)) { if let Some(i) = self.helper(p) { self.bf[i].tapped = true } }
                // what it is aimed at isn't sacrificed for its mana
                let mut haste = self.pay(p, &cost, Some(&v), self.unspent(self.aim));
                let alt = self.alt(card, x);
                if alt.is_none() && !matches!(f, From::Exile(i) if self.pl[p as usize].exile[i].free) { self.pl[p as usize].life -= 2 * d.cost.ph as i32 }
                if let (Some(l), Action::Cast(_, LIFE)) = (&d.r.life_cost, a) { self.pl[p as usize].life -= l.n }
                for _ in 0..delved {
                    let k = self.pick_delve(p);
                    let e = self.pl[p as usize].gy.remove(k);
                    self.pl[p as usize].gone.push(e);
                }
                let (mut aim, mut gone) = (std::mem::take(&mut self.aim), None);
                haste |= f == From::Top;
                self.take(p, f);
                if let Some(a) = alt {
                    if let Some(t) = &a.tap {
                        let all: Vec<usize> = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && !self.bf[i].tapped && self.fits(t, &self.view(i), p, 0)).collect();
                        // one that can't attack anyway, or the least
                        let best = all.iter().copied().min_by(|&a, &b| (self.can_attack(&self.bf[a]), self.creature_value(a)).partial_cmp(&(self.can_attack(&self.bf[b]), self.creature_value(b))).unwrap());
                        if let Some(i) = self.choose_perm(p, "What do you tap?", card, all, best) { self.bf[i].tapped = true }
                    }
                    for _ in 0..a.exile_gy {
                        let k = self.pick_delve(p);
                        let e = self.pl[p as usize].gy.remove(k);
                        self.pl[p as usize].gone.push(e);
                    }
                    let mut left = a.evidence;
                    while left > 0 {
                        // as few cards as possible
                        let gy = &self.pl[p as usize].gy;
                        let k = (0..gy.len()).max_by_key(|&k| self.def(gy[k]).mv).unwrap();
                        let e = self.pl[p as usize].gy.remove(k);
                        left -= self.def(e).mv;
                        self.pl[p as usize].gone.push(e);
                    }
                    if a.plot {
                        say!(self, "  plots {}", d.name);
                        self.pl[p as usize].exile.push(Playable { card, until: u32::MAX, burn: 0, after: self.turn + 1, free: true });
                        self.settle();
                        return;
                    }
                }
                say!(self, "  cast {}{} for {}{}", d.name, if d.cost.x > 0 { format!(" (X={x})") } else { String::new() }, cost.mv(),
                     match f { From::Hand(_) => "", From::Cmd => " from the command zone", From::Exile(_) => " from exile", From::Gy(_) => " from the graveyard", From::Top => " from the top of the library" });
                if let Some(a) = alt { if !a.name.is_empty() { say!(self, "    {}", a.name) } }
                for _ in 0..d.r.discard_cost { gone = self.discard_worst(p).map(|c| self.card_view(c, p)); }
                if let Some(s) = alt.and_then(|a| a.sac.as_ref()) {
                    for _ in 0..alt.unwrap().sac_n.max(1) {
                        let id = self.sacrifice_for(p, s, 0, card);
                        let i = self.idx(id).unwrap();
                        say!(self, "    sacrifices {}", self.def(self.bf[i].card).name);
                        self.leave(i, How::Destroy);
                    }
                }
                if let Some(s) = &d.r.sac_cost {
                    for _ in 0..d.r.sac_n.max(1) {
                        let id = if aim != 0 { std::mem::take(&mut aim) } else { self.sacrifice_for(p, s, 0, card) };
                        let i = self.idx(id).unwrap();
                        gone = Some(self.view(i));
                        say!(self, "    sacrifices {}", self.def(self.bf[i].card).name);
                        self.leave(i, How::Destroy);
                    }
                }
                let copies = if d.types & (INSTANT | SORCERY) != 0 { self.spell_copies(p) } else { 0 };
                // before anyone responds
                let storm = if d.r.storm { self.pl.iter().map(|q| q.spells).sum() } else { 0 };
                self.surcharge = d.r.counter_tax;
                let fate = self.countered(p, card, x, aim);
                self.surcharge = 0;
                self.pl[p as usize].spells += 1;
                // the copies come even if the spell itself is countered
                if storm > 0 { say!(self, "    storm: {storm} copies") }
                for _ in 0..storm {
                    if self.over { return }
                    let mut c = self.ctx(p, v);
                    (c.x, c.tgt) = (x, aim);
                    self.run(&d.r.spell, &mut c);
                    self.settle();
                }
                self.fizzled = fate.is_some();
                if let Some(exile) = fate {
                    if f == From::Cmd { self.pl[p as usize].cmd_zone = true }
                    else if exile || (matches!(f, From::Gy(_)) && alt.map_or(true, |a| a.exiled)) { self.pl[p as usize].gone.push(card) } else { self.pl[p as usize].gy.push(card) }
                    self.emit(Ev::Cast, v, p);
                } else {
                    self.emit(Ev::Cast, v, p);
                    self.settle();
                    if self.over || !self.pl[p as usize].alive { return }
                    for _ in 0..copies {
                        if self.over { return }
                        say!(self, "    a copy of {}", d.name);
                        self.emit(Ev::Copy, v, p);
                        let mut c = self.ctx(p, v);
                        (c.x, c.tgt) = (x, aim);
                        if let Some(g) = gone { c.it = g }
                        self.run(alt.and_then(|a| a.spell.as_ref()).unwrap_or(&d.r.spell), &mut c);
                        self.settle();
                    }
                    if self.over { return }
                    self.resolve_aimed(p, card, x, haste, aim, gone);
                    if bought {
                        let q = &mut self.pl[p as usize];
                        if let Some(k) = q.gy.iter().rposition(|&c| c == card) { q.gy.remove(k); q.hand.push(card) }
                    }
                    // flashback: exiled instead of back to the graveyard
                    if matches!(f, From::Gy(_)) && alt.map_or(true, |a| a.exiled) {
                        let q = &mut self.pl[p as usize];
                        if let Some(k) = q.gy.iter().rposition(|&c| c == card) { q.gy.remove(k); q.gone.push(card) }
                    }
                    self.fizzled = false;
                }
            }
            Action::Ability(id, k) => {
                let i = self.idx(id).unwrap();
                let v = self.view(i);
                let ab = &self.def(v.card).r.act[k as usize];
                self.pay(p, &ab.cost, None, if ab.tap || ab.sac || ab.exile { id } else { 0 });
                say!(self, "  activate {}", self.def(v.card).name);
                if let Some(f) = &ab.bounce {
                    let all: Vec<usize> = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && self.fits(f, &self.view(i), p, id)).collect();
                    let best = all.iter().copied().max_by_key(|&i| self.bf[i].tapped);
                    let i = self.choose_perm(p, "What goes back to your hand?", v.card, all, best).unwrap();
                    // an untapped land gives its mana first
                    if !self.bf[i].tapped {
                        if let Some(k) = self.def(self.bf[i].card).r.mana.first().and_then(|a| COLORS.iter().position(|c| a.c.contains(*c))) { self.pl[p as usize].pool[k] += 1 }
                    }
                    self.leave(i, How::Bounce);
                }
                let i = self.idx(id).unwrap();
                self.bf[i].loy_used |= ab.once;
                self.bf[i].tapped |= ab.tap;
                self.bf[i].charge -= ab.charge;
                self.pl[p as usize].life -= ab.life;
                if let Some(n) = ab.loyalty {
                    self.bf[i].charge += n;
                    self.bf[i].loy_used = true;
                }
                if let Some(f) = &ab.discard_f {
                    let h = &self.pl[p as usize].hand;
                    let k = (0..h.len()).filter(|&k| self.fits(f, &self.card_view(h[k], p), p, 0)).min_by(|&a, &b| self.want(p, h[a]).total_cmp(&self.want(p, h[b])));
                    let k = self.from_hand(p, f, v.card, k).unwrap();
                    let card = self.pl[p as usize].hand.remove(k);
                    say!(self, "    discards {}", self.def(card).name);
                    self.discarded(p, card);
                }
                let mut gone = None;
                if let Some(f) = &ab.sac_other {
                    let s = self.sacrifice_for(p, f, id, v.card);
                    let k = self.idx(s).unwrap();
                    gone = Some(self.view(k));
                    say!(self, "    sacrifices {}", self.def(self.bf[k].card).name);
                    self.leave(k, How::Destroy);
                }
                if ab.sac { let i = self.idx(id).unwrap(); self.leave(i, How::Destroy) }
                if ab.exile { let i = self.idx(id).unwrap(); self.leave(i, How::Exile) }
                let mut c = self.ctx(p, v);
                c.tgt = std::mem::take(&mut self.aim);
                if let Some(g) = gone { c.it = g }
                self.run(&ab.fx, &mut c);
                // with unbounded mana a pump is paid for again and again
                if self.pl[p as usize].infinite && !ab.tap && !ab.sac && matches!(ab.fx[..], [Fx::Pump { to: Sel::Each(_), .. }]) {
                    for _ in 0..100 { self.run(&ab.fx, &mut c) }
                }
            }
            Action::Equip(e, t) => {
                let i = self.idx(e).unwrap();
                let q = self.def(self.bf[i].card).r.equip.as_ref().unwrap();
                self.pay(p, &q.cost, None, self.unspent(t));
                self.pl[p as usize].energy -= q.energy;
                let (i, j) = (self.idx(e).unwrap(), self.idx(t).unwrap());
                say!(self, "  equip {} to {}", self.def(self.bf[i].card).name, self.def(self.bf[j].card).name);
                self.bf[i].attached = t;
            }
            Action::Cycle(h) => {
                let card = self.pl[p as usize].hand.remove(h);
                self.pay(p, self.def(card).r.cycle.as_ref().unwrap(), None, 0);
                say!(self, "  cycle {}", self.def(card).name);
                self.pl[p as usize].gy.push(card);
                self.emit(Ev::Discard, self.card_view(card, p), p);
                match &self.def(card).r.landcycle {
                    Some(f) => {
                        let mut c = self.ctx(p, self.card_view(card, p));
                        self.fetch(f, false, true, false, &mut c);
                    }
                    None => self.draw(p, 1),
                }
            }
        }
        self.settle();
    }
    /// A free spell (discover, hideaway): still a cast, so cast triggers happen.
    fn resolve_spell(&mut self, p: u8, card: CardId, x: i32, haste: bool) {
        say!(self, "    casts {} free", self.def(card).name);
        let v = self.card_view(card, p);
        self.emit(Ev::Cast, v, p);
        self.resolve_spell_inner(p, card, x, haste);
    }
    fn resolve_spell_inner(&mut self, p: u8, card: CardId, x: i32, haste: bool) {
        self.resolve_aimed(p, card, x, haste, 0, None)
    }
    /// `aim`: the chosen target (0: the pilot picks now); `gone`: what was sacrificed for it.
    pub fn resolve_aimed(&mut self, p: u8, card: CardId, x: i32, haste: bool, aim: u32, gone: Option<View>) {
        let d = self.def(card);
        let alt = self.alt(card, x);
        let x = match alt { Some(a) => 1 + a.kicked as i32, None => x };
        if let Some(fx) = alt.and_then(|a| a.spell.as_ref()) {
            let mut c = self.ctx(p, self.card_view(card, p));
            c.tgt = aim;
            if let Some(g) = gone { c.it = g }
            self.run(fx, &mut c);
            if alt.unwrap().shuffle {
                self.pl[p as usize].library.push(card);
                self.shuffle_library(p);
            } else { self.pl[p as usize].gy.push(card) }
            return;
        }
        if let Some(a) = &d.r.aura {
            // the target may be gone by now: the Aura then goes to the graveyard
            let t = if aim != 0 { self.idx(aim).filter(|&i| self.targetable(i, p)) } else { self.pick_enchant(p, &a.on) };
            let Some(i) = t else { self.pl[p as usize].gy.push(card); return };
            let t = self.bf[i].id;
            let id = self.enter(card, p, p, x, false, haste, None);
            let k = self.idx(id).unwrap();
            self.bf[k].attached = t;
            if a.protect {
                let c = self.pick_colour(p);
                let of: Vec<_> = ["White", "Blue", "Black", "Red", "Green"].iter().map(|s| crate::human::Pick::Text(s.to_string())).collect();
                self.bf[k].chosen = 1 << self.choose(p, "Protection from", Some(card), &of, c.trailing_zeros() as usize);
            }
            say!(self, "    on {}", self.def(self.bf[i].card).name);
            self.target_event(i, p);
            self.refresh();
        } else if d.types & PERMANENT != 0 {
            self.enter(card, p, p, x, false, haste, None);
        } else {
            let mut c = self.ctx(p, self.card_view(card, p));
            (c.x, c.tgt) = (x, aim);
            if let Some(g) = gone { c.it = g }
            self.run(&d.r.spell, &mut c);
            if d.r.to_bottom { self.pl[p as usize].library.insert(0, card) } else { self.pl[p as usize].gy.push(card) }
        }
    }
    /// How often the instant or sorcery being cast now is copied; uses up the lingering effects.
    pub fn spell_copies(&mut self, p: u8) -> i32 {
        std::mem::take(&mut self.pl[p as usize].copies) + self.active_copiers(p)
    }
    pub fn active_copiers(&self, p: u8) -> i32 {
        self.bf.iter().filter(|m| m.ctrl == p && self.def(m.card).r.copies_at > 0 && m.charge >= self.def(m.card).r.copies_at).count() as i32
    }
    /// The share of the opponents' spells that p's counterspell can counter (1 for a card that isn't in the deck).
    pub fn reach(&self, p: u8, c: CardId) -> f32 {
        self.pl[p as usize].reach.iter().find(|x| x.0 == c).map_or(1.0, |x| x.1)
    }
    /// What makes this card a counterspell, and whether it is a creature with flash.
    pub fn counterspell(&self, c: CardId) -> Option<(&'static Fx, bool)> {
        let d = self.def(c);
        let of = |v: &'static [Fx]| v.iter().find(|f| matches!(f, Fx::Counter { .. }));
        of(&d.r.spell).map(|f| (f, false)).or_else(|| if d.kw & FLASH == 0 { None } else { d.r.trig.iter().filter(|t| t.on == Ev::EnterSelf).find_map(|t| of(&t.fx)).map(|f| (f, true)) })
    }
    /// Each opponent in turn may counter the spell. Some(exile?) if one does.
    pub fn countered(&mut self, p: u8, card: CardId, x: i32, aim: u32) -> Option<bool> {
        if self.def(card).kw & UNCOUNTERABLE != 0 { return None }
        let v = self.card_view(card, p);
        for q in self.opps(p) {
            if self.pl[q as usize].emblem && self.pl[p as usize].spells == 0 {
                say!(self, "    the emblem of {} counters it", self.name(q));
                return Some(false);
            }
            // a trial copy doesn't know the other hands
            if self.depth > 0 { continue }
            let (mut wants, mut asked) = (None, vec![]);
            // one with a limit on the mana value first, then the narrowest, then the cheapest
            let mut order: Vec<usize> = (0..self.pl[q as usize].hand.len()).filter(|&h| self.counterspell(self.pl[q as usize].hand[h]).is_some()).collect();
            order.sort_by(|&a, &b| { let v = |h: usize| { let c = self.pl[q as usize].hand[h]; (!matches!(self.counterspell(c), Some((Fx::Counter { max: Some(_), .. }, _))), self.reach(q, c), self.def(c).mv) }; v(a).partial_cmp(&v(b)).unwrap() });
            for h in order {
                let k = self.pl[q as usize].hand[h];
                // a creature that counters as it enters counts itself
                let Some((tax, exile)) = self.counterspell(k).and_then(|(fx, body)| match fx {
                    Fx::Counter { f, tax, exile, max } if self.fits(f, &v, q, 0)
                        && max.as_ref().map_or(true, |n| v.mv + self.def(card).cost.x as i32 * x.max(0) <= self.num(n, &self.ctx(q, self.card_view(k, q))) + body as i32) => Some((*tax, *exile)), _ => None }) else { continue };
                let n = if tax { self.mana_available(p) + 1 } else { 0 };
                if !self.legal(q, Action::Cast(From::Hand(h), n)) { continue }
                if !*wants.get_or_insert_with(|| self.wants_counter(q, p, card, x, aim)) && !self.is_human(q) { break }
                if self.is_human(q) {
                    if self.over || asked.contains(&k) { continue }
                    asked.push(k);
                    let of = [crate::human::Pick::Text("Let it resolve".into()), crate::human::Pick::Text(format!("Cast {}", self.def(k).name))];
                    if self.choose(q, format!("Your opponent casts {}", self.def(card).name), Some(card), &of, (wants == Some(true)) as usize) == 0 || self.over { continue }
                }
                say!(self, "  {} responds:", self.name(q));
                let outer = self.contested;
                self.contested = outer.or(Some((p, card, x, aim)));
                self.act(q, Action::Cast(From::Hand(h), n));
                self.contested = outer;
                // the counterspell may itself have been countered
                if self.fizzled { break }
                if let Some(more) = &self.def(k).r.awaken {
                    if self.can_pay(q, more, None, 0) {
                        self.pay(q, more, None, 0);
                        let mut c = self.ctx(q, self.card_view(k, q));
                        self.run(&[Fx::Awaken], &mut c);
                    }
                }
                return Some(exile);
            }
        }
        None
    }

    // ---- turns
    pub fn begin_turn(&mut self) {
        self.turn += 1;
        self.phase = Phase::Main1;
        self.died = 0;
        self.fog = false;
        self.regrown.clear();
        let p = self.active;
        self.lw = self.pl[p as usize].lw;
        for q in &mut self.pl {
            q.dmg_turn = 0;
            q.spells = 0;
            q.drawn = 0;
            q.attackers = 0;
            q.drain = 0;
            q.copies = 0;
            q.infinite = false;
            q.looped = false;
            q.entered = 0;
        }
        self.pl[p as usize].land_drops = 1;
        self.land = None;
        for m in &mut self.bf {
            if m.ctrl == p {
                m.tapped = m.tapped && m.frozen;
                m.frozen = false;
                m.sick = false;
                m.guard = false;
            } else { m.goad = false }
            m.attacked = false;
            m.loy_used = false;
        }
        let v = self.player_view(p);
        if self.log.is_some() {
            let lives: Vec<String> = self.pl.iter().map(|q| if q.alive { q.life.to_string() } else { "-".into() }).collect();
            let s = format!("== turn {} (round {}) {} | life {}", self.turn, (self.turn - 1) / self.pl.len() as u32 + 1, self.name(p), lives.join("/"));
            self.log.as_mut().unwrap().push(s);
        }
        self.emit(Ev::Upkeep, v, p);
        self.settle();
        if self.initiative == Some(p) && !self.over { self.venture(p); self.settle() }
        if self.over || !self.pl[p as usize].alive { return }
        // on the play in a two-player game: no draw
        if self.pl.len() > 2 || self.turn > 1 { self.draw(p, 1) }
        if self.log.is_some() {
            let hand: Vec<&str> = self.pl[p as usize].hand.iter().map(|&c| self.def(c).name.as_str()).collect();
            let s = format!("  hand: {}", hand.join(", "));
            self.log.as_mut().unwrap().push(s);
        }
        self.settle();
        // Sagas after the draw step
        let sagas: Vec<u32> = self.bf.iter().filter(|m| m.ctrl == p && !self.def(m.card).r.chapters.is_empty()).map(|m| m.id).collect();
        for id in sagas {
            if let Some(i) = self.idx(id) {
                self.bf[i].charge += 1;
                self.chapter(id);
                self.settle();
            }
        }
        self.frame();
    }
    pub fn end_turn(&mut self) {
        let p = self.active;
        if self.pl[p as usize].alive && !self.over {
            let burn: i32 = self.pl[p as usize].exile.iter().map(|e| e.burn).sum();
            if burn > 0 {
                let v = self.player_view(p);
                say!(self, "  {burn} damage to each opponent for unplayed exiled cards");
                for q in self.opps(p) { self.dmg_player(q, burn, &v, false) }
                for e in &mut self.pl[p as usize].exile { e.burn = 0 }
            }
            if self.monarch == Some(p) { self.draw(p, 1) }
            for i in (0..self.bf.len()).rev() {
                if self.def(self.bf[i].card).r.fleeting { self.leave(i, How::Destroy) }
            }
            self.settle();
            self.emit(Ev::EndStep, self.player_view(p), p);
            self.settle();
            self.end_step_instants();
            if self.over || !self.pl[p as usize].alive { return self.next_player() }
            while self.pl[p as usize].hand.len() > 7 { self.discard_worst(p); }
        }
        // Leyline Tyrant: red mana stays, so everything left is tapped for it
        for i in 0..self.pl.len() {
            let keep = self.bf.iter().any(|m| m.ctrl == i as u8 && self.def(m.card).r.keep_red);
            let red = if keep { self.pl[i].pool[3] } else { 0 };
            self.pl[i].pool = [0, 0, 0, red, 0, 0];
            if keep && i as u8 == p {
                let s: Vec<(usize, i32)> = self.sources(p, None, 0).iter().filter(|s| s.mask & 8 != 0 && !s.sac).map(|s| (s.i, s.n)).collect();
                for (k, n) in s {
                    self.bf[k].tapped = true;
                    self.pl[i].pool[3] += n;
                }
            }
            let turn = self.turn;
            // what was not played in time stays in exile
            let (keep, late): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pl[i].exile).into_iter().partition(|e| e.until > turn);
            self.pl[i].exile = keep;
            self.pl[i].gone.extend(late.iter().map(|e| e.card));
        }
        for m in &mut self.bf {
            m.dmg = 0;
            m.deathtouched = false;
            (m.tp, m.tt, m.tkw, m.tbase, m.tsub) = (0, 0, 0, None, 0);
            m.shield = 0;
            if let Some(o) = m.orig.take() { m.card = o }
            if let Some(o) = m.stolen.take() {
                m.ctrl = o;
                m.sick = true;
            }
        }
        self.settle();
        self.next_player();
    }
    fn next_player(&mut self) {
        let n = self.pl.len() as u8;
        if !self.over {
            loop {
                self.active = (self.active + 1) % n;
                if self.pl[self.active as usize].alive { break }
            }
        }
    }
    /// From wherever this turn is to its end.
    /// Mana is lost when a phase ends (not with a loop running, which could be repeated).
    pub fn empty_pools(&mut self) {
        for i in 0..self.pl.len() {
            let q = &self.pl[i];
            if q.infinite || q.pool == [0; 6] { continue }
            let keep = self.bf.iter().any(|m| m.ctrl == i as u8 && self.def(m.card).r.keep_red);
            self.pl[i].pool = [0, 0, 0, if keep { self.pl[i].pool[3] } else { 0 }, 0, 0];
        }
    }
    pub fn finish_turn(&mut self) {
        let p = self.active;
        let ok = |g: &Game| !g.over && g.pl[p as usize].alive;
        if self.phase == Phase::Main1 && ok(self) {
            self.main_phase();
            self.empty_pools();
            self.phase = Phase::Combat;
        }
        if self.phase == Phase::Combat && ok(self) {
            self.combats(None);
            self.empty_pools();
            self.phase = Phase::Main2;
        }
        if ok(self) && !self.passed { self.main_phase() }
        self.passed = false;
        self.end_turn();
    }
    pub fn play(&mut self) {
        while !self.over && self.turn < self.set.max_turns {
            self.begin_turn();
            self.finish_turn();
        }
    }

    // ---- combat
    /// One combat after another while effects add them; `first`: attacks already chosen (Monte Carlo).
    pub fn combats(&mut self, first: Option<Vec<(u32, u8)>>) {
        let mut next = first;
        let mut n = 0;
        loop {
            let att = match next.take() { Some(a) => a, None => if self.is_human(self.active) { self.human_attacks() } else { self.choose_attacks() } };
            if !att.is_empty() { self.combat(&att) }
            if self.extra_combat == 0 || self.over || !self.pl[self.active as usize].alive || n > 20 { break }
            self.extra_combat -= 1;
            n += 1;
        }
        self.extra_combat = 0;
    }
    pub fn can_attack(&self, m: &Perm) -> bool {
        self.ty(m) & CREATURE != 0 && m.ctrl == self.active && !m.tapped && (!m.sick || m.kw & HASTE != 0)
            && m.kw & CANT_ATTACK == 0 && (m.kw & DEFENDER == 0 || m.kw & CAN_ATTACK != 0)
    }
    pub fn combat(&mut self, att: &[(u32, u8)]) {
        let p = self.active;
        // PW + q: that player's planeswalker with the most loyalty
        let att: Vec<(u32, u8)> = att.iter().map(|&(id, q)| {
            if q >= PW {
                let w = self.bf.iter().filter(|m| m.ctrl == q - PW && self.ty(m) & PLANESWALKER != 0).max_by_key(|m| m.charge).map_or(0, |m| m.id);
                if let Some(i) = self.idx(id) { self.bf[i].at_pw = w }
            }
            (id, q % PW)
        }).collect();
        let att = &att[..];
        self.pl[p as usize].attackers += att.len() as i32;
        for &(id, q) in att {
            let Some(i) = self.idx(id) else { continue };
            self.bf[i].attacking = Some(q);
            if self.bf[i].kw & VIGILANCE == 0 { self.bf[i].tapped = true }
            say!(self, "  attack {}{} with {} {}/{}", self.name(q), if self.bf[i].at_pw != 0 { "'s planeswalker" } else { "" }, self.def(self.bf[i].card).name, self.bf[i].p, self.bf[i].t);
        }
        for &(id, q) in att {
            let Some(i) = self.idx(id) else { continue };
            let v = self.view(i);
            if v.kw & DETHRONE != 0 && self.most_life(q) { self.bf[i].counters += 1 }
            self.emit(Ev::AttackSelf, v, q);
            self.emit(Ev::Attack, v, q);
            self.emit(Ev::AttackEquipped, v, q);
            self.bf[i].attacked = true;
            if v.kw & MYRIAD != 0 {
                for o in self.opps(p) {
                    if o == q { continue }
                    self.enter_as(v.card, p, p, 0, true, false, Some(o), true);
                }
            }
        }
        self.settle();
        if self.bf.iter().any(|m| m.attacking.is_some()) { self.frame() }
        if !self.over && self.pl[p as usize].alive {
            let mut blocks: Vec<(u32, u8, Vec<u32>)> =
                self.bf.iter().filter_map(|m| m.attacking.filter(|&q| self.pl[q as usize].alive).map(|q| (m.id, q, vec![]))).collect();
            for q in self.opps(p) { if self.is_human(q) { self.human_blocks(q, &mut blocks) } else { self.choose_blocks(q, &mut blocks) } }
            if self.over { return }
            for (a, _, b) in &blocks {
                for &k in b {
                    say!(self, "  {} blocks {}", self.def(self.bf[self.idx(k).unwrap()].card).name, self.def(self.bf[self.idx(*a).unwrap()].card).name);
                }
            }
            for (a, _, b) in &blocks {
                if b.iter().any(|&k| self.idx(k).map_or(false, |k| self.def(self.bf[k].card).r.freezes)) { if let Some(i) = self.idx(*a) { self.bf[i].frozen = true } }
            }
            self.frame();
            self.frame_blocks(&blocks);
            self.unblocked = blocks.iter().filter(|b| b.2.is_empty()).map(|b| b.0).collect();
            self.combat_tricks(p, &blocks);
            for q in self.opps(p) { if blocks.iter().any(|b| b.1 == q) { self.combat_tricks(q, &blocks) } }
            if self.over { return }
            self.combat_damage(&blocks);
        }
        self.unblocked.clear();
        self.ninjas.clear();
        self.bf.retain(|m| !m.myriad);
        for m in &mut self.bf { m.attacking = None; m.at_pw = 0 }
        self.settle();
        self.frame();
    }
    pub fn combat_damage(&mut self, blocks: &[(u32, u8, Vec<u32>)]) {
        if self.fog { return }
        // a ninja has taken the place of an attacker
        let moved: Vec<(u32, u8, Vec<u32>)>;
        let blocks = if self.ninjas.is_empty() { blocks } else {
            moved = blocks.iter().map(|(a, q, b)| (self.ninjas.iter().fold(*a, |a, n| if a == n.0 { n.1 } else { a }), *q, b.clone())).collect();
            &moved[..]
        };
        let was_first = |k: Keys| k & (FIRST | DOUBLE) != 0;
        let any_first = blocks.iter().any(|(a, _, b)| b.iter().chain([a]).any(|&id| self.idx(id).map_or(false, |i| was_first(self.bf[i].kw))));
        let mut struck: Vec<u32> = vec![];
        for step in if any_first { 0..2 } else { 1..2 } {
            let deals = |m: &Perm, struck: &[u32]| if step == 0 { was_first(m.kw) } else { !struck.contains(&m.id) || m.kw & DOUBLE != 0 };
            let mut now = vec![];
            let mut hits: Vec<(View, u8)> = vec![];
            // everything is read before any damage is dealt
            let mut to_perm: Vec<(u32, i32, View)> = vec![];
            let mut to_player: Vec<(u8, i32, View)> = vec![];
            for (a, q, b) in blocks {
                let Some(i) = self.idx(*a) else {
                    continue;
                };
                // regenerated: out of combat
                if self.bf[i].attacking.is_none() && self.bf[i].tapped { continue }
                let v = self.view(i);
                let alive: Vec<usize> = b.iter().filter_map(|&k| self.idx(k)).collect();
                if deals(&self.bf[i], &struck) {
                    now.push(v.id);
                    let mut left = v.p.max(0);
                    for (k, &j) in alive.iter().enumerate() {
                        let need = if v.kw & DEATHTOUCH != 0 { 1 } else { (self.bf[j].t - self.bf[j].dmg).max(0) };
                        let last = k + 1 == alive.len() && v.kw & TRAMPLE == 0;
                        let n = if last { left } else { left.min(need) };
                        to_perm.push((self.bf[j].id, n, v));
                        left -= n;
                    }
                    if b.is_empty() || v.kw & TRAMPLE != 0 {
                        let w = self.bf[i].at_pw;
                        if left > 0 && w != 0 {
                            to_perm.push((w, left, v));
                        } else if left > 0 {
                            to_player.push((*q, left, v));
                            hits.push((v, *q));
                        }
                    }
                }
                for &j in &alive {
                    if deals(&self.bf[j], &struck) {
                        now.push(self.bf[j].id);
                        to_perm.push((v.id, self.bf[j].p, self.view(j)));
                    }
                }
            }
            struck.extend(now);
            for (id, n, v) in to_perm {
                let Some(i) = self.idx(id) else { continue };
                self.dmg_perm(i, n, &v);
                // Vraska's +1
                if self.bf[i].guard { if let Some(k) = self.idx(v.id) { if self.bf[k].kw & INDESTRUCTIBLE == 0 { self.bf[k].deathtouched = true } } }
            }
            for (q, n, v) in &to_player {
                self.dmg_player(*q, *n, v, true);
                say!(self, "    {} deals {n} to {} (life {})", self.def(v.card).name, self.name(*q), self.pl[*q as usize].life);
            }
            for (v, q) in &hits { self.emit(Ev::HitSelf, *v, *q) }
            for q in 0..self.pl.len() as u8 { self.emit_batch(&hits, q) }
            self.settle();
            if self.over { return }
        }
    }
    /// "Whenever one or more ... deal combat damage to a player": once per damaged player.
    fn emit_batch(&mut self, hits: &[(View, u8)], q: u8) {
        for i in 0..self.bf.len() {
            let (id, ctrl) = (self.bf[i].id, self.bf[i].ctrl);
            let d = self.def(self.bf[i].card);
            if d.trig_mask & 1 << Ev::HitAny as u32 == 0 { continue }
            for (k, t) in d.r.trig.iter().enumerate() {
                if t.on != Ev::HitAny { continue }
                if let Some((v, _)) = hits.iter().find(|(v, o)| *o == q && self.fits(&t.f, v, ctrl, id)) {
                    self.queue.push(Pending { src: self.view(i), ctrl, idx: k as u8, it: *v, that: q, x: 0 });
                }
            }
        }
    }
}
