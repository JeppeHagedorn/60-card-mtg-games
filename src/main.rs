//! duelsim: 60-card decks against each other (Commander pods still work: a deck file with a commander).
//!   duelsim matrix DECK,DECK,... [-n GAMES per pair] [--first K]    every deck (the first K) against every other, one on one
//!   duelsim run DECK,DECK [-n GAMES] [--seed S] [--mc SEATS] [--rollouts R] [--rounds K] [--focus F] [--greedy SEATS]
//!   duelsim watch DECK,DECK [--seed S] [...]     one game, play by play
//!   duelsim hands DECK,DECK,... [-n GAMES per deck] [--only DECK,...]      measures which opening hands to keep: data/mulligans.json
//!   duelsim cards DECK[,DECK...]                          mapping report
use duelsim::{db::*, game::*, pilot::Mc};
use std::sync::atomic::{AtomicU64, Ordering};

fn main() {
    if let Err(e) = real_main() {
        eprintln!("duelsim: {e}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(cmd), Some(list)) = (args.first(), args.get(1)) else {
        return Err("usage: duelsim run|watch|cards DECK,DECK [options] (see src/main.rs)".into());
    };
    let opt = |k: &str, d: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned()).unwrap_or(d.to_string());
    let num = |k: &str, d: &str| opt(k, d).parse::<f64>().map_err(|_| format!("{k}: number expected"));
    let names: Vec<String> = list.split(',').map(String::from).collect();
    let mut slugs = names.clone();
    slugs.sort();
    slugs.dedup();
    let root = opt("--root", ".");
    let db: &'static Db = Box::leak(Box::new(Db::load(&root, &slugs)?));
    if cmd == "cards" { return report(db) }
    if !db.unmapped.is_empty() { return Err(format!("cards without a mapping:\n  {}", db.unmapped.join("\n  "))) }
    if cmd == "hands" { return hands(db, &root, &slugs, num("-n", "150000")? as u64, &opt("--only", "").split(',').filter(|s| !s.is_empty()).collect::<Vec<_>>()) }
    if cmd == "matrix" { return matrix(db, &slugs, &names, num("-n", "1000")? as u64, num("--seed", "1")? as u64, num("--mc", "0")? as u32, num("--life", "4.2")? as f32, num("--first", "99")? as usize) }
    if !(2..=4).contains(&names.len()) { return Err("2 to 4 decks".into()) }
    let decks: Vec<usize> = names.iter().map(|n| slugs.iter().position(|s| s == n).unwrap()).collect();
    let set: &'static Settings = Box::leak(Box::new(Settings { focus: num("--focus", "1.5")? as f32, life_w: num("--life", "4.2")? as f32, plan: num("--plan", "25")? as f32, delay: num("--delay", "0.9")? as f32, hold: num("--hold", "2.5")? as f32, counter: num("--counter", "2.2")? as f32, save: num("--save", "4")? as f32, wish: num("--wish", "1")? as f32, max_turns: 200 }));
    let mask = |k: &str| -> Result<u8, String> {
        Ok(opt(k, "").split(',').filter(|s| !s.is_empty())
            .map(|s| s.parse::<u8>().ok().filter(|n| (1..=4).contains(n)).ok_or(format!("{k}: seats 1-4, e.g. 1,3")))
            .collect::<Result<Vec<u8>, _>>()?.iter().fold(0, |a, s| a | 1 << (s - 1)))
    };
    // --life-a: another weight of life for the first deck, to compare pilots
    let life_a = num("--life-a", "0")? as f32;
    // --off: bits of the pilot's newer parts that the first deck goes without
    let off = num("--off", "0")? as u32;
    let (seats, greedy, flat, land_count) = (mask("--mc")?, mask("--greedy")?, mask("--flat")?, mask("--land-count")?);
    let mc = (seats != 0).then_some(Mc { seats, rollouts: num("--rollouts", "48")? as u32, top: 4, rounds: num("--rounds", "2")? as u32 });
    let seed = num("--seed", "1")? as u64;
    // seats[k]: which entry of the list sits k-th; everyone gets every seat equally often
    let start = |seed: u64, log: bool| {
        let n = decks.len();
        let rot: Vec<usize> = (0..n).map(|k| (k + seed as usize) % n).collect();
        let order: Vec<usize> = rot.iter().map(|&k| decks[k]).collect();
        let mut g = Game::new(db, set, &order, seed);
        if log { g.log = Some(vec![]) }
        g.mc = mc.map(|m| Mc { seats: (0..n).fold(0, |a, s| a | ((m.seats >> rot[s] & 1) << s)), ..m });
        for s in 0..n { g.pl[s].greedy = greedy >> rot[s] & 1 == 1; g.pl[s].flat = flat >> rot[s] & 1 == 1; g.pl[s].land_count = land_count >> rot[s] & 1 == 1; if life_a > 0.0 && rot[s] == 0 { g.pl[s].lw = life_a } if rot[s] == 0 { g.pl[s].off = off } }
        g.mulligans();
        g.play();
        (g, rot)
    };
    if cmd == "watch" {
        let (g, _) = start(seed, true);
        for l in g.log.as_ref().unwrap() { println!("{l}") }
        match (0..g.pl.len()).find(|&p| g.over && g.pl[p].alive) {
            Some(p) => println!("winner: {} on turn {}", g.name(p as u8), g.turn),
            None => println!("no winner after {} turns", g.turn),
        }
        return Ok(());
    }
    let n = num("-n", "1000")? as u64;
    let next = AtomicU64::new(0);
    let t0 = std::time::Instant::now();
    let threads = std::thread::available_parallelism().map_or(4, |x| x.get());
    let k = decks.len();
    let mut res: Vec<(u64, Option<usize>, usize, u32, Stats, Vec<usize>)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|_| s.spawn(|| {
            let mut out = vec![];
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n { return out }
                let (g, rot) = start(seed + i, false);
                let w = (0..k).find(|&p| g.over && g.pl[p].alive);
                out.push((seed + i, w.map(|p| rot[p]), w.unwrap_or(9), g.turn, g.stats.clone(), rot));
            }
        })).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    res.sort_by_key(|r| r.0);
    let secs = t0.elapsed().as_secs_f64();
    if let Some(path) = args.iter().position(|a| a == "--csv").and_then(|i| args.get(i + 1)) {
        let mut s = String::from("seed,winner,turns\n");
        for r in &res { s += &format!("{},{},{}\n", r.0, r.1.map_or("".into(), |w| (w + 1).to_string()), r.3) }
        std::fs::write(path, s).map_err(|e| e.to_string())?;
    }
    println!("{n} games in {secs:.1} s ({:.1} games/s)", n as f64 / secs);
    println!("{:<4}{:<14}{:>8}{:>8}{:>10}{:>10}{:>10}{:>12}", "", "deck", "win %", "+-", "mana/rnd", "drawn", "damage", if db.decks[decks[0]].commander.is_some() { "cmdr round" } else { "alt wins %" });
    for e in 0..k {
        let w = res.iter().filter(|r| r.1 == Some(e)).count() as f64 / n as f64;
        let (mut mana, mut drawn, mut dmg, mut cast, mut casts) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for r in &res {
            let s = r.5.iter().position(|&x| x == e).unwrap();
            mana += r.4.mana_spent[s] as f64 / (r.3 as f64 / k as f64);
            drawn += r.4.cards_drawn[s] as f64;
            dmg += r.4.dmg_dealt[s] as f64;
            if r.4.cmd_cast[s] > 0 {
                cast += (r.4.cmd_cast[s] as f64 / k as f64).ceil();
                casts += 1.0;
            }
        }
        let m = n as f64;
        println!("{:<4}{:<14}{:>8.1}{:>8.1}{:>10.2}{:>10.1}{:>10.1}{:>12.2}", e + 1, names[e], 100.0 * w, 196.0 * (w * (1.0 - w) / m).sqrt(), mana / m, drawn / m, dmg / m,
                 if db.decks[decks[e]].commander.is_some() { cast / f64::max(casts, 1.0) } else { 100.0 * res.iter().filter(|r| r.1 == Some(e) && r.4.alt_win).count() as f64 / m });
    }
    let seat: Vec<String> = (0..k).map(|s| format!("{:.1}", 100.0 * res.iter().filter(|r| r.2 == s).count() as f64 / n as f64)).collect();
    let mut t: Vec<u32> = res.iter().filter(|r| r.1.is_some()).map(|r| r.3.div_ceil(k as u32)).collect();
    t.sort();
    let q = |f: f64| t.get((t.len() as f64 * f) as usize).copied().unwrap_or(0);
    println!("win % by seat: {} | last round: median {}, 10-90% {}-{} | unfinished: {}", seat.join(" / "), q(0.5), q(0.1), q(0.9), res.iter().filter(|r| r.1.is_none()).count());
    Ok(())
}

fn report(db: &Db) -> Result<(), String> {
    for d in &db.decks {
        let mut ids: Vec<CardId> = d.cards.iter().copied().chain(d.commander).collect();
        ids.sort();
        ids.dedup();
        let un: Vec<&str> = db.unmapped.iter().filter_map(|u| u.strip_prefix(&format!("{}: ", d.slug))).collect();
        let cards: Vec<&Card> = ids.iter().map(|&i| &db.cards[i as usize]).collect();
        let approx: Vec<_> = cards.iter().filter(|c| !c.r.note.is_empty() && !c.r.blank).collect();
        let blank: Vec<_> = cards.iter().filter(|c| c.r.blank).collect();
        println!("{}: {} cards | {} exact, {} approximated, {} do nothing, {} not mapped", d.slug, cards.len(), cards.len() - approx.len() - blank.len() - un.len(), approx.len(), blank.len(), un.len());
        for c in approx { println!("  ~ {}: {}", c.name, c.r.note) }
        for c in blank { println!("  - {}: {}", c.name, c.r.note) }
        for c in un { println!("  ? {c}") }
    }
    Ok(())
}

/// Win % of the row deck against the column deck; both are on the play equally often. `first`: only the pairs of the first so many decks.
fn matrix(db: &'static Db, slugs: &[String], names: &[String], n: u64, seed: u64, mc: u32, life_w: f32, first: usize) -> Result<(), String> {
    let set: &'static Settings = Box::leak(Box::new(Settings { life_w, ..Default::default() }));
    let id: Vec<usize> = names.iter().map(|x| slugs.iter().position(|s| s == x).unwrap()).collect();
    let k = id.len();
    let jobs: Vec<(usize, usize, u64)> = (0..k.min(first)).flat_map(|a| (a + 1..k).flat_map(move |b| (0..n).map(move |i| (a, b, i)))).collect();
    let (next, broken) = (AtomicU64::new(0), AtomicU64::new(0));
    let t0 = std::time::Instant::now();
    let threads = std::thread::available_parallelism().map_or(4, |x| x.get());
    // (row, column, points of the row deck, won on the play, combo or poison, turns)
    let res: Vec<(usize, usize, f64, bool, bool, u32)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|_| s.spawn(|| {
            let mut out = vec![];
            while let Some(&(a, b, i)) = jobs.get(next.fetch_add(1, Ordering::Relaxed) as usize) {
                // each pair has its own shuffles: with the same ones a deck's lucky draws would count against every opponent
                let first = i % 2 == 0;
                let mut g = Game::new(db, set, &if first { [id[a], id[b]] } else { [id[b], id[a]] }, seed + i + 1_000_000 * (a * k + b) as u64);
                if mc > 0 { g.mc = Some(Mc { seats: 3, rollouts: mc, top: 4, rounds: 2 }) }
                // one broken game is named and counted, the others go on
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { g.mulligans(); g.play() })).is_err() {
                    eprintln!("FAILED: {} against {}, game {i} (seed {})", names[a], names[b], seed + i + 1_000_000 * (a * k + b) as u64);
                    broken.fetch_add(1, Ordering::Relaxed);
                }
                let w = (0..2).find(|&p| g.over && g.pl[p].alive);
                let pts = w.map_or(0.5, |w| ((w == 0) == first) as u8 as f64);
                out.push((a, b, pts, w == Some(0), g.stats.alt_win, g.turn));
            }
            out
        })).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    if broken.load(Ordering::Relaxed) > 0 { return Err(format!("{} games failed", broken.load(Ordering::Relaxed))) }
    println!("{} games in {:.1} s; +- {:.1} points per cell", res.len(), t0.elapsed().as_secs_f64(), 98.0 / (n as f64).sqrt());
    print!("{:<10}", "win %");
    for x in names { print!("{x:>10}") }
    println!("{:>10}", "mean");
    for a in 0..k {
        print!("{:<10}", names[a]);
        let mut sum = 0.0;
        for b in 0..k {
            if a == b || a.min(b) >= first { print!("{:>10}", "-"); continue }
            let v: f64 = res.iter().filter(|r| (r.0, r.1) == (a.min(b), a.max(b))).map(|r| r.2).sum::<f64>() / n as f64;
            let v = 100.0 * if a < b { v } else { 1.0 - v };
            sum += v;
            print!("{v:>10.1}");
        }
        println!("{:>10.1}", sum / (if a < first { k - 1 } else { first }).max(1) as f64);
    }
    let m = res.len() as f64;
    let mut t: Vec<u32> = res.iter().map(|r| r.5.div_ceil(2)).collect();
    t.sort();
    println!("on the play wins {:.1}% | median last round {} | ended by combo, poison or a card {:.1}% | unfinished {}", 100.0 * res.iter().filter(|r| r.3).count() as f64 / m,
             t[t.len() / 2], 100.0 * res.iter().filter(|r| r.4).count() as f64 / m, res.iter().filter(|r| r.2 == 0.5).count());
    Ok(())
}

/// What an opening hand is worth. Every kind of hand (lands, castable cheap spells) is dealt equally often, the rare ones
/// too, and played against the other decks. Its win rate is compared with that of one more mulligan: the average over the
/// hands that brings, each kept or sent back, whichever is better. Four cards are always kept.
fn hands(db: &'static Db, root: &str, slugs: &[String], n: u64, only: &[&str]) -> Result<(), String> {
    const DEALS: usize = 40000;
    let set: &'static Settings = Box::leak(Box::new(Settings::default()));
    let k = slugs.len() as u64;
    if k < 2 { return Err("hands: 2 decks or more".into()) }
    let threads = std::thread::available_parallelism().map_or(4, |x| x.get()) as u64;
    let mut keep: Vec<(usize, Keep)> = vec![];
    for d in (0..k).filter(|&d| only.is_empty() || only.contains(&slugs[d as usize].as_str())) {
        // how often each kind of hand turns up; those under 1 in 1000 are left out and never kept
        let mut g = Game::new(db, set, &[d as usize, d as usize], 1);
        let mut kinds: Vec<(usize, usize, usize, f64)> = vec![]; // cards put down, lands, early, share
        for down in 0..4 {
            let mut c = [[0u32; 6]; 8];
            for _ in 0..DEALS {
                let (hand, bottom, lib) = g.deal(0, down);
                let (l, e) = g.hand_shape(&hand);
                c[l][e.min(5)] += 1;
                g.pl[0].library = lib;
                g.pl[0].library.extend(bottom);
                g.pl[0].library.extend(hand);
            }
            for l in 0..8 { for e in 0..6 { if c[l][e] as usize * 1000 >= DEALS { kinds.push((down, l, e, c[l][e] as f64 / DEALS as f64)) } } }
        }
        let next = AtomicU64::new(0);
        let won: Vec<[[f64; 2]; 2]> = std::thread::scope(|s| {
            let hs: Vec<_> = (0..threads).map(|_| s.spawn(|| {
                let mut out = vec![[[0.0; 2]; 2]; kinds.len()]; // [seat][games, won]
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n { return out }
                    let (o, me, kind) = ((d + 1 + i % (k - 1)) % k, i / (k - 1) % 2, (i / (2 * k - 2)) as usize % kinds.len());
                    let mut g = Game::new(db, set, &if me == 0 { [d as usize, o as usize] } else { [o as usize, d as usize] }, i + 1);
                    g.deal_shape(me as u8, kinds[kind].0, (kinds[kind].1, kinds[kind].2));
                    g.mulligan(1 - me as u8, None);
                    g.play();
                    let c = &mut out[kind][me as usize];
                    c[0] += 1.0;
                    if g.over && g.pl[me as usize].alive { c[1] += 1.0 }
                }
            })).collect();
            hs.into_iter().map(|h| h.join().unwrap()).reduce(|mut a, b| {
                for (x, y) in a.iter_mut().zip(&b) { for s in 0..2 { for z in 0..2 { x[s][z] += y[s][z] } } }
                a
            }).unwrap()
        });
        let mut t: Keep = [[[[-99.0; 6]; 8]; 3]; 2];
        for s in 0..2 {
            let mut value = 0.0;
            for down in (0..4).rev() {
                let (mut sum, mut share) = (0.0, 0.0);
                for (&(m, l, e, p), w) in kinds.iter().zip(&won) {
                    if m != down { continue }
                    let rate = w[s][1] / w[s][0].max(1.0);
                    if m < 3 { t[s][m][l][e] = ((rate - value) * 1000.0).round() as f32 / 10.0 }
                    sum += p * rate.max(value);
                    share += p;
                }
                value = sum / share;
            }
            eprintln!("{:<9} {} {:.1}, {:.0} games per kind of hand", slugs[d as usize], ["on the play", "on the draw"][s], 100.0 * value, n as f64 / 2.0 / kinds.len() as f64);
        }
        keep.push((d as usize, t));
    }
    let path = format!("{root}/data/mulligans.json");
    let mut file: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or("{}".into())).map_err(|e| e.to_string())?;
    for (d, t) in &keep {
        let d = *d;
        let mut cards = std::collections::BTreeMap::<&str, usize>::new();
        for &c in &db.decks[d].cards { *cards.entry(&db.cards[c as usize].name).or_default() += 1 }
        let t: Vec<Vec<Vec<Vec<f64>>>> = t.iter().map(|a| a.iter().map(|b| b.iter().map(|c| c.iter().map(|x| (*x as f64 * 10.0).round() / 10.0).collect()).collect()).collect()).collect();
        file.insert(slugs[d].clone(), serde_json::json!({ "cards": cards, "keep": t }));
    }
    let text: Vec<String> = file.iter().map(|(s, v)| format!("{}: {v}", serde_json::json!(s))).collect();
    std::fs::write(&path, format!("{{\n{}\n}}\n", text.join(",\n"))).map_err(|e| e.to_string())
}
