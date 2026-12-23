// Your decisions at the table: what can be clicked on it, and the bar below with the question and the buttons.
// The engine (src/human.rs) says what can be chosen; the answer is one move, {act}, {attack} or {block}.
import { img } from "./table.js?v=b56452484a";
const esc = s => String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const cards = n => `${n} ${n === 1 ? "creature" : "creatures"}`;

export class Seat {
  /** send(move), undo(), read(card name) */
  constructor(table, dock, { send, undo, read }) {
    Object.assign(this, { table, dock, send, undo, read, ask: null, touch: false });
    const el = table.el;
    addEventListener("pointerdown", e => { this.touch = e.pointerType === "touch"; }, true);
    // a long press reads a card, a click plays it
    let timer = 0, held = false;
    el.addEventListener("pointerdown", e => {
      held = false; clearTimeout(timer);
      const c = e.target.closest("[data-card]"); if (!c || !this.ask) return;
      timer = setTimeout(() => { held = true; read(c.dataset.card); }, 480);
    });
    for (const t of ["pointerup", "pointercancel", "pointerleave"]) el.addEventListener(t, () => clearTimeout(timer));
    el.addEventListener("contextmenu", e => { if (this.ask && e.target.closest("[data-card]")) e.preventDefault(); });
    el.addEventListener("click", e => { if (held || (this.ask && this.click(e))) { held = false; e.stopPropagation(); e.preventDefault(); } }, true);
    dock.addEventListener("click", e => {
      const b = e.target.closest("button"); if (!b || b.disabled) return;
      if (b.dataset.act) return this.answer({ act: +b.dataset.act });
      if (b.dataset.do) this[b.dataset.do](b.dataset.v);
      if (b.dataset.hand) this.touched(b.dataset.hand);
    });
    addEventListener("keydown", e => { if (e.key === "Escape" && this.ask && this.sel) { this.sel = null; this.draw(); } });
  }
  /** Shows a decision; `f` is the frame on the table. */
  open(ask, f, opts) {
    Object.assign(this, { ask, f, opts, sel: null, note: "", to: new Map((ask.must || []).map(i => [i, ask.player])), hinted: false });
    this.draw();
  }
  /** Nothing to decide right now: html in the bar instead. */
  close(html = "") {
    this.ask = null; this.mark(new Map()); this.table.link([]);
    if (this.dock.innerHTML !== html) this.dock.innerHTML = html;
  }
  answer(m) { this.close("<p>…</p>"); this.send(m); }
  back() { this.close("<p>…</p>"); this.undo(); }

  name(id) { return this.f.bf.find(m => m.id === id)?.name ?? "?"; }
  size(id) { const m = this.f.bf.find(m => m.id === id); return !m ? "?" : m.kind === "creature" ? `${m.name.replace(/ \d+\/\d+$/, "")} ${m.p}/${m.t}` : m.name; }
  key(c) { return [...this.table.cards].find(([, x]) => x === c)?.[0] ?? ""; }
  idOf(c) { const k = this.key(c); return k[0] === "b" ? +k.slice(1) : null; }
  mark(on) {
    for (const [k, c] of this.table.cards) {
      const v = on.get(k) || "";
      for (const s of ["can", "chosen", "target", "hinted"]) c.classList.toggle(s, v.includes(s));
    }
    this.table.info[1].classList.toggle("target", !!on.get("player"));
  }

  draw() { this[`draw_${this.ask.ask}`](); }
  /** On a phone the hand on the table is too small to read: it is repeated in the bar. */
  hand(g) {
    if (this.table.z.W >= 560) return "";
    return `<div class="strip">${this.f.pl[this.opts.me].hand.map(n => { const k = "h:" + n; return `<button class="pic ${g?.has(k) ? "can" : ""} ${this.sel === k ? "chosen" : ""}" data-hand="${esc(n)}" aria-label="${esc(n)}"><img src="${img(n, "small")}" alt=""></button>`; }).join("")}</div>`;
  }
  touched(n) {
    const k = "h:" + n;
    if (this.ask.ask !== "act" || !this.options().has(k)) return this.read(n);
    this.sel = this.sel === k ? null : k; this.draw();
  }
  bar(title, main, more = "", hand = "") {
    const x = this.dock.querySelector(".strip")?.scrollLeft || 0;
    queueMicrotask(() => { const s = this.dock.querySelector(".strip"); if (s) s.scrollLeft = x; });
    this.dock.innerHTML = `${hand}<div class="q">${title}</div><div class="row">${main}${more}<button data-do="back" ${this.opts.first ? "disabled" : ""}>Undo</button></div>`;
  }
  click(e) {
    const c = e.target.closest(".mc"), plate = e.target.closest(".info.b");
    return this[`click_${this.ask.ask}`](c, plate) ?? false;
  }

  // ---- plays: cards in hand, abilities, equipment
  options() {
    // what belongs together: the plays of one card in hand or of one permanent
    const g = new Map();
    this.ask.choices.forEach((c, i) => {
      if (c.kind === "pass") return;
      const k = c.hand ? "h:" + c.card : c.from ? "b" + c.from : `x:${c.card ?? ""}:${c.how}`;
      g.has(k) || g.set(k, []); g.get(k).push({ ...c, i });
    });
    return g;
  }
  verb(c) {
    const n = { land: "Play", cast: "Cast", cycle: "Cycle", use: "Use", equip: "Equip" }[c.kind], how = c.how ? (c.kind === "use" && c.how.length > 20 ? `: ${c.how}` : ` ${c.how}`) : "";
    return c.kind === "combo" ? c.how : `${n} ${c.card}${how}${c.cost && !/^[^:]*\{/.test(c.how || "") ? ` for ${c.cost}` : ""}`;
  }
  draw_act() {
    const a = this.ask, g = this.options(), on = new Map(), hint = a.choices[a.hint];
    const [title, pass] = { main1: ["Your turn", "Go to combat"], main2: ["After combat", "End turn"], tricks: ["After blocks", "On to damage"], end: [`End of ${esc(this.opts.them)}'s turn`, "Do nothing"] }[a.when];
    for (const [k, c] of this.table.cards) {
      const h = k.startsWith(`h${this.opts.me}:`) && g.has("h:" + c.name_), b = g.has(k);
      if (h || b) on.set(k, "can");
    }
    const opts = this.sel && g.get(this.sel), rest = opts?.filter(c => c.on == null) ?? [], aims = opts?.filter(c => c.on != null) ?? [];
    if (opts) for (const [k, c] of this.table.cards) if (k === this.sel || (this.sel === "h:" + c.name_ && k.startsWith(`h${this.opts.me}:`))) on.set(k, "chosen");
    for (const c of aims) on.set("b" + c.on, (on.get("b" + c.on) === "chosen" ? "chosen " : "") + "target");
    const btn = c => `<button data-act="${c.i}" data-zoom="${esc(c.card ?? "")}">${esc(this.verb(c))}</button>`;
    let more = "";
    if (opts) more = rest.map(btn).join("") + `<button data-do="cancel">Back</button>`;
    else for (const [k, l] of g) if (k[0] === "x") more += l.length === 1 && l[0].on == null ? btn(l[0]) : `<button data-do="select" data-v="${esc(k)}" data-zoom="${esc(l[0].card)}">${esc(this.verb(l[0]))}</button>`;
    const text = opts ? (aims.length ? `${esc(this.verb(aims[0]))}: choose where` : esc(opts[0].card ?? "")) : `<b>${title}</b>${g.size ? "" : " Nothing to play."}`;
    let tip = "";
    if (this.hinted && !opts) {
      const at = hint.on != null ? ` on ${this.name(hint.on)}` : "";
      tip = ` <span class="hint">Pilot: ${esc(hint.kind === "pass" ? pass.toLowerCase() : this.verb(hint) + at)}</span>`;
      const k = hint.from ? "b" + hint.from : null;
      for (const [x, c] of this.table.cards) if (x === k || (hint.hand && c.name_ === hint.card && x.startsWith(`h${this.opts.me}:`))) on.set(x, "can hinted");
    }
    this.mark(on);
    this.bar(text + tip, opts ? more : `<button class="primary" data-act="0">${pass}</button>` + more, (this.sel && this.sel.startsWith("h:") ? `<button data-do="see">Read</button>` : "") + (opts ? "" : `<button data-do="hint">Hint</button>`), this.hand(g));
  }
  see() { this.read(this.sel.slice(2)); }
  cancel() { this.sel = null; this.draw(); }
  select(k) { this.sel = k; this.draw(); }
  hint() {
    if (this.ask.ask === "act" || this.ask.ask === "pick") { this.hinted = true; this.sel = null; }
    else this.to = new Map(this.ask.hint);
    this.draw();
  }
  click_act(c) {
    if (!c) return false;
    const g = this.options(), k = this.key(c), id = this.idOf(c);
    if (this.sel && id != null) {
      const t = g.get(this.sel)?.filter(o => o.on === id) ?? [];
      if (t.length) { this.answer({ act: t[0].i }); return true; }
    }
    const s = k.startsWith(`h${this.opts.me}:`) ? "h:" + c.name_ : k, o = g.get(s);
    if (!o) return false;
    if (this.sel === s) this.sel = null;
    // with a mouse the only way to play a card is played at once; a finger first sees what it touched
    else if (o.length === 1 && o[0].on == null && !this.touch) { this.answer({ act: o[0].i }); return true; }
    else this.sel = s;
    this.draw(); return true;
  }

  // ---- one choice among several
  draw_pick() {
    const a = this.ask, on = new Map(), h = i => this.hinted && i === a.hint;
    a.choices.forEach((c, i) => { if (c.id != null) on.set("b" + c.id, "target" + (h(i) ? " hinted" : "")); if (c.player != null) on.set("player", "target"); });
    this.mark(on);
    const pics = a.choices.every(c => c.card), many = a.choices.length > 3 && a.choices.every(c => c.id != null || c.player != null);
    const btn = (c, i) => pics ? `<button class="pic ${h(i) ? "hinted" : ""}" data-act="${i}" data-zoom="${esc(c.card)}" aria-label="${esc(c.card)}"><img src="${img(c.card, "small")}" alt=""></button>`
      : `<button class="${h(i) ? "hinted" : ""}" data-act="${i}">${esc(c.player != null ? this.opts.them : c.id != null ? this.size(c.id) : c.label)}</button>`;
    const about = a.card ? `<img class="about" src="${img(a.card, "small")}" alt="" data-zoom="${esc(a.card)}">` : "";
    this.bar(`${about}<span>${a.card && !a.title.includes(a.card) ? `<b>${esc(a.card)}</b><br>` : ""}${esc(a.title)}${many ? "<br>Click it on the table." : ""}</span>`, many ? "" : a.choices.map(btn).join(""), `<button data-do="hint">Hint</button>`, !this.f.turn && !pics ? this.hand() : "");
  }
  click_pick(c, plate) {
    const id = c && this.idOf(c), i = this.ask.choices.findIndex(o => plate ? o.player != null : id != null && o.id === id);
    if (i < 0) return false;
    this.answer({ act: i }); return true;
  }

  // ---- attacks
  draw_attack() {
    const a = this.ask, on = new Map(a.can.map(i => ["b" + i, this.to.has(i) ? "can chosen" : "can"]));
    this.mark(on);
    const n = this.to.size, pw = [...this.to.values()].filter(q => q === a.walker).length;
    const sum = [...this.to].filter(([, q]) => q !== a.walker).reduce((s, [i]) => s + Math.max(0, this.f.bf.find(m => m.id === i)?.p ?? 0), 0);
    this.bar(`<b>Attack?</b> ${n ? `${sum} damage if nothing blocks${pw ? `, ${cards(pw)} at the planeswalker` : ""}.` : `Click your creatures.${a.walker != null ? " A second click sends one at the planeswalker." : ""}`}`,
      `<button class="primary" data-do="attack">${n ? `Attack with ${n}` : "No attack"}</button><button data-do="all">${n === a.can.length ? "None" : "All"}</button>`, `<button data-do="hint">Hint</button>`);
  }
  all() { const a = this.ask; this.to = new Map(this.to.size === a.can.length ? a.must.map(i => [i, a.player]) : a.can.map(i => [i, a.player])); this.draw(); }
  attack() { this.answer({ attack: [...this.to] }); }
  click_attack(c) {
    const id = c && this.idOf(c), a = this.ask;
    if (id == null || !a.can.includes(id)) return false;
    const now = this.to.get(id);
    if (now == null) this.to.set(id, a.player); else if (now === a.player && a.walker != null) this.to.set(id, a.walker); else if (a.must.includes(id)) this.to.set(id, a.player); else this.to.delete(id);
    this.draw(); return true;
  }

  // ---- blocks: first your creature, then what it blocks
  draw_block() {
    const a = this.ask, on = new Map(), can = b => a.attackers.filter(x => x[1].includes(b)).map(x => x[0]);
    for (const [, l] of a.attackers) for (const b of l) on.set("b" + b, this.to.has(b) || this.sel === b ? "can chosen" : "can");
    if (this.sel) for (const x of can(this.sel)) on.set("b" + x, "target");
    this.mark(on); this.table.link([...this.to]);
    const n = x => [...this.to.values()].filter(y => y === x).length, me = this.f.pl[this.opts.me], short = a.menace.filter(([x, k]) => n(x) && n(x) < k);
    const through = a.attackers.filter(([x]) => !n(x) && !this.f.bf.some(m => m.id === x && m.walker)).reduce((s, [x]) => s + Math.max(0, this.f.bf.find(m => m.id === x)?.p ?? 0), 0);
    this.bar(this.sel ? `${esc(this.name(this.sel))}: choose the attacker` : `<b>You are attacked.</b> ${through} unblocked damage, you have ${me.life} life.${short.length ? ` It takes ${short[0][1] === 2 ? "two" : "three"} creatures to block ${esc(this.name(short[0][0]))}.` : this.to.size ? "" : " Click a creature to block with it."}${this.note ? ` <span class="hint">${esc(this.note)}</span>` : a.later.length ? ` <span class="hint">${esc(a.later.join(", "))}: after you confirm the blocks.</span>` : ""}`,
      `<button class="primary" data-do="block" ${short.length ? "disabled" : ""}>${this.to.size ? `Block with ${this.to.size}` : "No blocks"}</button>`, `<button data-do="hint">Hint</button>`);
  }
  block() { this.answer({ block: [...this.to] }); }
  click_block(c) {
    const id = c && this.idOf(c), a = this.ask; if (!c) return false;
    this.note = "";
    if (id == null) {
      // a card in hand: there is a moment for it, but not this one
      if (!this.key(c).startsWith(`h${this.opts.me}:`) || !a.later.includes(c.name_)) return false;
      this.note = `Confirm the blocks first; then you can cast ${c.name_} on a creature that fights.`; this.draw(); return true;
    }
    const can = b => a.attackers.filter(x => x[1].includes(b)).map(x => x[0]);
    if (this.sel && can(this.sel).includes(id)) { this.to.set(this.sel, id); this.sel = null; this.draw(); return true; }
    const l = can(id);
    if (!l.length) {
      const w = a.why.find(x => x[0] === id); if (!w) return false;
      this.note = `${this.name(id)} ${w[1]}.`; this.sel = null; this.draw(); return true;
    }
    if (this.to.has(id)) this.to.delete(id); else if (this.sel === id) this.sel = null; else if (l.length === 1) {
      this.to.set(id, l[0]); this.sel = null;
      const w = a.why.find(x => x[0] !== l[0] && !can(id).includes(x[0])); if (w) this.note = `${this.name(w[0])} ${w[1]}.`;
    } else this.sel = id;
    this.draw(); return true;
  }
}
