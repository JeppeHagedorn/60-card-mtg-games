//! The interface of the web page: one JSON request in, one JSON answer out. The data files are compiled in.
//!   {"cmd": "meta"}                                                  decks and cards
//!   {"cmd": "run", "decks": [DECK, DECK], "seed": 1, "n": 50, "mc": 0}      games, added up
//!   {"cmd": "watch", "decks": [DECK, DECK], "seed": 1, "mc": 0}             one game with the table after every play
//!   {"cmd": "play", "decks": [DECK, DECK], "seed": 1, "mc": 0, "moves": []}  the same with a person playing the first deck, up to
//!                                                                           their next decision (see human.rs)
//! DECK is the slug of a built-in deck or {"cards": {"Card Name": 4, ...}}. The first deck is on the play in odd seeds.
use crate::db::*;
use crate::game::*;
use crate::pilot::Mc;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

const ORACLE: &str = include_str!("../data/oracle.json");
const CARDS: &str = include_str!("../data/cards.json");
const POOL: &str = include_str!("../data/pool.json");
const MULLIGANS: &str = include_str!("../data/mulligans.json");
macro_rules! decks { ($($s:literal),*) => { [$(($s, include_str!(concat!("../data/decks/", $s, ".json")))),*] } }
pub const DECKS: [(&str, &str); 27] = decks!["green", "red", "white", "black", "blue", "golgari", "orzhov", "izzet", "bant", "white2", "white3", "black2", "blue2", "bant2", "bant3", "golgari2", "ptron", "pblack",
    "pwhite", "pburn", "paffinity", "pelves", "pfaeries", "pterror", "prally", "pbogles", "paltar"];

impl Game {
    /// Keeps the table for the replay; copies made to try something have no log and skip this.
    pub fn frame(&mut self) {
        let Some(log) = &self.log else { return };
        let lines = log.len();
        let names = |v: &[CardId]| v.iter().map(|&c| self.def(c).name.as_str()).collect::<Vec<_>>();
        let pl: Vec<Value> = self.pl.iter().enumerate().map(|(p, q)| json!({
            "life": q.life, "poison": q.poison, "library": q.library.len(), "hand": names(&q.hand), "gy": names(&q.gy), "exile": names(&q.gone), "emblem": q.emblem,
            "energy": q.energy, "monarch": self.monarch == Some(p as u8), "initiative": self.initiative == Some(p as u8),
        })).collect();
        let bf: Vec<Value> = self.bf.iter().map(|m| {
            let d = self.def(m.card);
            let ty = self.ty(m);
            let kind = if ty & CREATURE != 0 { "creature" } else if ty & LAND != 0 { "land" } else if ty & PLANESWALKER != 0 { "planeswalker" } else { "other" };
            json!({"id": m.id, "name": d.name, "ctrl": m.ctrl, "kind": kind, "land": d.types & LAND != 0, "token": d.token, "p": m.p, "t": m.t, "dmg": m.dmg, "tapped": m.tapped,
                "sick": m.sick, "counters": m.counters, "charge": m.charge, "on": m.attached, "attacking": m.attacking.is_some(), "walker": m.at_pw != 0})
        }).collect();
        let v = json!({"turn": self.turn, "active": self.active, "pl": pl, "bf": bf});
        self.frames.push((lines, v));
    }
    /// Notes in the last frame which attacker each blocker blocks.
    pub fn frame_blocks(&mut self, blocks: &[(u32, u8, Vec<u32>)]) {
        let Some((_, v)) = self.frames.last_mut() else { return };
        for m in v["bf"].as_array_mut().into_iter().flatten() {
            let id = m["id"].as_u64().unwrap_or(0) as u32;
            if let Some((a, _, _)) = blocks.iter().find(|b| b.2.contains(&id)) { m["blocking"] = json!(a) }
        }
    }
}

fn settings() -> &'static Settings {
    static S: OnceLock<Settings> = OnceLock::new();
    S.get_or_init(Settings::default)
}

/// The two decks of a request, and where they are in the database. Databases are kept: games borrow them for ever.
fn load(q: &Value) -> Result<(&'static Db, [usize; 2]), String> {
    static CACHE: OnceLock<Mutex<HashMap<String, &'static Db>>> = OnceLock::new();
    let d = q["decks"].as_array().filter(|d| d.len() == 2).ok_or("two decks expected")?;
    let mut files = vec![];
    for (i, d) in d.iter().enumerate() {
        let text = match d.as_str() {
            Some(s) => DECKS.iter().find(|x| x.0 == s).ok_or(format!("no deck {s}"))?.1.to_string(),
            None => {
                let n: u64 = d["cards"].as_object().ok_or("deck: cards expected")?.values().map(|v| v.as_u64().unwrap_or(0)).sum();
                if !(40..=250).contains(&n) { return Err(format!("a deck needs 40 to 250 cards, this one has {n}")) }
                json!({"cards": d["cards"]}).to_string()
            }
        };
        files.push((["A", "B"][i].to_string(), text));
    }
    let key = format!("{}|{}", files[0].1, files[1].1);
    let mut cache = CACHE.get_or_init(Default::default).lock().map_err(|e| e.to_string())?;
    if let Some(db) = cache.get(&key) { return Ok((*db, [0, 1])) }
    let mut db = Db::parse(ORACLE, CARDS, &files)?;
    db.set_keep(MULLIGANS)?;
    if !db.unmapped.is_empty() { return Err(format!("cards without rules: {}", db.unmapped.join(", "))) }
    let db: &'static Db = Box::leak(Box::new(db));
    cache.insert(key, db);
    Ok((db, [0, 1]))
}

/// A game ready to start, and whether the first deck is on the play.
fn deal(db: &'static Db, d: [usize; 2], seed: u64, mc: u32) -> (Game, bool) {
    let first = seed % 2 == 1;
    let mut g = Game::new(db, settings(), &if first { d } else { [d[1], d[0]] }, seed);
    if mc > 0 { g.mc = Some(Mc { seats: 3, rollouts: mc, top: 4, rounds: 2 }) }
    (g, first)
}

fn run(q: &Value) -> Result<Value, String> {
    let (db, d) = load(q)?;
    let (seed, n, mc) = (q["seed"].as_u64().unwrap_or(1), q["n"].as_u64().unwrap_or(50), q["mc"].as_u64().unwrap_or(0) as u32);
    let mut wins = [0u32; 2];
    let mut on_play = [0u32; 2];
    let mut alt = [0u32; 2];
    let mut mana = [0f64; 2];
    let mut rounds: BTreeMap<u32, [u32; 2]> = BTreeMap::new();
    // card: games in which it was seen (it left the library), and those won
    let mut seen: [HashMap<CardId, [u32; 2]>; 2] = Default::default();
    let mut open = 0;
    for s in seed..seed + n {
        let (mut g, first) = deal(db, d, s, mc);
        g.mulligans();
        g.play();
        let seat = |k: usize| if first { k } else { 1 - k };
        let round = g.turn.div_ceil(2);
        let w = (0..2).find(|&k| g.over && g.pl[seat(k)].alive);
        match w {
            Some(k) => {
                wins[k] += 1;
                if seat(k) == 0 { on_play[k] += 1 }
                if g.stats.alt_win { alt[k] += 1 }
                rounds.entry(round).or_default()[k] += 1;
            }
            None => open += 1,
        }
        for k in 0..2 {
            mana[k] += g.stats.mana_spent[seat(k)] as f64 / round as f64;
            let mut left: HashMap<CardId, i32> = HashMap::new();
            for &c in &db.decks[d[k]].cards { *left.entry(c).or_default() += 1 }
            for c in &g.pl[seat(k)].library { *left.entry(*c).or_default() -= 1 }
            let cards: HashSet<CardId> = left.iter().filter(|x| *x.1 > 0).map(|x| *x.0).collect();
            for c in cards {
                let e = seen[k].entry(c).or_default();
                e[0] += 1;
                if w == Some(k) { e[1] += 1 }
            }
        }
    }
    let cards: Vec<Value> = seen.iter().map(|m| Value::Object(m.iter().map(|(c, v)| (db.cards[*c as usize].name.clone(), json!(v))).collect::<Map<_, _>>())).collect();
    Ok(json!({"n": n, "wins": wins, "on_play": on_play, "alt": alt, "mana": mana, "open": open, "rounds": rounds, "cards": cards}))
}

fn watch(q: &Value) -> Result<Value, String> {
    let (db, d) = load(q)?;
    let (mut g, first) = deal(db, d, q["seed"].as_u64().unwrap_or(1), q["mc"].as_u64().unwrap_or(0) as u32);
    g.log = Some(vec![]);
    g.mulligans();
    g.frame();
    g.play();
    g.frame();
    let w = (0..2).find(|&p| g.over && g.pl[p].alive);
    Ok(json!({"first": first, "winner": w, "turns": g.turn, "log": g.log, "frames": g.frames.iter().map(|(n, f)| json!([n, f])).collect::<Vec<_>>()}))
}

fn play(q: &Value) -> Result<Value, String> {
    use crate::human::{Human, Move};
    // the last game, and what the Monte Carlo pilot decided in it: valid for as long as the moves are the same
    static LAST: Mutex<Option<(String, Vec<Value>, Vec<(usize, usize)>)>> = Mutex::new(None);
    let (db, d) = load(q)?;
    let mc = q["mc"].as_u64().unwrap_or(0) as u32;
    let said: Vec<Value> = q["moves"].as_array().cloned().unwrap_or_default();
    let moves = said.iter().map(Move::parse).collect::<Option<Vec<_>>>().ok_or("a move that can't be read")?;
    let (mut g, first) = deal(db, d, q["seed"].as_u64().unwrap_or(1), mc);
    let me = !first as u8;
    if let Some(mc) = &mut g.mc { mc.seats = 1 << (1 - me) }
    let key = format!("{}|{}|{mc}", q["decks"], q["seed"]);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let tape = match last.take() {
        Some((k, old, tape)) if k == key => {
            let same = old.iter().zip(&said).take_while(|(a, b)| a == b).count();
            tape.into_iter().filter(|t| t.0 <= same).collect()
        }
        _ => vec![],
    };
    g.human = Some(Box::new(Human::new(me, moves, tape)));
    g.log = Some(vec![]);
    g.mulligans();
    if !g.over { g.frame() }
    g.play();
    let mut h = g.human.take().ok_or("no seat")?;
    let ask = h.ask.take();
    if ask.is_none() {
        g.frame();
        (h.log, h.frames) = (g.log.take().unwrap_or_default(), std::mem::take(&mut g.frames));
    }
    *last = Some((key, said, h.tape));
    let w = (0..2).find(|&p| ask.is_none() && g.over && g.pl[p].alive);
    let turns = h.frames.last().map_or(0, |f| f.1["turn"].as_u64().unwrap_or(0));
    Ok(json!({"first": first, "me": me, "ask": ask, "winner": w, "turns": turns, "log": h.log, "frames": h.frames}))
}

fn meta() -> Result<Value, String> {
    let parse = |s: &str| serde_json::from_str::<Value>(s).map_err(|e| e.to_string());
    let (oracle, rules) = (parse(ORACLE)?, parse(CARDS)?);
    let mut cards = Map::new();
    let mut decks = vec![];
    for (slug, text) in DECKS {
        let d = parse(text)?;
        for n in d["cards"].as_object().ok_or("cards")?.keys() {
            let mut names = vec![n.clone()];
            if let Some(b) = rules["cards"][n]["back"].as_str() { names.push(b.to_string()) }
            for n in names {
                let mut c = oracle[&n].clone();
                if let Some(note) = rules["cards"][&n]["note"].as_str() { c["note"] = json!(note) }
                cards.insert(n, c);
            }
        }
        decks.push(json!({"slug": slug, "name": d["name"], "format": d["format"].as_str().unwrap_or("beginner"), "cards": d["cards"], "sideboard": d["sideboard"], "source": d["source"]}));
    }
    // more cards to edit decks with
    let pool = parse(POOL)?;
    for n in pool.as_array().ok_or("pool")? {
        let n = n.as_str().ok_or("pool")?;
        let mut c = oracle[n].clone();
        if let Some(note) = rules["cards"][n]["note"].as_str() { c["note"] = json!(note) }
        cards.insert(n.to_string(), c);
    }
    Ok(json!({"decks": decks, "cards": cards, "pool": pool}))
}

pub fn answer(q: &str) -> String {
    let r = serde_json::from_str::<Value>(q).map_err(|e| e.to_string()).and_then(|q| match q["cmd"].as_str() {
        Some("meta") => meta(),
        Some("run") => run(&q),
        Some("watch") => watch(&q),
        Some("play") => play(&q),
        _ => Err("cmd: meta, run, watch or play".into()),
    });
    r.unwrap_or_else(|e| json!({"error": e})).to_string()
}

// ---- WebAssembly: the page writes the request into `web_alloc`ed memory; the answer starts with its length
#[cfg(target_arch = "wasm32")]
mod wasm {
    #[no_mangle]
    pub extern "C" fn web_alloc(n: usize) -> *mut u8 {
        Box::leak(vec![0u8; n].into_boxed_slice()).as_mut_ptr()
    }
    /// # Safety
    /// `p` and `n` must come from `web_alloc`; the request is freed here.
    #[no_mangle]
    pub unsafe extern "C" fn web_call(p: *mut u8, n: usize) -> *mut u8 {
        let q = Vec::from_raw_parts(p, n, n);
        let a = super::answer(std::str::from_utf8(&q).unwrap_or(""));
        let mut out = (a.len() as u32).to_le_bytes().to_vec();
        out.extend(a.as_bytes());
        Box::leak(out.into_boxed_slice()).as_mut_ptr()
    }
    /// # Safety
    /// `p` must come from `web_call`.
    #[no_mangle]
    pub unsafe extern "C" fn web_free(p: *mut u8) {
        let n = u32::from_le_bytes([*p, *p.add(1), *p.add(2), *p.add(3)]) as usize + 4;
        drop(Vec::from_raw_parts(p, n, n));
    }
}
