//! Decisions. The default pilot knows no deck: it tries every legal play on a copy of the game and keeps the one with
//! the best `score`. `Mc` adds Monte Carlo on top for the seats that use it: the best few plays are played out with
//! the default pilot from positions where the hidden cards are reshuffled.
use crate::db::*;
use crate::game::*;
use crate::say;

#[derive(Clone, Copy, Debug)]
pub enum Target {
    Player(u8),
    Perm(usize),
}

#[derive(Clone, Copy)]
pub struct Mc {
    /// bit per seat
    pub seats: u8,
    pub rollouts: u32,
    /// how many plays are compared (the default pilot's best ones, passing included)
    pub top: usize,
    /// rounds played before the position is scored
    pub rounds: u32,
}

/// A play must improve the score by this much.
pub const EPS: f32 = 0.05;

/// The colours of a mana ability.
fn colour_mask(c: &str) -> u8 {
    if c == "any" { return 31 }
    COLORS.iter().enumerate().filter(|(_, x)| c.contains(**x)).fold(0, |a, (i, _)| a | 1 << i)
}
/// An attacker's power, weighed by how well it gets through.
fn punch(p: i32, k: Keys) -> f32 {
    let mut p = p.max(0) as f32;
    if k & CANT_ATTACK != 0 || (k & DEFENDER != 0 && k & CAN_ATTACK == 0) { p *= 0.4 }
    if k & FLYING != 0 { p *= 1.3 } else if k & UNBLOCKABLE != 0 { p *= 1.5 } else if k & SHADOW != 0 { p *= 1.5 } else if k & (BY_FLYERS | BY_HASTE) != 0 { p *= 1.4 } else if k >> PROT & 31 != 0 || k & THREE_BLOCKERS != 0 { p *= 1.35 } else if k & (TRAMPLE | MENACE) != 0 { p *= 1.15 }
    if k & DOUBLE != 0 { p *= 1.6 } else if k & FIRST != 0 { p *= 1.1 }
    if k & LIFELINK != 0 { p *= 1.3 }
    if k & INFECT != 0 { p *= 1.5 }
    p
}

impl Game {
    pub fn probe(&self) -> Game {
        let mut g = self.shallow();
        g.depth += 1;
        g.hidden = true;
        g.mc = None;
        g.rng.0 ^= 0xD1B54A32D192ED03;
        g
    }

    // ---- evaluation
    fn life_value(&self, l: i32) -> f32 {
        self.lw * (l.max(0) as f32).sqrt()
    }
    /// What a creature is worth beyond this turn, plus a bit if it can still attack this turn. Until-end-of-turn
    /// effects count for the second part only.
    pub fn creature_value(&self, i: usize) -> f32 {
        let m = &self.bf[i];
        let d = self.def(m.card);
        let now = self.phase == Phase::Main1 && m.ctrl == self.active && !m.tapped && (!m.sick || m.kw & HASTE != 0)
            && (m.kw & DEFENDER == 0 || m.kw & CAN_ATTACK != 0);
        let attack = if now { punch(m.p, m.kw) } else { 0.0 };
        if d.r.fleeting || m.stolen.is_some() { return (0.4 * attack).max(0.1) }
        let k = (m.kw & !m.tkw) | d.kw;
        let base = m.tbase.map_or(0, |b| b[0] - d.p);
        let p = punch(m.p - base - if self.pl[m.ctrl as usize].tdmg { m.tt } else { m.tp }, k);
        if k & CANT_ATTACK != 0 && k & CANT_BLOCK != 0 { return 0.1 + d.engine }
        let mut v = p + 0.4 * (m.t - m.tt).max(0) as f32 + d.engine;
        if k & DEATHTOUCH != 0 { v += 1.0 }
        if k & INDESTRUCTIBLE != 0 { v += 2.0 }
        if k & HEXPROOF != 0 { v += 0.8 }
        if k >> PROT & 31 != 0 { v += 2.0 }
        if k & VIGILANCE != 0 { v += 0.05 * p }
        if k & CANT_BLOCK != 0 { v -= 0.5 }
        (v + 0.3 * attack).max(0.1)
    }
    fn walker_value(&self, m: &Perm) -> f32 {
        2.0 + 0.7 * m.charge as f32
    }
    /// Mana a permanent gives each turn.
    pub fn mana_at(&self, m: &Perm) -> i32 {
        let d = self.def(m.card);
        match d.r.mana.first().and_then(|a| a.count.as_ref()) {
            Some(Num::Count(f)) => self.count(f, m.ctrl, m.id),
            _ if d.r.mana.iter().any(|a| a.uncounter) => (m.counters < 0) as i32,
            _ if d.r.set && self.whole_set(m.ctrl).0 => { let whole = self.whole_set(m.ctrl).1; d.r.mana.iter().filter(|a| !a.sac && !a.filter && (whole || a.cond.is_none())).map(|a| a.n).max().unwrap_or(0) }
            _ if d.r.mana.iter().any(|a| a.cond.is_some()) => d.r.mana.iter().filter(|a| !a.sac && !a.filter
                && a.cond.as_ref().map_or(true, |k| self.cond(k, &self.ctx(m.ctrl, self.card_view(m.card, m.ctrl))))).map(|a| a.n).max().unwrap_or(0),
            _ => self.mana_of(d),
        }
    }
    /// The only copy of one of the lands that belong together.
    fn set_piece(&self, m: &Perm) -> bool {
        self.def(m.card).r.set && self.bf.iter().filter(|x| x.ctrl == m.ctrl && x.card == m.card).count() == 1
    }
    /// Lands that belong together: how many different ones are in play, and how many more in hand.
    fn set_count(&self, p: u8) -> (usize, usize) {
        let out = |c: CardId| self.bf.iter().any(|m| m.ctrl == p && m.card == c);
        let s = &self.deck(p).set;
        (s.iter().filter(|&&c| out(c)).count(), s.iter().filter(|&&c| !out(c) && self.pl[p as usize].hand.contains(&c)).count())
    }
    fn mana_of(&self, d: &Card) -> i32 {
        d.r.mana.iter().filter(|a| !a.sac && !a.filter && a.cond.is_none()).map(|a| a.n).max().unwrap_or(0)
    }
    pub fn perm_value(&self, i: usize) -> f32 {
        let d = self.def(self.bf[i].card);
        let mana = if d.types & LAND != 0 { 2.0 } else { 1.6 } * self.mana_at(&self.bf[i]) as f32 + if self.set_piece(&self.bf[i]) { 3.0 } else { 0.0 };
        // what it keeps out of the game comes back without it
        let held = self.phased.iter().filter(|x| x.0 == self.bf[i].id && self.ty(&x.1) & CREATURE != 0)
            .map(|x| { let d = self.def(x.1.card); let v = 1.0 + punch(d.p, d.kw) + 0.4 * d.t as f32 + d.engine; if x.1.ctrl == self.bf[i].ctrl { -v } else { v } }).sum::<f32>();
        mana + held + if d.types & PLANESWALKER != 0 { self.walker_value(&self.bf[i]) } else if self.ty(&self.bf[i]) & CREATURE != 0 { self.creature_value(i) } else if d.token { 1.0 } else { d.engine }
    }
    /// The deck has no source of a colour this needs: it is only there for its other uses.
    fn never(&self, p: u8, c: CardId) -> bool {
        let (d, makes) = (self.def(c), self.deck(p).makes);
        (0..5).any(|k| d.cost.c[k] > 0 && makes >> k & 1 == 0)
    }
    pub fn on(&self, p: u8, k: u32) -> bool { self.pl[p as usize].off >> k & 1 == 0 }
    /// What the average card still in p's library is worth to it next.
    pub fn typical(&self, p: u8) -> f32 {
        let l = &self.pl[p as usize].library;
        l.iter().map(|&c| self.want(p, c)).sum::<f32>() / l.len().max(1) as f32
    }
    /// What a card in hand is worth.
    fn hand_value(&self, p: u8, c: CardId, lands: i32, mana: i32) -> f32 {
        let d = self.def(c);
        if d.types & LAND != 0 { return if lands < 5 { 2.0 } else if lands < 8 { 0.9 } else { 0.3 } }
        // what it really costs: less with a full graveyard, or nothing at all (Fireblast)
        // a second one adds nothing
        if d.role & OUTLET != 0 && self.bf.iter().any(|m| m.ctrl == p && m.card == c) { return 0.8 }
        let mut mv = d.mv;
        if self.on(p, 3) && d.r.less_self.is_some() { mv = self.spell_cost(p, c, From::Hand(0), 1).mv() }
        if self.on(p, 5) && d.r.alt.iter().any(|a| a.sac.is_some() && a.cost.mv() == 0 && a.zone != Zone::Graveyard) { mv = 0 }
        let late = (mv - mana - 2).max(0) as f32;
        // a cheap permanent does little by waiting
        let flat = self.pl[p as usize].flat || d.types & PERMANENT == 0;
        let mut base = d.r.hand.unwrap_or(if flat { 2.0 } else { (0.7 + 0.4 * d.mv as f32).min(2.0) });
        if self.on(p, 3) && d.r.less_self.is_some() && mv + 3 <= d.mv { base += 0.6 }
        // less than it is worth in play, or it would never be cast (Equipment)
        if self.on(p, 6) && d.r.hand.is_none() && d.types & PERMANENT != 0 && d.types & (CREATURE | PLANESWALKER) == 0 && d.engine > 0.0 && d.r.aura.is_none() && d.trig_mask & 1 << Ev::EnterSelf as u32 == 0 { base = base.min(0.7 * d.engine) }
        if self.on(p, 4) && self.counterspell(c).is_some() { base *= 0.4 + 0.6 * (2.0 * self.reach(p, c)).min(1.0) }
        if self.on(p, 12) && self.pl[p as usize].life <= 10 && d.types & INSTANT != 0 && d.r.spell.iter().any(|f| matches!(f, Fx::Remove { .. })) { base = base.min(1.3) }
        (base - 0.2 * late).max(0.4 * base)
    }
    fn lands(&self, p: u8) -> i32 {
        self.bf.iter().filter(|m| m.ctrl == p && self.ty(m) & LAND != 0).count() as i32
    }
    /// How strong a player's position is, in units of about a mana's worth of board.
    pub fn own(&self, p: u8) -> f32 {
        let q = &self.pl[p as usize];
        if !q.alive { return 0.0 }
        let mut v = self.life_value(q.life);
        if q.poison > 0 { v -= self.life_value(20) - self.life_value(20 - 2 * q.poison) }
        let (mut mana, mut lands, mut loops, mut mills, mut maps, mut outlets) = (0, 0, 0.0, 0.0, 0, 0);
        for i in 0..self.bf.len() {
            let m = &self.bf[i];
            // a stolen creature still counts for its owner
            if m.stolen == Some(p) { v += self.creature_value(i).max(m.p.max(0) as f32 + 0.4 * m.t.max(0) as f32) }
            if m.ctrl != p { continue }
            let d = self.def(m.card);
            mana += self.mana_at(m);
            if d.types & PLANESWALKER != 0 {
                v += self.walker_value(m);
                continue;
            }
            if let (Some(u), Some(j)) = (&d.r.untaps, self.idx(m.attached)) {
                if self.profit(p, j, u).is_some() { loops = if self.bf[j].sick && self.bf[j].kw & HASTE == 0 { 2.0 } else { 8.0 } } else if self.mills(j) && self.bf[j].ctrl == p { mills = if q.infinite { 6.0 } else { 1.0 } }
            }
            if d.types & LAND != 0 { lands += 1 }
            if !self.deck(p).set.is_empty() && self.maps(p, d).next().is_some() { maps += 1 }
            // one is enough
            if d.role & OUTLET != 0 { outlets += 1; if outlets > 1 { v += 0.3; continue } }
            v += if self.ty(&self.bf[i]) & CREATURE != 0 { self.creature_value(i) } else if d.token { 1.0 } else { d.engine };
            v += 0.4 * m.charge.min(4) as f32 * (d.r.chapters.is_empty()) as u8 as f32;
            if m.charge > 0 && d.foundry().is_some() { v += 0.9 * m.charge.min(9) as f32 }
            if m.hidden.is_some() { v += 1.5 }
        }
        v += 2.2 * mana.min(8) as f32 + 0.7 * (mana - 8).max(0) as f32;
        v += loops + mills + self.combo_plan(p);
        if !self.deck(p).set.is_empty() {
            let (b, h) = self.set_count(p);
            v += 2.0 * b as f32 + 1.2 * h as f32;
            // each search for one that is missing
            if self.on(p, 14) { v += 2.5 * maps.min(self.deck(p).set.len() - b - h) as f32 }
            // complete with the next land
            if self.on(p, 13) && h == 1 && b + 1 == self.deck(p).set.len() { v += 3.0 }
        }
        // a colour that the hand needs and no permanent gives
        let id = self.deck(p).colors & self.deck(p).makes;
        if id.count_ones() > 1 {
            let have = self.bf.iter().filter(|m| m.ctrl == p).flat_map(|m| &self.def(m.card).r.mana).fold(0u8, |a, m| a | colour_mask(&m.c));
            let need = q.hand.iter().map(|&c| &self.def(c).cost).fold(0u8, |a, k| (0..5).fold(a, |a, i| if k.c[i] > 0 { a | 1 << i } else { a }));
            v -= 1.5 * (id & need & !have).count_ones() as f32;
        }
        let mut seen = lands;
        for (k, &c) in q.hand.iter().enumerate() {
            let mut w = self.hand_value(p, c, seen, mana);
            // no more than it would add in play
            if self.on(p, 11) && mana >= 8 && self.def(c).types & LAND != 0 { w = w.min(0.6) }
            if self.def(c).types & LAND != 0 { seen += 1 }
            v += if k < 7 { w } else { 0.3 * w };
        }
        for e in &q.exile {
            let d = self.def(e.card);
            let now = if d.types & LAND != 0 { q.land_drops > 0 } else { d.mv <= self.mana_available(p) };
            if e.free { v += 2.4 } else if e.until > self.turn { v += 1.3 } else if now && self.active == p { v += 1.2 }
        }
        // mana that is still there may pay for something; floating mana is about to be lost
        v += 0.25 * q.pool.iter().sum::<i32>().min(12) as f32 * (self.active == p) as u8 as f32;
        if q.cmd_zone { v += 2.0 }
        if q.emblem { v += 15.0 }
        v += 0.4 * q.known.min(2) as f32;
        if self.active == p {
            if q.land_drops > 0 && q.hand.iter().any(|&c| self.def(c).types & LAND != 0) { v += 0.8 }
            // mana held back for a counterspell
            let ready = |c: CardId| if self.counterspell(c).is_some() && self.can_pay(p, &self.def(c).cost, None, 0) { if self.on(p, 1) { (2.0 * self.reach(p, c)).min(1.0) } else { 1.0 } } else { 0.0 };
            v += self.set.hold * q.hand.iter().map(|&c| ready(c)).fold(0.0, f32::max);
        }
        if let Some(w) = self.deck(p).wish { v += self.set.wish * [0.0, 0.5, 2.0, 5.0, 12.0][self.zones(p, w)] }
        // running out of cards
        v -= 0.1 * (30 - q.library.len() as i32).max(0) as f32;
        if q.library.is_empty() { v *= 0.1 }
        if self.monarch == Some(p) { v += 4.0 }
        if self.initiative == Some(p) { v += 5.0 }
        for &c in &q.gy { v += self.def(c).r.in_gy }
        v
    }
    /// How much each opponent's position counts against p (sums to 1).
    pub fn weights(&self, p: u8) -> [f32; 4] {
        let mut w = [0.0; 4];
        for q in self.opps(p) { w[q as usize] = self.own(q).max(1.0).powf(self.set.focus) }
        let s: f32 = w.iter().sum();
        if s > 0.0 { for x in &mut w { *x /= s } }
        w
    }
    pub fn can_block(&self, b: &Perm, a_kw: Keys) -> bool {
        self.ty(b) & CREATURE != 0 && !b.tapped && b.kw & CANT_BLOCK == 0 && a_kw & UNBLOCKABLE == 0
            && (a_kw & FLYING == 0 || b.kw & (FLYING | REACH) != 0) && a_kw >> PROT & 31 & self.colours(b) == 0 && a_kw & SHADOW == b.kw & SHADOW
            && (a_kw & BY_FLYERS == 0 || b.kw & FLYING != 0) && (a_kw & BY_HASTE == 0 || b.kw & HASTE != 0)
    }
    /// The damage opponents could do before p's next turn, against p's untapped creatures.
    fn danger(&self, p: u8) -> f32 {
        let life = self.pl[p as usize].life.max(1) as f32;
        let (mut total, mut worst) = (0.0f32, 0.0f32);
        for q in self.opps(p) {
            let mut att: Vec<(i32, Keys)> = self.bf.iter()
                .filter(|m| m.ctrl == q && self.ty(m) & CREATURE != 0 && m.kw & (CANT_ATTACK | DEFENDER) == 0 && m.p > 0)
                .map(|m| (m.p * if m.kw & DOUBLE != 0 { 2 } else { 1 } * if m.kw & INFECT != 0 { 2 } else { 1 }, m.kw)).collect();
            att.sort_by_key(|a| -a.0);
            let mut blk: Vec<&Perm> = self.bf.iter().filter(|m| m.ctrl == p && self.can_block(m, 0)).collect();
            let mut d = 0;
            for (pw, kw) in att {
                match blk.iter().position(|b| self.can_block(b, kw)) {
                    Some(k) => {
                        let b = blk.remove(k);
                        if kw & TRAMPLE != 0 { d += (pw - b.t).max(0) }
                    }
                    None => d += pw,
                }
            }
            total += d as f32;
            worst = worst.max(d as f32);
        }
        let r = (0.4 * total / life).min(1.5);
        8.0 * r * r.sqrt() + if worst >= life { 8.0 } else { 0.0 }
    }
    pub fn score(&self, p: u8, w: &[f32; 4]) -> f32 {
        if !self.pl[p as usize].alive { return -1000.0 }
        if self.over { return 1000.0 }
        let others: f32 = self.opps(p).iter().map(|&q| w[q as usize] * self.own(q)).sum();
        self.own(p) - others - self.danger(p)
    }

    // ---- small choices inside effects
    pub fn worst_card(&self, p: u8) -> Option<usize> {
        let h = &self.pl[p as usize].hand;
        let (lands, mana) = (self.lands(p), self.mana_available(p).max(self.lands(p)));
        let held = h.iter().filter(|&&c| self.def(c).types & LAND != 0).count() as i32;
        let q = &self.pl[p as usize];
        let v = |c: CardId| if self.def(c).r.all_zones && !q.gy.contains(&c) && h.iter().filter(|&&x| x == c).count() >= 2 { -1.0 }
            else if self.def(c).r.madness.as_ref().map_or(false, |k| self.can_pay(p, k, None, 0)) { -0.5 }
            else if self.def(c).r.in_gy > 0.0 { self.hand_value(p, c, lands, mana) - self.def(c).r.in_gy }
            else if self.def(c).r.flashback.is_some() && self.def(c).types & LAND == 0 { 0.6 * self.hand_value(p, c, lands, mana) }
            else if self.def(c).types & LAND != 0 { self.hand_value(p, c, lands + held - 1, mana) } else { self.hand_value(p, c, lands, mana) + 0.01 * self.def(c).mv as f32 };
        (0..h.len()).min_by(|&a, &b| v(h[a]).total_cmp(&v(h[b])))
    }
    /// Is discarding the worst card to draw `draw` good?
    pub fn wants_rummage(&self, p: u8, draw: i32) -> bool {
        let Some(k) = self.worst_card(p) else { return false };
        if self.pl[p as usize].library.len() < 8 { return false }
        let mana = self.mana_available(p).max(self.lands(p));
        let c = self.pl[p as usize].hand[k];
        if self.def(c).r.madness.as_ref().map_or(false, |k| self.can_pay(p, k, None, 0)) { return true }
        self.hand_value(p, c, self.lands(p), mana) - self.def(c).r.in_gy < 1.4 * draw as f32
    }
    /// How much p wants this card next (land counts include the hand).
    pub fn want(&self, p: u8, c: CardId) -> f32 {
        let q = &self.pl[p as usize];
        let d = self.def(c);
        let lands = self.lands(p) + q.hand.iter().filter(|&&c| self.def(c).types & LAND != 0).count() as i32;
        if d.r.set && !q.hand.contains(&c) && !self.bf.iter().any(|m| m.ctrl == p && m.card == c) { return 4.0 }
        if d.types & LAND != 0 { return if lands < 3 { 3.0 } else if lands < 5 { 1.8 } else if lands < 7 { 0.9 } else { 0.3 } }
        let mut v = self.hand_value(p, c, lands, lands.max(3)) + 0.05 * d.mv as f32;
        if d.r.all_zones && !q.hand.contains(&c) { v += 1.5 }
        if d.role != 0 && self.deck(p).altar.is_some() { v += self.altar_plan(p, None, Some(c)) - self.combo_plan(p) }
        if self.deck(p).loops {
            // the missing half of the loop
            let has = |f: &dyn Fn(&Card) -> bool| q.hand.iter().any(|&c| f(self.def(c))) || self.bf.iter().any(|m| m.ctrl == p && f(self.def(m.card)));
            let aura = |d: &Card| d.r.untaps.is_some();
            let source = |d: &Card| d.types & CREATURE != 0 && d.r.mana.iter().any(|a| a.count.is_some());
            if aura(d) && !has(&aura) || source(d) && !has(&source) { v += 1.5 }
        }
        v
    }
    /// Which of these goes to the graveyard (Moment of Truth): one that does something there, or the worst.
    pub fn to_graveyard(&self, p: u8, seen: &[CardId]) -> Option<usize> {
        let v = |c: CardId| {
            let d = self.def(c);
            if d.r.all_zones && !self.pl[p as usize].gy.contains(&c) { -2.0 } else if d.r.flashback.is_some() { -1.0 } else { self.want(p, c) }
        };
        (0..seen.len()).min_by(|&a, &b| v(seen[a]).total_cmp(&v(seen[b])))
    }
    /// The graveyard card to exile for delve.
    pub fn pick_delve(&self, p: u8) -> usize {
        let q = &self.pl[p as usize];
        let v = |c: CardId| {
            let d = self.def(c);
            if d.r.all_zones { if q.gone.contains(&c) { 3 } else { 0 } } else if d.r.flashback.is_some() { 2 } else { 1 }
        };
        (0..q.gy.len()).min_by_key(|&k| v(q.gy[k])).unwrap()
    }
    /// The permanent p misses least. `id`: the source, for "another".
    pub fn pick_sacrifice(&self, p: u8, f: Option<&Filter>, id: u32) -> Option<u32> {
        let v = |i: usize| self.spare(i);
        (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && f.map_or(self.ty(&self.bf[i]) & CREATURE != 0, |f| self.fits(f, &self.view(i), p, id)))
            .min_by(|&a, &b| v(a).total_cmp(&v(b))).map(|i| self.bf[i].id)
    }
    /// What sacrificing it costs: less if that sets something off, or if it is a tapped land.
    pub fn spare(&self, i: usize) -> f32 {
        self.perm_value(i) - if self.def(self.bf[i].card).trig_mask & (1 << Ev::DieSelf as u32 | 1 << Ev::LeaveSelf as u32 | 1 << Ev::GraveSelf as u32) != 0 { 2.0 } else { 0.0 }
            - if self.bf[i].tapped && self.def(self.bf[i].card).types & LAND != 0 { 0.1 } else { 0.0 }
    }
    /// The best fight between one of p's creatures (with this bonus) and an opponent's.
    pub fn pick_fight(&self, p: u8, bp: i32, bt: i32) -> Option<(usize, usize)> {
        let w = self.weights(p);
        let mut best: Option<(f32, usize, usize)> = None;
        for a in 0..self.bf.len() {
            let x = &self.bf[a];
            if x.ctrl != p || self.ty(x) & CREATURE == 0 { continue }
            for b in 0..self.bf.len() {
                let y = &self.bf[b];
                if y.ctrl == p || self.ty(y) & CREATURE == 0 || !self.targetable(b, p) { continue }
                let kills = |n: i32, k: Keys, z: &Perm, t: i32| z.kw & INDESTRUCTIBLE == 0 && n > 0 && (k & DEATHTOUCH != 0 || n + z.dmg >= t);
                let v = if kills(x.p + bp, x.kw, y, y.t) { (w[y.ctrl as usize] + 0.15) * self.perm_value(b) } else { 0.0 }
                    - if kills(y.p, y.kw, x, x.t + bt) { self.perm_value(a) } else { 0.0 };
                if best.map_or(true, |z| v > z.0) { best = Some((v, a, b)) }
            }
        }
        best.map(|x| (x.1, x.2))
    }
    /// Where n -1/-1 counters do the most good.
    pub fn pick_wither(&self, f: &Filter, n: i32, c: &Ctx) -> Option<u32> {
        let v = |i: usize| {
            let m = &self.bf[i];
            let dies = m.t - m.dmg <= n;
            if m.ctrl != c.ctrl { return if dies { self.perm_value(i) } else { 0.6 * n as f32 } }
            // it turns them into mana
            if self.def(m.card).r.mana.iter().any(|a| a.uncounter) && !dies { return 0.5 * n as f32 }
            if dies { -self.perm_value(i) } else { -(n as f32) }
        };
        (0..self.bf.len()).filter(|&i| self.targetable(i, c.ctrl) && self.fits(f, &self.view(i), c.ctrl, c.src.id))
            .max_by(|&a, &b| v(a).total_cmp(&v(b))).map(|i| self.bf[i].id)
    }
    pub fn aimable(&self, p: u8, i: usize, f: &Filter) -> bool {
        self.targetable(i, p) && self.fits(f, &self.view(i), p, 0)
    }
    pub fn pick_enchant(&self, p: u8, f: &Filter) -> Option<usize> {
        (0..self.bf.len()).filter(|&i| self.aimable(p, i, f)).max_by(|&a, &b| self.creature_value(a).total_cmp(&self.creature_value(b)))
    }
    pub fn targetable(&self, i: usize, by: u8) -> bool {
        // protection stops spells of its colour only; a deck of just that colour has no others
        let prot = self.bf[i].kw >> PROT & 31;
        self.bf[i].ctrl == by || (self.bf[i].kw & HEXPROOF == 0 && (prot == 0 || self.deck(by).colors as Keys & !prot != 0)
            && (self.def(self.bf[i].card).r.ward == 0 || self.mana_available(by) >= self.def(self.bf[i].card).r.ward))
    }
    pub fn colours(&self, m: &Perm) -> Keys {
        self.def(m.card).colors as Keys
    }
    /// The colour p wants protection from: that of the opponents' creatures in play, then of their cards.
    pub fn pick_colour(&self, p: u8) -> u8 {
        let mut v = [0.0f32; 5];
        for q in self.opps(p) {
            let d = self.deck(q);
            for &c in &d.cards { for (k, x) in v.iter_mut().enumerate() { if self.def(c).colors >> k & 1 == 1 { *x += 3.0 / d.cards.len() as f32 } } }
        }
        for i in 0..self.bf.len() {
            if self.bf[i].ctrl == p || self.ty(&self.bf[i]) & CREATURE == 0 { continue }
            for (k, x) in v.iter_mut().enumerate() { if self.colours(&self.bf[i]) >> k & 1 == 1 { *x += self.creature_value(i) } }
        }
        1 << (0..5).fold(0, |b, k| if v[k] > v[b] { k } else { b })
    }
    pub fn pick_damage_target(&self, to: &Sel, n: i32, c: &Ctx) -> Option<Target> {
        let w = self.weights(c.ctrl);
        let dt = c.src.kw & DEATHTOUCH != 0;
        if let (true, Sel::AnyTarget, Some(&q)) = (self.face, to, self.opps(c.ctrl).first()) { return Some(Target::Player(q)) }
        let mut best: Option<(f32, Target)> = None;
        let mut offer = |v: f32, t: Target| if best.as_ref().map_or(true, |b| v > b.0) { best = Some((v, t)) };
        for i in 0..self.bf.len() {
            let m = &self.bf[i];
            let walker = self.ty(m) & PLANESWALKER != 0 && matches!(to, Sel::AnyTarget);
            if m.ctrl == c.ctrl || (self.ty(m) & CREATURE == 0 && !walker) || c.used.contains(&m.id) || !self.targetable(i, c.ctrl) { continue }
            let ok = match to {
                Sel::AnyTarget => true,
                Sel::Target(f) => self.fits(f, &self.view(i), c.ctrl, c.src.id),
                Sel::Defending(f) => m.ctrl == c.that && self.fits(f, &self.view(i), c.ctrl, c.src.id),
                _ => false,
            };
            if !ok { continue }
            if walker {
                let part = if n >= m.charge { self.perm_value(i) } else { 0.7 * n as f32 };
                offer(w[m.ctrl as usize] * part, Target::Perm(i));
                continue;
            }
            let dies = m.kw & INDESTRUCTIBLE == 0 && (dt || m.dmg + n >= m.t) && !m.deathtouched && m.dmg < m.t;
            // the threat it is to us counts on top of what its owner loses
            offer(if dies { (w[m.ctrl as usize] + 0.15) * self.perm_value(i) - self.afterlife(i, &w) } else { 0.0 }, Target::Perm(i));
        }
        if matches!(to, Sel::AnyTarget) {
            for q in self.opps(c.ctrl) {
                let l = self.pl[q as usize].life;
                let v = if n >= l { w[q as usize] * self.own(q) } else { w[q as usize] * (self.life_value(l) - self.life_value(l - n)) };
                offer(v + 0.01, Target::Player(q));
            }
        }
        best.map(|b| b.1)
    }
    /// What a creature that dies is still worth to its owner, in the graveyard.
    fn afterlife(&self, i: usize, w: &[f32; 4]) -> f32 {
        let (m, d) = (&self.bf[i], self.def(self.bf[i].card));
        if d.token { 0.0 } else { w[m.owner as usize] * d.r.in_gy }
    }
    pub fn removal_targets(&self, to: &Sel, how: How, c: &Ctx) -> Vec<usize> {
        let (Sel::Target(f) | Sel::Defending(f)) = to else { return vec![] };
        (0..self.bf.len()).filter(|&i| self.targetable(i, c.ctrl) && self.fits(f, &self.view(i), c.ctrl, c.src.id)
                && (!matches!(to, Sel::Defending(_)) || self.bf[i].ctrl == c.that)
                && !(how == How::Destroy && self.bf[i].kw & INDESTRUCTIBLE != 0)).collect()
    }
    pub fn pick_removal_target(&self, to: &Sel, how: How, c: &Ctx) -> Option<usize> {
        let w = self.weights(c.ctrl);
        let all = self.removal_targets(to, how, c);
        // an Aura or Equipment is worth what its creature loses without it
        if self.depth < 2 && all.len() > 1 && all.iter().any(|&i| self.bf[i].attached != 0) {
            let mut seen: Vec<(CardId, u32, u8, i32, f32)> = vec![];
            return all.into_iter().map(|i| {
                let m = &self.bf[i];
                let v = seen.iter().find(|x| (x.0, x.1, x.2, x.3) == (m.card, m.attached, m.ctrl, m.counters)).map(|x| x.4).unwrap_or_else(|| {
                    let mut g = self.probe();
                    g.leave(i, how);
                    g.settle();
                    g.score(c.ctrl, &w)
                });
                if self.ty(m) & CREATURE == 0 { seen.push((m.card, m.attached, m.ctrl, m.counters, v)) }
                (i, v)
            }).max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
        }
        all.into_iter()
            .map(|i| (i, (w[self.bf[i].ctrl as usize] + 0.15) * self.perm_value(i) - if how == How::Destroy { self.afterlife(i, &w) } else { 0.0 }))
            .max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
    }
    pub fn pick_mode(&self, of: &'static [Vec<Fx>], c: &Ctx) -> usize {
        if self.depth >= 3 { return 0 }
        let w = self.weights(c.ctrl);
        let v = |k: usize| {
            let mut g = self.probe();
            let mut c2 = Ctx { ctrl: c.ctrl, src: c.src, it: c.it, that: c.that, x: c.x, used: vec![], tgt: c.tgt };
            g.run(&of[k], &mut c2);
            g.settle();
            g.score(c.ctrl, &w)
        };
        let s: Vec<f32> = (0..of.len()).map(v).collect();
        (0..of.len()).fold(0, |b, k| if s[k] > s[b] { k } else { b })
    }
    /// Cast this for free, or keep it? (a sweeper can hurt)
    pub fn wants_free(&self, p: u8, card: CardId) -> bool {
        let d = self.def(card);
        if d.types & PERMANENT != 0 || self.depth >= 3 { return d.cost.x == 0 }
        let w = self.weights(p);
        let mut g = self.probe();
        let mut c = g.ctx(p, g.card_view(card, p));
        g.run(&d.r.spell, &mut c);
        g.settle();
        g.score(p, &w) > self.score(p, &w)
    }
    /// Would the spell hurt q by more than a card is worth?
    pub fn wants_counter(&self, q: u8, p: u8, card: CardId, x: i32, aim: u32) -> bool {
        if self.looping { return true }
        let w = self.weights(q);
        let mut g = self.probe();
        g.resolve_aimed(p, card, x, false, aim, None);
        g.settle();
        let mut gain = self.score(q, &w) - g.score(q, &w);
        // a counterspell is worth what happens to the spell it was cast over
        if let (Some((o, c, x, aim)), true) = (self.contested, self.on(q, 10)) {
            let mut g = self.probe();
            g.resolve_aimed(o, c, x, false, aim, None);
            g.settle();
            let v = self.score(q, &w) - g.score(q, &w);
            gain += if o == q { -v } else { v };
        }
        gain > self.set.counter
    }

    // ---- main phase
    /// Lands: a tapped one unless an untapped one casts something now; coloured ones until there are three.
    fn pick_land(&mut self, p: u8) -> Option<From> {
        let o = self.land_options(p);
        // the Monte Carlo pilot plays the next turns out for each: which land comes first decides when a hand works
        match self.mc.filter(|m| m.seats >> p & 1 == 1 && !self.hidden) {
            Some(mc) if o.len() > 1 && self.phase == Phase::Main1 => {
                let l: Vec<Option<CardId>> = o.iter().map(|f| self.from_card(p, *f)).collect();
                let k = self.mc_best(p, o.len(), mc, move |g, k| g.land = l[k]);
                if k != 0 && self.human.is_none() { say!(self, "  [looks ahead: {} before {}]", self.show(p, Action::Land(o[k])), self.show(p, Action::Land(o[0]))) }
                Some(o[k])
            }
            _ => o.first().copied(),
        }
    }
    fn find_land(&self, p: u8, c: CardId) -> Option<From> {
        let q = &self.pl[p as usize];
        if q.land_drops <= 0 { return None }
        q.hand.iter().position(|&x| x == c).map(From::Hand)
            .or_else(|| q.exile.iter().position(|e| e.card == c && e.until >= self.turn && e.after <= self.turn).map(From::Exile))
    }
    /// The different lands p can play, best first by a rule of thumb.
    pub fn land_options(&self, p: u8) -> Vec<From> {
        let q = &self.pl[p as usize];
        if q.land_drops <= 0 { return vec![] }
        let mut opts: Vec<(From, CardId)> = q.hand.iter().enumerate().map(|(i, &c)| (From::Hand(i), c)).collect();
        opts.extend(q.exile.iter().enumerate().filter(|(_, e)| e.until >= self.turn && e.after <= self.turn).map(|(i, e)| (From::Exile(i), e.card)));
        opts.retain(|(_, c)| self.def(*c).types & LAND != 0);
        if opts.is_empty() { return vec![] }
        if opts.iter().all(|o| o.1 == opts[0].1) { return vec![opts[0].0] }
        let mana = self.mana_available(p);
        let mut spells: Vec<(From, CardId)> = q.hand.iter().enumerate().map(|(i, &c)| (From::Hand(i), c)).filter(|(_, c)| self.def(*c).types & LAND == 0).collect();
        if let (true, Some(c)) = (q.cmd_zone, self.deck(p).commander) { spells.push((From::Cmd, c)) }
        let need = spells.iter().any(|&(f, c)| self.spell_cost(p, c, f, 1).mv() == mana + 1);
        let id = self.deck(p).colors;
        let colored = self.bf.iter().filter(|m| m.ctrl == p && self.def(m.card).r.mana.iter().any(|a| a.c != "C")).count();
        let lands = self.lands(p);
        let v = |f: &From, c: CardId| -> f32 {
            let d = self.def(c);
            let col = d.r.mana.iter().any(|a| a.c != "C" && a.only.is_none());
            let mut v = 0.0;
            if d.r.set && !self.bf.iter().any(|m| m.ctrl == p && m.card == c) { v += 9.0 }
            if d.r.tapped { v += if need { -3.0 } else { 3.0 } }
            if col { v += if colored < 3 { 5.0 } else { 0.0 } } else { v += 1.0 }
            // the quicker combo
            if self.deck(p).loops {
                let mut g = self.probe();
                g.act(p, Action::Land(*f));
                v += g.combo_plan(p) - self.combo_plan(p);
            }
            // colours that no land gives yet
            let gives = |d: &Card, k: usize| d.r.mana.iter().any(|a| a.c.contains(COLORS[k]));
            for k in 0..5 {
                if id >> k & 1 == 1 && gives(d, k) && !self.bf.iter().any(|m| m.ctrl == p && gives(self.def(m.card), k)) { v += 2.0 }
            }
            if self.returns_land(c) {
                // returning another such land (or itself) gains nothing
                let plain = self.bf.iter().any(|m| m.ctrl == p && !m.awake && self.def(m.card).types & LAND != 0 && !self.returns_land(m.card));
                v += if plain { 1.0 } else { -12.0 }
            }
            else if self.mana_of(d) > 1 { v += if lands >= 4 { 4.0 } else { -8.0 } }
            if matches!(f, From::Exile(_)) { v += 10.0 }
            v
        };
        // `v` tries the land out: once for each kind, not in the comparison
        let mut ranked: Vec<(f32, From, CardId)> = vec![];
        for &(f, c) in &opts {
            let same = |x: &(f32, From, CardId)| x.2 == c && matches!(x.1, From::Exile(_)) == matches!(f, From::Exile(_));
            if !ranked.iter().any(same) { ranked.push((v(&f, c), f, c)) }
        }
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut kinds: Vec<CardId> = vec![];
        ranked.retain(|o| { let new = !kinds.contains(&o.2); if new { kinds.push(o.2) } new });
        ranked.into_iter().map(|o| o.1).collect()
    }
    pub fn actions(&self, p: u8, instant: bool) -> Vec<Action> {
        // the pilots try only the best few targets
        let some = if self.is_human(p) { usize::MAX } else { 4 };
        let q = &self.pl[p as usize];
        let mut out: Vec<Action> = vec![];
        let mut seen: Vec<CardId> = vec![];
        let mut from: Vec<(From, CardId)> = q.hand.iter().enumerate().map(|(i, &c)| (From::Hand(i), c)).collect();
        if let (true, Some(c)) = (q.cmd_zone, self.deck(p).commander) { from.push((From::Cmd, c)) }
        from.extend(q.exile.iter().enumerate().filter(|(_, e)| e.until >= self.turn && e.after <= self.turn).map(|(i, e)| (From::Exile(i), e.card)));
        if let Some(&top) = q.library.last() {
            if self.bf.iter().any(|m| m.ctrl == p && self.def(m.card).r.cast_top.as_ref().map_or(false, |f| self.fits(f, &self.card_view(top, p), p, 0))) {
                from.push((From::Top, top));
            }
        }
        from.extend(q.gy.iter().enumerate().filter(|(_, &c)| self.from_gy(c)).map(|(i, &c)| (From::Gy(i), c)));
        // creatures worth aiming at, best first
        let mut order: Vec<usize> = (0..self.bf.len()).filter(|&i| self.ty(&self.bf[i]) & CREATURE != 0).collect();
        if from.iter().any(|x| { let r = &self.def(x.1).r; r.aura.is_some() || r.bestow.is_some() || r.sac_cost.is_some() || r.spell.iter().any(|f| matches!(f, Fx::Steal { .. })) }) {
            order.sort_by(|&a, &b| self.creature_value(b).total_cmp(&self.creature_value(a)));
        }
        let mut gy_seen: Vec<CardId> = vec![];
        let attack = some == 4 && self.phase == Phase::Main1 && self.active == p;
        // mana for a Ninja: an attacker that nobody can block now, what doesn't help the attack comes after it
        let ninja = self.on(p, 0) && attack && q.hand.iter().any(|&c| self.def(c).r.ninjutsu.as_ref().map_or(false, |k| self.can_pay(p, k, None, 0)))
            && self.bf.iter().any(|m| self.can_attack(m) && self.def(m.card).r.ninjutsu.is_none() && !self.bf.iter().any(|b| b.ctrl != p && self.can_block(b, m.kw)));
        for (f, c) in from {
            let d = self.def(c);
            if ninja && !(d.r.strike || d.kw & HASTE != 0 || d.r.spell.iter().any(|f| matches!(f, Fx::Remove { .. } | Fx::Damage { .. }))) { continue }
            // it waits for a spell to counter
            if self.on(p, 2) && some == 4 && self.active == p && self.counterspell(c).is_some_and(|x| x.1) { continue }
            let seen = if matches!(f, From::Gy(_)) { &mut gy_seen } else { &mut seen };
            if d.types & LAND != 0 || seen.contains(&c) { continue }
            if d.r.linger && !seen.contains(&c) {
                // together with the spell it copies
                let mut twice: Vec<CardId> = vec![];
                let mut second: Vec<(From, CardId)> = q.hand.iter().enumerate().map(|(i, &c)| (From::Hand(i), c)).collect();
                second.extend(q.gy.iter().enumerate().filter(|(_, &c)| self.def(c).r.flashback.is_some()).map(|(i, &c)| (From::Gy(i), c)));
                for (g, e) in second {
                    let k = self.def(e);
                    if g == f || twice.contains(&e) || k.r.linger || k.r.copier || k.r.combat || k.types & (INSTANT | SORCERY) == 0
                        || (instant && (k.types & INSTANT == 0 || d.types & INSTANT == 0)) || k.r.spell.iter().any(|x| matches!(x, Fx::Counter { .. })) { continue }
                    twice.push(e);
                    if self.legal(p, Action::Double(f, g)) { out.push(Action::Double(f, g)) }
                }
            }
            if d.r.combat || d.r.linger || d.r.copier { continue }
            if instant && d.types & INSTANT == 0 && d.kw & FLASH == 0 { continue }
            if d.r.spell.iter().any(|x| matches!(x, Fx::Counter { .. })) { continue }
            seen.push(c);
            // cheaper after the attack
            if (d.r.late || self.on(p, 0) && d.r.ninjutsu.is_some()) && some == 4 && self.phase == Phase::Main1 && self.active == p && self.bf.iter().any(|m| self.can_attack(m)) { continue }
            if d.r.bestow.is_some() {
                let x = (1..60).take_while(|&x| self.can_pay(p, &self.bestow_cost(c, x).unwrap(), Some(&self.card_view(c, p)), 0)).last();
                if let Some(x) = x {
                    for i in order.iter().copied().filter(|&i| self.bf[i].ctrl == p).take(some) {
                        let a = Action::Bestow(f, self.bf[i].id, x);
                        if self.legal(p, a) { out.push(a) }
                    }
                }
            }
            let steal = d.r.spell.iter().find_map(|f| match f { Fx::Steal { to: Sel::Target(f), .. } => Some(f), _ => None });
            if let Some(on) = d.r.aura.as_ref().map(|a| &a.on).or(steal) {
                let at: Vec<usize> = order.iter().copied().filter(|&i| self.aimable(p, i, on)).collect();
                let good = |i: usize| d.r.untaps.as_ref().map_or(false, |u| self.bf[i].ctrl == p && (self.profit(p, i, u).is_some() || self.mills(i)));
                let at: Vec<usize> = at.iter().copied().filter(|&i| good(i)).chain(at.iter().copied().take(some)).collect();
                for i in at {
                    let a = Action::Aim(f, self.bf[i].id);
                    if !out.contains(&a) && self.legal(p, a) { out.push(a) }
                }
                continue;
            }
            let mut xs = if matches!(f, From::Gy(_)) && d.r.flashback.is_none() { vec![] } else { vec![1] };
            if d.cost.x > 0 {
                let m = self.max_x(p, c, f);
                if m < 1 && d.r.alt.is_empty() { continue }
                xs = if some > 4 { (1..=m).collect() } else if d.types & CREATURE != 0 { vec![m] } else { (1..=m.min(8)).chain((m > 8).then_some(m)).collect() };
            } else if d.r.chapters.len() > 1 {
                xs = (1..=d.r.chapters.len() as i32).collect();
            }
            if d.r.buyback.is_some() { xs.push(BUYBACK) }
            if d.r.life_cost.is_some() { xs.push(LIFE) }
            xs.extend((0..d.r.alt.len() as i32).map(|k| ALT - k));
            for x in xs {
                let a = Action::Cast(f, x);
                if self.legal(p, a) { out.push(a) }
            }
        }
        let mut best: Vec<(f32, u32)> = vec![];
        for (i, m) in self.bf.iter().enumerate() {
            if m.ctrl != p { continue }
            let d = self.def(m.card);
            for k in 0..d.r.act.len() {
                // the loop is an action of its own (`Combo::Altar`), not played round by round
                let a = Action::Ability(m.id, k as u8);
                if some == 4 && self.by_hand(p, a) { continue }
                let useful = match d.r.act[k].fx.first() { Some(Fx::PlayHidden) => m.hidden.is_some(), _ => true };
                if !d.r.act[k].combat && useful && !(ninja && !d.r.act[k].strike && d.r.act[k].cost.mv() > 0) && self.legal(p, a) {
                    out.push(a);
                    if some <= 4 || d.r.act[k].sac_other.is_some() { out.extend(self.repeats(p, m.id, k as u8)) }
                }
            }
            if d.types & CREATURE != 0 { best.push((self.creature_value(i), m.id)) }
        }
        for (i, &c) in q.gy.iter().enumerate() {
            for (k, a) in self.def(c).r.act.iter().enumerate() {
                let a2 = Action::GyAbility(i, k as u8);
                if a.zone == Zone::Graveyard && q.gy[..i].iter().all(|&x| x != c) && self.legal(p, a2) { out.push(a2) }
            }
        }
        if !instant {
            for k in crate::combo::ALL { if self.legal(p, Action::Combo(k)) && (some > 4 || k != crate::combo::Combo::Altar || self.altar_useful(p)) { out.push(Action::Combo(k)) } }
            // a copy into exile, by countering it
            if let Some(w) = self.deck(p).wish.filter(|w| !q.gone.contains(w)) {
                if let Some(i) = q.hand.iter().position(|&c| c == w) {
                    for j in 0..q.hand.len() { if j != i && self.legal(p, Action::SelfCounter(i, j)) { out.push(Action::SelfCounter(i, j)) } }
                }
            }
            best.sort_by(|a, b| b.0.total_cmp(&a.0));
            for m in self.bf.iter().filter(|m| m.ctrl == p && self.def(m.card).r.equip.is_some()) {
                for (_, t) in best.iter().take(if some > 4 { some } else { 3 }) {
                    let a = Action::Equip(m.id, *t);
                    if self.legal(p, a) { out.push(a) }
                }
            }
            for (i, &c) in q.hand.iter().enumerate() {
                if self.def(c).r.cycle.is_some() && !(ninja && q.land_drops <= 0) && self.legal(p, Action::Cycle(i)) { out.push(Action::Cycle(i)) }
            }
        }
        out
    }
    /// Every action with its gain over passing, best first. The gain includes what the mana left over can still buy:
    /// one card at a time, the biggest would always go first and strand the rest.
    pub fn ranked(&self, p: u8, acts: Vec<Action>) -> Vec<(f32, Action)> {
        let w = self.weights(p);
        let base = self.score(p, &w);
        // some plays only pay off in the attack right after
        let attacks = self.active == p && self.phase == Phase::Main1 && acts.iter().any(|&a| self.strikes(p, a));
        let after = |g: &Game| g.attack_values(&w).into_iter().map(|x| x.0).fold(f32::MIN, f32::max);
        let base2 = if attacks { after(self) } else { 0.0 };
        let tried: Vec<(f32, Action, Game)> = acts.into_iter().map(|a| {
            let mut g = self.probe();
            g.act(p, a);
            // a land that it found is played
            if self.on(p, 8) && self.active == p && self.phase != Phase::Combat && !g.over && g.pl[p as usize].land_drops > 0 {
                if let Some(&f) = g.land_options(p).first() { if !g.from_card(p, f).map_or(false, |c| g.returns_land(c)) { g.act(p, Action::Land(f)) } }
            }
            let v = if attacks && self.strikes(p, a) && !g.over && g.pl[p as usize].alive { after(&g) - base2 } else { g.score(p, &w) - base };
            (v, a, g)
        }).collect();
        let mut v: Vec<(f32, Action)> = if self.pl[p as usize].greedy || self.active != p {
            tried.iter().map(|t| (t.0, t.1)).collect()
        } else {
            // what each card in hand gains now; for those not castable yet, a typical gain for the cost
            let mut worth: Vec<(CardId, f32)> = vec![];
            for (gain, a, _) in &tried {
                if let Action::Cast(f, _) | Action::Aim(f, _) = a {
                    let c = self.from_card(p, *f).unwrap();
                    match worth.iter_mut().find(|x| x.0 == c) { Some(x) => x.1 = x.1.max(*gain), None => worth.push((c, *gain)) }
                }
            }
            let later = |c: CardId| {
                let d = self.def(c);
                if d.types & (LAND | INSTANT | SORCERY) != 0 || d.cost.x > 0 || self.never(p, c) { 0.0 } else { 0.8 * d.mv as f32 }
            };
            let value = |c: CardId| worth.iter().find(|x| x.0 == c).map_or_else(|| later(c), |x| x.1);
            let now = self.still_buys(p, &value);
            tried.iter().map(|(gain, a, g)| {
                let rest = if g.over || !g.pl[p as usize].alive { 0.0 } else { g.still_buys(p, &value) };
                // a play that is no good by itself (a ritual) must buy more than passing on it would
                (if *gain > EPS { gain + rest } else { (gain + rest - now).min(gain + rest) }, *a)
            }).collect()
        };
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v
    }
    /// A play to judge together with the attack that follows.
    fn strikes(&self, p: u8, a: Action) -> bool {
        match a {
            Action::Cast(f, _) => self.from_card(p, f).map_or(false, |c| self.def(c).r.strike),
            Action::Ability(id, k) => self.idx(id).map_or(false, |i| self.def(self.bf[i].card).r.act[k as usize].strike),
            _ => false,
        }
    }
    /// The most value that the mana still available pays for, among the cards in hand and the commander.
    fn still_buys(&self, p: u8, value: &dyn Fn(CardId) -> f32) -> f32 {
        let mana = self.mana_available(p).min(24) as usize;
        if mana == 0 { return 0.0 }
        let q = &self.pl[p as usize];
        let mut best = [0.0f32; 25];
        let mut from: Vec<(From, CardId)> = q.hand.iter().enumerate().map(|(i, &c)| (From::Hand(i), c)).collect();
        if let (true, Some(c)) = (q.cmd_zone, self.deck(p).commander) { from.push((From::Cmd, c)) }
        from.extend(q.exile.iter().enumerate().filter(|(_, e)| e.until >= self.turn && e.after <= self.turn).map(|(i, e)| (From::Exile(i), e.card)));
        for (f, c) in from {
            let v = value(c);
            if v <= EPS { continue }
            let k = self.spell_cost(p, c, f, 1).mv() as usize;
            for m in (k..=mana).rev() { best[m] = best[m].max(best[m - k] + v) }
        }
        0.9 * best[mana]
    }
    pub fn main_phase(&mut self) {
        let p = self.active;
        if self.is_human(p) { return self.human_main(p) }
        // with unbounded mana: the ability used last and how often in a row, and those used enough
        let (mut last, mut times, mut enough) = (Action::Pass, 0, vec![]);
        for _ in 0..80 {
            if self.over || !self.pl[p as usize].alive { return }
            // a land that returns another waits until that one's mana is spent
            let mut late = None;
            // chosen once a turn; new cards can bring a first land
            let planned = self.land.and_then(|c| self.find_land(p, c)).or_else(|| self.pick_land(p));
            self.land = planned.and_then(|f| self.from_card(p, f));
            // the land that completes the set is looked for before another one is played
            if let Some(a) = planned.and_then(|f| self.find_first(p, f)) {
                self.act(p, a);
                self.land = None;
                self.frame();
                continue;
            }
            if let Some(f) = planned {
                if !self.from_card(p, f).map_or(false, |c| self.returns_land(c)) {
                    self.act(p, Action::Land(f));
                    self.frame();
                    continue;
                }
                late = Some(Action::Land(f));
            }
            if self.burn_out(p, false) { return }
            // the hand may have changed
            if late.is_some() { late = self.land.and_then(|c| self.find_land(p, c)).map(Action::Land) }
            let mut acts = self.actions(p, false);
            acts.retain(|a| !enough.contains(a));
            if acts.is_empty() {
                let Some(l) = late else { return };
                self.act(p, l);
                self.frame();
                continue;
            }
            let r = self.ranked(p, acts);
            // (with unbounded mana it plays most of its cards anyway: no rollouts before each)
            let a = match self.mc.filter(|m| m.seats >> p & 1 == 1 && !self.pl[p as usize].infinite) {
                Some(mc) => self.mc_main(p, &r, mc),
                None => if r[0].0 > EPS { r[0].1 } else { Action::Pass },
            };
            let a = self.before_storm(p, a, &r).unwrap_or(a);
            match (a, late) {
                (Action::Pass, None) => return,
                (Action::Pass, Some(l)) => self.act(p, l),
                _ => self.act(p, a),
            }
            times = if a == last { times + 1 } else { 1 };
            last = a;
            // the rest at once, without weighing the same choice again each time
            if times == 3 && self.pl[p as usize].infinite && matches!(a, Action::Ability(..)) {
                for _ in 0..40 { if self.over || !self.legal(p, a) { break } self.act(p, a) }
                enough.push(a);
            }
            self.frame();
        }
    }
    /// Its abilities that find a land of p's set.
    fn maps<'a>(&'a self, p: u8, d: &'a Card) -> impl Iterator<Item = usize> + 'a {
        d.r.act.iter().enumerate().filter(move |(_, a)| matches!(&a.fx[..], [Fx::Fetch { f, hand: true, .. }] if self.deck(p).set.iter().any(|&c| self.fits(f, &self.card_view(c, p), p, 0)))).map(|x| x.0)
    }
    /// A storm spell waits for the other spells that leave enough mana for it.
    pub fn before_storm(&self, p: u8, a: Action, r: &[(f32, Action)]) -> Option<Action> {
        let Action::Cast(f, _) = a else { return None };
        let c = self.from_card(p, f).filter(|&c| self.def(c).r.storm)?;
        let first = r.iter().find(|x| x.1 == Action::Combo(crate::combo::Combo::Altar)).into_iter();
        first.chain(r.iter().filter(|x| x.0 > EPS)).map(|x| x.1).find(|&b| {
            if b == a || !matches!(b, Action::Cast(..) | Action::Aim(..) | Action::Combo(_)) { return false }
            let mut g = self.probe();
            g.act(p, b);
            !g.over && g.pl[p as usize].hand.iter().position(|&x| x == c).map_or(false, |h| g.legal(p, Action::Cast(From::Hand(h), 1)))
        })
    }
    /// One round of a loop that is ready to run as a whole.
    pub fn by_hand(&self, p: u8, a: Action) -> bool {
        let Action::Ability(id, k) = a else { return false };
        self.idx(id).map_or(false, |i| { let d = self.def(self.bf[i].card); d.altar_mana() > 0 && d.r.act[k as usize].sac_other.is_some() }) && self.altar_ready(p)
    }
    /// A search for a land of the set (Expedition Map) that can be paid for before the land `f` is played, if `f` isn't one itself.
    pub fn find_first(&self, p: u8, f: From) -> Option<Action> {
        let set = &self.deck(p).set;
        let missing = |c: CardId| set.contains(&c) && !self.bf.iter().any(|m| m.ctrl == p && m.card == c);
        if set.is_empty() || !self.on(p, 13) || self.from_card(p, f).map_or(true, |c| missing(c)) { return None }
        let q = &self.pl[p as usize];
        if q.hand.iter().any(|&c| missing(c)) || !q.library.iter().any(|&c| missing(c)) { return None }
        self.bf.iter().filter(|m| m.ctrl == p).flat_map(|m| self.maps(p, self.def(m.card)).map(|k| Action::Ability(m.id, k as u8)))
            .find(|&a| self.legal(p, a))
    }
    /// Several burn spells that together kill the opponent, whatever each is worth by itself. True if they did.
    fn burn_out(&mut self, p: u8, instant: bool) -> bool {
        if !self.on(p, 9) || self.depth > 0 || self.pl.len() != 2 { return false }
        let Some(&foe) = self.opps(p).first() else { return true };
        let burns = |g: &Game, c: CardId| g.def(c).r.spell.iter().any(|f| match f {
            Fx::Damage { to: Sel::AnyTarget | Sel::Opps, .. } => true,
            // metalcraft
            Fx::When { then, .. } => then.iter().any(|f| matches!(f, Fx::Damage { to: Sel::AnyTarget, .. })),
            _ => false,
        });
        for _ in 0..12 {
            let q = &self.pl[p as usize];
            if self.over || !q.alive { return self.over }
            let n = q.hand.iter().chain(&q.gy).filter(|&&c| burns(self, c)).count() as i32;
            // no single spell does more than about six
            if n < 1 || self.pl[foe as usize].life > 6 * n && self.mana_available(p) < self.pl[foe as usize].life { return false }
            let mut g = self.probe();
            g.face = true;
            let mut first = None;
            for _ in 0..12 {
                // paid with mana first, then with lands; the most damage for the mana first
                let mut best: Option<((bool, f32), Action)> = None;
                for a in g.actions(p, instant) {
                    let Action::Cast(f, x) = a else { continue };
                    let Some(c) = g.from_card(p, f) else { continue };
                    if !burns(&g, c) { continue }
                    let sac = g.def(c).r.alt.get((ALT - x).max(0) as usize).filter(|_| x <= ALT).map_or(false, |a| a.sac.is_some());
                    let mut h = g.probe();
                    let (life, mana) = (h.pl[foe as usize].life, h.mana_available(p));
                    h.act(p, a);
                    let dmg = if h.over { 99 } else { life - h.pl[foe as usize].life } as f32;
                    if dmg <= 0.0 { continue }
                    let v = (!sac, dmg / if sac { 1.0 } else { (mana - h.mana_available(p)).max(1) as f32 });
                    if best.as_ref().map_or(true, |b| v > b.0) { best = Some((v, a)) }
                }
                let Some((_, a)) = best else { break };
                first.get_or_insert(a);
                g.act(p, a);
                if g.over || !g.pl[foe as usize].alive { break }
            }
            if g.pl[foe as usize].alive && !g.over || !g.pl[p as usize].alive { return false }
            self.face = true;
            self.act(p, first.unwrap());
            self.face = false;
            self.frame();
        }
        self.over
    }
    pub fn returns_land(&self, c: CardId) -> bool {
        self.def(c).r.trig.iter().any(|t| t.fx.iter().any(|f| matches!(f, Fx::BounceLand)))
    }
    /// At the end of a turn, everyone but its player may use instants they have the mana for.
    pub fn end_step_instants(&mut self) {
        for p in self.opps(self.active) {
            if self.is_human(p) { self.human_end_step(p); continue }
            if self.burn_out(p, true) { return }
            for _ in 0..5 {
                if self.over || !self.pl[p as usize].alive || self.mana_available(p) == 0 { break }
                let r = self.ranked(p, self.actions(p, true));
                match r.first() {
                    Some(&(v, a)) if v > EPS => {
                        say!(self, " {} at the end of the turn:", self.name(p));
                        self.act(p, a);
                        self.frame()
                    }
                    _ => break,
                }
            }
        }
    }

    // ---- combat
    fn attack_options(&self) -> Vec<Vec<(u32, u8)>> {
        let p = self.active;
        let mine: Vec<usize> = (0..self.bf.len()).filter(|&i| self.can_attack(&self.bf[i])).collect();
        let mut out: Vec<Vec<(u32, u8)>> = vec![vec![]];
        if mine.is_empty() { return out }
        let opps = self.opps(p);
        let safe = |i: usize, q: u8| {
            let a = &self.bf[i];
            let d = self.def(a.card);
            if a.p <= 0 && d.trig_mask & 1 << Ev::AttackSelf as u32 == 0 { return false }
            !self.bf.iter().any(|b| b.ctrl == q && self.can_block(b, a.kw) && a.kw & INDESTRUCTIBLE == 0
                && (b.p >= a.t || b.kw & DEATHTOUCH != 0) && !(b.t <= a.p && b.kw & INDESTRUCTIBLE == 0 && self.def(b.card).mv > d.mv))
        };
        for &q in &opps {
            let s: Vec<(u32, u8)> = mine.iter().filter(|&&i| safe(i, q)).map(|&i| (self.bf[i].id, q)).collect();
            let a: Vec<(u32, u8)> = mine.iter().filter(|&&i| self.bf[i].p > 0).map(|&i| (self.bf[i].id, q)).collect();
            // the vigilant and the strongest only: keeps the rest home
            let mut half = s.clone();
            half.sort_by_key(|(id, _)| -self.bf[self.idx(*id).unwrap()].p);
            half.truncate(s.len().div_ceil(2));
            let w = self.bf.iter().filter(|m| m.ctrl == q && self.ty(m) & PLANESWALKER != 0).map(|m| m.charge).max();
            if let Some(mut left) = w {
                // everything at the planeswalker, or just enough of it
                let all: Vec<(u32, u8)> = s.iter().map(|x| (x.0, x.1 + PW)).collect();
                let mut some = s.clone();
                some.sort_by_key(|(id, _)| self.bf[self.idx(*id).unwrap()].p);
                for x in &mut some {
                    if left > 0 { left -= self.bf[self.idx(x.0).unwrap()].p; x.1 += PW }
                }
                for o in [all, some] { if !o.is_empty() && !out.contains(&o) { out.push(o) } }
            }
            for o in [s, a, half] { if !o.is_empty() && !out.contains(&o) { out.push(o) } }
        }
        if opps.len() > 1 && mine.len() > 1 {
            // each creature where it is safe, enough on the first player to kill, the rest on the next
            for (k, &q) in opps.iter().enumerate() {
                let mut left = self.pl[q as usize].life;
                let r = opps[(k + 1) % opps.len()];
                let mut o = vec![];
                let mut m = mine.clone();
                m.sort_by_key(|&i| -self.bf[i].p);
                for i in m {
                    if left > 0 && self.bf[i].p > 0 {
                        o.push((self.bf[i].id, q));
                        left -= self.bf[i].p;
                    } else if safe(i, r) { o.push((self.bf[i].id, r)) }
                }
                if left <= 0 && !out.contains(&o) { out.push(o) }
            }
            let spread: Vec<(u32, u8)> = mine.iter().filter_map(|&i| opps.iter().find(|&&q| safe(i, q)).map(|&q| (self.bf[i].id, q))).collect();
            if !out.contains(&spread) { out.push(spread) }
        }
        // what attacks each combat if able
        if mine.iter().any(|&i| self.bf[i].kw & MUST_ATTACK != 0) {
            for o in &mut out { self.force(o) }
            let all = std::mem::take(&mut out);
            for o in all { if !out.contains(&o) { out.push(o) } }
        }
        out
    }
    /// Adds the creatures that must attack.
    pub fn force(&self, o: &mut Vec<(u32, u8)>) {
        let Some(&q) = self.opps(self.active).first() else { return };
        for m in &self.bf { if m.kw & MUST_ATTACK != 0 && self.can_attack(m) && !o.iter().any(|x| x.0 == m.id) { o.push((m.id, q)) } }
    }
    /// Several uses at once of an ability that wants them (Pestilence).
    fn repeats(&self, p: u8, id: u32, k: u8) -> Vec<Action> {
        if !self.idx(id).map_or(false, |i| self.def(self.bf[i].card).r.act[k as usize].repeat) { return vec![] }
        (2..=6).map(|n| Action::Repeat(id, k, n)).take_while(|&a| self.legal(p, a)).collect()
    }
    /// The creature that -X/-X is spent on best.
    pub fn pick_shrink(&self, f: &Filter, n: i32, c: &Ctx) -> Option<usize> {
        let v = |i: usize| {
            let m = &self.bf[i];
            let s = if m.t - m.dmg <= n { self.perm_value(i) } else { 0.1 };
            if m.ctrl == c.ctrl { -s } else { s }
        };
        (0..self.bf.len()).filter(|&i| self.targetable(i, c.ctrl) && self.fits(f, &self.view(i), c.ctrl, c.src.id)).max_by(|&a, &b| v(a).total_cmp(&v(b)))
    }
    /// The n permanents that gain most from leaving and coming back.
    pub fn pick_blink(&self, f: &Filter, n: usize, c: &Ctx) -> Vec<u32> {
        let p = c.ctrl;
        let all: Vec<usize> = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && self.fits(f, &self.view(i), p, c.src.id)).collect();
        let w = self.weights(p);
        let mut seen: Vec<(CardId, bool, i32, f32)> = vec![];
        let mut v: Vec<(f32, u32)> = vec![];
        for i in all {
            let m = &self.bf[i];
            let known = seen.iter().find(|s| (s.0, s.1, s.2) == (m.card, m.tapped, m.counters)).map(|s| s.3);
            let x = known.unwrap_or_else(|| if self.depth >= 2 {
                // too deep to try: what does something as it enters
                (self.def(m.card).trig_mask & 1 << Ev::EnterSelf as u32 != 0) as u8 as f32 * 2.0 - if self.def(m.card).token { 9.0 } else { 0.0 }
            } else {
                let mut g = self.probe();
                g.blink(p, &[m.id]);
                g.settle();
                g.score(p, &w)
            });
            if known.is_none() { seen.push((m.card, m.tapped, m.counters, x)) }
            v.push((x, m.id));
        }
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.into_iter().take(n).map(|x| x.1).collect()
    }
    /// Every attack worth considering, with the score after it.
    fn attack_values(&self, w: &[f32; 4]) -> Vec<(f32, Vec<(u32, u8)>)> {
        let p = self.active;
        self.attack_options().into_iter().map(|o| {
            let mut g = self.probe();
            g.phase = Phase::Combat;
            if !o.is_empty() {
                g.combat(&o);
                for _ in 0..3 {
                    if g.extra_combat == 0 || g.over { break }
                    g.extra_combat -= 1;
                    let again: Vec<(u32, u8)> = o.iter().filter(|(id, q)| g.pl[(*q % PW) as usize].alive && g.idx(*id).map_or(false, |i| g.can_attack(&g.bf[i]))).copied().collect();
                    if again.is_empty() { break }
                    g.combat(&again);
                }
            }
            (g.score(p, w), o)
        }).collect()
    }
    pub fn choose_attacks(&mut self) -> Vec<(u32, u8)> {
        let p = self.active;
        let opts = self.attack_options();
        if opts.len() == 1 { return opts.into_iter().next().unwrap() }
        let w = self.weights(p);
        let mut r = self.attack_values(&w);
        r.sort_by(|a, b| b.0.total_cmp(&a.0));
        if let Some(mc) = self.mc.filter(|m| m.seats >> p & 1 == 1) { return self.mc_attack(p, r, mc) }
        r.swap_remove(0).1
    }
    pub fn choose_blocks(&self, q: u8, blocks: &mut [(u32, u8, Vec<u32>)]) {
        let mut free: Vec<usize> = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == q && self.can_block(&self.bf[i], 0)).collect();
        if free.is_empty() { return }
        // ten poison is twenty life
        let mut life = self.pl[q as usize].life;
        if blocks.iter().any(|b| b.1 == q && self.idx(b.0).map_or(false, |i| self.bf[i].kw & INFECT != 0)) { life = life.min(2 * (10 - self.pl[q as usize].poison)) }
        let lose = |i: usize| self.creature_value(i) + self.plan_loss(i)
            // it brings another artifact back
            - if self.def(self.bf[i].card).role & RETURNS != 0 && self.pl[self.bf[i].ctrl as usize].gy.iter().any(|&c| self.def(c).types & ARTIFACT != 0) { 1.5 } else { 0.0 };
        let hit = |m: &Perm| m.p.max(0) * if m.kw & DOUBLE != 0 { 2 } else { 1 };
        let hurt = |m: &Perm| if m.at_pw != 0 { 0 } else { hit(m) * if m.kw & INFECT != 0 { 2 } else { 1 } };
        let mut order: Vec<usize> = (0..blocks.len()).filter(|&k| blocks[k].1 == q).collect();
        order.sort_by_key(|&k| -hit(&self.bf[self.idx(blocks[k].0).unwrap()]));
        let mut incoming: i32 = order.iter().map(|&k| hurt(&self.bf[self.idx(blocks[k].0).unwrap()])).sum();
        // does x (alone, fighting y) kill y?
        let kills = |x: &Perm, y: &Perm| {
            let first = |m: &Perm| m.kw & (FIRST | DOUBLE) != 0;
            let raw = |x: &Perm, y: &Perm| y.kw & INDESTRUCTIBLE == 0 && y.kw >> PROT & self.colours(x) == 0 && x.p > 0 && (x.kw & DEATHTOUCH != 0 || hit(x) >= y.t - y.dmg);
            raw(x, y) && !(first(y) && !first(x) && raw(y, x))
        };
        // what these blockers keep from getting through: a trampler's damage beyond their toughness does
        let soak = |a: &Perm, by: &[usize]| if a.kw & TRAMPLE == 0 { hit(a) } else {
            by.iter().map(|&b| if a.kw & DEATHTOUCH != 0 { 1 } else { (self.bf[b].t - self.bf[b].dmg).max(0) }).sum::<i32>().min(hit(a))
        };
        let stops = |a: &Perm, by: &[usize]| if a.at_pw != 0 { 0 } else { soak(a, by) * if a.kw & INFECT != 0 { 2 } else { 1 } };
        for &k in &order {
            let ai = self.idx(blocks[k].0).unwrap();
            let a = &self.bf[ai];
            let saves = |by: &[usize]| self.life_value(life - (incoming - stops(a, by)).min(life - 1).max(0)) - self.life_value((life - incoming).max(0))
                + self.idx(a.at_pw).map_or(0.0, |w| 0.7 * soak(a, by).min(self.bf[w].charge) as f32);
            let av = 0.8 * self.creature_value(ai);
            let mut best: Option<(f32, Vec<usize>)> = None;
            if blockers_needed(a.kw) == 1 {
                for &b in &free {
                    let m = &self.bf[b];
                    if !self.can_block(m, a.kw) { continue }
                    let v = saves(&[b]) + if kills(m, a) { av } else { 0.0 } - if kills(a, m) { lose(b) + 0.3 } else { 0.0 };
                    if v > 0.0 && best.as_ref().map_or(true, |x| v > x.0) { best = Some((v, vec![b])) }
                }
            }
            if best.as_ref().map_or(true, |x| x.0 < av) && free.len() <= 14 && a.kw & THREE_BLOCKERS == 0 {
                for (n, &b) in free.iter().enumerate() {
                    for &c in &free[n + 1..] {
                        let (x, y) = (&self.bf[b], &self.bf[c]);
                        if !self.can_block(x, a.kw) || !self.can_block(y, a.kw) || a.kw & INDESTRUCTIBLE != 0 { continue }
                        let dead = x.p + y.p >= a.t - a.dmg || (x.kw | y.kw) & DEATHTOUCH != 0;
                        if !dead && a.kw & MENACE == 0 { continue }
                        let (vx, vy) = (lose(b) + 0.3, lose(c) + 0.3);
                        let loss = if a.kw & DEATHTOUCH != 0 && a.p >= 2 || hit(a) >= x.t + y.t { vx + vy }
                            else if hit(a) >= x.t.min(y.t) { (if a.p >= x.t { vx } else { 0.0 }).max(if a.p >= y.t { vy } else { 0.0 }) } else { 0.0 };
                        let v = saves(&[b, c]) + if dead { av } else { 0.0 } - loss;
                        if v > 0.0 && best.as_ref().map_or(true, |z| v > z.0) { best = Some((v, vec![b, c])) }
                    }
                }
            }
            if let Some((_, b)) = best {
                incoming -= stops(a, &b);
                free.retain(|x| !b.contains(x));
                blocks[k].2 = b.iter().map(|&i| self.bf[i].id).collect();
            }
        }
        // whoever connects takes the crown or the initiative: worth stopping every one of them, if that can be done
        let title = if self.monarch == Some(q) { 4.0 } else { 0.0 } + if self.initiative == Some(q) { 5.0 } else { 0.0 };
        if title > 0.0 {
            let (mut left, mut loss, mut more) = (free.clone(), 0.0, vec![]);
            let all = order.iter().all(|&k| {
                let a = &self.bf[self.idx(blocks[k].0).unwrap()];
                let by: Vec<usize> = blocks[k].2.iter().filter_map(|&b| self.idx(b)).collect();
                if a.at_pw != 0 || a.p <= 0 || !by.is_empty() && stops(a, &by) >= hurt(a) { return true }
                if !by.is_empty() || blockers_needed(a.kw) > 1 { return false }
                let cost = |b: usize| if kills(a, &self.bf[b]) { lose(b) } else { 0.0 } - if kills(&self.bf[b], a) { 0.8 * self.creature_value(self.idx(a.id).unwrap()) } else { 0.0 };
                let Some(b) = left.iter().copied().filter(|&b| self.can_block(&self.bf[b], a.kw) && stops(a, &[b]) >= hurt(a)).min_by(|&x, &y| cost(x).total_cmp(&cost(y))) else { return false };
                left.retain(|&x| x != b);
                loss += cost(b);
                more.push((k, b));
                true
            });
            // what one side loses the other gains
            if all && loss < 1.8 * title {
                for (k, b) in more {
                    let a = &self.bf[self.idx(blocks[k].0).unwrap()];
                    incoming -= hurt(a);
                    free.retain(|&x| x != b);
                    blocks[k].2 = vec![self.bf[b].id];
                }
            }
        }
        // still lethal: chump the biggest with the cheapest
        if incoming >= life {
            for &k in &order {
                if incoming < life || !blocks[k].2.is_empty() { continue }
                let a = &self.bf[self.idx(blocks[k].0).unwrap()];
                let need = blockers_needed(a.kw);
                let mut can: Vec<usize> = free.iter().copied().filter(|&b| self.can_block(&self.bf[b], a.kw)).collect();
                can.sort_by(|&x, &y| lose(x).total_cmp(&lose(y)));
                if can.len() < need { continue }
                can.truncate(need);
                incoming -= stops(a, &can);
                free.retain(|x| !can.contains(x));
                blocks[k].2 = can.iter().map(|&i| self.bf[i].id).collect();
            }
        }
        // still lethal through trample: more toughness in the way, if that saves the player
        if incoming >= life {
            let mut plan: Vec<(usize, Vec<usize>)> = order.iter().copied().filter(|&k| self.bf[self.idx(blocks[k].0).unwrap()].kw & TRAMPLE != 0)
                .map(|k| (k, blocks[k].2.iter().filter_map(|&b| self.idx(b)).collect())).collect();
            let of = |k: usize| &self.bf[self.idx(blocks[k].0).unwrap()];
            while incoming >= life {
                let mut best: Option<(i32, f32, usize, usize)> = None;
                for (j, (k, by)) in plan.iter().enumerate() {
                    let a = of(*k);
                    if by.is_empty() && blockers_needed(a.kw) > 1 { continue }
                    for &b in free.iter().filter(|&&b| self.can_block(&self.bf[b], a.kw)) {
                        let gain = stops(a, &[&by[..], &[b]].concat()) - stops(a, by);
                        if gain > 0 && best.map_or(true, |x| (gain, -lose(b)) > (x.0, x.1)) { best = Some((gain, -lose(b), j, b)) }
                    }
                }
                let Some((gain, _, j, b)) = best else { break };
                incoming -= gain;
                plan[j].1.push(b);
                free.retain(|&x| x != b);
            }
            if incoming < life {
                // and nobody who isn't needed for it
                for (k, by) in &mut plan {
                    let a = of(*k);
                    let mut all = by.clone();
                    all.sort_by(|&x, &y| lose(y).total_cmp(&lose(x)));
                    for b in all {
                        let less: Vec<usize> = by.iter().copied().filter(|&x| x != b).collect();
                        let back = stops(a, by) - stops(a, &less);
                        if incoming + back < life && (less.is_empty() || less.len() >= blockers_needed(a.kw)) {
                            incoming += back;
                            *by = less;
                        }
                    }
                }
                let ids: Vec<(usize, Vec<u32>)> = plan.into_iter().map(|(k, by)| (k, by.iter().map(|&i| self.bf[i].id).collect())).collect();
                for (k, by) in ids { blocks[k].2 = by }
            }
        }
    }
    /// Something that can turn a whole attack: a pump for the team in hand, or an untapped creature that pumps.
    fn team_trick(&self, p: u8) -> bool {
        self.pl[p as usize].hand.iter().any(|&c| self.def(c).r.combat && matches!(self.def(c).r.spell.first(), Some(Fx::Pump { to: Sel::Each(_), .. })))
            || self.bf.iter().any(|m| m.ctrl == p && !m.tapped && self.def(m.card).r.act.iter().any(|a| a.in_combat && a.tap && matches!(a.fx.first(), Some(Fx::Pump { to: Sel::Target(_), .. }))))
    }
    /// After blocks, p uses combat tricks and firebreathing while it helps (the attacker first, then the defenders).
    pub fn combat_tricks(&mut self, p: u8, blocks: &[(u32, u8, Vec<u32>)]) {
        if blocks.is_empty() || !self.pl[p as usize].alive { return }
        // a trial of an attack looks no further, except for what helps a whole attack
        if self.depth > 0 && !(self.depth == 1 && p == self.active && self.team_trick(p)) { return }
        let acts = |g: &Game| -> Vec<Action> {
            let mut v: Vec<Action> = g.bf.iter().filter(|m| m.ctrl == p).flat_map(|m| {
                let act = &g.def(m.card).r.act;
                (0..act.len()).filter(|&k| (act[k].combat || act[k].in_combat) && !matches!(act[k].fx.first(), Some(Fx::Pump { to: Sel::Target(_), .. })))
                    .flat_map(|k| std::iter::once(Action::Ability(m.id, k as u8)).chain(if g.is_human(p) && act[k].sac_other.is_none() { vec![] } else { g.repeats(p, m.id, k as u8) })).collect::<Vec<_>>()
            }).collect();
            let fighting: Vec<u32> = blocks.iter().flat_map(|(a, _, b)| b.iter().chain([a])).copied()
                .filter(|&id| g.idx(id).map_or(false, |i| g.bf[i].ctrl == p)).collect();
            let q = &g.pl[p as usize];
            for m in g.bf.iter().filter(|m| m.ctrl == p) {
                for (k, a) in g.def(m.card).r.act.iter().enumerate() {
                    if (a.combat || a.in_combat) && matches!(a.fx.first(), Some(Fx::Pump { to: Sel::Target(_), .. })) { v.extend(fighting.iter().map(|&t| Action::AbilityAt(m.id, k as u8, t))) }
                }
            }
            for (i, &c) in q.hand.iter().enumerate() {
                let d = g.def(c);
                if d.r.ninjutsu.is_some() && !q.hand[..i].contains(&c) { v.extend(g.unblocked.iter().map(|&t| Action::Ninja(i, t))) }
                if d.r.combat && !q.hand[..i].contains(&c) && matches!(d.r.spell.first(), Some(Fx::Pump { to: Sel::Each(_), .. })) {
                    // the whole team: no target
                    v.push(Action::Cast(From::Hand(i), 1));
                    v.extend((0..d.r.alt.len() as i32).map(|k| Action::Cast(From::Hand(i), ALT - k)));
                    continue;
                }
                if d.types & INSTANT == 0 || !(d.r.combat || d.r.sac_cost.is_some()) || q.hand[..i].contains(&c) { continue }
                v.extend(fighting.iter().map(|&id| Action::Aim(From::Hand(i), id)));
            }
            v.retain(|&a| g.legal(p, a));
            v
        };
        let w = self.weights(p);
        let after = |g: &Game, a: Action| {
            let mut g = g.probe();
            g.act(p, a);
            g.combat_damage(blocks);
            g.score(p, &w)
        };
        if self.is_human(p) {
            return self.human_tricks(p, acts, |g, a| {
                let v: Vec<f32> = a.iter().map(|&a| after(g, a)).collect();
                let b = (0..a.len()).fold(0, |b, k| if v[k] > v[b] { k } else { b });
                if v[b] > v[0] + 0.01 { b } else { 0 }
            })
        }
        for _ in 0..40 {
            let v = acts(self);
            if v.is_empty() || self.over { return }
            let base = after(self, Action::Pass);
            let best = v.into_iter().map(|a| (after(self, a), a)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            if best.0 <= base + 0.01 { return }
            self.act(p, best.1);
        }
    }

    // ---- Monte Carlo
    /// A copy for a playout: what p can't see is reshuffled.
    fn determinized(&self, p: u8, seed: u64) -> Game {
        let mut g = self.shallow();
        g.mc = None;
        g.hidden = true;
        g.rng = Rng(seed);
        for q in self.opps(p) {
            let q = &mut g.pl[q as usize];
            let n = q.hand.len();
            q.library.append(&mut q.hand);
            q.known = 0;
            for _ in 0..n {
                let k = g.rng.below(q.library.len());
                let c = q.library.swap_remove(k);
                q.hand.push(c);
            }
        }
        g
    }
    /// p's share of the position: 1 for a win, 0 when out.
    fn outcome(&self, p: u8) -> f32 {
        if !self.pl[p as usize].alive { return 0.0 }
        if self.over { return 1.0 }
        let f = |q: u8| (self.own(q) - self.danger(q)).max(1.0).powi(2);
        f(p) / (0..self.pl.len() as u8).filter(|&q| self.pl[q as usize].alive).map(f).sum::<f32>()
    }
    fn playout(mut self, p: u8, rounds: u32) -> f32 {
        let end = self.turn + rounds * self.pl.iter().filter(|q| q.alive).count() as u32;
        self.finish_turn();
        while !self.over && self.pl[p as usize].alive && self.turn < end {
            self.begin_turn();
            self.finish_turn();
        }
        self.outcome(p)
    }
    /// The option with the best mean outcome; every option meets the same hidden cards.
    fn mc_best(&mut self, p: u8, n: usize, mc: Mc, start: impl Fn(&mut Game, usize)) -> usize {
        if n == 1 { return 0 }
        let seed = self.rng.next();
        if let Some(k) = self.taped() { return k.min(n - 1) }
        let mut sum = vec![0.0f64; n];
        let mut live = vec![true; n];
        for r in 0..mc.rollouts {
            for k in 0..n {
                if !live[k] { continue }
                let mut g = self.determinized(p, seed.wrapping_add(r as u64 * 0x9E37));
                start(&mut g, k);
                sum[k] += g.playout(p, mc.rounds) as f64;
            }
            // drop what is clearly behind
            if r % 16 == 15 {
                let top = (0..n).filter(|&k| live[k]).map(|k| sum[k]).fold(f64::MIN, f64::max) / (r + 1) as f64;
                for k in 0..n {
                    if live[k] && top - sum[k] / (r + 1) as f64 > 0.6 / ((r + 1) as f64).sqrt() { live[k] = false }
                }
                if live.iter().filter(|&&x| x).count() == 1 { break }
            }
        }
        // ties go to the default pilot's order
        let b = (0..n).filter(|&k| live[k]).fold(None, |b: Option<usize>, k| match b { Some(j) if sum[j] >= sum[k] => Some(j), _ => Some(k) });
        self.record(b.unwrap());
        b.unwrap()
    }
    fn mc_main(&mut self, p: u8, r: &[(f32, Action)], mc: Mc) -> Action {
        let mut opts: Vec<Action> = r.iter().filter(|x| x.0 > -4.0).take(mc.top - 1).map(|x| x.1).collect();
        let at = r.iter().take(opts.len()).filter(|x| x.0 > EPS).count();
        opts.insert(at, Action::Pass);
        let o = opts.clone();
        let k = self.mc_best(p, opts.len(), mc, move |g, k| {
            if o[k] == Action::Pass { g.phase = if g.phase == Phase::Main1 { Phase::Combat } else { Phase::Main2 }; g.passed = g.phase == Phase::Main2; g.empty_pools() }
            else { g.act(p, o[k]) }
        });
        if k != 0 && self.human.is_none() { say!(self, "  [MC prefers {} over {}]", self.show(p, opts[k]), self.show(p, opts[0])) }
        opts[k]
    }
    fn mc_attack(&mut self, p: u8, mut r: Vec<(f32, Vec<(u32, u8)>)>, mc: Mc) -> Vec<(u32, u8)> {
        let none = r.iter().position(|x| x.1.is_empty()).unwrap_or(0);
        if none >= mc.top { r.swap(none, mc.top - 1) }
        r.truncate(mc.top);
        let o: Vec<Vec<(u32, u8)>> = r.iter().map(|x| x.1.clone()).collect();
        let k = self.mc_best(p, r.len(), mc, move |g, k| {
            g.combats(Some(o[k].clone()));
            g.empty_pools();
            g.phase = Phase::Main2;
        });
        if k != 0 && self.human.is_none() { say!(self, "  [MC changes the attack]") }
        r.swap_remove(k).1
    }
    fn show(&self, p: u8, a: Action) -> String {
        let n = |id: u32| self.idx(id).map_or("?", |i| self.def(self.bf[i].card).name.as_str());
        match a {
            Action::Pass => "passing".into(),
            Action::Combo(k) => format!("{k:?}"),
            Action::GyAbility(k, _) => format!("{} in the graveyard", self.def(self.pl[p as usize].gy[k]).name),
            Action::SelfCounter(..) => "countering its own spell".into(),
            Action::Land(f) | Action::Cast(f, _) | Action::Aim(f, _) | Action::Double(_, f) => self.from_card(p, f).map_or("?".into(), |c| self.def(c).name.clone()),
            Action::Ability(id, _) => format!("{}'s ability", n(id)),
            Action::Repeat(id, _, k) => format!("{}'s ability {k} times", n(id)),
            Action::AbilityAt(id, _, t) => format!("{}'s ability on {}", n(id), n(t)),
            Action::Ninja(h, t) => format!("{} in place of {}", self.def(self.pl[p as usize].hand[h]).name, n(t)),
            Action::Bestow(f, t, _) => format!("{} on {}", self.from_card(p, f).map_or("?", |c| self.def(c).name.as_str()), n(t)),
            Action::Equip(e, t) => format!("{} on {}", n(e), n(t)),
            Action::Cycle(h) => format!("cycling {}", self.def(self.pl[p as usize].hand[h]).name),
        }
    }

    /// What decides whether an opening hand is worth keeping: its lands, and the spells of three mana or less whose
    /// colours those lands give.
    pub fn hand_shape(&self, hand: &[CardId]) -> (usize, usize) {
        let mut have = 0u8;
        let mut lands = 0;
        // for one mana it is a land, once there is another one
        let finder = |d: &Card| d.r.landcycle.is_some() && d.r.cycle.map_or(false, |k| k.mv() == 1);
        let first = hand.iter().any(|&c| self.def(c).types & LAND != 0);
        for &c in hand {
            let d = self.def(c);
            if d.types & LAND == 0 {
                if first && finder(d) { lands += 1 }
                continue;
            }
            lands += 1;
            for a in &d.r.mana { for (k, x) in COLORS.iter().enumerate() { if a.c == "any" || a.c.contains(*x) { have |= 1 << k } } }
            // a land that fetches one
            if d.r.act.iter().any(|a| a.fx.iter().any(|f| matches!(f, Fx::Fetch { .. }))) { have = 31 }
        }
        let early = hand.iter().filter(|&&c| {
            let d = self.def(c);
            d.types & LAND == 0 && !finder(d) && d.mv <= 3 && (0..5).all(|k| d.cost.c[k] == 0 || have >> k & 1 == 1)
        }).count();
        (lands, early)
    }
    /// Is this hand worth more than a mulligan? `down`: cards that went to the bottom.
    pub fn keeps(&self, p: u8, hand: &[CardId], down: usize) -> bool {
        let (lands, early) = self.hand_shape(hand);
        let q = &self.pl[p as usize];
        if q.land_count { return (2..=5).contains(&lands) }
        match &self.db.decks[q.deck as usize].keep {
            Some(t) if self.pl.len() == 2 => {
                // the table is good to about 1.5 points: an unusual number of lands must be clearly better than a mulligan
                let bar = if (2..=4).contains(&lands) { 0.0 } else { 2.0 };
                t[(p != 0) as usize][down.min(2)][lands][early.min(5)] >= bar
            }
            _ => (3..=4).contains(&lands) || (lands == 5 && early >= 2) || (lands == 2 && early >= 3),
        }
    }
    /// The card to put on the bottom after a mulligan: a land beyond the third (the colour there is most of), or else
    /// the spell that is hardest to cast.
    pub fn to_the_bottom(&self, hand: &[CardId]) -> usize {
        let (lands, _) = self.hand_shape(hand);
        let same = |c: CardId| hand.iter().filter(|&&x| x == c).count();
        let is_land = |k: usize| self.def(hand[k]).types & LAND != 0;
        if lands > 3 || lands == hand.len() { return (0..hand.len()).filter(|&k| is_land(k)).max_by_key(|&k| same(hand[k])).unwrap() }
        (0..hand.len()).filter(|&k| !is_land(k)).max_by_key(|&k| (if self.def(hand[k]).r.landcycle.is_some() { 0 } else { self.def(hand[k]).mv }, same(hand[k]))).unwrap()
    }
    /// London mulligans: seven new cards, then one to the bottom for each mulligan. The first is free with more than two players.
    pub fn mulligans(&mut self) {
        for p in 0..self.pl.len() as u8 { self.mulligan(p, None) }
    }
    /// Seven new cards, `down` of them put aside for the bottom: (hand, bottom, library).
    pub fn deal(&mut self, p: u8, down: usize) -> (Vec<CardId>, Vec<CardId>, Vec<CardId>) {
        let q = &mut self.pl[p as usize];
        q.library.append(&mut q.hand);
        let mut lib = std::mem::take(&mut q.library);
        self.rng.shuffle(&mut lib);
        let mut hand = lib.split_off(lib.len() - 7);
        let bottom = (0..down).map(|_| hand.remove(self.to_the_bottom(&hand))).collect();
        (hand, bottom, lib)
    }
    /// Deals until the hand has this shape (to measure what such a hand is worth).
    pub fn deal_shape(&mut self, p: u8, down: usize, shape: (usize, usize)) {
        loop {
            let (hand, bottom, lib) = self.deal(p, down);
            let (l, e) = self.hand_shape(&hand);
            let q = &mut self.pl[p as usize];
            q.library = bottom;
            q.library.extend(lib);
            q.hand = hand;
            if (l, e.min(5)) == shape { return }
        }
    }
    /// `force`: exactly this many mulligans (to measure what a hand is worth).
    pub fn mulligan(&mut self, p: u8, force: Option<usize>) {
        if self.over { return }
        if self.is_human(p) { return self.human_mulligan(p) }
        for k in 0..4 {
            let down = k - (self.pl.len() > 2 && k > 0) as usize;
            let (hand, bottom, mut lib) = self.deal(p, down);
            let stop = match force { Some(n) => k == n, None => k == 3 || self.keeps(p, &hand, down) };
            if self.human.is_some() {
                // a person does not hear what their opponent holds
                say!(self, "{} {}", self.name(p), if stop { format!("keeps {} cards", 7 - down) } else { "mulligans".into() });
            } else if self.log.is_some() {
                let list = |v: &[CardId]| v.iter().map(|&c| self.def(c).name.clone()).collect::<Vec<_>>().join(", ");
                let (shown, down) = (list(&hand), list(&bottom));
                say!(self, "{} {}: {shown}{}", self.name(p), if stop { "keeps" } else { "mulligans" }, if down.is_empty() { String::new() } else { format!(" (bottom: {down})") });
            }
            for c in bottom { lib.insert(0, c) }
            self.pl[p as usize].hand = hand;
            self.pl[p as usize].library = lib;
            if stop { return }
        }
    }
}
