//! A person in one of the seats. The game is played again from its seed with the moves made so far; at the first
//! decision without a move it stops there and says what can be chosen. The pilot still taps the mana and takes the
//! small decisions of its own cards ("may" triggers, order of blockers).
use crate::db::*;
use crate::game::*;
use crate::pilot::EPS;
use crate::say;
use serde_json::{json, Value};

#[derive(Clone)]
pub enum Move {
    Act(usize),
    Attack(Vec<(u32, u8)>),
    Block(Vec<(u32, u32)>),
}
impl Move {
    pub fn parse(v: &Value) -> Option<Move> {
        let pairs = |v: &Value| -> Option<Vec<(u32, u32)>> {
            v.as_array()?.iter().map(|p| Some((p[0].as_u64()? as u32, p[1].as_u64()? as u32))).collect()
        };
        if let Some(k) = v["act"].as_u64() { return Some(Move::Act(k as usize)) }
        if let Some(a) = pairs(&v["attack"]) { return Some(Move::Attack(a.into_iter().map(|(a, q)| (a, q as u8)).collect())) }
        pairs(&v["block"]).map(Move::Block)
    }
}

/// Something that can be chosen: a permanent, a player, a card or just words.
#[derive(Clone)]
pub enum Pick {
    Perm(u32),
    Player(u8),
    Card(CardId),
    Text(String),
}

#[derive(Clone)]
pub struct Human {
    pub seat: u8,
    pub moves: Vec<Move>,
    pub next: usize,
    /// the open decision; the log and frames up to it
    pub ask: Option<Value>,
    pub log: Vec<String>,
    pub frames: Vec<(usize, Value)>,
    /// the Monte Carlo pilot's decisions, and after how many moves: those from the last request are not thought out again
    pub tape: Vec<(usize, usize)>,
    pub played: usize,
}
impl Human {
    pub fn new(seat: u8, moves: Vec<Move>, tape: Vec<(usize, usize)>) -> Human {
        Human { seat, moves, next: 0, ask: None, log: vec![], frames: vec![], tape, played: 0 }
    }
}

impl Game {
    /// Does a person decide for p? Never in the copies the pilots try things on.
    pub fn is_human(&self, p: u8) -> bool {
        self.depth == 0 && self.human.as_ref().map_or(false, |h| h.seat == p)
    }
    fn next_move(&mut self) -> Option<Move> {
        let h = self.human.as_mut()?;
        h.next += 1;
        h.moves.get_mut(h.next - 1).map(|m| std::mem::replace(m, Move::Act(0)))
    }
    /// Stops the game at this decision. What still runs until everything has returned is not recorded.
    fn halt(&mut self, ask: Value) {
        self.frame();
        let (log, frames) = (self.log.take().unwrap_or_default(), std::mem::take(&mut self.frames));
        let Some(h) = self.human.as_mut() else { return };
        (h.ask, h.log, h.frames) = (Some(ask), log, frames);
        self.over = true;
    }
    /// The decision the Monte Carlo pilot took here the last time, if the game got this far then.
    pub fn taped(&mut self) -> Option<usize> {
        let h = self.human.as_mut()?;
        let k = h.tape.get(h.played)?.1;
        h.played += 1;
        Some(k)
    }
    pub fn record(&mut self, k: usize) {
        if let Some(h) = &mut self.human {
            h.tape.push((h.next, k));
            h.played = h.tape.len();
        }
    }

    fn tell(&self, p: &Pick) -> Value {
        match p {
            Pick::Perm(id) => json!({"id": id, "label": self.idx(*id).map_or("?", |i| self.def(self.bf[i].card).name.as_str())}),
            Pick::Player(q) => json!({"player": q}),
            Pick::Card(c) => json!({"card": self.def(*c).name}),
            Pick::Text(s) => json!({"label": s}),
        }
    }
    /// A choice among these: `hint` for the pilots, the person's own at a person's seat. One option is no choice.
    pub fn choose(&mut self, p: u8, title: impl Into<String>, about: Option<CardId>, of: &[Pick], hint: usize) -> usize {
        if self.over || of.len() < 2 || !self.is_human(p) { return hint }
        match self.next_move() {
            Some(Move::Act(k)) if k < of.len() => k,
            Some(_) => hint,
            None => {
                let of: Vec<Value> = of.iter().map(|x| self.tell(x)).collect();
                self.halt(json!({"ask": "pick", "title": title.into(), "card": about.map(|c| self.def(c).name.as_str()), "choices": of, "hint": hint}));
                hint
            }
        }
    }
    /// The same for permanents, by their place on the battlefield.
    pub fn choose_perm(&mut self, p: u8, title: &str, about: CardId, of: Vec<usize>, hint: Option<usize>) -> Option<usize> {
        if !self.is_human(p) || of.is_empty() { return hint }
        let o: Vec<Pick> = of.iter().map(|&i| Pick::Perm(self.bf[i].id)).collect();
        let k = hint.and_then(|h| of.iter().position(|&i| i == h)).unwrap_or(0);
        Some(of[self.choose(p, title, Some(about), &o, k)])
    }
    /// The same for cards in a zone, by their place in it; copies of a card count once.
    pub fn choose_card(&mut self, p: u8, title: &str, about: Option<CardId>, zone: &[CardId], of: Vec<usize>, hint: Option<usize>) -> Option<usize> {
        if !self.is_human(p) || of.is_empty() { return hint }
        let mut o: Vec<usize> = vec![];
        for k in of { if o.iter().all(|&j| zone[j] != zone[k]) { o.push(k) } }
        let cards: Vec<Pick> = o.iter().map(|&k| Pick::Card(zone[k])).collect();
        let k = hint.and_then(|h| o.iter().position(|&i| zone[i] == zone[h])).unwrap_or(0);
        Some(o[self.choose(p, title, about, &cards, k)])
    }

    /// The same for the modes of a card, named by its rules text.
    pub fn choose_mode(&mut self, p: u8, about: CardId, of: &'static [Vec<Fx>], hint: usize) -> usize {
        let text = &self.def(about).text;
        let bullets: Vec<&str> = text.lines().filter_map(|l| l.trim().strip_prefix('•')).map(|l| l.trim()).collect();
        let name = |k: usize| if bullets.len() == of.len() { bullets[k].to_string() } else {
            match (&of[k][..], of.len()) {
                ([], _) => "Don't".into(),
                ([Fx::Dig { f, .. }, ..], _) if f.0.iter().any(|f| f.types & LAND != 0) => "Lands".into(),
                ([Fx::Dig { .. }, ..], _) => "Creatures".into(),
                ([Fx::Rummage { .. } | Fx::DiscardThen { .. }, ..], _) => "Discard a card".into(),
                ([Fx::SacThen { .. }, ..], _) => "Sacrifice a land".into(),
                (_, 2) if of.iter().any(|o| o.is_empty()) => "Do it".into(),
                ([Fx::Draw { who: Sel::Opps, .. }, ..], _) => "Your opponent".into(),
                ([Fx::Draw { .. }, ..], _) => "You".into(),
                _ => format!("Option {}", k + 1),
            }
        };
        let o: Vec<Pick> = (0..of.len()).map(|k| Pick::Text(name(k))).collect();
        self.choose(p, "Choose", Some(about), &o, hint)
    }

    // ---- the turn
    /// One play after another out of `acts` until the person passes.
    fn human_acts(&mut self, p: u8, when: &str, acts: impl Fn(&Game) -> Vec<Action>, hint: impl Fn(&Game, &[Action]) -> usize) {
        while !self.over && self.pl[p as usize].alive {
            let mut a = vec![Action::Pass];
            a.extend(acts(self));
            if a.len() == 1 { return }
            match self.next_move() {
                Some(Move::Act(k)) => match a.get(k) {
                    None | Some(Action::Pass) => return,
                    Some(&x) => { self.act(p, x); self.frame() }
                },
                Some(_) => return,
                None => {
                    let choices: Vec<Value> = a.iter().map(|&x| self.tell_act(p, x)).collect();
                    let hint = hint(self, &a);
                    return self.halt(json!({"ask": "act", "when": when, "choices": choices, "hint": hint}));
                }
            }
        }
    }
    pub fn human_main(&mut self, p: u8) {
        let when = if self.phase == Phase::Main2 { "main2" } else { "main1" };
        let acts = |g: &Game| {
            let mut a: Vec<Action> = g.land_options(p).into_iter().map(Action::Land).collect();
            a.extend(g.actions(p, false));
            a
        };
        self.human_acts(p, when, acts, |g, a| {
            // as the pilot: a land first, unless it returns another one
            if let Action::Land(f) = a[1] {
                if let Some(k) = g.find_first(p, f).and_then(|x| a.iter().position(|&y| y == x)) { return k }
                if g.from_card(p, f).map_or(false, |c| !g.returns_land(c)) { return 1 }
            }
            let rest = a[1..].iter().copied().filter(|&a| !matches!(a, Action::Land(_)) && !g.by_hand(p, a)).collect();
            match g.ranked(p, rest).first() {
                Some(r) if r.0 > EPS => a.iter().position(|x| *x == r.1).unwrap_or(0),
                _ => matches!(a[1], Action::Land(_)) as usize,
            }
        });
    }
    /// After blocks.
    pub fn human_tricks(&mut self, p: u8, acts: impl Fn(&Game) -> Vec<Action>, best: impl Fn(&Game, &[Action]) -> usize) {
        self.human_acts(p, "tricks", |g| {
            let mut a = acts(g);
            for x in g.actions(p, true) { if !a.contains(&x) { a.push(x) } }
            a
        }, best);
    }
    pub fn human_end_step(&mut self, p: u8) {
        self.human_acts(p, "end", |g| g.actions(p, true), |g, a| {
            let r = g.ranked(p, a[1..].to_vec());
            r.first().filter(|r| r.0 > EPS).and_then(|r| a.iter().position(|x| *x == r.1)).unwrap_or(0)
        });
    }
    /// One play for the page: its kind, the card, the target and what it costs.
    fn tell_act(&self, p: u8, a: Action) -> Value {
        let nm = |c: Option<CardId>| c.map_or("", |c| self.def(c).name.as_str());
        let card = |f: From| self.from_card(p, f);
        let place = |f: From| match f { From::Hand(_) | From::Cmd => "", From::Exile(_) => "from exile", From::Top => "from the top of the library", From::Gy(_) => "from the graveyard" };
        let hand = |f: From| matches!(f, From::Hand(_));
        match a {
            Action::Pass => json!({"kind": "pass"}),
            Action::Land(f) => json!({"kind": "land", "card": nm(card(f)), "hand": hand(f), "how": place(f)}),
            Action::Cast(f, x) => {
                let c = card(f).unwrap();
                let d = self.def(c);
                let mut how = vec![place(f).to_string()];
                if let Some(a) = self.alt(c, x) { how.push(a.name.clone()) }
                else if d.cost.x > 0 { how.push(format!("X = {x}")) }
                else if d.r.chapters.len() > 1 { how.push(format!("from chapter {x}")) }
                if d.r.life_cost.is_some() && x == LIFE { how.push(format!("for {} life", d.r.life_cost.as_ref().unwrap().n)) }
                if d.r.buyback.is_some() && x == BUYBACK { how.push("with buyback".into()) }
                how.retain(|s| !s.is_empty());
                let cost = self.cast_cost(p, c, f, if d.cost.x > 0 { x } else { 0 }, a).mv();
                json!({"kind": "cast", "card": d.name, "hand": hand(f), "how": how.join(", "), "cost": cost})
            }
            Action::Aim(f, id) => {
                let c = card(f).unwrap();
                json!({"kind": "cast", "card": nm(Some(c)), "hand": hand(f), "how": place(f), "cost": self.cast_cost(p, c, f, 0, a).mv(), "on": id})
            }
            Action::Double(f, g) => json!({"kind": "cast", "card": nm(card(f)), "hand": hand(f), "how": format!("to copy {}", nm(card(g)))}),
            Action::SelfCounter(i, j) => {
                let h = &self.pl[p as usize].hand;
                json!({"kind": "cast", "card": nm(Some(h[i])), "hand": true, "how": format!("and exile it with {}", nm(Some(h[j])))})
            }
            Action::Ability(id, k) => {
                let d = self.def(self.bf[self.idx(id).unwrap()].card);
                let ab = &d.r.act[k as usize];
                // the ability's own line of the card, if that can be told
                let lines: Vec<&str> = d.text.lines().filter(|l| if ab.loyalty.is_some() { l.starts_with(['+', '−', '0']) } else { l.contains(": ") && !l.starts_with('(') && !l.contains(": Add ") }).collect();
                let how = if lines.len() == d.r.act.len() { lines[k as usize].to_string() } else if let Some(n) = ab.loyalty { format!("{n:+}") } else if d.r.act.len() > 1 { format!("ability {}", k + 1) } else { String::new() };
                json!({"kind": "use", "card": d.name, "from": id, "how": how, "cost": ab.cost.mv()})
            }
            Action::AbilityAt(id, k, t) => { let mut v = self.tell_act(p, Action::Ability(id, k)); v["on"] = json!(t); v }
            Action::Ninja(h, id) => {
                let d = self.def(self.pl[p as usize].hand[h]);
                json!({"kind": "cast", "card": d.name, "hand": true, "how": "in place of this attacker", "cost": d.r.ninjutsu.as_ref().map_or(0, |k| k.mv()), "on": id})
            }
            Action::Bestow(f, id, x) => {
                let c = card(f).unwrap();
                json!({"kind": "cast", "card": nm(Some(c)), "hand": hand(f), "how": format!("as an Aura, X = {x}"), "cost": self.bestow_cost(c, x).map_or(0, |k| k.mv()), "on": id})
            }
            Action::Repeat(id, k, n) => { let mut v = self.tell_act(p, Action::Ability(id, k)); v["how"] = json!(format!("{} {n} times", v["how"].as_str().unwrap_or("")).trim()); v }
            Action::GyAbility(k, _) => json!({"kind": "use", "card": nm(Some(self.pl[p as usize].gy[k])), "how": "in the graveyard"}),
            Action::Equip(e, t) => {
                let d = self.def(self.bf[self.idx(e).unwrap()].card);
                json!({"kind": "equip", "card": d.name, "from": e, "on": t, "cost": d.r.equip.as_ref().map_or(0, |q| q.cost.mv())})
            }
            Action::Cycle(h) => json!({"kind": "cycle", "card": nm(Some(self.pl[p as usize].hand[h])), "hand": true}),
            Action::Combo(k) => json!({"kind": "combo", "how": match k {
                crate::combo::Combo::CopyLoop => "The copy loop: unbounded copies",
                crate::combo::Combo::InfiniteMana => "The loop: unbounded mana",
                crate::combo::Combo::MillOut => "The loop: mill their library",
                crate::combo::Combo::Altar => "The loop: unbounded casts (and mana, with Golem Foundry)",
                crate::combo::Combo::AltarPays => "The loop: use it",
                crate::combo::Combo::DrawOut => "The loop: draw your library",
            }}),
        }
    }

    // ---- combat
    pub fn human_attacks(&mut self) -> Vec<(u32, u8)> {
        if self.over { return vec![] }
        let p = self.active;
        let can: Vec<u32> = self.bf.iter().filter(|m| self.can_attack(m)).map(|m| m.id).collect();
        let Some(&q) = self.opps(p).first() else { return vec![] };
        if can.is_empty() { return vec![] }
        let walker = self.bf.iter().any(|m| m.ctrl == q && self.ty(m) & PLANESWALKER != 0);
        match self.next_move() {
            Some(Move::Attack(v)) => {
                let mut out: Vec<(u32, u8)> = vec![];
                for (id, at) in v {
                    if can.contains(&id) && (at == q || (walker && at == q + PW)) && out.iter().all(|o| o.0 != id) { out.push((id, at)) }
                }
                self.force(&mut out);
                out
            }
            Some(_) => { let mut o = vec![]; self.force(&mut o); o }
            None => {
                let must: Vec<u32> = self.bf.iter().filter(|m| m.kw & MUST_ATTACK != 0 && self.can_attack(m)).map(|m| m.id).collect();
                let mut g = self.shallow();
                g.mc = None;
                g.hidden = true;
                let hint = g.choose_attacks();
                self.halt(json!({"ask": "attack", "can": can, "must": must, "player": q, "walker": walker.then_some(q + PW), "hint": hint}));
                vec![]
            }
        }
    }
    pub fn human_blocks(&mut self, q: u8, blocks: &mut [(u32, u8, Vec<u32>)]) {
        if self.over { return }
        let can = |g: &Game, a: u32| -> Vec<u32> {
            let kw = g.idx(a).map_or(0, |i| g.bf[i].kw);
            g.bf.iter().filter(|b| b.ctrl == q && g.can_block(b, kw)).map(|b| b.id).collect()
        };
        let attackers: Vec<(u32, Vec<u32>)> = blocks.iter().filter(|b| b.1 == q).map(|b| (b.0, can(self, b.0))).collect();
        if attackers.iter().all(|a| a.1.is_empty()) { return }
        match self.next_move() {
            Some(Move::Block(v)) => {
                let mut used: Vec<u32> = vec![];
                for b in blocks.iter_mut().filter(|b| b.1 == q) {
                    let ok = &attackers.iter().find(|a| a.0 == b.0).unwrap().1;
                    for &(x, a) in &v { if a == b.0 && ok.contains(&x) && !used.contains(&x) { b.2.push(x); used.push(x) } }
                    if self.idx(b.0).map_or(false, |i| b.2.len() < blockers_needed(self.bf[i].kw)) { b.2.clear() }
                }
            }
            Some(_) => {}
            None => {
                let mut b = blocks.to_vec();
                self.choose_blocks(q, &mut b);
                let hint: Vec<(u32, u32)> = b.iter().filter(|b| b.1 == q).flat_map(|b| b.2.iter().map(|&x| (x, b.0))).collect();
                let menace: Vec<(u32, usize)> = attackers.iter().map(|a| (a.0, self.idx(a.0).map_or(1, |i| blockers_needed(self.bf[i].kw)))).filter(|a| a.1 > 1).collect();
                // why some creature of theirs can't be blocked by some of yours, and what can still be cast after blocks
                let why: Vec<(u32, &str)> = attackers.iter().filter_map(|a| {
                    let kw = self.bf[self.idx(a.0)?].kw;
                    let w = if kw & UNBLOCKABLE != 0 { "can't be blocked" } else if kw & SHADOW != 0 { "has shadow: only shadow blocks it" }
                        else if kw & FLYING != 0 { "has flying: only flying or reach blocks it" } else if kw & BY_FLYERS != 0 { "only creatures with flying block it" } else if kw & BY_HASTE != 0 { "only creatures with haste block it" } else if kw >> PROT & 31 != 0 { "has protection from a colour" } else { return None };
                    Some((a.0, w))
                }).collect();
                let mut later: Vec<&str> = self.pl[q as usize].hand.iter().filter(|&&c| {
                    let d = self.def(c);
                    d.types & INSTANT != 0 && d.r.combat && self.can_pay(q, &self.spell_cost(q, c, From::Hand(0), 0), Some(&self.card_view(c, q)), 0)
                }).map(|&c| self.def(c).name.as_str()).collect();
                later.sort();
                later.dedup();
                self.halt(json!({"ask": "block", "attackers": attackers, "menace": menace, "why": why, "later": later, "hint": hint}));
            }
        }
    }

    // ---- the opening hand
    /// London mulligans by hand: seven cards, and after keeping one to the bottom for each mulligan.
    pub fn human_mulligan(&mut self, p: u8) {
        for k in 0..4usize {
            if self.over { return }
            let (hand, _, lib) = self.deal(p, 0);
            let hint = !self.keeps(p, &hand, k.min(2)) as usize;
            self.pl[p as usize].hand = hand;
            self.pl[p as usize].library = lib;
            let say = match k { 0 => "Keep this hand?".to_string(), 1 => "Keep these? One card goes to the bottom.".into(), n => format!("Keep these? {n} cards go to the bottom.") };
            let no = k < 3 && self.choose(p, say, None, &[Pick::Text("Keep".into()), Pick::Text("Mulligan".into())], hint) == 1;
            if self.over { return }
            if no { say!(self, "{} mulligans", self.name(p)); continue }
            for _ in 0..k {
                let h = self.pl[p as usize].hand.clone();
                let worst = self.to_the_bottom(&h);
                let c = self.choose_card(p, "Put a card on the bottom", None, &h, (0..h.len()).collect(), Some(worst)).unwrap();
                if self.over { return }
                let c = self.pl[p as usize].hand.remove(c);
                self.pl[p as usize].library.insert(0, c);
            }
            say!(self, "{} keeps {} cards", self.name(p), 7 - k);
            return;
        }
    }
}
