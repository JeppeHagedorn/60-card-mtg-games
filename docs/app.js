import { Table, setImages, img, artist } from "./table.js?v=673590aab2";
import { Seat } from "./seat.js?v=673590aab2";
const $ = s => document.querySelector(s);
const esc = s => String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const pct = x => (100 * x).toFixed(0);
const cap = s => s[0].toUpperCase() + s.slice(1);

// ---- engine
const workers = Array.from({ length: Math.max(1, Math.min(4, (navigator.hardwareConcurrency || 2) - 1)) }, () => new Worker("worker.js?v=673590aab2"));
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

// a format is a tab: its decks, its results and the matchup it opens with
const FORMATS = { beginner: { name: "Beginner decks", start: ["white", "green"] }, pauper: { name: "Pauper", start: ["ptron", "pblack"] } };
let format = "beginner", all_;
let meta, tables, pilotTable = "strong", deckTable = "original";
const ADJUSTED = { white: "white3", black: "black2", blue: "blue2", bant: "bant3", golgari: "golgari2" };
const FACE = { green: "Ghalta, Primal Hunger", red: "Chandra's Spitfire", white: "Knight-Captain of Eos", black: "Doom Whisperer", blue: "Jace, Unraveler of Secrets", golgari: "Vraska the Unseen", orzhov: "Liliana, Death's Majesty", izzet: "Haughty Djinn", bant: "Axebane Guardian", white2: "Darien, King of Kjeldor", white3: "Darien, King of Kjeldor", black2: "Doom Whisperer", blue2: "Cryptic Serpent", bant2: "Wall of Omens", bant3: "Hover Barrier", golgari2: "Vraska the Unseen", ptron: "Urza's Tower", paltar: "Myr Retriever", pblack: "Gray Merchant of Asphodel", pwhite: "Leonardo, Big Brother", pburn: "Guttersnipe", paffinity: "Myr Enforcer", pelves: "Priest of Titania", pfaeries: "Spellstutter Sprite", pterror: "Tolarian Terror", prally: "Goblin Bushwhacker", pbogles: "Slippery Bogle" };
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const mine = () => meta.decks.filter(d => d.format === format);
const options = slug => { const o = l => l.map(d => `<option value="${d.slug}" ${d.slug === slug ? "selected" : ""}>${esc(label(d)[0])}</option>`).join(""), old = d => !/\d$/.test(d.slug); if (mine().every(old)) return o(mine()); return `<optgroup label="Original decks">${o(mine().filter(old))}</optgroup><optgroup label="Adjusted decks">${o(mine().filter(d => !old(d)))}</optgroup>`; };
const sides = [{ slug: "white", cards: null }, { slug: "green", cards: null }];
const deck = slug => meta.decks.find(d => d.slug === slug);
const label = d => { const m = d.name.match(/^(?:#\d+ )?([^:]+): (.*)$/); return m ? [m[1], m[2]] : [cap(d.slug), d.name]; };
const list = k => sides[k].cards ?? deck(sides[k].slug).cards;
const plain = slug => label(deck(slug))[0];
const title = k => plain(sides[k].slug) + (sides[k].cards ? " (edited)" : "") + (sides[0].slug === sides[1].slug && !sides[0].cards && !sides[1].cards ? [" A", " B"][k] : "");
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
  readCard(t.dataset.card);
});
function readCard(n) {
  const c = meta.cards[n];
  tip.hidden = zoom.hidden = true; pause();
  $("#card").innerHTML = (img(n) ? `<img class="big" src="${img(n)}" alt="">` : "") + (c
    ? `<h3><span>${esc(n)}</span><span>${cost(c.cost)}</span></h3><p class="type">${esc(c.type)}${c.power != null ? ` · ${esc(c.power)}/${esc(c.toughness)}` : ""}${c.loyalty ? ` · loyalty ${esc(c.loyalty)}` : ""}</p>
       <p>${esc(c.text || "")}</p>${c.note ? `<p class="note"><strong>In this simulator:</strong> ${esc(c.note)}.</p>` : ""}
       <p><a href="https://scryfall.com/search?q=${encodeURIComponent('!"' + n + '"')}" target="_blank" rel="noopener">See the card on Scryfall</a></p><form method="dialog"><button>Close</button></form>`
    : `<h3>${esc(n.replace(/ \d+\/\d+$/, ""))}</h3><p class="type">Token</p><form method="dialog"><button>Close</button></form>`);
  $("#card").showModal();
}

// a card under the mouse is shown large
const zoom = $("#zoom");
document.addEventListener("pointermove", e => {
  const t = e.pointerType !== "touch" && e.target.closest?.("[data-card], [data-zoom]"), u = t && !t.closest("dialog") && img(t.dataset.card || t.dataset.zoom);
  zoom.hidden = !u;
  if (!u) return;
  if (zoom.src !== u) zoom.src = u;
  const w = 270, h = w * 1.394;
  zoom.style.left = (e.clientX + 28 + w > innerWidth ? Math.max(8, e.clientX - w - 28) : e.clientX + 28) + "px";
  zoom.style.top = Math.max(8, Math.min(e.clientY - h / 2, innerHeight - h - 8)) + "px";
});
function pileOf(names, heading) {
  $("#card").innerHTML = `<h3>${esc(heading)}</h3>${names.length ? `<div class="pile">${names.map(n => `<img src="${img(n)}" alt="${esc(n)}" loading="lazy">`).join("")}</div>` : "<p>No cards.</p>"}<form method="dialog"><button>Close</button></form>`;
  $("#card").classList.add("wide"); $("#card").showModal();
}
$("#card").onclose = () => $("#card").classList.remove("wide");

// ---- formats
function drawAll() {
  tables = all_[format];
  $("#formats").innerHTML = Object.entries(FORMATS).map(([k, f]) => `<button data-f="${k}" aria-current="${k === format}">${f.name}</button>`).join("");
  drawMatrix(); drawCompare(); drawSides();
}
function setFormat(f) {
  format = f; deckTable = "original";
  FORMATS[f].start.forEach((slug, k) => { sides[k] = { slug, cards: null }; });
}
$("#formats").onclick = e => {
  const f = e.target.dataset.f; if (!f || f === format) return;
  // a game or a run of the other format ends here
  pause(); seat.close(); game = null; $("#replay").hidden = true; job++; $("#run").disabled = false; $("#stop").hidden = true; $("#status").textContent = ""; $("#results").innerHTML = ""; shown = null;
  history.replaceState(null, "", f === "beginner" ? location.pathname : "#" + f);
  setFormat(f); drawAll();
};

// ---- matrix
function drawMatrix() {
  const adj = deckTable === "adjusted";
  const has = { strong: adj ? tables.strongAdjusted : tables.strong, fast: true }, pair = tables.decks.length < 3;
  $("#matrix").classList.toggle("pair", pair);
  $("#h-matrix").textContent = pair ? "Head to head" : "Every deck against every other";
  const use = has[pilotTable] ? pilotTable : "fast";
  const t = use === "fast" ? tables.all : adj ? tables.strongAdjusted : tables.strong;
  const all = tables.decks.map(d => adj && ADJUSTED[d] || d).filter(d => t.win[d]);
  const mean = a => { const o = all.filter(b => b !== a); return o.reduce((s, b) => s + t.win[a][b][0], 0) / o.length; };
  const order = [...all].sort((a, b) => mean(b) - mean(a));
  const short = s => plain(s).replace(/,.*/, "") + (adj && /\d$/.test(s) ? "*" : "");
  $("#matrix-sub").textContent = t.note + (adj ? " * adjusted deck." : "") + " 50 would be even. Click a cell to try that matchup.";
  $("#matrix").innerHTML = `<thead><tr><th><span>Win % of the row deck</span></th>${order.map(b => `<th scope="col">${short(b)}</th>`).join("")}${pair ? "" : `<th scope="col">Average</th>`}</tr></thead><tbody>` +
    order.map(a => `<tr><th scope="row">${short(a)}</th>` + order.map(b => {
      if (a === b) return `<td class="self">–</td>`;
      const [w, n] = t.win[a][b], x = Math.min(1, Math.abs(w - 50) / 35) * 62;
      return `<td><button style="--c:color-mix(in oklab, var(${w >= 50 ? "--a" : "--bad"}) ${x.toFixed(0)}%, var(--mid))" data-a="${a}" data-b="${b}" data-tip="${short(a)} wins ${w.toFixed(1)}% against ${short(b)} (±${(196 * Math.sqrt(w / 100 * (1 - w / 100) / n)).toFixed(1)}, ${n} games). Click to try it.">${w.toFixed(pair ? 1 : 0)}</button></td>`;
    }).join("") + (pair ? "" : `<td class="mean">${mean(a).toFixed(0)}</td>`) + "</tr>").join("") + "</tbody>";
  const seg = (l, now) => l.map(([k, n, ok]) => `<button data-t="${k}" aria-pressed="${k === now}" ${ok === false ? "disabled" : ""}>${n}</button>`).join("");
  $("#deck-seg").hidden = !tables.decks.some(d => ADJUSTED[d]);
  $("#deck-seg").innerHTML = seg([["original", "Original decks"], ["adjusted", "Adjusted decks"]], deckTable);
  $("#pilot-seg").innerHTML = seg([["strong", "Strong pilot", !!has.strong], ["fast", "Fast pilot"]], use);
}
$("#pilot-seg").onclick = e => { const t = e.target.dataset.t; if (t) { pilotTable = t; drawMatrix(); } };
$("#deck-seg").onclick = e => { const t = e.target.dataset.t; if (t) { deckTable = t; drawMatrix(); } };
$("#matrix").onclick = e => {
  const b = e.target.closest("button[data-a]");
  if (!b) return;
  sides[0] = { slug: b.dataset.a, cards: null }; sides[1] = { slug: b.dataset.b, cards: null };
  drawSides(); $("#play").scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" }); run();
};

// ---- original against adjusted
function drawCompare() {
  const any = tables.decks.some(d => ADJUSTED[d]);
  $("#s-compare").hidden = !any; if (!any) return;
  const W = tables.all.win, mean = (a, field) => { const o = field.filter(b => b !== a && b.replace(/\d$/, "") !== a.replace(/\d$/, "")); return o.reduce((s, b) => s + W[a][b][0], 0) / o.length; };
  const old = tables.decks, fair = old.map(d => ADJUSTED[d] || d);
  const bar = (a, b) => `<div class="dumb" data-tip="Original ${a.toFixed(1)}%, adjusted ${b.toFixed(1)}%"><i class="mid"></i><i class="span" style="left:${Math.min(a, b)}%;width:${Math.abs(a - b)}%"></i><i class="dot" style="left:${a}%"></i><i class="dot now" style="left:${b}%"></i></div>`;
  $("#compare").innerHTML = `<div class="key2"><span><i class="dot"></i>Original</span><span><i class="dot now"></i>Adjusted</span><span>Line in the middle: 50%</span></div>` + Object.entries(ADJUSTED).map(([a, b]) => {
    const x = deck(a).cards, y = deck(b).cards, diff = [...new Set([...Object.keys(x), ...Object.keys(y)])].map(n => [n, (y[n] || 0) - (x[n] || 0)]).filter(d => d[1]);
    const chips = up => diff.filter(d => d[1] > 0 === up).map(([n, d]) => `<li><span>${up ? "+" : "−"}${Math.abs(d)}</span>${name(n)}</li>`).join("");
    const row = (t, f) => { const p = mean(a, f), q = mean(b, f); return `<div class="cmp"><span>${t}</span>${bar(p, q)}<b>${p.toFixed(0)} → ${q.toFixed(0)}</b></div>`; };
    return `<article class="panel"><h3>${esc(plain(a))}</h3>${row("Against the original decks", old)}${row("Against the adjusted decks", fair)}
      <details><summary>${diff.filter(d => d[1] > 0).reduce((s, d) => s + d[1], 0)} cards changed</summary><div class="diff"><ul>${chips(false)}</ul><ul>${chips(true)}</ul></div></details>
      <div class="controls"><button data-a="${b}" data-b="${a}">Watch them play each other</button><span>Adjusted wins ${W[b][a][0].toFixed(0)}% of those</span></div></article>`;
  }).join("");
}
$("#compare").onclick = e => {
  const d = e.target.dataset; if (!d.a) return;
  sides[0] = { slug: d.a, cards: null }; sides[1] = { slug: d.b, cards: null };
  drawSides(); toTable(); watch();
};
const toTable = () => $("#boxes").scrollIntoView({ behavior: calm.matches ? "auto" : "smooth" });

// ---- decks
const isLand = n => /Land/.test(meta.cards[n].type);
function drawBoxes() {
  const w = !sides.some(s => s.cards) && sides[0].slug !== sides[1].slug && tables.all.win[sides[0].slug]?.[sides[1].slug]?.[0];
  $("#boxes").innerHTML = sides.map((s, k) => `<div class="box ${k ? "b" : "a"}" style="background-image:url('${img(FACE[s.slug], "art_crop")}')"><div>
    <select aria-label="${k ? "Deck at the top" : "Deck at the bottom"}" data-k="${k}">${options(s.slug)}</select>
    <span>${esc(cap(label(deck(s.slug))[1]))}${s.cards ? " (edited)" : ""}</span>${w ? `<b>${k ? 100 - Math.round(w) : Math.round(w)}%<small> of games won</small></b>` : ""}</div></div>`).join("");
  $("#credit").textContent = `Art above: ${sides.map(s => `${FACE[s.slug]} by ${artist(FACE[s.slug])}`).join("; ")}.`;
}
$("#boxes").onchange = e => { sides[+e.target.dataset.k] = { slug: e.target.value, cards: null }; drawSides(opened()); };
function drawSides(open = [false, false]) {
  drawBoxes();
  document.querySelectorAll(".side").forEach((el, k) => {
    const s = sides[k], base = deck(s.slug), cards = list(k), sum = o => Object.values(o).reduce((a, b) => a + b, 0), total = sum(cards), size = sum(base.cards);
    const names = [...new Set([...Object.keys(base.cards), ...Object.keys(cards)])].sort((a, b) => isLand(a) - isLand(b) || a.localeCompare(b));
    const many = Object.entries(cards).filter(([n, c]) => c > 4 && !/Basic/.test(meta.cards[n].type)).map(x => x[0]);
    el.innerHTML = `<select aria-label="Deck ${k + 1}">${options(s.slug)}</select>
      <p class="plan">${esc(cap(label(base)[1]))}${base.source ? `<br><small>List: ${esc(base.source)}</small>` : ""}</p>
      <details ${open[k] ? "open" : ""}><summary>${s.cards ? "Edited list" : "Card list"}, ${total} cards</summary>
      <ul class="list">${names.map(n => `<li class="${(cards[n] || 0) !== (base.cards[n] || 0) ? "changed" : ""}"><button class="pm" data-d="-1" data-n="${esc(n)}" aria-label="One less ${esc(n)}">−</button><span class="n">${cards[n] || 0}</span><button class="pm" data-d="1" data-n="${esc(n)}" aria-label="One more ${esc(n)}">+</button>${name(n)}<span class="cost">${cost(meta.cards[n].cost)}</span></li>`).join("")}</ul>
      ${base.sideboard ? `<h4>Sideboard, not used here</h4><ul class="list">${Object.entries(base.sideboard).map(([n, c]) => `<li><span class="n">${c}</span><a class="name" href="https://scryfall.com/search?q=${encodeURIComponent('!"' + n + '"')}" target="_blank" rel="noopener">${esc(n)}</a></li>`).join("")}</ul>` : ""}
      <div class="edit"><input type="text" list="pool" placeholder="Add a card (decks and maybeboards)" aria-label="Add a card">${s.cards ? `<button data-reset>Undo changes</button>` : ""}</div>
      ${total !== size || many.length ? `<p class="warn">${total !== size ? `${total} cards instead of ${size}. ` : ""}${many.length ? `More than four: ${esc(many.join(", "))}.` : ""}</p>` : ""}</details>`;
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
addEventListener("resize", () => { if (shown) drawResults(...shown); if (game && !game.q) drawLife(), mark(); });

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

// ---- a game at the table
let game = null, at = 0, playing = false, run_ = 0;
const table = new Table($("#table"));
const sleep = ms => new Promise(f => setTimeout(f, ms));
/** What the page needs to show a game that the engine played. */
function prepare(g, names, you) {
  g.side = g.first ? [0, 1] : [1, 0]; // deck of each seat
  g.names = you ? [`${names[0]} (you)`, names[1]] : names;
  g.text = g.log.map(l => l.replace(/P[12] ([AB])\b/g, (_, x) => names[x === "A" ? 0 : 1]).replace(/([A-Z][a-z]+) \d+\/\d+(?= \d+\/\d+| \(| blocks| deals|$)/g, "$1"));
  return g;
}
const link = you => history.replaceState(null, "", sides.some(s => s.cards) ? "#watch" : `#${sides[0].slug}-${sides[1].slug}-${$("#seed").value}${you ? "-play" : ""}`);
function setTable(you) {
  $("#replay").hidden = false; $("#wstatus").textContent = "";
  $("#dock").hidden = !you; $("#replay").classList.toggle("seated", you);
  $("#open").checked = table.open = !you;
  table.clear();
}

// ---- a seat at the table: the engine plays the game again with your moves so far, up to your next decision
const seat = new Seat(table, $("#dock"), { send: m => move([...game.moves, m]), undo: () => move(game.moves.slice(0, -1), true), read: readCard });
async function sit() {
  pause(); seat.close();
  const seed = Math.max(1, Math.floor(+$("#seed").value) || 1), names = [title(0), title(1)];
  $("#seed").value = seed; $("#wstatus").textContent = "Shuffling…"; $("#sit").disabled = $("#load").disabled = true;
  try {
    const q = { cmd: "play", decks: request(), seed, mc: +$("#wpilot").value }, g = prepare(await ask({ ...q, moves: [] }), names, true);
    Object.assign(g, { q, plain: names, moves: [] });
    game = g; at = 0; setTable(true); link(true);
    $("#pos").max = g.frames.length - 1;
    show(0, false); $("#replay").scrollIntoView({ behavior: calm.matches ? "auto" : "smooth" }); play();
  } catch (e) { $("#wstatus").textContent = e.message; }
  $("#sit").disabled = $("#load").disabled = false;
}
$("#sit").onclick = () => sit();
async function move(moves, undone = false) {
  zoom.hidden = true;
  const old = game, slow = setTimeout(() => { if (game === old) seat.close("<p>Your opponent is thinking…</p>"); }, 300);
  try {
    const g = prepare(await ask({ ...old.q, moves }), old.plain, true);
    if (game !== old) return; // another game was started meanwhile
    Object.assign(g, { q: old.q, plain: old.plain, moves, heard: undone ? 0 : old.log.length });
    game = g; $("#pos").max = g.frames.length - 1;
    // the last frame was only the pause for the decision
    if (undone) { at = g.frames.length - 1; pause(); show(at, false); }
    else { at = Math.max(0, old.frames.length - 2); play(); }
  } catch (e) { if (game === old) { decide(); $("#dock").insertAdjacentHTML("afterbegin", `<p class="warn">${esc(e.message)}</p>`); } }
  finally { clearTimeout(slow); }
}
/** The bar below the table: your decision, or the way to it. */
function decide() {
  if (!game?.q) return;
  if (at < game.frames.length - 1) return seat.close(`<div class="q">${playing ? "" : "Looking back. "}</div><div class="row"><button id="tomove">${game.ask ? "To your move" : "To the end"}</button></div>`);
  if (!game.ask) return seat.close(`<div class="q">The game is over.</div><div class="row"><button data-do="back">Undo</button></div>`);
  seat.open(game.ask, game.frames[at][1], { me: game.me, them: game.plain[1], first: !game.moves.length });
}
$("#dock").addEventListener("click", e => { if (e.target.id === "tomove") jump(game.frames.length - 1); });

async function watch() {
  pause(); seat.close();
  const seed = Math.max(1, Math.floor(+$("#seed").value) || 1), names = [title(0), title(1)];
  $("#seed").value = seed; $("#wstatus").textContent = "Shuffling…"; $("#sit").disabled = $("#load").disabled = true;
  try {
    const g = prepare(await ask({ cmd: "watch", decks: request(), seed, mc: +$("#wpilot").value }), names);
    game = g; at = 0; setTable(false); link(false);
    $("#pos").max = g.frames.length - 1;
    drawLife(); show(0, false);
    play();
  } catch (e) { $("#wstatus").textContent = e.message; }
  $("#sit").disabled = $("#load").disabled = false;
}
$("#load").onclick = () => watch();
$("#random").onclick = () => {
  const d = mine().map(d => d.slug).sort(() => Math.random() - .5);
  sides[0] = { slug: d[0], cards: null }; sides[1] = { slug: d.find(x => x.replace(/\d$/, "") !== d[0].replace(/\d$/, "")), cards: null };
  $("#seed").value = 1 + Math.floor(Math.random() * 99999); drawSides(opened()); watch();
};
$("#seed").onkeydown = e => { if (e.key === "Enter") watch(); };

/** The spells cast between two frames: name, deck, and whether it answers another spell. */
function casts(i) {
  const out = [], f = game.frames[i - 1];
  let seat = f[1].active, by = null;
  for (const l of game.log.slice(Math.max(f[0], game.heard || 0), game.frames[i][0])) {
    const t = l.match(/^== turn.* P(\d)/), o = l.match(/^\s*P(\d) \w+ (responds|at the end of the turn)/), c = l.match(/^\s*cast (.+)/);
    if (t) seat = t[1] - 1;
    if (o) by = { seat: o[1] - 1, reply: o[2] === "responds" };
    if (!c) continue;
    const n = Object.keys(meta.cards).filter(n => c[1].startsWith(n)).sort((a, b) => b.length - a.length)[0];
    if (n) out.push({ n, k: game.side[by ? by.seat : seat], reply: !!by?.reply });
    by = null;
  }
  return out;
}
/** One step forward as it would look at a table; false if something else took over meanwhile. */
async function forward() {
  const me = ++run_, speed = +$("#speed").value;
  for (const c of calm.matches ? [] : casts(at + 1).filter(c => !game.q || c.k)) {
    table.cast(c.n, c.k, c.reply);
    await sleep(950 * speed);
    if (me !== run_) return false;
  }
  show(at + 1, true);
  if (game.q && at === game.frames.length - 1) return me === run_;
  const [n, f] = game.frames[at], old = game.frames[at - 1], text = game.log.slice(old[0], n).join("\n");
  await sleep((f.bf.some(m => m.blocking != null) ? 1500 : f.bf.some(m => m.attacking) ? 1200 : f.turn !== old[1].turn ? 850 : /cast|activate/.test(text) ? 800 : 600) * speed);
  return me === run_;
}
async function play() {
  if (!game) return;
  if (at >= game.frames.length - 1 && !game.q) show(0, false);
  playing = true; $("#playbtn").textContent = "Pause"; decide();
  if (!await (async () => { const me = ++run_; await sleep(game.q ? 0 : 700); return me === run_; })()) return;
  while (playing && at < game.frames.length - 1) if (!await forward()) return;
  pause();
}
function pause() { const was = playing; playing = false; run_++; $("#playbtn").textContent = "Play"; if (was || !seat.ask) decide(); }
const jump = i => { pause(); show(i, false); };
$("#playbtn").onclick = () => playing ? (pause(), show(at, true)) : play();
$("#pos").oninput = e => jump(+e.target.value);
$("#next").onclick = () => { if (playing) pause(); if (at < game.frames.length - 1) forward(); };
$("#prev").onclick = () => jump(at - 1);
const turnAt = i => game.frames[i][1].turn;
$("#nextt").onclick = () => { let i = at; while (i < game.frames.length - 1 && turnAt(i) === turnAt(at)) i++; jump(i); };
$("#prevt").onclick = () => { let i = at; while (i > 0 && turnAt(i) === turnAt(at)) i--; while (i > 0 && turnAt(i - 1) === turnAt(i)) i--; jump(i); };
$("#open").onchange = e => { table.open = e.target.checked; if (game) show(at, true); };
$("#full").onclick = () => document.fullscreenElement ? document.exitFullscreen() : $("#replay").requestFullscreen?.();
document.addEventListener("fullscreenchange", () => { $("#full").textContent = document.fullscreenElement ? "Leave full screen" : "Full screen"; });
document.addEventListener("keydown", e => {
  if (!game || $("#card").open || e.ctrlKey || e.metaKey || e.altKey || e.target.closest("input:not([type=range]), select, textarea")) return;
  const r = $("#board").getBoundingClientRect(); if (r.bottom < 80 || r.top > innerHeight - 80) return;
  const b = e.key === " " && !e.target.closest("button, summary, a") ? (seat.ask ? "#dock .primary" : "#playbtn") : e.key === "ArrowRight" ? (e.shiftKey ? "#nextt" : "#next") : e.key === "ArrowLeft" ? (e.shiftKey ? "#prevt" : "#prev") : null;
  if (b && $(b)) { e.preventDefault(); $(b).click(); }
});
$("#table").onclick = e => {
  const z = e.target.closest("[data-zone]"); if (!z || z.dataset.zone === "lib") return;
  pause(); const p = +z.dataset.p, q = game.frames[at][1].pl[p];
  pileOf([...(z.dataset.zone === "gy" ? q.gy : q.exile)].reverse(), `${game.names[game.side[p]]}: ${z.dataset.zone === "gy" ? "graveyard" : "exile"}`);
};

function show(i, move) {
  at = Math.max(0, Math.min(game.frames.length - 1, i));
  $("#pos").value = at;
  $("#prev").disabled = $("#prevt").disabled = at === 0;
  $("#next").disabled = $("#nextt").disabled = at === game.frames.length - 1;
  const [n, f] = game.frames[at];
  table.draw(f, { side: game.side, names: game.names }, !move || calm.matches);
  const from = at ? game.frames[at - 1][0] : 0;
  let start = n; while (start > 0 && !game.text[start - 1].startsWith("==")) start--;
  $("#turnname").textContent = f.turn ? `Round ${Math.ceil(f.turn / 2)}, ${game.names[game.side[f.active]]}` : "Opening hands";
  const lines = game.text.slice(start, n).map((l, i) => [l, i + start]).filter(([l]) => !/^\s+hand:/.test(l));
  $("#log").innerHTML = lines.map(([l, i]) => `<li class="${/^ {4}/.test(l) ? "sub2" : ""} ${i >= from ? "cur" : ""}">${esc(cap(l.replace(/^\*+/, "").trim()))}</li>`).join("") || `<li>${f.turn ? "The turn begins." : game.ask && !game.moves.length ? "The opening hand." : "Both players keep these hands."}</li>`;
  $("#log").scrollTop = 1e6;
  mark();
  if (!playing) decide();
  const over = at === game.frames.length - 1 && !game.ask, k = game.winner == null ? null : game.side[game.winner];
  $("#end").hidden = !over;
  if (over) $("#end").innerHTML = `<div><h3>${k == null ? "Nobody wins" : game.q && !k ? "You win" : `${esc(game.names[k])} wins`}</h3><p>Round ${Math.ceil(game.turns / 2)}, ${f.pl.map((q, p) => `${esc(game.names[game.side[p]])} at ${q.life}`).join(", ")}</p><div class="controls"><button class="primary" id="again">Next game</button><button id="look">Look at the table</button></div></div>`;
}
$("#end").onclick = e => {
  if (e.target.id === "look") $("#end").hidden = true;
  if (e.target.id === "again") { $("#seed").value = +$("#seed").value + 1; game.q ? sit() : watch(); }
};
function mark() { const m = $("#marker"); if (m && game && !game.q) { const x = lifeX(turnAt(at)); m.setAttribute("x1", x); m.setAttribute("x2", x); } }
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
$("#life").onclick = e => { const t = e.target.dataset?.turn; if (t != null) jump(game.frames.findIndex(f => f[1].turn === +t)); };

// ---- start
try {
  let pics;
  [meta, all_, pics] = await Promise.all([ask({ cmd: "meta" }), ...["matrix.json?v=673590aab2", "images.json?v=673590aab2"].map(f => fetch(f).then(r => r.json()))]);
  setImages(pics);
  const pool = document.createElement("datalist"); pool.id = "pool";
  pool.innerHTML = Object.keys(meta.cards).filter(n => meta.pool.includes(n) || meta.decks.some(d => d.cards[n])).sort().map(n => `<option value="${esc(n)}">`).join("");
  document.body.append(pool);
  const h = location.hash.match(/^#(\w+)-(\w+)-(\d+)(-play)?$/);
  if (h && deck(h[1]) && deck(h[2])) { sides[0].slug = h[1]; sides[1].slug = h[2]; $("#seed").value = h[3]; }
  if (h && deck(h[1])) format = deck(h[1]).format; else if (FORMATS[location.hash.slice(1)]) setFormat(location.hash.slice(1));
  drawAll();
  if (h) await (h[4] ? sit() : watch());
} catch (e) { $("#matrix-sub").textContent = "The page could not start: " + e.message; }
