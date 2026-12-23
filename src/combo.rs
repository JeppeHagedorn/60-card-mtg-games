//! Loops, played as the shortcut a player would announce. The engine has no stack, so it checks that every piece is
//! really there (cards, zones, mana, colours), lets the opponents counter, and applies the outcome.
use crate::db::*;
use crate::game::*;
use crate::say;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combo {
    /// A "copy target spell" that is itself copied while a spell is on the stack: the copy copies the original, for ever.
    /// Ral, Storm Conduit deals 1 each time.
    CopyLoop,
    /// Freed from the Real on a creature that taps for blue and more.
    InfiniteMana,
    /// Doorkeeper with Freed from the Real and unbounded mana: the opponents' libraries.
    MillOut,
    /// Whispers of the Muse with buyback and unbounded blue mana: all cards but a few.
    DrawOut,
    /// Two Myr Retrievers and Ashnod's Altar: one is sacrificed for two mana and returns the other, which costs two.
    /// Unbounded casts and deaths; with Golem Foundry in play unbounded colourless mana too.
    Altar,
    /// What the running loop is for: Pactdoll Terror drains, Golem Foundry makes an army.
    AltarPays,
}
pub const ALL: [Combo; 6] = [Combo::CopyLoop, Combo::InfiniteMana, Combo::MillOut, Combo::DrawOut, Combo::Altar, Combo::AltarPays];

impl Game {
    fn castable(&self, p: u8) -> Vec<(From, CardId)> {
        let q = &self.pl[p as usize];
        let is = |c: CardId| self.def(c).types & (INSTANT | SORCERY) != 0;
        let mut v: Vec<(From, CardId)> = q.hand.iter().enumerate().map(|(i, &c)| (From::Hand(i), c)).filter(|x| is(x.1)).collect();
        v.extend(q.gy.iter().enumerate().map(|(i, &c)| (From::Gy(i), c)).filter(|x| is(x.1) && self.def(x.1).r.flashback.is_some()));
        v
    }
    /// The cheapest payable set of spells that starts the loop, first cast first, and whether Ral's -2 is needed.
    /// `S` is any instant or sorcery, `G` one with a lingering copy effect, `C` a copier. The loop runs if
    /// C is copied (an active Pyromancer Ascension, or a G resolved over S) or if a second C targets the first:
    /// S C (Ascension) | S G C | G C (G itself copied: Ral's -2 or an effect already waiting) | S C C.
    fn copy_loop(&self, p: u8) -> Option<(Vec<(From, CardId)>, bool)> {
        let all = self.castable(p);
        let cs: Vec<_> = all.iter().copied().filter(|x| self.def(x.1).r.copier).collect();
        if cs.is_empty() { return None }
        let gs: Vec<_> = all.iter().copied().filter(|x| self.def(x.1).r.linger).collect();
        // on the stack before the loop starts: must be castable by itself (a counterspell needs a target)
        let ss: Vec<_> = all.iter().copied().filter(|x| !self.def(x.1).r.copier && !self.def(x.1).r.combat && self.legal(p, Action::Cast(x.0, 1))
            && self.def(x.1).r.discard_cost == 0 && !self.def(x.1).r.spell.iter().any(|f| matches!(f, Fx::Counter { .. }))).collect();
        let mut lines: Vec<(Vec<(From, CardId)>, bool)> = vec![];
        let ral = self.bf.iter().any(|m| m.ctrl == p && !m.loy_used && self.def(m.card).r.act.iter()
            .any(|a| a.loyalty.map_or(false, |n| m.charge + n >= 0) && matches!(a.fx[..], [Fx::Linger])));
        for &c in &cs {
            if self.active_copiers(p) > 0 { for &s in &ss { lines.push((vec![s, c], false)) } }
            for &g in &gs {
                if self.pl[p as usize].copies > 0 { lines.push((vec![g, c], false)) } else if ral { lines.push((vec![g, c], true)) }
                for &s in &ss { if s.0 != g.0 { lines.push((vec![s, g, c], false)) } }
            }
            for &d in &cs { if c.0 != d.0 { for &s in &ss { lines.push((vec![s, c, d], false)) } } }
        }
        lines.into_iter().map(|l| (self.total(p, &l.0), l)).filter(|(k, _)| self.can_pay(p, k, None, 0)).min_by_key(|(k, _)| k.mv()).map(|x| x.1)
    }
    fn total(&self, p: u8, l: &[(From, CardId)]) -> Cost {
        let mut t = Cost::default();
        for &(f, c) in l {
            let k = self.spell_cost(p, c, f, 1);
            for i in 0..5 { t.c[i] += k.c[i] }
            t.g += k.g;
        }
        t
    }
    /// Something that profits from every copy: Ral wins at once, a Quandrix Pledgemage grows.
    fn copy_payoff(&self, p: u8) -> bool {
        self.bf.iter().any(|m| m.ctrl == p && self.def(m.card).r.trig.iter().any(|t| t.on == Ev::Copy))
    }
    /// The permanent that Freed from the Real untaps with profit, and the colours of the profit.
    pub fn untapper(&self, p: u8) -> Option<(usize, u8)> {
        for a in &self.bf {
            if a.ctrl != p { continue }
            let Some(u) = &self.def(a.card).r.untaps else { continue };
            let Some(i) = self.idx(a.attached) else { continue };
            if let Some(k) = self.profit(p, i, u) { return Some((i, k)) }
        }
        None
    }
    /// The colours of unbounded mana that a permanent gives if it untaps for `u`.
    pub fn profit(&self, p: u8, i: usize, u: &Cost) -> Option<u8> {
        let m = &self.bf[i];
        if m.ctrl != p { return None }
        let c = (0..5).find(|&c| u.c[c] > 0)?;
        self.def(m.card).r.mana.iter().find_map(|a| {
            let n = a.count.as_ref().map_or(a.n, |k| self.num(k, &self.ctx(p, self.view(i))));
            let mask = if a.c == "any" { self.deck(p).colors } else { a.c.chars().filter_map(|x| COLORS.iter().position(|y| *y == x)).fold(0, |k, b| k | 1 << b) };
            // a bounce land's profit is the other colour only
            (n >= 2 && mask >> c & 1 == 1 && !a.sac && !a.uncounter).then_some(if a.both { mask & !(1 << c) } else { mask })
        })
    }
    /// In how many of p's own turns the untap loop can start (0: this turn), by the quickest route: the pieces in hand and in
    /// play, the mana of each turn, summoning sickness, and for a missing piece the usual wait until it is drawn.
    /// `skip`: a permanent to leave out.
    pub fn combo_eta(&self, p: u8, skip: Option<usize>) -> f32 {
        const FAR: f32 = 14.0;
        let q = &self.pl[p as usize];
        let mine: Vec<usize> = (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && Some(i) != skip).collect();
        let now = self.active == p && self.phase != Phase::Combat;
        let first = if now { 0 } else { 1 };
        // kinds of card
        let aura = |d: &Card| d.r.untaps.is_some();
        let double = |d: &Card| d.types & LAND != 0 && d.r.mana.iter().any(|a| a.both);
        let counter = |d: &Card| d.types & CREATURE != 0 && d.r.mana.iter().any(|a| a.count.is_some());
        let wakes = |d: &Card| d.types & CREATURE != 0 && d.r.trig.iter().any(|t| t.fx.iter().any(|f| matches!(f, Fx::Choose { of } if of.iter().flatten().any(|f| matches!(f, Fx::Awaken)))));
        let held = |f: &dyn Fn(&Card) -> bool| q.hand.iter().filter(|&&c| f(self.def(c))).count();
        // turns until one of these is drawn
        let wait = |f: &dyn Fn(&Card) -> bool| {
            let k = q.library.iter().filter(|&&c| f(self.def(c))).count();
            if k == 0 { FAR } else { ((q.library.len() + 1) as f32 / (k + 1) as f32).min(FAR) }
        };
        let have = |f: &dyn Fn(&Card) -> bool| if held(f) > 0 { 0.0 } else { wait(f) };
        // the mana of a coming turn, with a land each turn while there are any
        let lands = held(&|d| d.types & LAND != 0) as f32;
        let base: i32 = mine.iter().map(|&i| self.mana_at(&self.bf[i])).sum();
        let left = self.mana_available(p) as f32;
        let mana = |t: i32| {
            if t == 0 { return left + (q.land_drops > 0 && lands > 0.0) as u8 as f32 }
            let drops = t as f32 + (now && q.land_drops > 0) as u8 as f32;
            base as f32 + drops.min(lands) + 0.4 * (drops - lands).max(0.0)
        };
        let paid = |from: f32, need: f32| {
            let mut t = (from.ceil() as i32).max(first);
            while t < FAR as i32 && mana(t) < need { t += 1 }
            t as f32
        };
        let ready = |i: usize| { let m = &self.bf[i]; if (m.sick && m.kw & HASTE == 0) || m.tapped { 1.0f32.max(first as f32) } else { first as f32 } };
        let worn = |i: usize| self.bf.iter().any(|a| a.ctrl == p && a.attached == self.bf[i].id && aura(self.def(a.card)));
        let a = have(&aura);
        let mut best = FAR;
        // a source in play
        let walls = mine.iter().filter(|&&i| self.bf[i].kw & DEFENDER != 0).count();
        for &i in &mine {
            let d = self.def(self.bf[i].card);
            let t = if double(d) && self.bf[i].awake { ready(i) } else if counter(d) {
                // it needs a second defender
                if walls >= 2 { ready(i) } else { ready(i).max(paid(have(&|d| d.kw & DEFENDER != 0), 3.0)) }
            } else { continue };
            best = best.min(if worn(i) { t } else { t.max(paid(a, 3.0)) });
        }
        // the creature that makes the mana, still to be cast
        let t = paid(have(&counter), 3.0) + 1.0;
        let t = if walls >= 1 || held(&|d| d.kw & DEFENDER != 0 && !counter(d)) > 0 { t } else { t.max(have(&|d| d.kw & DEFENDER != 0 && !counter(d)) + 1.0) };
        best = best.min(t.max(paid(a, 3.0)));
        // a land that gives two, to be awakened
        let l = if mine.iter().any(|&i| double(self.def(self.bf[i].card)) && !self.bf[i].awake) { 0.0 } else { have(&double) };
        let t = paid(have(&wakes).max(l), 3.0);
        best = best.min(if mana(t as i32) >= 6.0 { t.max(paid(a, 3.0)) } else { (t + 1.0).max(paid(a, 3.0)) });
        best
    }
    /// What the untap loop is worth to p before it runs: the settings' `plan`, less for every turn it is away, and less without a use for the mana.
    pub fn combo_plan(&self, p: u8) -> f32 { self.plan_without(p, None) }
    /// The Altar loop's pieces: the one that sacrifices in play, the creatures in play, and those in hand or graveyard.
    fn altar(&self, p: u8) -> Option<(usize, Vec<usize>, usize)> {
        let (o, r) = self.deck(p).altar?;
        let on = |c: CardId| (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && self.bf[i].card == c).collect::<Vec<_>>();
        let q = &self.pl[p as usize];
        Some((*on(o).first()?, on(r), q.hand.iter().chain(&q.gy).filter(|&&c| c == r).count()))
    }
    /// The Altar loop runs: everything is there.
    pub fn altar_ready(&self, p: u8) -> bool {
        self.altar(p).map_or(false, |(_, r, more)| !r.is_empty() && r.len() + more >= 2)
    }
    /// Does running the loop do p any good now? A Foundry gives Golems, and they give mana; a drain wins; storm counts the casts.
    pub fn altar_useful(&self, p: u8) -> bool {
        self.bf.iter().any(|m| m.ctrl == p && self.def(m.card).role & PAYS != 0)
            || self.pl[p as usize].hand.iter().any(|&c| self.def(c).r.storm && self.can_pay(p, &self.def(c).cost, Some(&self.card_view(c, p)), 0))
    }
    /// Is there something for the running loop to do, and what: the drain or the army still missing.
    fn altar_pays(&self, p: u8) -> Option<(usize, i32)> {
        let mine = |f: &dyn Fn(&Card) -> bool| (0..self.bf.len()).find(|&i| self.bf[i].ctrl == p && f(self.def(self.bf[i].card)));
        if let Some(i) = mine(&|d| d.drains()) { return Some((i, 0)) }
        let i = mine(&|d| d.foundry().is_some())?;
        let Fx::Token { name, .. } = &self.def(self.bf[i].card).foundry()?.fx[0] else { return None };
        let c = self.db.index[name];
        // enough to win next turn through every blocker, and to stay alive until then
        let need: i32 = self.opps(p).iter().map(|&o| 4 + (self.pl[o as usize].life.max(0) / self.def(c).p.max(1)).min(12)
            + self.bf.iter().filter(|m| m.ctrl == o && self.ty(m) & CREATURE != 0).count() as i32).sum();
        let more = need.min(24) - self.bf.iter().filter(|m| m.ctrl == p && m.card == c).count() as i32;
        (more > 0).then_some((i, more))
    }
    /// The Altar loop in turns, as `combo_eta`: what is missing has to be drawn, the rest has to be paid for.
    /// `extra`: a card to count as if in hand.
    fn altar_eta(&self, p: u8, skip: Option<usize>, extra: Option<CardId>) -> f32 {
        const FAR: f32 = 16.0;
        let Some((o, r)) = self.deck(p).altar else { return FAR };
        let q = &self.pl[p as usize];
        // how many of each role: in play, in hand, in the library
        let count = |v: &mut dyn Iterator<Item = CardId>| v.fold([0usize; 5], |mut n, c| {
            let k = self.def(c).role;
            if k != 0 { for (i, n) in n.iter_mut().enumerate() { *n += (k >> i & 1) as usize } }
            n
        });
        let on = count(&mut (0..self.bf.len()).filter(|&i| self.bf[i].ctrl == p && Some(i) != skip).map(|i| self.bf[i].card));
        let held = count(&mut q.hand.iter().copied().chain(extra));
        let lib = count(&mut q.library.iter().copied());
        const O: usize = 0;
        const R: usize = 1;
        const F: usize = 2;
        const P: usize = 3;
        // the wait for n of k cards; the deck sees about two cards a turn
        let wait = |k: usize, n: usize| if n == 0 { 0.0 } else if k < n { FAR } else { (n as f32 * (q.library.len() + 1) as f32 / (k + 1) as f32 / 1.8).min(FAR) };
        let (mut need, mut waits) = (0, vec![]);
        if on[O] == 0 { need += self.def(o).mv; if held[O] == 0 { waits.push(wait(lib[O], 1)) } }
        // a storm spell is not the end of the game, but nearly
        if on[P] == 0 { need += 3; if held[P] == 0 { let w = wait(lib[P], 1); waits.push(if held[4] > 0 { w.min(3.0) } else { w }) } }
        let dead = q.gy.iter().filter(|&&c| c == r).count() + skip.map_or(false, |i| self.bf[i].card == r) as usize;
        // one that searches for the creature
        let find = if lib[R] > 0 { held[F] } else { 0 };
        if on[R] == 0 { need += self.def(r).mv }
        // two of them, one of those in play or castable
        let lack = (2usize.saturating_sub(on[R] + held[R] + dead)).max((on[R] + held[R] == 0) as usize);
        need += 4 * lack.min(find) as i32;
        waits.push(wait(lib[R] + lib[F], lack.saturating_sub(find)));
        waits.sort_by(|a, b| b.total_cmp(a));
        let drawn = waits[0] + 0.4 * waits[1..].iter().sum::<f32>();
        let now = self.active == p && self.phase != Phase::Combat;
        let lands = q.hand.iter().filter(|&&c| self.def(c).types & LAND != 0).count() as f32;
        let base: i32 = self.bf.iter().filter(|m| m.ctrl == p).map(|m| self.mana_at(m)).sum();
        let mut sum = if now { self.mana_available(p) as f32 } else { 0.0 };
        let (mut t, mut before) = (0.0f32, 0.0);
        while sum < need as f32 && t < FAR {
            before = sum;
            t += 1.0;
            sum += (base as f32 + t.min(lands) + 0.4 * (t - lands).max(0.0)).max(0.5);
        }
        // part of a turn's mana, so that every piece paid for counts
        if t > 0.0 && sum > before { t -= 0.5 * (sum - need as f32) / (sum - before) }
        if !now { t = t.max(1.0) }
        (drawn.max(t) + 0.3 * drawn.min(t)).min(FAR)
    }
    pub fn altar_plan(&self, p: u8, skip: Option<usize>, extra: Option<CardId>) -> f32 {
        // twice Bant's: this loop is all the deck has (measured: 1, 2 and 4 times gave 36.4, 38.5 and 38.7 against the field)
        2.0 * self.set.plan * self.set.delay.powf(1.5 * self.altar_eta(p, skip, extra))
    }
    fn plan_without(&self, p: u8, skip: Option<usize>) -> f32 {
        if self.deck(p).altar.is_some() { return self.altar_plan(p, skip, None) }
        if !self.deck(p).loops { return 0.0 }
        let q = &self.pl[p as usize];
        let held = |f: &dyn Fn(&Card) -> bool| q.hand.iter().filter(|&&c| f(self.def(c))).count();
        let mut o = self.bf.iter().filter(|m| m.ctrl == p && self.def(m.card).r.toughness_dmg).count() as f32
            + 0.8 * held(&|d| d.r.toughness_dmg || d.r.buyback.is_some()) as f32 + 0.5 * held(&|d| d.cost.x > 0) as f32;
        let auras = held(&|d| d.r.untaps.is_some());
        if auras > self.untapper(p).is_none() as usize && (0..self.bf.len()).any(|i| self.bf[i].ctrl == p && self.mills(i)) { o += 0.8 }
        self.set.plan * self.set.delay.powf(self.combo_eta(p, skip)) * (0.6 + 0.4 * o.min(1.0))
    }
    /// What losing this creature would cost the plan.
    pub fn plan_loss(&self, i: usize) -> f32 {
        let p = self.bf[i].ctrl;
        if !self.deck(p).loops && self.deck(p).altar.is_none() { return 0.0 }
        (self.combo_plan(p) - self.plan_without(p, Some(i))).max(0.0)
    }
    /// A creature that taps to mill opponents.
    pub fn mills(&self, i: usize) -> bool {
        self.def(self.bf[i].card).r.act.iter().any(|a| a.tap && matches!(a.fx[..], [Fx::Mill { who: Sel::Opps, .. }]))
    }
    fn miller(&self, p: u8) -> Option<usize> {
        (0..self.bf.len()).find(|&i| {
            let m = &self.bf[i];
            m.ctrl == p && !m.sick && self.mills(i)
                && self.bf.iter().any(|a| a.ctrl == p && a.attached == m.id && self.def(a.card).r.untaps.is_some())
        })
    }
    /// A round costs what it gives. The profit is the Golems of a Foundry: they are sacrificed for mana as well.
    fn altar_mana(&mut self, p: u8) {
        if self.pl[p as usize].infinite || !self.bf.iter().any(|m| m.ctrl == p && self.def(m.card).foundry().is_some()) { return }
        say!(self, "  Golems for unbounded mana");
        self.pl[p as usize].infinite = true;
        self.pl[p as usize].pool[5] += 100_000;
    }
    pub fn combo_ready(&self, p: u8, k: Combo) -> bool {
        let q = &self.pl[p as usize];
        match k {
            Combo::CopyLoop => self.active == p && self.copy_payoff(p) && self.copy_loop(p).is_some(),
            Combo::InfiniteMana => !q.infinite && self.active == p && self.untapper(p).map_or(false, |(i, _)| {
                let m = &self.bf[i];
                let sick = m.sick && m.kw & HASTE == 0;
                // tapped already: the first untap has to be paid for
                !sick && (!m.tapped || self.can_pay(p, &Cost { c: [0, 1, 0, 0, 0], ..Default::default() }, None, m.id))
            }),
            Combo::MillOut => q.infinite && q.pool[1] >= 100 && self.miller(p).is_some() && self.opps(p).iter().any(|&o| !self.pl[o as usize].library.is_empty()),
            Combo::Altar => !q.looped && self.active == p && self.phase != Phase::Combat && self.altar_ready(p),
            Combo::AltarPays => q.looped && self.active == p && self.phase != Phase::Combat && self.altar_ready(p) && self.altar_pays(p).is_some(),
            Combo::DrawOut => q.infinite && q.pool[1] >= 100 && q.library.len() > 5 && q.hand.iter().any(|&c| self.def(c).r.buyback.is_some()),
        }
    }
    pub fn do_combo(&mut self, p: u8, k: Combo) {
        match k {
            Combo::CopyLoop => {
                let (line, ral) = self.copy_loop(p).unwrap();
                let names: Vec<&str> = line.iter().map(|x| self.def(x.1).name.as_str()).collect();
                say!(self, "  COMBO: {}{}", if ral { "Ral's -2, " } else { "" }, names.join(", "));
                if ral {
                    let i = self.bf.iter().position(|m| m.ctrl == p && !m.loy_used && self.def(m.card).r.act.iter()
                        .any(|a| a.loyalty.map_or(false, |n| m.charge + n >= 0) && matches!(a.fx[..], [Fx::Linger]))).unwrap();
                    self.bf[i].charge -= 2;
                    self.bf[i].loy_used = true;
                }
                let cost = self.total(p, &line);
                self.pay(p, &cost, None, 0);
                self.pl[p as usize].copies = 0;
                // out of their zones, from the back so that the places stay right
                let place = |f: From| match f { From::Hand(i) => (0, i), From::Gy(i) => (1, i), _ => (2, 0) };
                let mut order = line.clone();
                order.sort_by_key(|x| std::cmp::Reverse(place(x.0)));
                for (f, _) in &order {
                    match *f { From::Hand(i) => { self.pl[p as usize].hand.remove(i); } From::Gy(i) => { self.pl[p as usize].gy.remove(i); } _ => {} }
                }
                let mut stopped = false;
                for &(f, c) in &line {
                    // one counterspell on any of them breaks the loop
                    self.looping = true;
                    let fate = if stopped { None } else { self.countered(p, c, 1, 0) };
                    self.looping = false;
                    stopped |= fate.is_some();
                    let q = &mut self.pl[p as usize];
                    q.spells += 1;
                    if matches!(f, From::Gy(_)) || fate == Some(true) { q.gone.push(c) } else { q.gy.push(c) }
                    let v = self.card_view(c, p);
                    self.emit(Ev::Cast, v, p);
                    self.settle();
                    if self.over { return }
                }
                if stopped { return }
                let burns = self.bf.iter().any(|m| m.ctrl == p && self.def(m.card).r.trig.iter().any(|t| t.on == Ev::Copy && matches!(t.fx[..], [Fx::Damage { .. }])));
                if burns {
                    say!(self, "*** {} loops for ever: 1 damage each time", self.name(p));
                    self.stats.alt_win = true;
                    for q in self.opps(p) { self.pl[q as usize].life = 0 }
                } else {
                    for i in 0..self.bf.len() {
                        if self.bf[i].ctrl == p && self.def(self.bf[i].card).r.trig.iter().any(|t| t.on == Ev::Copy) { self.bf[i].counters += 1000 }
                    }
                }
            }
            Combo::InfiniteMana => {
                let (i, colors) = self.untapper(p).unwrap();
                if self.bf[i].tapped {
                    let id = self.bf[i].id;
                    self.pay(p, &Cost { c: [0, 1, 0, 0, 0], ..Default::default() }, None, id);
                }
                say!(self, "  COMBO: unbounded mana from {}", self.def(self.bf[i].card).name);
                self.pl[p as usize].infinite = true;
                for c in 0..5 { if colors >> c & 1 == 1 { self.pl[p as usize].pool[c] += 100_000 } }
            }
            Combo::MillOut => {
                say!(self, "  COMBO: mills everything");
                for q in self.opps(p) {
                    let mut l = std::mem::take(&mut self.pl[q as usize].library);
                    self.pl[q as usize].gy.append(&mut l);
                    self.pl[q as usize].known = 0;
                }
                self.stats.alt_win = true;
            }
            Combo::Altar => {
                // the first round is really played: triggers and counterspells happen
                let (o, r) = self.deck(p).altar.unwrap();
                say!(self, "  COMBO: {} with {}", self.def(o).name, self.def(r).name);
                self.looping = true;
                for _ in 0..2 {
                    let held = |g: &Game| g.pl[p as usize].hand.iter().position(|&c| c == r);
                    let Some((_, on, _)) = self.altar(p) else { break };
                    let Some(&i) = on.first() else { break };
                    self.leave(i, How::Destroy);
                    self.pl[p as usize].pool[5] += self.def(o).altar_mana();
                    self.settle();
                    if self.over { break }
                    if let Some(h) = held(self) {
                        if self.legal(p, Action::Cast(From::Hand(h), 1)) { self.act(p, Action::Cast(From::Hand(h), 1)) }
                        break;
                    }
                }
                self.looping = false;
                if self.over || !self.altar_ready(p) { return }
                say!(self, "  the loop runs: unbounded casts");
                let q = &mut self.pl[p as usize];
                q.looped = true;
                q.spells += 200;
                self.altar_mana(p);
            }
            Combo::AltarPays => {
                let (i, n) = self.altar_pays(p).unwrap();
                let d = self.def(self.bf[i].card);
                if n == 0 {
                    say!(self, "*** {} loops for ever: {} drains each time", self.name(p), d.name);
                    self.stats.alt_win = true;
                    for q in self.opps(p) { self.pl[q as usize].life = 0 }
                } else {
                    say!(self, "  COMBO: {} makes an army", d.name);
                    let mut c = self.ctx(p, self.view(i));
                    for _ in 0..n { self.run(&d.foundry().unwrap().fx, &mut c) }
                    self.altar_mana(p);
                }
            }
            Combo::DrawOut => {
                say!(self, "  COMBO: draws the library");
                let n = self.pl[p as usize].library.len() as i32 - 5;
                self.draw(p, n);
            }
        }
    }
}
