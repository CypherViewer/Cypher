"use strict";

// Browser implementation of Cypher's own ui/worldmap/globe.rs, projection.rs
// and mod.rs. Positions are in regions, on the same equidistant spherical cap
// as the native map. All world-space arithmetic stays double precision.
function createWorldGlobe(canvas, redraw, settled, clicked, hovered) {
  const R = Math.PI / 2048,
    limit = (0.9 * Math.PI) / R;
  const clamp = (v, a, b) => Math.max(a, Math.min(v, b));
  const smooth = (t) => t * t * (3 - 2 * t);
  const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const cross = ([x, y, z], [u, v, w]) => [
    y * w - z * v,
    z * u - x * w,
    x * v - y * u,
  ];
  const unit = (a) => {
    const n = Math.hypot(...a);
    return a.map((x) => x / n);
  };
  const local = ([cx, cy], x, y) => {
    const dx = x - cx,
      dy = y - cy,
      d = Math.hypot(dx, dy);
    const s = d ? Math.sin(d * R) / d : R;
    return [dx * s, dy * s, Math.cos(d * R)];
  };
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  let focus = null,
    middle = [1024, 1024],
    zoom = -1,
    target = -1,
    pivot,
    flight;
  let pinned = true,
    frame = 0,
    last = 0,
    panTimer,
    view,
    speed = [0, 0];
  let width = 0,
    height = 0;
  const pointers = new Map();
  const minZoom = () => Math.log2((Math.min(width, height) * 0.3 * R) / 256);
  const flatMin = () =>
    Math.log2(
      clamp(Math.floor((Math.min(width, height) / 512) * 5) * 0.2, 1, 128) /
        256,
    );
  function atZoom() {
    const scale = 256 * 2 ** zoom,
      radius = scale / R;
    const close = smooth(clamp((zoom + 8.5) / 4, 0, 1));
    const globe = pinned || zoom <= flatMin();
    const cap = focus.map((v, i) => middle[i] + close * (v - middle[i]));
    const [fx, fy] = focus;
    const up = local(cap, fx, fy);
    const right = local(cap, fx + 0.5, fy),
      left = local(cap, fx - 0.5, fy);
    const east = unit(
      right.map(
        (v, i) => v - left[i] - up[i] * (dot(right, up) - dot(left, up)),
      ),
    );
    const north = cross(up, east);
    const rotate = (v) => [dot(east, v), dot(north, v), dot(up, v)];
    const cx = width / 2,
      cy = height / 2;
    function project(x, y) {
      if (!globe) return [cx + (x - fx) * scale, cy - (y - fy) * scale, 1];
      const [a, b, c] = rotate(local(cap, x, y));
      return [cx + a * radius, cy - b * radius, c];
    }
    function pick(x, y, turn = false) {
      if (!globe) return [fx + (x - cx) / scale, fy - (y - cy) / scale];
      const a = (x - cx) / radius,
        b = (cy - y) / radius,
        d = a * a + b * b;
      if (d > 1) return null;
      const c = Math.sqrt(1 - d);
      const [u, v, w] = up.map((z, i) => east[i] * a + north[i] * b + z * c);
      const theta = Math.atan2(Math.hypot(u, v), w);
      if (!turn && theta > R * limit) return null;
      const k = theta / (R * (Math.hypot(u, v) || 1));
      return [cap[0] + k * u, cap[1] + k * v];
    }
    const covers = Math.hypot(cx, cy) < 0.999 * radius;
    return {
      cap,
      project,
      pick,
      rotate,
      east,
      north,
      up,
      globe,
      close,
      covers,
      scale,
      radius,
      cx,
      cy,
    };
  }
  function look(p, follow = false) {
    const d = dist(p, middle),
      reach = limit - 1024;
    const move = follow || !view?.globe || view.close >= 1;
    if (move && d > reach)
      middle = p.map((v, i) => v - ((v - middle[i]) * reach) / d);
    focus =
      move || d < limit * 0.95
        ? p
        : p.map((v, i) => middle[i] + ((v - middle[i]) * limit * 0.95) / d);
    view = atZoom();
  }
  function schedule() {
    if (!frame) frame = requestAnimationFrame(step);
  }
  function stop() {
    cancelAnimationFrame(frame);
    frame = 0;
    last = 0;
    flight = null;
    speed = [0, 0];
    target = zoom;
    pivot = null;
    clearTimeout(panTimer);
  }
  function pause() {
    stop();
    pointers.clear();
  }
  function reset() {
    pause();
    focus = null;
    view = null;
    middle = [1024, 1024];
    zoom = target = -1;
  }
  function sync(w, h, point) {
    width = w;
    height = h;
    if (!focus && point) look(point, true);
    if (!focus || !w || !h) return null;
    zoom = Math.max(zoom, minZoom());
    target = Math.max(target, minZoom());
    view = atZoom();
    view.bounds = visibleBounds();
    return view;
  }
  function settle() {
    clearTimeout(panTimer);
    if (focus)
      panTimer = setTimeout(
        () => settled(focus.map(Math.floor), view.scale),
        180,
      );
  }
  // Smooth optimal zoom and pan, including the in-place case (Flight::new).
  function fly(to, z = -1) {
    stop();
    if (!focus || !width || reduced.matches) {
      zoom = target = z;
      look(to, true);
      redraw();
      return;
    }
    const from = focus,
      distTo = dist(from, to);
    const w0 = width / (256 * 2 ** zoom),
      w1 = width / (256 * 2 ** z);
    const stationary = distTo < 1e-6 * Math.min(w0, w1);
    const b = w1 * w1 - w0 * w0,
      r = 4 * distTo * distTo;
    const r0 = stationary ? 0 : -Math.asinh((b + r) / (4 * w0 * distTo));
    const length = stationary
      ? Math.abs(Math.log(w1 / w0))
      : -Math.asinh((b - r) / (4 * w1 * distTo)) - r0;
    if (length < 1e-6) {
      zoom = target = z;
      look(to, true);
      redraw();
      return;
    }
    const start = performance.now(),
      duration = clamp((length * 0.45) / Math.SQRT2, 0.5, 3.5) * 1000;
    flight = (now) => {
      const t = clamp((now - start) / duration, 0, 1),
        s = length * smooth(t);
      if (t === 1) {
        flight = null;
        zoom = target = z;
        look(to, true);
        return;
      }
      const w = stationary
        ? w0 * Math.exp(Math.sign(w1 - w0) * s)
        : (w0 * Math.cosh(r0)) / Math.cosh(s + r0);
      const k = stationary
        ? 0
        : (w0 * (Math.cosh(r0) * Math.tanh(s + r0) - Math.sinh(r0))) /
          (2 * distTo);
      zoom = target = clamp(Math.log2(width / w / 256), minZoom(), 4);
      look(
        from.map((v, i) => v + (to[i] - v) * k),
        true,
      );
    };
    schedule();
  }
  function move(dx, dy) {
    if (!view) return;
    const pos = view.pick(view.cx - dx, view.cy - dy, true);
    if (pos) look(pos);
  }
  function step(now) {
    frame = 0;
    const dt = last ? clamp((now - last) / 1000, 0.001, 0.1) : 0.016;
    last = now;
    if (flight) flight(now);
    else if (view) {
      if (zoom !== target) {
        const old = zoom,
          delta = target - zoom;
        zoom +=
          Math.abs(delta) < 0.005 || reduced.matches
            ? delta
            : delta * Math.min(dt / 0.3, 0.5);
        const under = pivot && view.pick(...pivot, true);
        if (under)
          look(
            focus.map((v, i) => under[i] + (v - under[i]) * 2 ** (old - zoom)),
          );
        else view = atZoom();
      }
      if (Math.hypot(...speed) >= 10) {
        move(speed[0] * dt, speed[1] * dt);
        speed = speed.map((v) => v * Math.exp(-dt / 0.3));
      } else speed = [0, 0];
    }
    redraw();
    if (flight || zoom !== target || Math.hypot(...speed) >= 10) schedule();
    else {
      last = 0;
      settle();
    }
  }
  function zoomBy(delta, origin = null) {
    if (!view) return;
    flight = null;
    speed = [0, 0];
    pivot = origin;
    target = clamp(target + delta, minZoom(), 4);
    schedule();
  }
  function overview() {
    if (!focus || !width) return;
    pinned = true;
    fly(focus, minZoom() + 0.6);
  }
  function pin(enabled) {
    pinned = enabled;
    if (!enabled && zoom <= flatMin()) fly(focus, -1);
    else redraw();
  }
  function pointer(e) {
    const rect = canvas.getBoundingClientRect();
    return [
      ((e.clientX - rect.left) * width) / rect.width,
      ((e.clientY - rect.top) * height) / rect.height,
    ];
  }
  canvas.onwheel = (e) => {
    e.preventDefault();
    zoomBy(
      (-e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? height : 1)) /
        150,
      pointer(e),
    );
  };
  canvas.onkeydown = (e) => {
    const d = {
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
    }[e.key];
    if (!view) return;
    if (d) {
      e.preventDefault();
      stop();
      move(
        -d[0] * Math.min(width * 0.3, view.scale),
        -d[1] * Math.min(height * 0.3, view.scale),
      );
      redraw();
      settle();
    }
    if (["+", "=", "-"].includes(e.key)) {
      e.preventDefault();
      zoomBy(e.key === "-" ? -1 : 1);
    }
  };
  canvas.onpointerdown = (e) => {
    if (!view || e.button !== 0) return;
    stop();
    canvas.setPointerCapture(e.pointerId);
    const point = pointer(e);
    pointers.set(e.pointerId, {
      point,
      start: point,
      time: e.timeStamp,
      moved: false,
    });
    if (pointers.size > 1) for (const p of pointers.values()) p.moved = true;
  };
  canvas.onpointermove = (e) => {
    const p = pointers.get(e.pointerId),
      next = pointer(e);
    if (!p) {
      hovered(...next, view?.pick(...next));
      return;
    }
    if (!p.moved && dist(next, p.start) < 4) return;
    p.moved = true;
    const dx = next[0] - p.point[0],
      dy = next[1] - p.point[1];
    if (pointers.size === 2) {
      const other = [...pointers.values()].find((o) => o !== p).point;
      const ratio =
        Math.max(1, dist(next, other)) / Math.max(1, dist(p.point, other));
      zoomBy(
        Math.log2(ratio),
        next.map((x, i) => (x + other[i]) / 2),
      );
      move(dx / 2, dy / 2);
    } else {
      move(dx, dy);
      const rate = 1000 / Math.max(8, e.timeStamp - p.time);
      p.velocity = [dx * rate, dy * rate];
    }
    p.point = next;
    p.time = e.timeStamp;
    redraw();
  };
  canvas.onlostpointercapture = (e) => pointers.delete(e.pointerId);
  canvas.onpointerup = (e) => {
    const p = pointers.get(e.pointerId);
    pointers.delete(e.pointerId);
    if (!p || !view) return;
    if (!p.moved) {
      const [x, y] = pointer(e);
      clicked(view.pick(x, y), x, y);
      return;
    }
    if (!pointers.size) {
      const velocity = p.velocity || [0, 0],
        s = Math.hypot(...velocity);
      if (!reduced.matches && s > 150 && e.timeStamp - p.time < 80)
        speed = velocity.map((v) => v * Math.min(5000 / s, 1));
      schedule();
    }
  };

  // Orthographic bounds as in GlobeView::visible_bounds. When the limb is
  // visible the screen corners alone do not enclose the visible hemisphere.
  function visibleBounds() {
    let x0 = 65536,
      x1 = -1,
      y0 = 65536,
      y1 = -1;
    const add = (x, y) => {
      const g = view.pick(x, y, true);
      if (!g) return;
      x0 = Math.min(x0, g[0]);
      x1 = Math.max(x1, g[0]);
      y0 = Math.min(y0, g[1]);
      y1 = Math.max(y1, g[1]);
    };
    const { cx, cy, radius, globe, covers } = view;
    const n = globe ? 16 : 1;
    for (let i = 0; i <= n; i++)
      for (let j = 0; j <= n; j++) add((width * i) / n, (height * j) / n);
    if (globe && !covers) {
      // Sample just inside the limb. At 0.999 radius the inverse projection
      // loses 29 regions, enough to drop a tile when the globe turns.
      const edge = radius * (1 - 1e-12);
      for (let i = 0; i < 128; i++) {
        const a = (i * Math.PI) / 64;
        add(cx + edge * Math.cos(a), cy + edge * Math.sin(a));
      }
    }
    return [x0, y0, x1, y1];
  }
  function requests() {
    if (!view) return [];
    const { globe, scale, project, cap } = view;
    const [x0, y0, x1, y1] = view.bounds ?? visibleBounds();
    const level = clamp(Math.floor(1 - Math.log2(scale / 256)), 1, 8);
    const size = 2 ** (level - 1),
      tiles = [];
    for (
      let x = Math.max(0, Math.floor(x0 / size) * size);
      x <= Math.min(65535, x1);
      x += size
    ) {
      for (
        let y = Math.max(0, Math.floor(y0 / size) * size);
        y <= Math.min(65535, y1);
        y += size
      ) {
        const mx = x + size / 2,
          my = y + size / 2;
        // GlobeView::tile_shows uses the cap and depth. A projected
        // midpoint outside the canvas can still have a visible curved edge.
        if (globe && (project(mx, my)[2] < -0.3 || dist([mx, my], cap) > limit))
          continue;
        tiles.push({
          x,
          y,
          size,
          level,
          id: [level, x, y].join(),
          priority: dist(focus, [mx, my]),
        });
      }
    }
    return tiles.sort((a, b) => a.priority - b.priority);
  }
  // Native Tycho-2 sky (ui/worldmap/sky.rs and aurora-render/stars.rs).
  // Catalogue files and attribution are shipped together by install-admin.
  let stars = [],
    haze,
    skyStarted = false;
  const tilt = Math.PI / 6,
    offset = (25 * Math.PI) / 180;
  const galactic = (x, y, z) => {
    const t = y * Math.cos(offset) - x * Math.sin(offset);
    return [
      t * Math.cos(tilt) + z * 0.5,
      t * 0.5 - z * Math.cos(tilt),
      -x * Math.cos(offset) - y * Math.sin(offset),
    ];
  };
  const direction = (lon, lat) => [
    Math.cos(lat) * Math.cos(lon),
    Math.cos(lat) * Math.sin(lon),
    Math.sin(lat),
  ];
  async function binary(path, magic) {
    const response = await fetch(path, { credentials: "same-origin" });
    if (!response.ok || response.status === 204) return;
    const buf = await response.arrayBuffer();
    if (
      buf.byteLength >= 12 &&
      new TextDecoder().decode(buf.slice(0, 8)) === magic
    )
      return new DataView(buf);
  }
  async function catalogue() {
    const data = await binary("/stars.bin", "AURSTAR1");
    if (!data || data.byteLength !== 12 + data.getUint32(8, true) * 8) return;
    for (let i = 12; i < data.byteLength; i += 8) {
      const l = 2 * 10 ** (-0.003 * data.getInt16(i + 4, true));
      if (l < 0.03) continue;
      const v = clamp(Math.sqrt(l / 1.5), 0.25, 1);
      const d = direction(
        (data.getUint16(i, true) * Math.PI) / 32768,
        (data.getInt16(i + 2, true) * Math.PI) / 65534,
      );
      const p = galactic(
        dot(d, [-0.0548756, -0.8734371, -0.483835]),
        dot(d, [0.4941094, -0.4448296, 0.7469822]),
        dot(d, [-0.8676661, -0.1980764, 0.4559838]),
      );
      const bv = data.getInt16(i + 6, true);
      stars.push({
        p,
        v,
        size: 0.7 + 1.3 * v,
        color: bv === 32767 ? "white" : bv > 800 ? "#ffe4c0" : "#dee9ff",
      });
    }
    redraw();
  }
  async function milkyWay() {
    const data = await binary("/milky_way.bin", "AURMWAY2");
    if (!data || data.byteLength < 32 || !window.DecompressionStream) return;
    const word = (n) => data.getUint32(n, true);
    const w = word(8),
      h = word(12),
      cw = word(20),
      ch = word(24);
    if (
      w !== 2048 ||
      h !== 512 ||
      cw < 1 ||
      ch < 1 ||
      word(28) + 32 !== data.byteLength
    )
      return;
    const packed = new Blob([data.buffer.slice(32)])
      .stream()
      .pipeThrough(new DecompressionStream("deflate"));
    const bytes = new Uint8Array(await new Response(packed).arrayBuffer());
    if (bytes.length !== w * h * 2 + cw * ch) return;
    const pixels = new ImageData(w, h);
    let seed = 3417,
      total = 0;
    const rand = () => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      return seed / 4294967296;
    };
    for (let j = 1; j < 2 * w * h; j += 2) total += bytes[j];
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const i = y * w + x;
        const lum =
          255 * ((bytes[i * 2] / 255) ** 2 * 0.12 * 1.6 * 0.45) ** (1 / 2.2);
        const warm = clamp(
          (bytes[
            2 * w * h + Math.floor((y * ch) / h) * cw + Math.floor((x * cw) / w)
          ] -
            45) /
            90,
          0,
          1,
        );
        pixels.data[i * 4] = lum * (0.82 + 0.18 * warm);
        pixels.data[i * 4 + 1] = lum * 0.88;
        pixels.data[i * 4 + 2] = lum * (1 - 0.3 * warm);
        pixels.data[i * 4 + 3] = 255;
        const count = Math.floor(
          (bytes[i * 2 + 1] * 26000) / (total || 1) + rand(),
        );
        for (let n = 0; n < count; n++) {
          const p = galactic(
            ...direction(
              ((x + rand()) / w - 0.5) * 2 * Math.PI,
              (((y + rand()) / h - 0.5) * Math.PI) / 2,
            ),
          );
          stars.push({
            p,
            v: 0.1 + 0.45 * rand() ** 3,
            size: 0.5,
            color: warm > 0.5 ? "#ffe9d8" : "#e6edff",
          });
        }
      }
      if (y % 96 === 95) await new Promise((resolve) => setTimeout(resolve, 0));
    }
    haze = document.createElement("canvas");
    haze.width = w;
    haze.height = h;
    haze.getContext("2d").putImageData(pixels, 0, 0);
    redraw();
  }
  // Project a native mip tile's grid vertices. Triangle UVs point north at
  // the top. The same triangles are used for the faint galactic band.
  function mesh(ctx, image, n, m, point) {
    const rows = [];
    for (let j = 0; j <= m; j++) {
      const row = [];
      rows.push(row);
      for (let i = 0; i <= n; i++) row.push(point(i / n, j / m));
    }
    const tw = image.width / n,
      th = image.height / m;
    for (let j = 0; j < m; j++)
      for (let i = 0; i < n; i++) {
        const a = rows[j][i],
          b = rows[j][i + 1],
          c = rows[j + 1][i],
          d = rows[j + 1][i + 1];
        if (Math.min(a[2], b[2], c[2], d[2]) < -0.02) continue;
        if (
          Math.max(a[0], b[0], c[0], d[0]) < 0 ||
          Math.min(a[0], b[0], c[0], d[0]) > width ||
          Math.max(a[1], b[1], c[1], d[1]) < 0 ||
          Math.min(a[1], b[1], c[1], d[1]) > height
        )
          continue;
        function triangle(o, u, v, flip) {
          const s = flip ? -1 : 1;
          const x = ((u[0] - o[0]) / tw) * s,
            y = ((u[1] - o[1]) / tw) * s;
          const p = ((v[0] - o[0]) / th) * s,
            q = ((v[1] - o[1]) / th) * s;
          const dx = (i + flip) * tw,
            dy = (j + flip) * th;
          const mx = (o[0] + u[0] + v[0]) / 3,
            my = (o[1] + u[1] + v[1]) / 3;
          ctx.save();
          ctx.beginPath();
          // Extend the clipping edges by a fraction of a pixel to prevent
          // antialiased seams over the ocean disc.
          for (const t of [o, u, v]) {
            const k = 0.75 / (Math.hypot(t[0] - mx, t[1] - my) || 1);
            ctx.lineTo(t[0] + (t[0] - mx) * k, t[1] + (t[1] - my) * k);
          }
          ctx.closePath();
          ctx.clip();
          ctx.transform(
            x,
            y,
            p,
            q,
            o[0] - dx * x - dy * p,
            o[1] - dx * y - dy * q,
          );
          ctx.drawImage(image, 0, 0);
          ctx.restore();
        }
        triangle(a, b, c, 0);
        triangle(d, c, b, 1);
      }
  }
  let skyLayer;
  let skyKey = "";
  function sky(target) {
    if (!skyStarted) {
      skyStarted = true;
      catalogue().catch(() => {});
      milkyWay().catch(() => {});
    }
    const { cx, cy, rotate, radius } = view,
      scale = Math.hypot(width, height) * 0.75;
    const key = [
      width,
      height,
      ...view.east,
      ...view.up,
      stars.length,
      !!haze,
    ].join();
    if (key === skyKey) {
      target.drawImage(skyLayer, 0, 0, width, height);
      return;
    }
    skyKey = key;
    if (!skyLayer) skyLayer = document.createElement("canvas");
    skyLayer.width = width;
    skyLayer.height = height;
    const ctx = skyLayer.getContext("2d");
    // Bake the band once per camera orientation, before additive star
    // blending. Overlapping triangles must not brighten the shared edges.
    ctx.fillStyle = "#070b16";
    ctx.fillRect(0, 0, width, height);
    if (haze && graphics) {
      ctx.globalCompositeOperation = "lighter";
      graphics.haze(ctx, haze, scale);
    } else if (haze)
      mesh(ctx, haze, 72, 12, (u, v) => {
        const [x, y, z] = rotate(
          galactic(
            ...direction((u - 0.5) * Math.PI * 2, (v - 0.5) * Math.PI * 0.5),
          ),
        );
        return [cx + x * scale, cy - y * scale, -z];
      });
    ctx.globalCompositeOperation = "lighter";
    for (const star of stars) {
      const [a, b, z] = rotate(star.p);
      const x = cx + a * scale,
        y = cy - b * scale;
      if (z >= 0 || x < 0 || y < 0 || x > width || y > height) continue;
      ctx.fillStyle = star.color;
      ctx.globalAlpha = star.v;
      if (star.size === 0.5) ctx.fillRect(Math.round(x), Math.round(y), 1, 1);
      else {
        const r = star.size;
        ctx.beginPath();
        ctx.moveTo(x, y - r);
        ctx.lineTo(x + r, y);
        ctx.lineTo(x, y + r);
        ctx.lineTo(x - r, y);
        ctx.fill();
      }
    }
    target.drawImage(skyLayer, 0, 0, width, height);
  }

  // The 3D mesh is rendered as a transparent layer above the ocean.
  // Keep the local map on the normal canvas and defer allocating WebGL
  // until the curved map is visible. Use the same UVs without GPU support.
  let graphics;
  function renderer() {
    const layer = document.createElement("canvas");
    const gl = layer.getContext("webgl2", {
      alpha: true,
      depth: false,
      antialias: false,
    });
    if (!gl) return null;
    const program = gl.createProgram();
    function attach(type, source) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      gl.deleteShader(shader);
    }
    attach(
      gl.VERTEX_SHADER,
      `#version 300 es
    layout(location=0) in vec4 vertex;
    layout(location=1) in vec3 color;
    out vec2 uv;
    out vec3 tint;
    void main(){gl_Position=vec4(vertex.xy,0.,1.);uv=vertex.zw;tint=color;}`,
    );
    attach(
      gl.FRAGMENT_SHADER,
      `#version 300 es
    precision mediump float;
    in vec2 uv;
    in vec3 tint;
    uniform sampler2D tile;
    uniform float opacity;
    out vec4 color;
    void main(){color=texture(tile,uv)*vec4(tint,1.)*opacity;}`,
    );
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
    gl.useProgram(program);
    const opacity = gl.getUniformLocation(program, "opacity");
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.enableVertexAttribArray(0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 28, 0);
    gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 28, 16);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    const textures = new Map(),
      verts = new Float32Array(81 * 7),
      depths = new Float32Array(81),
      indices = new Uint16Array(8 * 8 * 6);
    layer.addEventListener("webglcontextlost", () => {
      graphics = null;
      redraw();
    });
    function discard(image) {
      if (textures.has(image)) {
        gl.deleteTexture(textures.get(image));
        textures.delete(image);
      }
    }
    function paint(ctx, entries, sun, skyScale = 0) {
      if (layer.width !== canvas.width || layer.height !== canvas.height) {
        layer.width = canvas.width;
        layer.height = canvas.height;
      }
      gl.viewport(0, 0, layer.width, layer.height);
      gl.clear(gl.COLOR_BUFFER_BIT);
      for (const { image, x, y, size, alpha } of entries) {
        const mid = view.project(x + size / 2, y + size / 2);
        if (
          !skyScale &&
          (mid[2] < -0.3 ||
            dist([x + size / 2, y + size / 2], view.cap) > limit)
        )
          continue;
        let tex = textures.get(image);
        if (!tex) {
          tex = gl.createTexture();
          textures.set(image, tex);
          gl.bindTexture(gl.TEXTURE_2D, tex);
          gl.texImage2D(
            gl.TEXTURE_2D,
            0,
            gl.RGBA,
            gl.RGBA,
            gl.UNSIGNED_BYTE,
            image,
          );
          for (const axis of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T])
            gl.texParameteri(gl.TEXTURE_2D, axis, gl.CLAMP_TO_EDGE);
          // ui/map_tiles.rs already chooses the map's own mip level.
          // Only the Milky Way in sky.rs asks for a texture mip chain.
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
          gl.texParameteri(
            gl.TEXTURE_2D,
            gl.TEXTURE_MIN_FILTER,
            skyScale ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR,
          );
          if (skyScale) gl.generateMipmap(gl.TEXTURE_2D);
        } else gl.bindTexture(gl.TEXTURE_2D, tex);
        gl.uniform1f(opacity, alpha);
        // Same arc subdivisions and rim rejection as GlobeView::paint_tile.
        const n = skyScale ? 8 : subdivisions(size);
        let k = 0;
        for (let j = 0; j <= n; j++)
          for (let i = 0; i <= n; i++) {
            const u = i / n,
              v = j / n,
              index = j * (n + 1) + i;
            if (skyScale) {
              const s = (x + u) / 12,
                t = (y + v) / 3;
              const [a, b, z] = view.rotate(
                galactic(
                  ...direction(
                    (s - 0.5) * Math.PI * 2,
                    (t - 0.5) * Math.PI * 0.5,
                  ),
                ),
              );
              verts[k++] = (a * skyScale) / view.cx;
              verts[k++] = (b * skyScale) / view.cy;
              verts[k++] = s;
              verts[k++] = t;
              verts[k++] = 1;
              verts[k++] = 1;
              verts[k++] = 1;
              depths[index] = -z;
            } else {
              const [a, b, z] = view.project(x + size * u, y + size * v);
              verts[k++] = a / view.cx - 1;
              verts[k++] = 1 - b / view.cy;
              verts[k++] = u;
              verts[k++] = 1 - v;
              depths[index] = z;
              shade(
                verts,
                k,
                (a - view.cx) / view.radius,
                (view.cy - b) / view.radius,
                z,
                sun,
                1,
              );
              k += 3;
            }
          }
        let count = 0;
        for (let j = 0; j < n; j++)
          for (let i = 0; i < n; i++) {
            const a = j * (n + 1) + i,
              b = a + 1,
              c = a + n + 1,
              d = c + 1;
            if (Math.min(depths[a], depths[b], depths[c], depths[d]) <= -0.02)
              continue;
            indices[count++] = a;
            indices[count++] = b;
            indices[count++] = d;
            indices[count++] = a;
            indices[count++] = d;
            indices[count++] = c;
          }
        if (!count) continue;
        gl.bufferData(gl.ARRAY_BUFFER, verts, gl.STREAM_DRAW, 0, k);
        gl.bufferData(
          gl.ELEMENT_ARRAY_BUFFER,
          indices,
          gl.STREAM_DRAW,
          0,
          count,
        );
        gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0);
      }
      ctx.drawImage(layer, 0, 0, width, height);
    }
    function haze(ctx, image, scale) {
      const patches = [];
      for (let y = 0; y < 3; y++)
        for (let x = 0; x < 12; x++)
          patches.push({ image, x, y, alpha: 1, size: 1 });
      paint(ctx, patches, null, scale);
    }
    return { paint, discard, haze };
  }
  const subdivisions = (size) => clamp(Math.ceil((size * R) / 0.025), 1, 8);
  // globe.rs sky_to_local: east, north and up at the avatar, then the
  // current camera rotation. Panning the map must not drag the sun with it.
  function skyLight(region) {
    const point = region?.position;
    const valid = (v, n) =>
      Array.isArray(v) && v.length === n && v.every(Number.isFinite);
    if (!valid(point, 2)) return {};
    const [x, y] = point,
      up = local(view.cap, x, y),
      right = local(view.cap, x + 0.5, y),
      left = local(view.cap, x - 0.5, y);
    const east = unit(
      right.map(
        (v, i) => v - left[i] - up[i] * (dot(right, up) - dot(left, up)),
      ),
    );
    const north = cross(up, east);
    function turn(dir) {
      if (!valid(dir, 3) || !Math.hypot(...dir)) return null;
      return unit(
        view.rotate(
          up.map((v, i) => east[i] * dir[0] + north[i] * dir[1] + v * dir[2]),
        ),
      );
    }
    return { sun: turn(region.sun), moon: turn(region.moon) };
  }
  // globe.rs lit and GlobeView::light_at. Map tiles carry this tint at
  // each vertex. The ocean and software projection use the same function.
  function shade(out, k, x, y, z, sun, gain) {
    const limb = 0.35 + 0.65 * Math.pow(Math.max(z, 0), 0.6);
    const near = view.close * gain,
      far = gain - near;
    if (!sun) {
      out[k] = out[k + 1] = out[k + 2] = near + far * limb;
      return;
    }
    const d = x * sun[0] + y * sun[1] + z * sun[2],
      day = smooth(clamp((d + 0.12) / 0.3, 0, 1)),
      f = far * (0.65 + 0.35 * limb),
      direct = near + f * day * (0.6 + 0.4 * Math.max(0, d)),
      night = f * (1 - day);
    out[k] = direct + 0.3 * night;
    out[k + 1] = direct + 0.34 * night;
    out[k + 2] = direct + 0.5 * night;
  }
  // The ocean is smooth across entire map tiles. Cache a compact light
  // field in projected coordinates, independent of tile fetches and fades.
  let lightMap,
    lightKey = "",
    lightPixels;
  function illumination(ctx, sun) {
    const { cx, cy, radius: r, close } = view;
    const key = [width, height, r, close, ...(sun || [])].join();
    if (lightKey !== key) {
      const scale = Math.min(1, 384 / Math.max(width, height)),
        w = Math.max(1, Math.round(width * scale)),
        h = Math.max(1, Math.round(height * scale));
      if (!lightMap) lightMap = document.createElement("canvas");
      const layer = lightMap.getContext("2d");
      if (lightMap.width !== w || lightMap.height !== h || !lightPixels) {
        lightMap.width = w;
        lightMap.height = h;
        lightPixels = layer.createImageData(w, h);
      }
      const pixels = lightPixels.data;
      for (let j = 0; j < h; j++) {
        const y = (cy - ((j + 0.5) * height) / h) / r;
        for (let i = 0; i < w; i++) {
          const x = (((i + 0.5) * width) / w - cx) / r;
          const k = (j * w + i) * 4;
          shade(
            pixels,
            k,
            x,
            y,
            Math.sqrt(Math.max(0, 1 - x * x - y * y)),
            sun,
            255,
          );
          pixels[k + 3] = 255;
        }
      }
      layer.putImageData(lightPixels, 0, 0);
      lightKey = key;
    }
    ctx.globalCompositeOperation = "multiply";
    ctx.drawImage(lightMap, 0, 0, width, height);
    ctx.globalCompositeOperation = "source-over";
  }
  // sky.rs paint_bodies, the untextured region sky. The moon is drawn
  // first. Bodies on our side of the sky sphere are behind the viewer.
  function body(ctx, dir, size, color) {
    if (!dir || dir[2] >= 0) return;
    const scale = Math.hypot(width, height) * 0.75,
      x = view.cx + dir[0] * scale,
      y = view.cy - dir[1] * scale;
    if (x < -size || y < -size || x > width + size || y > height + size) return;
    for (const [r, opacity] of [
      [size * 1.6, 0.22],
      [size * 0.5, 1],
    ]) {
      const g = ctx.createRadialGradient(x, y, 0, x, y, r);
      g.addColorStop(0, color);
      g.addColorStop(1, color + "00");
      ctx.globalAlpha = opacity;
      ctx.fillStyle = g;
      ctx.fillRect(x - r, y - r, r * 2, r * 2);
    }
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.arc(x, y, size * 0.16, 0, Math.PI * 2);
    ctx.fill();
  }
  // globe.rs halo_glow: the atmosphere scatters toward the sun even
  // when the sun itself has gone behind the planet.
  let rim,
    rimKey = "";
  function halo(ctx, sun) {
    const { cx, cy, radius: r } = view,
      w = clamp(r * 0.06, 4, 28);
    if (!rim) rim = document.createElement("canvas");
    const key = [width, height, r, ...(sun || [])].join();
    if (key === rimKey) {
      ctx.drawImage(rim, 0, 0, width, height);
      return;
    }
    rimKey = key;
    if (rim.width !== Math.ceil(width) || rim.height !== Math.ceil(height)) {
      rim.width = Math.ceil(width);
      rim.height = Math.ceil(height);
    }
    const layer = rim.getContext("2d");
    layer.clearRect(0, 0, rim.width, rim.height);
    layer.fillStyle = "rgba(111,184,224,.45)";
    if (sun) {
      const around = layer.createConicGradient(0, cx, cy);
      for (let i = 0; i <= 128; i++) {
        const a = (i * Math.PI) / 64,
          d = Math.cos(a) * sun[0] - Math.sin(a) * sun[1],
          day = smooth(clamp((d + 0.1) / 0.35, 0, 1)),
          behind = Math.max(0, -sun[2]),
          toward = clamp(
            d / Math.max(0.001, Math.sqrt(Math.max(0, 1 - sun[2] * sun[2]))),
            0,
            1,
          ),
          glow = Math.min(
            1,
            0.03 + 0.55 * day + 0.6 * behind * behind * toward ** 6,
          );
        around.addColorStop(i / 128, "rgba(111,184,224," + glow + ")");
      }
      layer.fillStyle = around;
    }
    layer.fillRect(0, 0, rim.width, rim.height);
    const fade = layer.createRadialGradient(
      cx,
      cy,
      Math.max(0, r - 1),
      cx,
      cy,
      r + w,
    );
    fade.addColorStop(0, "#fff");
    fade.addColorStop(1, "#fff0");
    layer.globalCompositeOperation = "destination-in";
    layer.fillStyle = fade;
    layer.fillRect(0, 0, rim.width, rim.height);
    layer.globalCompositeOperation = "source-over";
    ctx.drawImage(rim, 0, 0, width, height);
  }
  function paint(ctx, entries, region = null) {
    const { cx, cy, radius: r, globe, covers, close, project, scale } = view;
    // Closeness fades the light, not the pinned globe's projection.
    // Even at close=1 each tile edge must meet the projected neighbour.
    const lit = globe && close < 1;
    const { sun, moon } = lit ? skyLight(region) : {};
    ctx.save();
    if (globe && graphics === undefined) graphics = renderer();
    if (globe && !covers) {
      sky(ctx);
      body(ctx, moon, 40, "#e6ecf5");
      body(ctx, sun, 64, "#fff1d0");
      halo(ctx, sun);
      ctx.beginPath();
      ctx.arc(cx, cy, r, 0, 2 * Math.PI);
      ctx.clip();
    }
    ctx.fillStyle = "#1d475f";
    ctx.fillRect(0, 0, width, height);
    if (globe && graphics) {
      if (lit) illumination(ctx, sun);
      graphics.paint(ctx, entries, sun);
    } else {
      for (const { x, y, size, image, alpha } of entries) {
        ctx.globalAlpha = alpha;
        if (globe) {
          const n = subdivisions(size);
          mesh(ctx, image, n, n, (u, v) =>
            project(x + u * size, y + (1 - v) * size),
          );
        } else {
          const [a, b] = project(x, y + size);
          ctx.drawImage(image, a, b, size * scale + 0.4, size * scale + 0.4);
        }
      }
      ctx.globalAlpha = 1;
      if (lit) illumination(ctx, sun);
    }
    ctx.restore();
  }
  return {
    pause,
    reset,
    sync,
    fly,
    paint,
    requests,
    overview,
    zoomBy,
    pin,
    discard: (image) => graphics?.discard(image),
    get pinned() {
      return pinned;
    },
    get moving() {
      return (
        !!flight ||
        !!frame ||
        zoom !== target ||
        Math.hypot(...speed) >= 10 ||
        pointers.size > 0
      );
    },
    get zoomIn() {
      return target < 4;
    },
    get zoomOut() {
      return target > minZoom() + 0.001;
    },
  };
}
