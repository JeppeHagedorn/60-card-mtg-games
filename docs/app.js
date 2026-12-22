const $ = s => document.querySelector(s);
const esc = s => String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const pct = x => (100 * x).toFixed(0);
const cap = s => s[0].toUpperCase() + s.slice(1);

// ---- engine
const workers = Array.from({ length: Math.max(1, Math.min(4, (navigator.hardwareConcurrency || 2) - 1)) }, () => new Worker("worker.js"));
const waiting = new Map();
let nextId = 1;
for (const w of workers) {
  w.onmessage = e => { waiting.get(e.data.id)?.(e.data.r); waiting.delete(e.data.id); };
  w.onerror = () => { for (const [id, f] of waiting) { f({ error: "The engine could not be loaded." }); waiting.delete(id); } };
}
const ask = (q, k = 0) => new Promise((ok, no) => {
  const id = nextId++;
  waiting.set(id, r => r.error ? no(new Error(r.error)) : ok(r));
  workers[k].postMessage({ id, q });
});

let meta, tables, pilotTable = "strong";
const sides = [{ slug: "white", cards: null }, { slug: "green", cards: null }];
const deck = slug => meta.decks.find(d => d.slug === slug);
const label = d => { const m = d.name.match(/^#\d+ ([^:]+): (.*)$/); return m ? [m[1], m[2]] : [cap(d.slug), d.name]; };
const list = k => sides[k].cards ?? deck(sides[k].slug).cards;
const title = k => label(deck(sides[k].slug))[0] + (sides[k].cards ? " (edited)" : "") + (sides[0].slug === sides[1].slug && !sides[0].cards && !sides[1].cards ? [" A", " B"][k] : "");
const request = () => sides.map(s => s.cards ? { cards: s.cards } : s.slug);

// ---- tooltip and card details
const tip = $("#tip");
document.addEventListener("pointermove", e => {
  const t = e.target.closest?.("[data-tip]");
  tip.hidden = !t || e.pointerType === "touch";
  if (tip.hidden) return;
  tip.textContent = t.dataset.tip;
  const r = tip.getBoundingClientRect();
  tip.style.left = Math.max(8, Math.min(e.clientX + 14, innerWidth - r.width - 8)) + "px";
  tip.style.top = (e.clientY + 18 + r.height > innerHeight ? e.clientY - r.height - 10 : e.clientY + 18) + "px";
});
const cost = c => (c || "").replace(/\{([^}]+)\}/g, (_, x) => `<span class="pip ${"WUBRG".includes(x[0]) ? x[0] : ""}">${esc(x.length > 1 && x.includes("/") ? x[0] : x)}</span>`);
const name = n => `<button class="name" data-card="${esc(n)}">${esc(n)}</button>`;
document.addEventListener("click", e => {
  const t = e.target.closest("[data-card]");
  if (e.target === $("#card")) $("#card").close();
  if (!t) return;
  const n = t.dataset.card, c = meta.cards[n];
  tip.hidden = true;
  $("#card").innerHTML = c
    ? `<h3><span>${esc(n)}</span><span>${cost(c.cost)}</span></h3><p class="type">${esc(c.type)}${c.power != null ? ` · ${esc(c.power)}/${esc(c.toughness)}` : ""}${c.loyalty ? ` · loyalty ${esc(c.loyalty)}` : ""}</p>
       <p>${esc(c.text || "")}</p>${c.note ? `<p class="note"><strong>In this simulator:</strong> ${esc(c.note)}.</p>` : ""}
       <p><a href="https://scryfall.com/search?q=${encodeURIComponent('!"' + n + '"')}" target="_blank" rel="noopener">See the card on Scryfall</a></p><form method="dialog"><button>Close</button></form>`
    : `<h3>${esc(n)}</h3><p class="type">Token</p><form method="dialog"><button>Close</button></form>`;
  $("#card").showModal();
});

// ---- matrix
function drawMatrix() {
  const t = tables[pilotTable], all = t.decks ?? tables.decks;
  const mean = a => { const o = all.filter(b => b !== a); return o.reduce((s, b) => s + t.win[a][b][0], 0) / o.length; };
  const order = [...all].sort((a, b) => mean(b) - mean(a));
  const short = s => label(deck(s))[0].replace(/,.*/, "");
  $("#matrix-sub").textContent = t.note;
  $("#matrix").innerHTML = `<thead><tr><th><span>Win % of the row deck</span></th>${order.map(b => `<th scope="col">${short(b)}</th>`).join("")}<th scope="col">Average</th></tr></thead><tbody>` +
    order.map(a => `<tr><th scope="row">${short(a)}</th>` + order.map(b => {
      if (a === b) return `<td class="self">–</td>`;
      const [w, n] = t.win[a][b], x = Math.min(1, Math.abs(w - 50) / 35) * 62;
      return `<td><button style="--c:color-mix(in oklab, var(${w >= 50 ? "--a" : "--bad"}) ${x.toFixed(0)}%, var(--mid))" data-a="${a}" data-b="${b}" data-tip="${short(a)} wins ${w.toFixed(1)}% against ${short(b)} (±${(196 * Math.sqrt(w / 100 * (1 - w / 100) / n)).toFixed(1)}, ${n} games). Click to try it.">${w.toFixed(0)}</button></td>`;
    }).join("") + `<td class="mean">${mean(a).toFixed(0)}</td></tr>`).join("") + "</tbody>";
  $("#pilot-seg").innerHTML = [["strong", "Strong pilot"], ["fast", "Fast pilot"], ["adjusted", "Adjusted decks"]].filter(x => tables[x[0]]).map(([k, l]) => `<button data-t="${k}" aria-pressed="${k === pilotTable}">${l}</button>`).join("");
}
$("#pilot-seg").onclick = e => { const t = e.target.dataset.t; if (t) { pilotTable = t; drawMatrix(); } };
$("#matrix").onclick = e => {
  const b = e.target.closest("button[data-a]");
  if (!b) return;
  sides[0] = { slug: b.dataset.a, cards: null }; sides[1] = { slug: b.dataset.b, cards: null };
  drawSides(); $("#play").scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" }); run();
};

// ---- decks
const isLand = n => /Land/.test(meta.cards[n].type);
function drawSides(open = [false, false]) {
  document.querySelectorAll(".side").forEach((el, k) => {
    const s = sides[k], base = deck(s.slug), cards = list(k), total = Object.values(cards).reduce((a, b) => a + b, 0);
    const names = [...new Set([...Object.keys(base.cards), ...Object.keys(cards)])].sort((a, b) => isLand(a) - isLand(b) || a.localeCompare(b));
    const many = Object.entries(cards).filter(([n, c]) => c > 4 && !/Basic/.test(meta.cards[n].type)).map(x => x[0]);
    el.innerHTML = `<select aria-label="Deck ${k + 1}">${meta.decks.map(d => `<option value="${d.slug}" ${d.slug === s.slug ? "selected" : ""}>${esc(label(d)[0])}</option>`).join("")}</select>
      <p class="plan">${esc(cap(label(base)[1]))}</p>
      <details ${open[k] ? "open" : ""}><summary>${s.cards ? "Edited list" : "Card list"}, ${total} cards</summary>
      <ul class="list">${names.map(n => `<li class="${(cards[n] || 0) !== (base.cards[n] || 0) ? "changed" : ""}"><button class="pm" data-d="-1" data-n="${esc(n)}" aria-label="One less ${esc(n)}">−</button><span class="n">${cards[n] || 0}</span><button class="pm" data-d="1" data-n="${esc(n)}" aria-label="One more ${esc(n)}">+</button>${name(n)}<span class="cost">${cost(meta.cards[n].cost)}</span></li>`).join("")}</ul>
      <div class="edit"><input type="text" list="pool" placeholder="Add a card (decks and maybeboards)" aria-label="Add a card">${s.cards ? `<button data-reset>Undo changes</button>` : ""}</div>
      ${total !== 60 || many.length ? `<p class="warn">${total !== 60 ? `${total} cards instead of 60. ` : ""}${many.length ? `More than four: ${esc(many.join(", "))}.` : ""}</p>` : ""}</details>`;
  });
}
document.querySelector(".sides").addEventListener("change", e => {
  const el = e.target.closest(".side"), k = +el.dataset.side;
  if (e.target.tagName === "SELECT") { sides[k] = { slug: e.target.value, cards: null }; drawSides(opened()); }
  else { const n = Object.keys(meta.cards).find(c => c.toLowerCase() === e.target.value.trim().toLowerCase()); if (n) change(k, n, 1); }
});
const opened = () => [...document.querySelectorAll(".side details")].map(d => d.open);
function change(k, n, d) {
  const c = { ...list(k) };
  c[n] = Math.max(0, (c[n] || 0) + d);
  if (!c[n]) delete c[n];
  const base = deck(sides[k].slug).cards, same = Object.keys({ ...c, ...base }).every(x => c[x] === base[x]);
  sides[k].cards = same ? null : c;
  drawSides(opened());
  document.querySelector(`.side[data-side="${k}"] [data-n="${CSS.escape(n)}"][data-d="${d}"]`)?.focus();
}
document.querySelector(".sides").addEventListener("click", e => {
  const el = e.target.closest(".side"), k = el && +el.dataset.side;
  if (e.target.dataset.d) change(k, e.target.dataset.n, +e.target.dataset.d);
  if ("reset" in e.target.dataset) { sides[k].cards = null; drawSides(opened()); }
});

// charts are drawn at the size they are shown, so that their text stays readable
const chartWidth = s => Math.max(280, $(s).clientWidth);
let shown = null;
addEventListener("resize", () => { if (shown) drawResults(...shown); if (game) { drawLife(); show(at); } });

// ---- statistics
let job = 0;
async function run() {
  const me = ++job, n = +$("#games").value, mc = +$("#pilot").value, size = mc ? 2 : 50;
  const decks = request(), names = [title(0), title(1)], seed = 1 + 2 * Math.floor(Math.random() * 1e6);
  const sum = { n: 0, wins: [0, 0], on_play: [0, 0], alt: [0, 0], mana: [0, 0], open: 0, rounds: {}, cards: [{}, {}] };
  let next = 0, last = 0;
  $("#run").disabled = true; $("#stop").hidden = false; $("#status").textContent = "Starting the engine…";
  const add = r => {
    sum.n += r.n; sum.open += r.open;
    for (const k of [0, 1]) {
      for (const f of ["wins", "on_play", "alt", "mana"]) sum[f][k] += r[f][k];
      for (const [c, v] of Object.entries(r.cards[k])) { const e = sum.cards[k][c] ??= [0, 0]; e[0] += v[0]; e[1] += v[1]; }
    }
    for (const [t, v] of Object.entries(r.rounds)) { const e = sum.rounds[t] ??= [0, 0]; e[0] += v[0]; e[1] += v[1]; }
  };
  try {
    await Promise.all(workers.map(async (_, w) => {
      while (next < n && me === job) {
        const at = next; next += size;
        const r = await ask({ cmd: "run", decks, seed: seed + at, n: Math.min(size, n - at), mc }, w);
        if (me !== job) return;
        add(r);
        $("#status").textContent = `${sum.n} of ${n} games`;
        if (performance.now() - last > 250) { last = performance.now(); drawResults(sum, names); }
      }
    }));
    if (me !== job) return;
    drawResults(sum, names);
    $("#status").textContent = `${sum.n} games played`;
  } catch (e) { if (me !== job) return; job++; $("#status").textContent = e.message; }
  $("#run").disabled = false; $("#stop").hidden = true;
}
$("#run").onclick = run;
$("#stop").onclick = () => { job++; $("#run").disabled = false; $("#stop").hidden = true; $("#status").textContent += ", stopped"; };

function drawResults(s, names) {
  shown = [s, names];
  const p = s.wins[0] / s.n, e = 1.96 * Math.sqrt(Math.max(p * (1 - p), .0025) / s.n), games = [s.wins[0], s.wins[1]];
  const sure = p - e > .5 ? `${names[0]} is ahead.` : p + e < .5 ? `${names[1]} is ahead.` : "Too close to call with this many games.";
  const rounds = Object.keys(s.rounds).map(Number), lo = Math.min(...rounds), hi = Math.max(...rounds);
  const mid = (() => { let c = 0; for (const r of rounds.sort((a, b) => a - b)) { c += s.rounds[r][0] + s.rounds[r][1]; if (2 * c >= s.n - s.open) return r; } })();
  const play = (s.on_play[0] + s.on_play[1]) / Math.max(1, s.n - s.open);
  const alt = k => s.alt[k] ? `${names[k]} won ${s.alt[k]} by combo, poison or a card's own win. ` : "";
  $("#results").innerHTML = `<div class="score"><div class="big"><div><span>${esc(names[0])}</span><b>${pct(p)}%</b></div><div><span>${esc(names[1])}</span><b>${pct(s.wins[1] / s.n)}%</b></div></div>
    <div class="split" role="img" aria-label="${esc(names[0])} ${pct(p)}%"><i style="width:${100 * p}%"></i><i></i></div>
    <p>${esc(sure)} ±${(100 * e).toFixed(1)} points after ${s.n} games. ${esc(alt(0) + alt(1))}Half the games are over by round ${mid ?? "–"}. The player who starts wins ${pct(play)}%.</p></div>
    <div class="grid"><div class="panel wide"><h3>When each deck wins</h3>${key(names)}${histogram(s.rounds, lo, hi, names)}</div>${[0, 1].map(k => cardTable(s, k, names)).join("")}</div>`;
}
const key = names => `<div class="key"><span class="a"><i></i>${esc(names[0])}</span><span class="b"><i></i>${esc(names[1])}</span></div>`;
function histogram(r, lo, hi, names) {
  if (!isFinite(lo)) return "";
  hi = Math.max(hi, lo + 7);
  const W = chartWidth("#results") - 34, H = 190, top = Math.max(1, ...Object.values(r).flat()), x = i => 34 + (i - lo) * (W - 40) / (hi - lo + 1), bw = Math.min(22, (W - 40) / (hi - lo + 1) / 2 - 2), y = v => 160 - v / top * 145;
  let o = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Wins by round"><line x1="34" x2="${W}" y1="160" y2="160" stroke="var(--axis)"/><text x="30" y="${y(top) + 4}" text-anchor="end">${top}</text><line x1="34" x2="${W}" y1="${y(top)}" y2="${y(top)}" stroke="var(--line)"/>`;
  const step = Math.ceil((hi - lo + 1) / (W / 40));
  for (let i = lo; i <= hi; i++) {
    const v = r[i] || [0, 0], c = x(i) + (W - 40) / (hi - lo + 1) / 2;
    v.forEach((n, k) => { if (n) { const h = 160 - y(n), q = Math.min(4, h), l = k ? c + 1 : c - 1 - bw; o += `<path d="M${l} 160v${-(h - q)}q0 ${-q} ${q} ${-q}h${bw - 2 * q}q${q} 0 ${q} ${q}v${h - q}z" fill="var(${k ? "--b" : "--a"})"/>`; } });
    if ((i - lo) % step === 0) o += `<text x="${c}" y="178" text-anchor="middle">${i}</text>`;
    o += `<rect x="${x(i)}" y="0" width="${(W - 40) / (hi - lo + 1)}" height="180" fill="transparent" data-tip="Round ${i}: ${esc(names[0])} won ${v[0]}, ${esc(names[1])} ${v[1]}"/>`;
  }
  return o + "</svg>";
}
function cardTable(s, k, names) {
  const base = s.wins[k] / s.n, min = Math.max(10, s.n / 50);
  const rows = Object.entries(s.cards[k]).filter(([n, v]) => v[0] >= min && !/Basic/.test(meta.cards[n]?.type)).map(([n, v]) => ({ n, g: v[0], w: v[1] / v[0], d: v[1] / v[0] - base })).sort((a, b) => b.d - a.d);
  const max = Math.max(.05, ...rows.map(r => Math.abs(r.d)));
  return `<div class="panel ${k ? "b" : "a"}"><h3>${esc(names[k])}: win rate when a card is seen</h3><p>Compared with the deck's ${pct(base)}%. Long games show more cards, so slow decks see everything pushed one way.</p>
    <table class="cards"><thead><tr><th>Card</th><th>Win %</th><th style="width:34%">vs. average</th></tr></thead><tbody>${rows.map(r => {
      const w = 50 * Math.abs(r.d) / max;
      return `<tr data-tip="Seen in ${r.g} games, won ${(100 * r.w).toFixed(1)}% (±${(196 * Math.sqrt(r.w * (1 - r.w) / r.g)).toFixed(1)})"><td>${name(r.n)}</td><td>${pct(r.w)}</td><td><div class="dev"><i style="width:${w}%;${r.d >= 0 ? "left:50%;border-radius:0 4px 4px 0" : `right:50%;opacity:.55;border-radius:4px 0 0 4px`}"></i></div></td></tr>`;
    }).join("")}</tbody></table></div>`;
}

// ---- replay
let game = null, at = 0;
async function watch() {
  const seed = Math.max(1, Math.floor(+$("#seed").value) || 1), names = [title(0), title(1)];
  $("#seed").value = seed; $("#wstatus").textContent = "Playing…";
  try {
    const g = await ask({ cmd: "watch", decks: request(), seed, mc: 0 });
    // deck of each seat
    g.side = g.first ? [0, 1] : [1, 0];
    g.names = names;
    g.text = g.log.map(l => l.replace(/P[12] ([AB])\b/g, (_, x) => names[x === "A" ? 0 : 1]));
    game = g; at = 0;
    $("#pos").max = g.frames.length - 1;
    $("#replay").hidden = false;
    $("#wstatus").textContent = `${names[0]} against ${names[1]}: ${g.winner == null ? "nobody" : names[g.side[g.winner]]} wins in round ${Math.ceil(g.turns / 2)}`;
    drawLife(); show(0);
    history.replaceState(null, "", sides.some(s => s.cards) ? "#watch" : `#${sides[0].slug}-${sides[1].slug}-${seed}`);
  } catch (e) { $("#wstatus").textContent = e.message; }
}
$("#load").onclick = watch;
$("#random").onclick = () => { $("#seed").value = 1 + Math.floor(Math.random() * 99999); watch(); };
$("#seed").onkeydown = e => { if (e.key === "Enter") watch(); };
$("#pos").oninput = e => show(+e.target.value);
$("#next").onclick = () => show(at + 1);
$("#prev").onclick = () => show(at - 1);
const turnAt = i => game.frames[i][1].turn;
$("#nextt").onclick = () => { let i = at; while (i < game.frames.length - 1 && turnAt(i) === turnAt(at)) i++; show(i); };
$("#prevt").onclick = () => { let i = at; while (i > 0 && turnAt(i) === turnAt(at)) i--; while (i > 0 && turnAt(i - 1) === turnAt(i)) i--; show(i); };

function show(i) {
  at = Math.max(0, Math.min(game.frames.length - 1, i));
  $("#pos").value = at;
  $("#prev").disabled = $("#prevt").disabled = at === 0;
  $("#next").disabled = $("#nextt").disabled = at === game.frames.length - 1;
  const [n, f] = game.frames[at], before = at ? new Set(game.frames[at - 1][1].bf.map(m => m.id)) : new Set();
  const byId = new Map(f.bf.map(m => [m.id, m]));
  const seats = game.side[0] === 0 ? [0, 1] : [1, 0]; // deck A on top
  $("#board").innerHTML = seats.map(p => {
    const q = f.pl[p], k = game.side[p], mine = f.bf.filter(m => m.ctrl === p);
    const tile = (m, count = 1) => {
      const on = byId.get(m.on), extra = [m.kind === "creature" ? `<b>${m.p}/${m.t}</b>` : m.kind === "planeswalker" ? `<b>${m.charge}</b>` : "",
        m.counters && m.kind === "creature" ? `<small>${m.counters > 0 ? "+" : ""}${m.counters} counters</small>` : "", m.dmg ? `<small>${m.dmg} damage</small>` : "", on ? `<small>on ${esc(on.name)}</small>` : "", m.kind === "other" && m.charge ? `<small>${m.charge} counters</small>` : ""].join("");
      return `<button class="tile ${m.tapped ? "tapped" : ""} ${m.attacking ? "attacking" : ""} ${at && !before.has(m.id) ? "new" : ""}" data-card="${esc(m.token ? m.name.replace(/ \d+\/\d+$/, "") : m.name)}" ${m.tapped ? 'data-tip="Tapped"' : ""}>${count > 1 ? `<b>${count}×</b>` : ""}${esc(m.token ? m.name.replace(/ \d+\/\d+$/, " token") : m.name)}${extra}</button>`;
    };
    const lands = {};
    for (const m of mine.filter(m => m.kind === "land")) (lands[m.name + m.tapped] ??= []).push(m);
    return `<div class="half ${k ? "b" : "a"}"><div class="who"><b>${esc(game.names[k])}</b><span class="hp">${q.life}</span><span>life</span>${q.poison ? `<span>${q.poison} poison</span>` : ""}<span>${q.library.toLocaleString()} in library</span><span data-tip="${esc(q.gy.join(", ") || "Empty")}">${q.gy.length} in graveyard</span>${q.exile.length ? `<span data-tip="${esc(q.exile.join(", "))}">${q.exile.length} exiled</span>` : ""}${f.active === p && f.turn ? `<span class="now">their turn</span>` : ""}</div>
      <div class="row">${mine.filter(m => m.kind === "creature").map(m => tile(m)).join("")}</div>
      <div class="row">${mine.filter(m => m.kind === "other" || m.kind === "planeswalker").map(m => tile(m)).join("")}${Object.values(lands).map(l => tile(l.some(m => !before.has(m.id)) && at ? l.find(m => !before.has(m.id)) : l[0], l.length)).join("")}</div>
      <div class="hand">Hand: ${q.hand.map(name).join(" ") || "empty"}</div></div>`;
  }).join("");
  const from = at ? game.frames[at - 1][0] : 0;
  let start = n; while (start > 0 && !game.text[start - 1].startsWith("==")) start--;
  $("#turnname").textContent = f.turn ? `Round ${Math.ceil(f.turn / 2)}, ${game.names[game.side[f.active]]}` : "Opening hands";
  const lines = game.text.slice(start, n).map((l, i) => [l, i + start]).filter(([l]) => !/^\s+hand:/.test(l));
  $("#log").innerHTML = lines.map(([l, i]) => `<li class="${/^ {4}/.test(l) ? "sub2" : ""} ${i >= from ? "cur" : ""}">${esc(cap(l.replace(/^\*+/, "").trim()))}</li>`).join("") || `<li>${f.turn ? "The turn begins." : "Both players keep these hands."}</li>`;
  $("#log").scrollTop = 1e6;
  const m = $("#marker"); if (m) { const x = lifeX(f.turn); m.setAttribute("x1", x); m.setAttribute("x2", x); }
}
let lifeX = () => 0;
function drawLife() {
  // life at the end of each turn
  const last = {}; for (const [, f] of game.frames) last[f.turn] = f;
  const turns = Object.keys(last).map(Number), end = Math.max(...turns), W = chartWidth("#replay"), H = 170;
  const clip = v => Math.max(0, Math.min(40, v)), top = Math.max(20, ...turns.flatMap(t => last[t].pl.map(q => clip(q.life))));
  lifeX = t => 34 + t / end * (W - 130);
  const y = v => 145 - clip(v) / top * 130, ends = [];
  const lines = [0, 1].map(k => {
    const p = game.side.indexOf(k), pts = turns.map(t => [lifeX(t), y(last[t].pl[p].life)]);
    ends.push(pts.at(-1)[1]);
    return `<polyline points="${pts.map(q => q.join()).join(" ")}" fill="none" stroke="var(${k ? "--b" : "--a"})" stroke-width="2" stroke-linejoin="round"/>`;
  });
  if (Math.abs(ends[0] - ends[1]) < 14) { const u = ends[0] <= ends[1] ? 0 : 1; ends[u] -= 7; ends[1 - u] += 7; }
  $("#life").innerHTML = `<figcaption>Life after each turn. Click to go there.</figcaption>${key(game.names)}<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Life totals"><line x1="34" x2="${W - 96}" y1="145" y2="145" stroke="var(--axis)"/><line x1="34" x2="${W - 96}" y1="${y(20)}" y2="${y(20)}" stroke="var(--line)"/><text x="28" y="149" text-anchor="end">0</text><text x="28" y="${y(20) + 4}" text-anchor="end">20</text>
    <line id="marker" y1="8" y2="145" stroke="var(--ink2)" stroke-dasharray="3 3"/>${lines.join("")}${[0, 1].map(k => `<text x="${W - 90}" y="${ends[k] + 4}">${esc(game.names[k])}</text>`).join("")}
    ${turns.map(t => `<rect data-turn="${t}" x="${lifeX(t) - (W - 130) / end / 2}" y="0" width="${(W - 130) / end}" height="150" fill="transparent" style="cursor:pointer" data-tip="${t ? `Round ${Math.ceil(t / 2)}: ` : "Start: "}${[0, 1].map(k => `${esc(game.names[k])} ${last[t].pl[game.side.indexOf(k)].life}`).join(", ")}"/>`).join("")}
    <text x="${W / 2 - 48}" y="165" text-anchor="middle">${Math.ceil(end / 2)} rounds</text></svg>`;
}
$("#life").onclick = e => { const t = e.target.dataset?.turn; if (t != null) show(game.frames.findIndex(f => f[1].turn === +t)); };

// ---- start
try {
  [meta, tables] = await Promise.all([ask({ cmd: "meta" }), fetch("matrix.json").then(r => r.json())]);
  const pool = document.createElement("datalist"); pool.id = "pool";
  pool.innerHTML = Object.keys(meta.cards).filter(n => meta.pool.includes(n) || meta.decks.some(d => d.cards[n])).sort().map(n => `<option value="${esc(n)}">`).join("");
  document.body.append(pool);
  const h = location.hash.match(/^#(\w+)-(\w+)-(\d+)$/);
  if (h && deck(h[1]) && deck(h[2])) { sides[0].slug = h[1]; sides[1].slug = h[2]; $("#seed").value = h[3]; }
  drawMatrix(); drawSides();
  if (h) { await watch(); $("#watch").scrollIntoView(); }
} catch (e) { $("#matrix-sub").textContent = "The page could not start: " + e.message; }
