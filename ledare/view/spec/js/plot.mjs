// Drawing a plot: its axes, ticks and titles, its curves, bands, bars,
// points and lines, and its crosshair's readout.

import { own } from "./context.mjs";
import { el } from "./dom.mjs";
import { eng, num, withUnit } from "./format.mjs";
import { candidates, placed, textBox } from "./labels.mjs";
import { quiet } from "./state.mjs";

// Ticks between `lo` and `hi`, about `n` of them, at round numbers.
export function nice(lo, hi, n) {
  const raw = (hi - lo) / Math.max(1, n);
  if (!(raw > 0)) return [lo];
  const magnitude = Math.pow(10, Math.floor(Math.log10(raw)));
  const q = raw / magnitude;
  const step = (q < 1.5 ? 1 : q < 3.5 ? 2 : q < 7.5 ? 5 : 10) * magnitude;
  const ticks = [];
  for (
    let x = Math.ceil(lo / step - 1e-9) * step;
    x <= hi + step * 1e-9;
    x += step
  )
    ticks.push(Math.abs(x) < step * 1e-9 ? 0 : x);
  return ticks;
}

// The plots that read out their main curve under the pointer, each its
// scales and points.
const readouts = new WeakMap();

// A plot: `o.x` and `o.y` its axes, each a domain, ticks and a title, and
// where `log` on a logarithmic scale, the x axis's labels left out where
// `hide`; `o.bars`, `o.lines`, `o.pts`, `o.hl` and `o.vl` what it draws;
// `o.read`, the curve that a crosshair reads out under the pointer, its
// points and how its x and y are written.
// How a family of `n` faint curves is shaded: null of a few, each at its
// CSS's .32; of more, each at an opacity within a group's, so that one
// curve alone fades no more than to about half of that as they grow many,
// and where all of them overlap they add up to at most the group's,
// rather than to the ink's full strength, as 45 curves at .32 would.
function familyShade(n) {
  if (n <= 4) return null;
  const group = 0.6;
  const each = (0.32 * Math.pow(4 / n, 0.25)) / group;
  return { group, each: Number(each.toFixed(3)) };
}

// The room above a plot that its y axis's title takes.
const TITLE_ROOM = 14;

export function plot(o) {
  const W = 470;
  const H = o.H;
  // Of a y axis with a title, room above the plot for it (`TITLE_ROOM`).
  const m = {
    l: o.left || 52,
    r: 12,
    t: o.y.title ? 8 + TITLE_ROOM : 8,
    b: o.x.hide ? 6 : 30,
  };
  const pw = W - m.l - m.r;
  const ph = H - m.t - m.b;
  const tx = (v) => (o.x.log ? Math.log10(v) : v);
  const ty = (v) => (o.y.log ? Math.log10(v) : v);
  const X = (v) =>
    m.l + ((tx(v) - tx(o.x.dom[0])) / (tx(o.x.dom[1]) - tx(o.x.dom[0]))) * pw;
  const Y = (v) =>
    m.t +
    ph -
    ((ty(v) - ty(o.y.dom[0])) / (ty(o.y.dom[1]) - ty(o.y.dom[0]))) * ph;
  const svg = el("svg:svg", {
    class: "plot",
    viewBox: "0 0 " + W + " " + H,
    role: "img",
  });
  const add = (node) => svg.appendChild(node);
  for (const [v, label] of o.y.ticks) {
    add(
      el("svg:line", {
        class: "gridl",
        x1: m.l,
        x2: W - m.r,
        y1: Y(v),
        y2: Y(v),
      }),
    );
    add(
      el(
        "svg:text",
        { x: m.l - 6, y: Y(v) + 3.5, "text-anchor": "end" },
        label,
      ),
    );
  }
  for (const [v, label] of o.x.ticks) {
    add(
      el("svg:line", {
        class: "gridl",
        x1: X(v),
        x2: X(v),
        y1: m.t,
        y2: m.t + ph,
      }),
    );
    // A label at the frame's right end ends there.
    if (label && !o.x.hide)
      add(
        el(
          "svg:text",
          {
            x: Math.min(X(v), W - 2),
            y: m.t + ph + 14,
            "text-anchor": X(v) > W - m.r - 24 ? "end" : "middle",
          },
          label,
        ),
      );
  }
  if (o.x.title && !o.x.hide)
    add(
      el("svg:text", { x: W - m.r, y: H - 3, "text-anchor": "end" }, o.x.title),
    );
  // The bars, which a label keeps clear of.
  const blocks = [];
  for (const b of o.bars || []) {
    const x0 = X(b.x0) + 1;
    const x1 = X(b.x1) - 1;
    blocks.push([x0, Y(b.n), x1, Y(0)]);
    add(
      el("svg:rect", {
        class: "barx",
        x: x0,
        y: Y(b.n),
        width: Math.max(1, x1 - x0),
        height: Math.max(0, Y(0) - Y(b.n)),
        rx: 2,
        "data-tip": b.tip,
      }),
    );
  }
  // The lines across the plot, a reference's or a limit's; their labels
  // are placed with the others, after every curve.
  const labels = [];
  for (const h of o.hl || []) {
    add(
      el("svg:line", {
        class: h.cls,
        x1: m.l,
        x2: W - m.r,
        y1: Y(h.y),
        y2: Y(h.y),
      }),
    );
    if (h.label)
      labels.push({
        kind: "h",
        at: Y(h.y),
        text: h.label,
        cls: h.cls,
        prefer: h,
      });
  }
  for (const v of o.vl || []) {
    add(
      el("svg:line", {
        class: v.cls,
        x1: X(v.x),
        x2: X(v.x),
        y1: m.t,
        y2: m.t + ph,
      }),
    );
    if (v.label)
      labels.push({
        kind: "v",
        at: X(v.x),
        text: v.label,
        cls: v.cls,
        prefer: v,
      });
  }
  // A limit's forbidden side, a band of 10 px beside its line, lightly
  // tinted and hatched by diagonal strokes clipped to it, drawn of
  // geometry alone, as an SVG pattern would need an id that the page's
  // own may not have.
  // The bands, which a label keeps clear of as of another label.
  const bands = [];
  for (const z of o.zones || []) {
    const band = 10;
    let x0 = m.l;
    let x1 = m.l + pw;
    let y0 = m.t;
    let y1 = m.t + ph;
    if (z.side === "x") {
      const at = X(z.at);
      [x0, x1] = z.lower ? [at - band, at] : [at, at + band];
    } else {
      const at = Y(z.at);
      [y0, y1] = z.lower ? [at, at + band] : [at - band, at];
    }
    x0 = Math.max(m.l, x0);
    x1 = Math.min(m.l + pw, x1);
    y0 = Math.max(m.t, y0);
    y1 = Math.min(m.t + ph, y1);
    if (!(x1 > x0 && y1 > y0)) continue;
    bands.push([x0, y0, x1, y1]);
    add(
      el("svg:rect", {
        class: "zonef",
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
      }),
    );
    for (let k = x0 - y1; k < x1 - y0; k += 5) {
      const ya = Math.max(y0, x0 - k);
      const yb = Math.min(y1, x1 - k);
      if (yb > ya)
        add(
          el("svg:line", {
            class: "hatch",
            x1: ya + k,
            y1: ya,
            x2: yb + k,
            y2: yb,
          }),
        );
    }
  }
  // A line's points that its scales can place, each run of them a
  // polyline, kept within the plot's frame; the highlighted ones' kept
  // as points, which the labels keep clear of.
  const placeable = (p) =>
    isFinite(p[0]) &&
    isFinite(p[1]) &&
    (!o.x.log || p[0] > 0) &&
    (!o.y.log || p[1] > 0);
  const highlighted = [];
  // The faint family's shade by how many it is (`familyShade`): of many,
  // its curves in a group whose opacity caps what they add up to.
  const shade = familyShade(
    (o.lines || []).filter((l) => /\bfam\b/.test(l.cls)).length,
  );
  const family = shade
    ? add(el("svg:g", { class: "famg", opacity: shade.group }))
    : null;
  for (const line of o.lines || []) {
    let run = [];
    const flush = () => {
      if (run.length > 1) {
        const drawn = el("svg:polyline", {
          class: line.cls,
          points: run
            .map((p) => p[0].toFixed(1) + "," + p[1].toFixed(1))
            .join(" "),
        });
        if (family && /\bfam\b/.test(line.cls)) {
          drawn.style.opacity = shade.each;
          family.appendChild(drawn);
        } else add(drawn);
        if (/\bmain\b/.test(line.cls)) highlighted.push(run);
      }
      run = [];
    };
    for (const p of line.pts) {
      if (!placeable(p)) {
        flush();
        continue;
      }
      const y = Math.max(m.t - 40, Math.min(m.t + ph + 40, Y(p[1])));
      run.push([X(p[0]), y]);
    }
    flush();
  }
  // What the labels keep clear of beside the curves: the limits' bands
  // and the fixed texts.
  const taken = bands.concat(blocks);
  for (const p of o.labels || [])
    add(
      el(
        "svg:text",
        { x: m.l - 6, y: Y(p.y) + 3.5, "text-anchor": "end", class: "lab" },
        p.text,
      ),
    );
  // The y axis's title above the plot, left-aligned over its tick
  // labels, outside the plot's area as the x axis's is below it, where
  // nothing that the plot draws can cross it.
  if (o.y.title)
    add(
      el(
        "svg:text",
        { class: "ytitle", x: 2, y: m.t - TITLE_ROOM + 7 },
        o.y.title,
      ),
    );
  for (const k of o.marks || []) {
    if (!placeable([k.x, k.y])) continue;
    add(el("svg:circle", { class: "mk", cx: X(k.x), cy: Y(k.y), r: 4.5 }));
    if (k.label)
      labels.push({
        kind: "m",
        x: X(k.x),
        y: Y(k.y),
        text: k.label,
        cls: "lab",
        prefer: k,
      });
  }
  for (const p of o.pts || [])
    add(
      el("svg:circle", {
        class: "pt " + p.cls,
        cx: X(p.x),
        cy: Y(p.y),
        r: p.r || 4,
        "data-cond": p.cond,
        "data-tip": p.tip,
      }),
    );
  // The labels last, over every curve, each where it collides least: a
  // line's own limit first, then the markers, the references, and a
  // sibling's limit.
  const rank = (l) =>
    /\blim\b/.test(l.cls) && !/\bsib\b/.test(l.cls)
      ? 0
      : l.kind === "m" || /\brefh\b/.test(l.cls)
        ? 1
        : /\bsib\b/.test(l.cls)
          ? 3
          : 2;
  const frame = [m.l, m.t, m.l + pw, m.t + ph];
  for (const l of labels.slice().sort((a, b) => rank(a) - rank(b))) {
    const [x, y, anchor] = placed(
      candidates(l, frame),
      l.text,
      frame,
      highlighted,
      taken,
    );
    taken.push(textBox(l.text, x, y, anchor));
    add(
      el(
        "svg:text",
        {
          class: (/\blim\b/.test(l.cls) ? "badt" : "lab") + " halo",
          x,
          y,
          "text-anchor": anchor,
        },
        l.text,
      ),
    );
  }
  if (o.read) {
    add(el("svg:line", { class: "ch", y1: m.t, y2: m.t + ph }));
    add(el("svg:circle", { class: "chd", r: 4 }));
    readouts.set(svg, {
      W,
      left: m.l,
      right: m.l + pw,
      X,
      Y,
      pts: o.read.pts.filter(placeable),
      fx: o.read.fx,
      fy: o.read.fy,
    });
  }
  return svg;
}

// The domain of `values`, with `pad` of its span on each side.
export function domain(values, pad) {
  let lo = Math.min(...values);
  let hi = Math.max(...values);
  if (lo === hi) {
    const a = Math.abs(lo) || 1;
    lo -= a * 0.1;
    hi += a * 0.1;
  }
  const p = (hi - lo) * pad;
  return [lo - p, hi + p];
}

// The limit's lines on a row's scale.
export function limitLines(row) {
  if (row.mode === "margin") return [{ v: 0, label: "limit, margin 0" }];
  const found = [];
  if (row.lo !== null)
    found.push({
      v: row.lo,
      label: "limit ≥ " + withUnit(num(row.lo), row.c.unit),
    });
  if (row.hi !== null)
    found.push({
      v: row.hi,
      label: "limit ≤ " + withUnit(num(row.hi), row.c.unit),
      upper: true,
    });
  return found;
}

export const scaleTitle = (row) =>
  row.mode === "margin"
    ? "margin, " + (row.c.line.du || "1")
    : row.label + (row.c.unit && row.c.unit !== "1" ? ", " + row.c.unit : "");

// An axis's ticks: of a logarithmic one each decade, else round numbers,
// all written with one prefix.
export function ticksOf(dom, log, unit, count) {
  if (log) {
    const ticks = [];
    const step = Math.max(
      1,
      Math.ceil((Math.log10(dom[1]) - Math.log10(dom[0])) / 6),
    );
    for (
      let k = Math.ceil(Math.log10(dom[0]) - 1e-9);
      k <= Math.log10(dom[1]) + 1e-9;
      k += step
    )
      ticks.push([Math.pow(10, k), eng(Math.pow(10, k), unit)]);
    return ticks;
  }
  const values = nice(dom[0], dom[1], count);
  const top = Math.max(...values.map(Math.abs));
  return values.map((v) => [v, eng(v, unit, top)]);
}

// The domain of curves' values, padded, positive where `log`.
export function curveDomain(lists, log) {
  const all = [];
  for (const list of lists)
    for (const v of list) if (isFinite(v) && (!log || v > 0)) all.push(v);
  if (!all.length) return log ? [1, 10] : [0, 1];
  if (log) {
    const lo = Math.min(...all);
    const hi = Math.max(...all);
    return lo === hi ? [lo / 2, hi * 2] : [lo / 1.3, hi * 1.3];
  }
  return domain(all, 0.05);
}

// A figure's legend on one row, and how the figure is read, its type's
// sentences, behind a small disclosure at the row's end, which each
// line keeps as it was left (`read`).
export function legendRow(legend, sentences) {
  const text = sentences.filter(Boolean).join(" ");
  if (!text) return legend;
  return el(
    "details",
    { class: "howread", open: quiet().read ? "" : null },
    el(
      "summary",
      {},
      legend || el("span", { class: "clegend" }),
      el("span", { class: "hr" }, "how this is read"),
    ),
    el("div", { class: "cap" }, text),
  );
}

// A plot's crosshair at the point of its main curve nearest the pointer,
// and its readout; or none.
export function crosshair(event) {
  for (const node of own(".plot .ch, .plot .chd")) node.style.display = "none";
  const svg = event.target.closest && event.target.closest("svg.plot");
  const read = svg && readouts.get(svg);
  if (!read || !read.pts.length) return null;
  const box = svg.getBoundingClientRect();
  if (!box.width) return null;
  const at = ((event.clientX - box.left) / box.width) * read.W;
  if (at < read.left || at > read.right) return null;
  let best = read.pts[0];
  for (const p of read.pts)
    if (Math.abs(read.X(p[0]) - at) < Math.abs(read.X(best[0]) - at)) best = p;
  const line = svg.querySelector(".ch");
  const dot = svg.querySelector(".chd");
  const x = read.X(best[0]);
  line.setAttribute("x1", x);
  line.setAttribute("x2", x);
  line.style.display = "block";
  dot.setAttribute("cx", x);
  dot.setAttribute("cy", read.Y(best[1]));
  dot.style.display = "block";
  return read.fx(best[0]) + ": " + read.fy(best[1]);
}
