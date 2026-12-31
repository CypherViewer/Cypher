"use strict";

// Isolated viewer floaters send only their own egui triangles and managed
// texture deltas. No world capture, executable content or platform actions.
async function cypherPanelFrame(packet) {
  const compressed = Uint8Array.from(atob(packet), (c) => c.charCodeAt(0));
  const decoded = new Blob([compressed])
    .stream()
    .pipeThrough(new DecompressionStream("deflate"));
  const buf = await new Response(decoded).arrayBuffer();
  let at = 0;
  const view = new DataView(buf);
  const uint = () => {
    const n = view.getUint32(at, true);
    at += 4;
    return n;
  };
  const float = () => {
    const n = view.getFloat32(at, true);
    at += 4;
    return n;
  };
  const array = (type, length) => {
    const a = new type(buf, at, length);
    at += a.byteLength;
    return a;
  };
  if (buf.byteLength > 16777216 || uint() !== 0x31495543)
    throw Error("Incompatible viewer window.");
  const set = [],
    free = [],
    meshes = [];
  for (let i = uint(); i > 0; i--) {
    const id = uint(),
      patch = uint(),
      x = uint(),
      y = uint(),
      w = uint(),
      h = uint();
    if (w > 4096 || h > 4096) throw Error("Invalid texture size.");
    set.push({ id, patch, x, y, w, h, pixels: array(Uint8Array, w * h * 4) });
  }
  for (let i = uint(); i > 0; i--) free.push(uint());
  for (let i = uint(); i > 0; i--) {
    const id = uint(),
      clip = [float(), float(), float(), float()];
    const count = uint(),
      num = uint(),
      vertices = array(Float32Array, count * 5);
    const bytes = new Uint8Array(buf, vertices.byteOffset, vertices.byteLength);
    meshes.push({
      id,
      clip,
      vertices,
      bytes,
      indices: array(Uint32Array, num),
    });
  }
  if (at !== buf.byteLength) throw Error("Invalid window frame.");
  return { set, free, meshes };
}

function cypherPanelPainter(canvas, software = false) {
  const gl =
    !software &&
    canvas.getContext("webgl2", {
      alpha: true,
      premultipliedAlpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: true,
    });
  if (!gl) return cypherPanelSoftware(canvas);
  const textures = new Map(),
    program = gl.createProgram();
  function shader(type, source) {
    const sh = gl.createShader(type);
    gl.shaderSource(sh, source);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS))
      throw Error("Window shader unavailable.");
    gl.attachShader(program, sh);
    gl.deleteShader(sh);
  }
  shader(
    gl.VERTEX_SHADER,
    "#version 300 es\n" +
      [
        "layout(location=0) in vec2 position; layout(location=1) in vec2 uv; layout(location=2) in vec4 color;",
        "uniform vec2 size; out vec2 v; out vec4 c;",
        "void main(){v=uv; c=color; gl_Position=vec4(position / size * vec2(2.,-2.) + vec2(-1.,1.),0.,1.);}",
      ].join("\n"),
  );
  shader(
    gl.FRAGMENT_SHADER,
    "#version 300 es\n" +
      [
        "precision highp float; uniform sampler2D atlas; in vec2 v; in vec4 c; out vec4 outColor;",
        "void main(){outColor=c*texture(atlas,v);}",
      ].join("\n"),
  );
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS))
    throw Error("Window compositor unavailable.");
  gl.useProgram(program);
  const viewport = gl.getUniformLocation(program, "size"),
    vbo = gl.createBuffer(),
    ebo = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ebo);
  for (let i = 0; i < 3; i++) {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(
      i,
      i === 2 ? 4 : 2,
      i === 2 ? gl.UNSIGNED_BYTE : gl.FLOAT,
      i === 2,
      20,
      8 * i,
    );
  }
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  gl.enable(gl.SCISSOR_TEST);
  function draw(frame) {
    const { width: w, height: h } = canvas;
    gl.viewport(0, 0, w, h);
    gl.scissor(0, 0, w, h);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(viewport, w, h);
    for (const t of frame.set) {
      if (!textures.has(t.id)) textures.set(t.id, gl.createTexture());
      gl.bindTexture(gl.TEXTURE_2D, textures.get(t.id));
      if (t.patch)
        gl.texSubImage2D(
          gl.TEXTURE_2D,
          0,
          t.x,
          t.y,
          t.w,
          t.h,
          gl.RGBA,
          gl.UNSIGNED_BYTE,
          t.pixels,
        );
      else {
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
        gl.texImage2D(
          gl.TEXTURE_2D,
          0,
          gl.RGBA,
          t.w,
          t.h,
          0,
          gl.RGBA,
          gl.UNSIGNED_BYTE,
          t.pixels,
        );
      }
    }
    for (const { id, clip, bytes, indices } of frame.meshes) {
      const [x, y, right, bottom] = clip.map(Math.round);
      if (!textures.has(id) || right <= x || bottom <= y) continue;
      gl.scissor(x, h - bottom, right - x, bottom - y);
      gl.bindTexture(gl.TEXTURE_2D, textures.get(id));
      gl.bufferData(gl.ARRAY_BUFFER, bytes, gl.STREAM_DRAW);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STREAM_DRAW);
      gl.drawElements(gl.TRIANGLES, indices.length, gl.UNSIGNED_INT, 0);
    }
    for (const id of frame.free) {
      gl.deleteTexture(textures.get(id));
      textures.delete(id);
    }
  }
  return {
    draw,
    destroy() {
      for (const tex of textures.values()) gl.deleteTexture(tex);
      textures.clear();
      gl.deleteBuffer(vbo);
      gl.deleteBuffer(ebo);
      gl.deleteProgram(program);
      gl.getExtension("WEBGL_lose_context")?.loseContext();
    },
  };
}

// The 2D fallback keeps a phone without WebGL usable. It rasterizes the same
// premultiplied triangles in sRGB space and converts only the finished image
// to the straight-alpha format expected by ImageData.
function cypherPanelSoftware(canvas) {
  const ctx = canvas.getContext("2d");
  if (!ctx) throw Error("Window canvas unavailable.");
  const textures = new Map();
  function draw(frame) {
    const w = canvas.width,
      h = canvas.height;
    const image = ctx.createImageData(w, h),
      out = image.data;
    for (const t of frame.set) {
      if (!t.patch) textures.set(t.id, t);
      else {
        const dst = textures.get(t.id);
        if (!dst || t.w + t.x > dst.w || t.h + t.y > dst.h)
          throw Error("Missing window texture.");
        for (let y = 0; y < t.h; y++)
          dst.pixels.set(
            t.pixels.subarray(y * t.w * 4, (y + 1) * t.w * 4),
            4 * ((y + t.y) * dst.w + t.x),
          );
      }
    }
    const color = new Float64Array(4);
    for (const {
      vertices: v,
      indices: i,
      bytes: c,
      clip,
      id,
    } of frame.meshes) {
      const tex = textures.get(id);
      if (!tex) continue;
      const { pixels: p, w: tw, h: th } = tex;
      const x0 = Math.max(0, Math.round(clip[0])),
        x1 = Math.min(w, Math.round(clip[2]));
      const y0 = Math.max(0, Math.round(clip[1])),
        y1 = Math.min(h, Math.round(clip[3]));
      for (let j = 0; j < i.length; j += 3) {
        const a = i[j] * 5,
          b = i[j + 1] * 5,
          d = i[j + 2] * 5;
        const ax = v[a],
          ay = v[a + 1],
          bx = v[b],
          by = v[b + 1],
          dx = v[d],
          dy = v[d + 1];
        const denom = (by - dy) * (ax - dx) + (dx - bx) * (ay - dy);
        if (!denom) continue;
        const left = Math.max(x0, Math.floor(Math.min(ax, bx, dx))),
          right = Math.min(x1, Math.ceil(Math.max(ax, bx, dx)));
        const top = Math.max(y0, Math.floor(Math.min(ay, by, dy))),
          bottom = Math.min(y1, Math.ceil(Math.max(ay, by, dy)));
        for (let y = top; y < bottom; y++)
          for (let x = left; x < right; x++) {
            const px = x + 0.50001 - dx,
              py = y + 0.50002 - dy;
            const l = ((by - dy) * px + (dx - bx) * py) / denom,
              m = ((dy - ay) * px + (ax - dx) * py) / denom,
              n = 1 - l - m;
            if (l < 0 || m < 0 || n < 0) continue;
            const u = Math.max(
              0,
              Math.min(
                tw - 1,
                (v[a + 2] * l + v[b + 2] * m + v[d + 2] * n) * tw - 0.5,
              ),
            );
            const q = Math.max(
              0,
              Math.min(
                th - 1,
                (v[a + 3] * l + v[b + 3] * m + v[d + 3] * n) * th - 0.5,
              ),
            );
            const t = 4 * ((q | 0) * tw + (u | 0)),
              u1 = t + (u < tw - 1 ? 4 : 0),
              stride = q < th - 1 ? 4 * tw : 0;
            const fx = u - (u | 0),
              fy = q - (q | 0),
              k = (y * w + x) * 4;
            for (let channel = 0; channel < 4; channel++) {
              const s = t + channel,
                e = u1 + channel;
              const sample =
                (p[s] * (1 - fx) + p[e] * fx) * (1 - fy) +
                (p[s + stride] * (1 - fx) + p[e + stride] * fx) * fy;
              const off = 16 + channel;
              color[channel] =
                ((c[a * 4 + off] * l +
                  c[b * 4 + off] * m +
                  c[d * 4 + off] * n) *
                  sample) /
                255;
            }
            const inv = 1 - color[3] / 255;
            for (let channel = 0; channel < 4; channel++)
              out[k + channel] = color[channel] + out[k + channel] * inv;
          }
      }
    }
    for (let j = 0; j < out.length; j += 4) {
      if (out[j + 3] && out[j + 3] !== 255)
        for (let k = j; k < j + 3; k++) out[k] = (out[k] * 255) / out[j + 3];
    }
    ctx.putImageData(image, 0, 0);
    for (const id of frame.free) textures.delete(id);
  }
  return {
    draw,
    destroy() {
      textures.clear();
    },
  };
}

function createNativePanels(command, open, close) {
  const panels = new Map();
  let followLease = null;
  document.addEventListener("cypher-follow", (e) => {
    if (typeof e.detail !== "string" || !e.detail) return;
    panels.get("follow")?.destroy();
    panels.delete("follow");
    followLease = e.detail;
    open("follow");
  });
  const controls = {
    move: [280, 32],
    nativeInventory: [340, 280],
    nativePreferences: [720, 460],
    cameraControls: [320, 360],
    cameraPosition: [330, 216],
    ownedLand: [460, 240],
    groupTitles: [520, 320],
    omniFilter: [800, 440],
    bumps: [300, 140],
    streamTitle: [220, 100],
    streamHistory: [400, 150],
    follow: [340, 198],
    hoverHeight: [560, 340],
    beacons: [300, 470],
    assetBlacklist: [715, 300],
    regionTracker: [440, 310],
    soundExplorer: [610, 350],
    avatarRender: [490, 310],
    lighting: [400, 560],
    environment: [450, 300],
    weather: [540, 620],
  };
  function view(name, session) {
    const root = document.getElementById("panel-" + name);
    const canvas = document.createElement("canvas"),
      feedback = document.createElement("div");
    const entry = { session, destroy };
    const lease = name === "follow" ? followLease : null;
    const [minW, minH] = controls[name];
    canvas.tabIndex = 0;
    canvas.setAttribute("role", "application");
    canvas.setAttribute("aria-labelledby", "windowTitle-" + name);
    root.replaceChildren(canvas, feedback);
    feedback.textContent = "Opening window…";
    let painter = null,
      timer,
      busy = false,
      disposed = false,
      stopped = false,
      ready = false;
    let id = crypto.randomUUID(),
      generation = 0,
      mods = 0,
      last = 0,
      events = [],
      keys = new Map(),
      pressed = new Map();
    let accelerated = true,
      retries = 0;
    function destroy() {
      if (disposed) return;
      disposed = true;
      if (lease) {
        if (followLease === lease) followLease = null;
        document.dispatchEvent(
          new CustomEvent("cypher-follow-close", { detail: lease }),
        );
      }
      clearTimeout(timer);
      window.removeEventListener("blur", releasePanel);
      document.removeEventListener("visibilitychange", visibilityChanged);
      observer.disconnect();
      painter?.destroy();
      painter = null;
      root.replaceChildren();
      events = [];
    }
    function queue(event) {
      if (!ready || disposed || stopped) return;
      mods = event.m ?? mods;
      if (event.t === "move" && events.at(-1)?.t === "move") events.pop();
      if (events.length >= 128) {
        const i = events.findIndex((e) => e.t === "move" || e.t === "wheel");
        if (i >= 0) events.splice(i, 1);
        else {
          problem("Too much input. Reopen the window.");
          return;
        }
      }
      events.push(event);
      last = performance.now();
      schedule(0);
    }
    function schedule(ms = 0) {
      if (disposed || busy || stopped) return;
      clearTimeout(timer);
      timer = setTimeout(tick, ms);
    }
    function problem(message) {
      stopped = true;
      feedback.hidden = false;
      const retry = document.createElement("button");
      retry.textContent = "Retry";
      retry.onclick = () => {
        if (disposed) return;
        destroy();
        panels.set(name, view(name, session));
      };
      feedback.replaceChildren(
        document.createTextNode(message || "Window unavailable."),
        retry,
      );
    }
    async function tick() {
      if (disposed || busy || stopped) return;
      if (document.hidden || !root.clientWidth || !root.clientHeight) {
        schedule(500);
        return;
      }
      busy = true;
      const width = Math.min(1800, Math.max(minW, root.clientWidth)),
        height = Math.min(1400, Math.max(minH, root.clientHeight));
      const batch = events.splice(0, 40);
      try {
        const frame = await command("panel", {
          target: name,
          input: {
            id,
            generation,
            width,
            height,
            events: batch,
            mods,
            ...(name === "cameraControls" && {
              held: pressed.size > 0,
              objectView: document.getElementById("camObjectView").getAttribute("aria-pressed") === "true",
            }),
            ...(lease ? { lease } : {}),
          },
        });
        if (disposed) return;
        if (frame.generation !== generation + 1)
          throw Error("Invalid window response.");
        generation = frame.generation;
        if (!frame.open) {
          close(name);
          return;
        }
        if (frame.packet) {
          const decoded = await cypherPanelFrame(frame.packet);
          if (disposed) return;
          if (canvas.width !== width) canvas.width = width;
          if (canvas.height !== height) canvas.height = height;
          painter ??= cypherPanelPainter(canvas, !accelerated);
          painter.draw(decoded);
          feedback.hidden = true;
          ready = true;
        }
        if (!ready) throw Error("No image for this window.");
        canvas.style.cursor =
          {
            PointingHand: "pointer",
            Text: "text",
            Grab: "grab",
            Grabbing: "grabbing",
            ResizeHorizontal: "ew-resize",
            ResizeVertical: "ns-resize",
            Crosshair: "crosshair",
            NotAllowed: "not-allowed",
          }[frame.cursor] || "default";
        canvas.dataset.keyboard = frame.keyboard ? "true" : "false";
        if (name === "cameraControls" && document.activeElement === canvas && document.hasFocus()) {
          if (frame.launch === "objectView" || frame.launch === "mouselook")
            document.dispatchEvent(new CustomEvent("cypher-camera-mode", { detail: frame.launch }));
        }
        if (Object.hasOwn(controls, frame.launch) || frame.launch === "blocked")
          open(frame.launch);
        if (
          frame.adjusted &&
          (name === "cameraControls" ||
            name === "cameraPosition" ||
            name === "hoverHeight" ||
            name === "nativePreferences")
        ) {
          document.dispatchEvent(new Event("cypher-native-settings-changed"));
          document.dispatchEvent(new Event("cypher-viewer-refresh"));
        }
        if (
          name === "nativeInventory" &&
          typeof frame.reveal === "string" &&
          frame.reveal
        )
          document.dispatchEvent(
            new CustomEvent("cypher-inventory-native", {
              detail: { token: frame.reveal },
            }),
          );
        if ((name === "ownedLand" || name === "groupTitles") && frame.group)
          document.dispatchEvent(
            new CustomEvent("cypher-group-profile", {
              detail: { id: frame.group },
            }),
          );
        if (name === "ownedLand" && frame.destination)
          document.dispatchEvent(
            new CustomEvent(
              frame.destination.teleport
                ? "cypher-owned-teleport"
                : "cypher-map-position",
              { detail: frame.destination },
            ),
          );
        if (frame.launch === "map") {
          open("map");
          if (frame.tracked) {
            const form = document.getElementById("mapSearch");
            form.elements.namedItem("region").value = frame.tracked;
            form.requestSubmit();
          }
        }
        retries = 0;
      } catch (error) {
        if (disposed) return;
        // A lost response may have applied a button press. Re-seed the
        // atlas with an empty frame and never replay the input.
        if (
          !batch.length &&
          retries++ < 1 &&
          (error.message === "panel expired" ||
            error.message === "Failed to fetch")
        ) {
          generation = 0;
          id = crypto.randomUUID();
          ready = false;
          events = [];
          keys.clear();
          pressed.clear();
        } else problem(error.message);
      } finally {
        busy = false;
        schedule(
          events.length
            ? 0
            : pressed.size || performance.now() - last < 500
              ? 45
              : document.activeElement === canvas
                ? 300
                : 750,
        );
      }
    }
    function flags(e) {
      return (
        (e.shiftKey ? 1 : 0) |
        (e.ctrlKey ? 2 : 0) |
        (e.altKey ? 4 : 0) |
        (e.metaKey ? 8 : 0)
      );
    }
    function point(e) {
      const r = canvas.getBoundingClientRect();
      return {
        x: ((e.clientX - r.left) * canvas.width) / Math.max(1, r.width),
        y: ((e.clientY - r.top) * canvas.height) / Math.max(1, r.height),
        m: flags(e),
      };
    }
    canvas.oncontextmenu = (e) => e.preventDefault();
    canvas.onpointermove = (e) => {
      const down = pressed.get(e.pointerId);
      if (down && !(e.buttons & [1, 4, 2][down.button])) {
        canvas.onpointercancel(e);
        return;
      }
      if (e.isPrimary) queue({ t: "move", ...point(e) });
    };
    canvas.onpointerdown = (e) => {
      if (!ready || !e.isPrimary || e.button > 2) return;
      e.preventDefault();
      canvas.focus({ preventScroll: true });
      canvas.setPointerCapture(e.pointerId);
      const pos = point(e);
      const event = { t: "button", ...pos, button: e.button, down: true };
      pressed.set(e.pointerId, event);
      queue({ t: "move", ...pos });
      queue(event);
    };
    canvas.onpointerup = (e) => {
      const event = pressed.get(e.pointerId);
      if (!event) return;
      pressed.delete(e.pointerId);
      queue({ ...event, ...point(e), down: false });
    };
    canvas.onlostpointercapture = canvas.onpointercancel = (e) => {
      const event = pressed.get(e.pointerId);
      if (event) queue({ ...event, x: -1, y: -1, down: false });
      pressed.delete(e.pointerId);
    };
    canvas.onpointerleave = (e) => {
      if (!pressed.has(e.pointerId)) queue({ t: "leave" });
    };
    canvas.addEventListener(
      "wheel",
      (e) => {
        if (e.ctrlKey) return;
        e.preventDefault();
        const step =
          e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? canvas.height : 1;
        const clamp = (n) => Math.max(-8000, Math.min(8000, n));
        queue({ t: "move", ...point(e) });
        queue({
          t: "wheel",
          x: clamp(-e.deltaX * step),
          y: clamp(-e.deltaY * step),
          m: flags(e),
        });
      },
      { passive: false },
    );
    canvas.onkeydown = (e) => {
      if (e.isComposing || e.altKey || e.ctrlKey || e.metaKey) return;
      if (e.key === "Escape" && canvas.dataset.keyboard !== "true") return;
      e.stopPropagation();
      e.preventDefault();
      const key = {
        t: "key",
        value: e.key === " " ? "Space" : e.key,
        m: flags(e),
        down: true,
        repeat: e.repeat,
      };
      keys.set(e.code, key);
      queue(key);
      if (Array.from(e.key).length === 1)
        queue({ t: "text", value: e.key, m: key.m });
    };
    canvas.onkeyup = (e) => {
      const key = keys.get(e.code);
      if (!key) return;
      keys.delete(e.code);
      queue({ ...key, down: false, m: flags(e) });
      e.stopPropagation();
    };
    canvas.onpaste = (e) => {
      if (canvas.dataset.keyboard !== "true") return;
      e.preventDefault();
      const value = e.clipboardData.getData("text/plain");
      if (new TextEncoder().encode(value).length <= 2048)
        queue({ t: "paste", value });
    };
    function visibilityChanged() {
      if (document.hidden) releasePanel();
    }
    document.addEventListener("visibilitychange", visibilityChanged);
    window.addEventListener("blur", releasePanel);
    canvas.onblur = releasePanel;
    function releasePanel() {
      if (document.activeElement !== canvas && !pressed.size && !keys.size && !mods)
        return;
      for (const key of keys.values()) queue({ ...key, m: 0, down: false });
      for (const event of pressed.values())
        queue({ ...event, x: -1, y: -1, down: false, m: 0 });
      keys.clear();
      pressed.clear();
      mods = 0;
      queue({ t: "leave" });
    }
    canvas.addEventListener("webglcontextlost", () => {
      if (!disposed) problem("Graphics context lost.");
    });
    const observer = new ResizeObserver(() => schedule(30));
    observer.observe(root);
    schedule();
    return entry;
  }
  return {
    update(visible, session) {
      for (const [name, panel] of panels)
        if (panel.session !== session || !visible.has(name)) {
          panel.destroy();
          panels.delete(name);
        }
      if (session)
        for (const name of Object.keys(controls))
          if (visible.has(name) && !panels.has(name))
            panels.set(name, view(name, session));
    },
  };
}
