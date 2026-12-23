// The card table: every card is one element that moves from zone to zone, so the browser animates the play.
// Frames come from the engine (src/web.rs); the first deck sits at the bottom.
const esc = s => String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
let images = {};
export const setImages = x => { images = x; };
export const artist = n => images[n]?.[1] || "";
export const img = (n, kind = "normal") => {
  const i = images[n];
  if (i) return `https://cards.scryfall.io/${kind}/front/${i[0][0]}/${i[0][1]}/${i[0]}.jpg`;
  return "";
};
const RATIO = 1.394;

export class Table {
  constructor(el) {
    this.el = el; this.cards = new Map(); this.open = true;
    el.innerHTML = `<div class="felt a"></div><div class="felt b"></div><svg class="arrows" aria-hidden="true"></svg><div class="layer"></div><div class="info b"></div><div class="info a"></div>`;
    this.layer = el.querySelector(".layer"); this.svg = el.querySelector("svg");
    this.info = [el.querySelector(".info.a"), el.querySelector(".info.b")];
    this.felt = [el.querySelector(".felt.a"), el.querySelector(".felt.b")];
    new ResizeObserver(() => { if (this.frame) this.draw(this.frame, this.opt, true); }).observe(el);
  }
  clear() { this.layer.innerHTML = ""; this.cards.clear(); this.frame = null; }

  size() {
    const W = this.el.clientWidth, H = this.el.clientHeight, g = Math.max(4, H * .009), mid = H * .055;
    const h = Math.min((H - mid - 8 * g) / 5.1, W / 4.2 * RATIO), w = h / RATIO;
    const s = .74, side = Math.min(190, W * .24);
    // distance of each row's middle from the player's own edge; spare height goes between the rows
    const spare = (H - mid - 8 * g - 5.1 * h) / 6, hand = g + s * h / 2, back = g * 2 + s * h + spare + .4 * h, front = back + .4 * h + g + spare + h / 2;
    return { W, H, g, h, w, s, side, y: (k, row) => k ? { hand, back, front }[row] : H - { hand, back, front }[row], up: k => k ? 1 : -1 };
  }
  pile(z, k, which) { return { x: z.W - z.g - z.w * z.s * (which === "gy" ? (z.W < 560 ? .98 : 1.62) : .5), y: z.y(k, "hand"), s: z.s, r: 0 }; }

  /** Where every visible card goes. */
  layout(f, side) {
    const z = this.z = this.size(), out = [], byId = new Map(f.bf.map(m => [m.id, m])), at = new Map();
    const fight = f.bf.some(m => m.attacking);
    f.pl.forEach((q, p) => {
      const k = side[p], mine = f.bf.filter(m => m.ctrl === p && !byId.has(m.on));
      const row = (list, name) => {
        // equal lands and tokens lie on top of each other
        const stacks = new Map();
        for (const m of list) {
          const same = m.kind === "land" || (m.token && !m.attacking && m.blocking == null);
          const key = same ? [m.name, m.tapped, m.p, m.t, m.counters, f.bf.filter(a => a.on === m.id).length ? m.id : ""].join() : m.id;
          stacks.has(key) ? stacks.get(key).push(m) : stacks.set(key, [m]);
        }
        const sc = name === "back" ? .8 : 1, off = z.w * sc * .2, gap = z.g * 1.2;
        const st = [...stacks.values()].map(c => ({ c, w: (c[0].tapped ? z.h : z.w) * sc + (c.length - 1) * off }));
        const total = st.reduce((a, s) => a + s.w + gap, -gap), room = z.W - 2 * z.g, last = st.at(-1)?.w || 0;
        const squeeze = total > room && st.length > 1 ? Math.max(.1, (room - last) / (total - last)) : 1;
        let x = z.g + Math.max(0, (room - total) / 2);
        for (const s of st) {
          s.c.forEach((m, i) => {
            const push = name === "front" ? (m.attacking ? .16 : fight && m.blocking == null ? -.1 : 0) * z.h : 0;
            const e = { key: "b" + m.id, name: m.name, m, k, x: x + ((m.tapped ? z.h : z.w) * sc / 2 + i * off) * (squeeze < 1 && i ? squeeze : 1), y: z.y(k, name) + push * z.up(k), r: m.tapped ? 90 : 0, s: sc, zi: 100 + out.length + (m.attacking || m.blocking != null ? 200 : 0), face: true };
            at.set(m.id, e); out.push(e);
          });
          x += (s.w + gap) * squeeze;
        }
      };
      row(mine.filter(m => m.kind === "creature"), "front");
      row([...mine.filter(m => m.kind === "land").sort((a, b) => a.name.localeCompare(b.name) || a.tapped - b.tapped), ...mine.filter(m => m.kind !== "creature" && m.kind !== "land")], "back");
      // the hand between the player's plate and the piles
      const x0 = z.g + z.side + z.g, x1 = z.W - z.g - z.w * z.s * (z.W < 560 ? 1.58 : 2.3), n = q.hand.length, cw = z.w * z.s;
      const step = n > 1 ? Math.min(cw + 4, (x1 - x0 - cw) / (n - 1)) : 0, start = x0 + Math.max(0, (x1 - x0 - cw - step * (n - 1)) / 2) + cw / 2, count = {};
      q.hand.forEach((c, i) => {
        const j = count[c] = (count[c] || 0) + 1;
        out.push({ key: `h${p}:${c}:${j}`, name: c, k, x: start + i * step, y: z.y(k, "hand"), r: 0, s: z.s, zi: 400 + i, face: this.open || k === 0, zone: "hand" });
      });
      if (q.gy.length) out.push({ key: `g${p}:${q.gy.length}`, name: q.gy.at(-1), k, ...this.pile(z, k, "gy"), zi: 20, face: true, zone: "gy", p });
      if (q.library) out.push({ key: `l${p}`, name: "", k, ...this.pile(z, k, "lib"), zi: 30, face: false, zone: "lib", p });
    });
    // Auras and Equipment stick out from under what they are on
    const under = {};
    for (const m of f.bf) {
      const h = at.get(m.on); if (!h) continue;
      const n = under[m.on] = (under[m.on] || 0) + 1;
      const e = { key: "b" + m.id, name: m.name, m, k: side[m.ctrl], x: h.x + n * z.w * .1, y: h.y - n * z.h * .15 * h.s, r: h.r, s: h.s * .94, zi: h.zi - .1 * n, face: true };
      at.set(m.id, e); out.push(e);
    }
    // blockers step in front of what they block
    const seen = {};
    for (const m of f.bf) {
      const a = m.blocking != null && at.get(m.blocking), b = at.get(m.id); if (!a || !b) continue;
      const n = seen[m.blocking] = (seen[m.blocking] || 0) + 1, dx = a.x + (n - 1) * z.w * .7 - b.x;
      b.x += dx; b.y += .1 * z.h * z.up(b.k); b.zi += 50;
      for (const x of f.bf) if (x.on === m.id) at.get(x.id).x += dx;
    }
    this.at = at;
    return out;
  }

  place(c, e, z = this.z) {
    c.style.transform = `translate(${e.x - z.w / 2}px,${e.y - z.h / 2}px) rotate(${e.r}deg) scale(${e.s})`;
    c.style.zIndex = Math.round(e.zi * 10);
  }
  make(name) {
    const c = document.createElement("button");
    c.className = "mc"; c.innerHTML = `<span class="flip"><span class="front"><em></em><img alt="" draggable="false"></span><span class="rear"></span></span><b class="pt"></b><b class="ct"></b><b class="dm"></b>`;
    c.name_ = null; if (name) this.dress(c, name);
    this.layer.append(c);
    return c;
  }
  dress(c, name) {
    if (c.name_ === name) return;
    c.name_ = name;
    const i = c.querySelector("img"), u = img(name);
    c.querySelector("em").textContent = name;
    i.hidden = !u; if (u) i.src = u;
  }

  /** opt: {side: deck of each seat, names, now: animate?} */
  draw(f, opt, snap = false) {
    this.frame = f; this.opt = opt;
    const want = this.layout(f, opt.side), z = this.z, L = this.layer;
    L.classList.toggle("snap", snap);
    L.style.setProperty("--w", z.w + "px"); L.style.setProperty("--h", z.h + "px");
    const keys = new Set(want.map(e => e.key)), free = [...this.cards].filter(([k]) => !keys.has(k) && k[0] !== "l");
    const take = e => {
      const p = e.key.match(/^[hg](\d)/)?.[1];
      let i = free.findIndex(([k, c]) => c.name_ === e.name && c.k === e.k);
      if (i < 0) i = free.findIndex(([, c]) => c.name_ === e.name);
      // cards further down a pile don't fly to the hand of somebody else
      if (i < 0 || (e.m?.token)) return null;
      const [[k, c]] = free.splice(i, 1);
      this.cards.delete(k); return c;
    };
    // the hand is matched last: what was in it may be what is now on the table
    for (const e of [...want].sort((a, b) => (a.zone === "hand") - (b.zone === "hand"))) {
      let c = this.cards.get(e.key);
      if (!c) {
        c = e.zone === "lib" ? null : take(e);
        if (!c) {
          c = this.make(e.name);
          const lib = this.pile(z, e.k, "lib");
          c.classList.add("snapone"); c.classList.toggle("down", !e.m?.token);
          this.place(c, e.m?.token ? { ...e, s: .2 } : { ...lib, zi: 900 });
          if (!snap) c.offsetWidth;
          c.classList.remove("snapone");
        }
        this.cards.set(e.key, c);
      }
      if (e.name) this.dress(c, e.name);
      c.k = e.k;
      const m = e.m;
      c.classList.toggle("down", !e.face);
      c.classList.toggle("attacking", !!m?.attacking); c.classList.toggle("blocking", m?.blocking != null);
      c.classList.toggle("tucked", e.zone === "gy" && z.W < 560);
      c.classList.toggle("tapped", !!m?.tapped); c.classList.toggle("sick", !!(m && m.kind === "creature" && m.sick && f.active === m.ctrl));
      c.style.setProperty("--s", `var(--${e.k ? "b" : "a"})`);
      const pt = m?.kind === "creature" ? `${m.p}/${m.t}` : m?.kind === "planeswalker" ? m.charge : "";
      const ct = m?.counters && m.kind === "creature" ? (m.counters > 0 ? "+" : "") + m.counters : m && m.kind !== "planeswalker" && m.charge ? m.charge + "●" : "";
      c.children[1].textContent = e.zone === "lib" ? f.pl[e.p].library : e.zone === "gy" ? f.pl[e.p].gy.length : pt;
      c.children[2].textContent = ct; c.children[3].textContent = m?.dmg ? "−" + m.dmg : "";
      if (e.zone === "gy" || e.zone === "lib") { c.dataset.zone = e.zone; c.dataset.p = e.p; delete c.dataset.card; }
      else { delete c.dataset.zone; e.face ? c.dataset.card = e.name : delete c.dataset.card; }
      c.setAttribute("aria-label", e.zone === "lib" ? `Library, ${f.pl[e.p].library} cards` : e.zone === "gy" ? `Graveyard, ${f.pl[e.p].gy.length} cards` : e.face ? e.name + (m?.tapped ? ", tapped" : "") : "A card in hand");
      this.place(c, e);
    }
    // what left: under the graveyard pile, back into the library, or gone
    for (const [k, c] of free) {
      if (!this.cards.has(k)) continue;
      this.cards.delete(k);
      const p = opt.side.indexOf(c.k), dead = f.pl.findIndex((q, i) => i === p && q.gy.includes(c.name_));
      c.classList.remove("attacking", "blocking"); c.style.pointerEvents = "none";
      if (snap) { c.remove(); continue; }
      if (dead >= 0) this.place(c, { ...this.pile(z, c.k, "gy"), zi: 10 }); else c.style.opacity = 0;
      setTimeout(() => c.remove(), 520);
    }
    this.plates(f, opt, snap); this.arrows(f, opt);
  }

  plates(f, opt, snap) {
    f.pl.forEach((q, p) => {
      const k = opt.side[p], el = this.info[k], was = el.life, d = was == null || snap ? 0 : q.life - was, z = this.z;
      el.life = q.life;
      el.style.width = z.side + "px"; el.style.height = z.h * z.s + "px"; el.style.left = z.g + "px"; el.style.top = z.y(k, "hand") - z.h * z.s / 2 + "px";
      this.felt[k].classList.toggle("on", f.active === p && !!f.turn);
      el.innerHTML = `<span class="hp">${q.life}</span><span class="nm">${esc(opt.names[k])}</span><span class="ex">${[q.poison ? `${q.poison} poison` : "", q.emblem ? "emblem" : "", q.energy ? `${q.energy} energy` : "", q.monarch ? "monarch" : "", q.initiative ? "initiative" : "", q.exile.length ? `<button data-zone="exile" data-p="${p}">${q.exile.length} exiled</button>` : ""].filter(Boolean).join(" · ") || (f.active === p && f.turn ? "taking a turn" : "")}</span>${d ? `<i class="${d > 0 ? "up" : "dn"}">${d > 0 ? "+" : "−"}${Math.abs(d)}</i>` : ""}`;
    });
  }
  arrows(f, opt) {
    const z = this.z, o = [];
    const line = (a, b, cls) => { const mx = (a[0] + b[0]) / 2 + (b[1] - a[1]) * .1, my = (a[1] + b[1]) / 2 - (b[0] - a[0]) * .1; o.push(`<path class="${cls}" d="M${a}Q${mx},${my} ${b}"/><circle class="${cls}" cx="${b[0]}" cy="${b[1]}" r="6"/>`); };
    for (const m of f.bf) {
      if (!m.attacking || f.bf.some(b => b.blocking === m.id)) continue;
      const a = this.at.get(m.id), k = 1 - opt.side[m.ctrl];
      line([a.x, a.y - (k ? 1 : -1) * z.h * .3], [z.g + z.side * .5, z.y(k, "hand") + (k ? 1 : -1) * z.h * z.s * .45], k ? "a" : "b");
    }
    this.svg.innerHTML = o.join("");
  }
  /** Planned blocks: a line from each creature to the attacker. */
  link(pairs) {
    this.svg.querySelectorAll(".plan").forEach(x => x.remove());
    for (const [b, a] of pairs) {
      const p = this.at?.get(b), q = this.at?.get(a); if (!p || !q) continue;
      this.svg.insertAdjacentHTML("beforeend", `<path class="a plan" d="M${p.x},${p.y - this.z.h * .3}L${q.x},${q.y + this.z.h * .3}"/><circle class="a plan" cx="${q.x}" cy="${q.y + this.z.h * .3}" r="6"/>`);
    }
  }
  /** Shows a card being cast in the middle of the table. */
  cast(name, k, countered = false) {
    const z = this.z, p = this.opt.side.indexOf(k);
    let c = [...this.cards].filter(([key, c]) => key.startsWith(`h${p}:`) && c.name_ === name).sort().at(-1)?.[1]; // of two copies the one that will be gone
    if (!c) {
      c = this.make(name); c.k = k; c.classList.add("snapone"); this.place(c, { ...this.pile(z, k, "gy"), zi: 950 }); c.offsetWidth; c.classList.remove("snapone");
      this.cards.set("x" + name + Math.random(), c);
    }
    this.layer.classList.remove("snap"); c.classList.remove("down"); c.classList.toggle("countered", false);
    c.style.setProperty("--s", `var(--${k ? "b" : "a"})`);
    this.place(c, { x: z.W / 2 + (countered ? z.w * 1.7 : 0), y: z.H / 2, r: 0, s: Math.min(1.9, z.H * .45 / z.h), zi: 960 + (countered ? 1 : 0) });
    c.classList.add("casting"); setTimeout(() => c.classList.remove("casting"), 900);
  }
}
