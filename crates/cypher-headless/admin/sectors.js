"use strict";

// Cypher's ui/worldmap/sectors.rs, using the same merged borders, label boxes
// and row runs produced by Atlas::parse. ATLAS Agni 1.0 by Veyrn Ashrynthal
// (Persistence Lab), CC BY 4.0 https://creativecommons.org/licenses/by/4.0/
// The browser draws this layer locally. No coordinates are sent to the atlas.
function createSectorAtlas(redraw) {
  const tiers = [20, 16, 13.5, 11.5],
    areaShare = 0.62,
    globePiece = 24;
  // ui/worldmap/globe.rs: the cap ends before positions can wrap around.
  const capRadius = 0.9 * 2048;
  let chart,
    started = false,
    showNames = false;
  const valid = (v, n) =>
    Array.isArray(v) && v.length === n && v.every(Number.isFinite);
  function validChart(a) {
    if (
      !valid(a?.bounds, 4) ||
      !a.bounds.every(Number.isInteger) ||
      !Array.isArray(a.sectors) ||
      !Array.isArray(a.rows) ||
      !Array.isArray(a.borders)
    )
      return false;
    const [x0, y0, x1, y1] = a.bounds,
      width = x1 - x0;
    return (
      width > 0 &&
      width <= 8192 &&
      a.rows.length === y1 - y0 &&
      a.rows.length > 0 &&
      a.rows.length <= 8192 &&
      a.sectors.length < 65535 &&
      a.sectors.every(
        (s) =>
          typeof s?.name === "string" &&
          typeof s.code === "string" &&
          typeof s.title === "string" &&
          (s.area == null || typeof s.area === "string") &&
          (s.label == null ||
            (Array.isArray(s.label) &&
              s.label.length === 2 &&
              valid(s.label[0], 2) &&
              valid(s.label[1], 2))),
      ) &&
      a.borders.every((b) => valid(b, 4)) &&
      a.rows.every(
        (row) =>
          Array.isArray(row) &&
          row.every(
            (run, i) =>
              valid(run, 2) &&
              run.every(Number.isInteger) &&
              run[0] >= 0 &&
              run[0] < width &&
              (!i || run[0] > row[i - 1][0]) &&
              (run[1] === 65535 || (run[1] >= 0 && run[1] < a.sectors.length)),
          ),
      )
    );
  }
  async function load() {
    started = true;
    try {
      const response = await fetch("/sectors.json");
      if (!response.ok) return;
      const data = await response.json();
      if (!validChart(data)) return;
      chart = data;
    } catch {
      // Optional static asset. A missing atlas must not take down the map
      // or cause a fresh request every frame.
      return;
    }
    redraw();
  }
  function tooltip(gx, gy) {
    if (!chart || !showNames || !Number.isFinite(gx) || !Number.isFinite(gy))
      return null;
    const [x0, y0, x1, y1] = chart.bounds;
    if (gx < x0 || gy < y0 || gx >= x1 || gy >= y1) return null;
    const x = Math.floor(gx) - x0,
      row = chart.rows[Math.floor(gy) - y0];
    let lo = 0,
      hi = row.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (row[mid][0] <= x) lo = mid + 1;
      else hi = mid;
    }
    const sector = lo && chart.sectors[row[lo - 1][1]];
    if (!sector) return null;
    return (
      "Sector: " +
      sector.name +
      (sector.code === sector.name ? "" : " · " + sector.code)
    );
  }
  function ramp(v, a, b) {
    const t = Math.max(0, Math.min(1, (v - a) / (b - a)));
    return t * t * (3 - 2 * t);
  }
  function point(view, x, y) {
    if (
      view.globe &&
      view.cap &&
      (x - view.cap[0]) ** 2 + (y - view.cap[1]) ** 2 > capRadius ** 2
    )
      return null;
    const p = view.project(x, y);
    return p?.[2] > 0 ? p : null;
  }
  function line(path, view, x0, y0, x1, y1) {
    const dx = x1 - x0,
      dy = y1 - y0;
    const pieces = view.globe
      ? Math.min(
          64,
          Math.max(
            1,
            Math.ceil(
              ((Math.abs(dx) + Math.abs(dy)) * view.scale) / globePiece,
            ),
          ),
        )
      : 1;
    let last = point(view, x0, y0),
      drawing = false;
    for (let i = 1; i <= pieces; i++) {
      const next = point(view, x0 + (dx * i) / pieces, y0 + (dy * i) / pieces);
      if (last && next) {
        if ((next[0] - last[0]) ** 2 + (next[1] - last[1]) ** 2 >= 0.0001) {
          if (!drawing) path.moveTo(last[0], last[1]);
          path.lineTo(next[0], next[1]);
          drawing = true;
        }
      } else drawing = false;
      last = next;
    }
  }
  // Labels are static. Keep their four tiers of CSS pixel measurements
  // between globe frames, just as the viewer reuses text layouts.
  const runs = new Map();
  let fontFamily;
  function textRun(ctx, text, size, family) {
    const key = size + ":" + text;
    if (runs.has(key)) return runs.get(key);
    const font = "600 " + size + "px " + family;
    ctx.font = font;
    const m = ctx.measureText(text);
    const ascent = m.fontBoundingBoxAscent ?? size * 0.8;
    const run = {
      font,
      text,
      width: m.width,
      ascent,
      height: ascent + (m.fontBoundingBoxDescent ?? size * 0.2),
    };
    runs.set(key, run);
    return run;
  }
  function label(ctx, view, width, height, s, fade, family) {
    if (!s.label) return;
    const [[cx, cy], [hx, hy]] = s.label;
    const at = point(view, cx, cy);
    if (!at) return;
    let ppr = view.scale;
    if (view.globe) {
      const east = point(view, cx + 1, cy);
      if (!east) return;
      ppr = Math.hypot(east[0] - at[0], east[1] - at[1]);
    }
    const bw = 2 * hx * ppr * 0.9,
      bh = 2 * hy * ppr;
    const [x, y] = at;
    if (
      bh < tiers.at(-1) ||
      x + bw / 2 < 0 ||
      x - bw / 2 > width ||
      y + bh / 2 < 0 ||
      y - bh / 2 > height
    )
      return;
    for (const size of tiers) {
      const title = textRun(ctx, s.title, size, family);
      if (title.width > bw || title.height > bh) continue;
      const area = s.area
        ? textRun(ctx, s.area, size * areaShare, family)
        : null;
      const total = title.height + (area?.height || 0);
      if ((area?.width || 0) > bw || total > bh) continue;
      let top = y - total / 2;
      for (const run of area ? [area, title] : [title]) {
        ctx.font = run.font;
        ctx.fillStyle = "rgba(0,0,0," + Math.floor(190 * fade) / 255 + ")";
        ctx.fillText(run.text, x + 1, top + run.ascent + 1);
        ctx.fillStyle = "rgba(255,255,255," + 0.92 * fade + ")";
        ctx.fillText(run.text, x, top + run.ascent);
        top += run.height;
      }
      return;
    }
  }
  function paint(ctx, view, width, height, names) {
    showNames = !!names;
    if (!started) load();
    if (!chart || !ctx || !view || width <= 0 || height <= 0) return;
    const scale = view.scale;
    const alpha =
      ramp(scale, 0.35, 1.2) * (1 - 0.5 * ramp(scale, 96, 512)) * 0.34;
    const fade = 1 - ramp(scale, 48, 96);
    if (alpha <= 0.004 && (!showNames || fade <= 0.01)) return;
    ctx.save();
    if (view.globe && !view.covers && view.radius > 0) {
      const clip = new Path2D();
      clip.arc(view.cx, view.cy, view.radius, 0, 2 * Math.PI);
      ctx.clip(clip);
    }
    if (alpha > 0.004) {
      // Use the very same inverse-projected bounds as the tile layer,
      // plus the one-region border margin from sectors::visible_bounds.
      const [left, bottom, right, top] = view.bounds ?? chart.bounds;
      const path = new Path2D();
      for (const [x0, y0, x1, y1] of chart.borders) {
        if (x1 < left - 1 || x0 > right + 1 || y1 < bottom - 1 || y0 > top + 1)
          continue;
        line(path, view, x0, y0, x1, y1);
      }
      // The native hairline fades to zero one point either side. Batch its
      // two half-opacity bands instead of allocating a gradient per segment.
      const a = Math.floor(255 * alpha) / 255;
      ctx.lineJoin = "round";
      ctx.lineCap = "butt";
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = "rgba(255,255,255," + a / 2 + ")";
      ctx.stroke(path);
      ctx.lineWidth = 0.5;
      ctx.strokeStyle = "rgba(255,255,255," + a / (2 - a) + ")";
      ctx.stroke(path);
    }
    if (showNames && fade > 0.01) {
      ctx.textAlign = "center";
      ctx.textBaseline = "alphabetic";
      const family = getComputedStyle(ctx.canvas).fontFamily;
      if (family !== fontFamily) {
        runs.clear();
        fontFamily = family;
      }
      for (const sector of chart.sectors)
        label(ctx, view, width, height, sector, fade, family);
    }
    ctx.restore();
  }
  return { paint, tooltip };
}
