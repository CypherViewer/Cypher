"use strict";
// World cursor glyphs and hotspots from aurora-viewer/src/cursors.rs.
// Paths from aurora-viewer/assets/icons/tabler (filled/pointer and outline, including chevron-up).
// Tabler Icons, Copyright © 2020-2026 Paweł Kuna, MIT. See NOTICE.md.
function cypherPointerPreferences(localOption) {
  const paths = {
    pointer:
      "M3.039 4.277l3.904 13.563c.185 .837 .92 1.516 1.831 1.642l.17 .016a2.2 2.2 0 0 0 1.982 -1.006l.045 -.078l1.4 -2.072l4.05 4.05a2.067 2.067 0 0 0 2.924 0l1.047 -1.047c.388 -.388 .606 -.913 .606 -1.461l-.008 -.182a2.067 2.067 0 0 0 -.598 -1.28l-4.047 -4.048l2.103 -1.412c.726 -.385 1.18 -1.278 1.053 -2.189a2.2 2.2 0 0 0 -1.701 -1.845l-13.524 -3.89a1 1 0 0 0 -1.236 1.24z",
    crosshair:
      "M4 8v-2a2 2 0 0 1 2 -2h2 M4 16v2a2 2 0 0 0 2 2h2 M16 4h2a2 2 0 0 1 2 2v2 M16 20h2a2 2 0 0 0 2 -2v-2 M9 12l6 0 M12 9l0 6",
    "circle-dot":
      "M12 12m-1 0a1 1 0 1 0 2 0a1 1 0 1 0 -2 0 M12 12m-9 0a9 9 0 1 0 18 0a9 9 0 1 0 -18 0",
    "hand-finger":
      "M8 13v-8.5a1.5 1.5 0 0 1 3 0v7.5 M11 11.5v-2a1.5 1.5 0 1 1 3 0v2.5 M14 10.5a1.5 1.5 0 0 1 3 0v1.5 M17 11.5a1.5 1.5 0 0 1 3 0v4.5a6 6 0 0 1 -6 6h-2h.208a6 6 0 0 1 -5.012 -2.7a69.74 69.74 0 0 1 -.196 -.3c-.312 -.479 -1.407 -2.388 -3.286 -5.728a1.5 1.5 0 0 1 .536 -2.022a1.867 1.867 0 0 1 2.28 .28l1.47 1.47",
    "hand-click":
      "M8 13v-8.5a1.5 1.5 0 0 1 3 0v7.5 M11 11.5v-2a1.5 1.5 0 0 1 3 0v2.5 M14 10.5a1.5 1.5 0 0 1 3 0v1.5 M17 11.5a1.5 1.5 0 0 1 3 0v4.5a6 6 0 0 1 -6 6h-2h.208a6 6 0 0 1 -5.012 -2.7l-.196 -.3c-.312 -.479 -1.407 -2.388 -3.286 -5.728a1.5 1.5 0 0 1 .536 -2.022a1.867 1.867 0 0 1 2.28 .28l1.47 1.47 M5 3l-1 -1 M4 7h-1 M14 3l1 -1 M15 6h1",
    "hand-move":
      "M8 13v-8.5a1.5 1.5 0 0 1 3 0v7.5 M11 11.5v-2a1.5 1.5 0 0 1 3 0v2.5 M14 10.5a1.5 1.5 0 0 1 3 0v1.5 M17 11.5a1.5 1.5 0 0 1 3 0v4.5a6 6 0 0 1 -6 6h-2h.208a6 6 0 0 1 -5.012 -2.7l-.196 -.3c-.312 -.479 -1.407 -2.388 -3.286 -5.728a1.5 1.5 0 0 1 .536 -2.022a1.867 1.867 0 0 1 2.28 .28l1.47 1.47 M2.541 5.594a13.487 13.487 0 0 1 2.46 -1.427 M14 3.458c1.32 .354 2.558 .902 3.685 1.612",
    armchair:
      "M5 11a2 2 0 0 1 2 2v2h10v-2a2 2 0 1 1 4 0v4a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-4a2 2 0 0 1 2 -2 M5 11v-5a3 3 0 0 1 3 -3h8a3 3 0 0 1 3 3v5 M6 19v2 M18 19v2",
    "shopping-cart":
      "M4 19a2 2 0 1 0 4 0a2 2 0 1 0 -4 0 M15 19a2 2 0 1 0 4 0a2 2 0 1 0 -4 0 M17 17h-11v-14h-2 M6 5l14 1l-1 7h-13",
    coin: "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0 M14.8 9a2 2 0 0 0 -1.8 -1h-2a2 2 0 1 0 0 4h2a2 2 0 1 1 0 4h-2a2 2 0 0 1 -1.8 -1 M12 7v10",
    package:
      "M12 3l8 4.5l0 9l-8 4.5l-8 -4.5l0 -9l8 -4.5 M12 12l8 -4.5 M12 12l0 9 M12 12l-8 -4.5 M16 5.25l-8 4.5",
    "player-play": "M7 4v16l13 -8l-13 -8",
    "player-pause":
      "M6 6a1 1 0 0 1 1 -1h2a1 1 0 0 1 1 1v12a1 1 0 0 1 -1 1h-2a1 1 0 0 1 -1 -1l0 -12 M14 6a1 1 0 0 1 1 -1h2a1 1 0 0 1 1 1v12a1 1 0 0 1 -1 1h-2a1 1 0 0 1 -1 -1l0 -12",
    "device-tv":
      "M3 9a2 2 0 0 1 2 -2h14a2 2 0 0 1 2 2v9a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2l0 -9 M16 3l-4 4l-4 -4",
    "zoom-in":
      "M3 10a7 7 0 1 0 14 0a7 7 0 1 0 -14 0 M7 10l6 0 M10 7l0 6 M21 21l-6 -6",
    "hand-grab":
      "M8 11v-3.5a1.5 1.5 0 0 1 3 0v2.5 M11 9.5v-3a1.5 1.5 0 0 1 3 0v3.5 M14 7.5a1.5 1.5 0 0 1 3 0v2.5 M17 9.5a1.5 1.5 0 0 1 3 0v4.5a6 6 0 0 1 -6 6h-2h.208a6 6 0 0 1 -5.012 -2.7l-.196 -.3c-.312 -.479 -1.407 -2.388 -3.286 -5.728a1.5 1.5 0 0 1 .536 -2.022a1.867 1.867 0 0 1 2.28 .28l1.47 1.47",
  };
  const anchor = document.getElementById("motion").closest("section");
  function group(label) {
    const section = node("section", "");
    section.hidden = true;
    section.dataset.settings = "accessibility";
    section.dataset.subpage = "";
    section.append(node("h3", label));
    anchor.before(section);
    return section;
  }
  const pointer = group("Pointer");
  const normalSize = localOption(
    pointer,
    "prefsCursorSize",
    "Cursor size",
    [16, 64, 1, " px"],
    32,
    "Size of Cypher’s cursor in physical pixels. The system cursor follows your operating system.",
  );
  const normal = localOption(
    pointer,
    "prefsCursor",
    "Cursor style",
    new Map([
      ["Original", "Theme arrow"],
      ["Arrow", "Arrow"],
      ["Crosshair", "Crosshair"],
      ["Ring", "Ring"],
      ["System", "Original system cursor"],
    ]),
    "System",
    "Shape used when no special action cursor is active.",
  );
  const touch = group("Touch cursor");
  const touchSize = localOption(
    touch,
    "prefsTouchSize",
    "Touch cursor size",
    [16, 64, 1, " px"],
    32,
  );
  const hand = localOption(
    touch,
    "prefsTouchCursor",
    "Touch cursor look",
    new Map([
      ["Finger", "Pointing hand"],
      ["Click", "Click hand"],
      ["Move", "Moving hand"],
      ["NormalPointer", "Normal cursor"],
    ]),
    "Finger",
    "Hand shown when an object can be touched.",
  );
  const root = document.documentElement;
  const scrolling = document
    .getElementById("prefsScroll")
    .closest("[data-settings]");
  const arrows =
    CSS.supports("selector(::-webkit-scrollbar-button)") &&
    localOption(
      scrolling,
      "prefsScrollArrows",
      "Arrow buttons at the ends",
      null,
      false,
      "Click a button to scroll a line. Hold to continue scrolling.",
    );
  const auto = localOption(
    scrolling,
    "prefsAutoScroll",
    "Middle-click auto-scroll",
    null,
    false,
    "Press the middle mouse button in a list and move to scroll. Click once to keep scrolling until the next click, Escape or the wheel.",
  );
  const stop = middleScrolling(auto);
  let arrowColor;
  const urls = [];
  function syncScroll(ink) {
    if (!auto.checked) stop();
    root.classList.toggle("arrowScroll", !!arrows?.checked);
    if ((!arrows?.checked && !auto.checked) || arrowColor === ink) return;
    arrowColor = ink;
    for (const previous of urls) URL.revokeObjectURL(previous);
    urls.length = 0;
    ["up", "right", "down", "left"].forEach((name, i) => {
      const svg =
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="' +
        ink +
        '" stroke-width="3" stroke-linejoin="round" stroke-linecap="round" transform="rotate(' +
        90 * i +
        ' 12 12)" d="M6 15l6 -6l6 6"/></svg>';
      const url = URL.createObjectURL(
        new Blob([svg], { type: "image/svg+xml" }),
      );
      urls.push(url);
      root.style.setProperty("--scroll-" + name, 'url("' + url + '")');
    });
  }
  const actions = {
    sit: "armchair",
    buy: "shopping-cart",
    pay: "coin",
    open: "package",
    play: "player-play",
    pause: "player-pause",
    media: "device-tv",
    zoom: "zoom-in",
    grab: "hand-grab",
  };
  const images = new Map();
  function preview(section, label) {
    const area = node("div", "");
    area.className = "cursorExample";
    area.append(node("span", label));
    section.append(area);
    return area;
  }
  const sample = preview(pointer, "Move the pointer here to preview");
  const handSample = preview(touch, "Touch cursor preview");
  // The same two-pass stroke as cursors::draw_icon. SVG-sized Blob URLs
  // keep the browser cursor and hotspot at the requested physical size.
  function set(key, shape, physical, fallback, ink, edge) {
    const size = Math.max(1, Math.round(physical / (devicePixelRatio || 1)));
    const cacheKey = [shape, size, ink, edge].join("|");
    const previous = images.get(key);
    if (previous?.key === cacheKey) return;
    if (previous) URL.revokeObjectURL(previous.url);
    let image = "",
      x = 0,
      y = 0;
    const arrow = (scale) => {
      const d = paths.pointer;
      image +=
        '<g transform="translate(' +
        -0.4 * scale +
        " " +
        -0.4 * scale +
        ") scale(" +
        0.62 * scale +
        ')"><path d="' +
        d +
        '" fill="' +
        edge +
        '" stroke="' +
        edge +
        '" stroke-width="3.2"/><path fill="' +
        ink +
        '" d="' +
        d +
        '"/></g>';
      x = y = Math.max(1, Math.round((1.4 * scale * size) / 32));
    };
    const glyph = (name, factor = 32 / 24, offset = 0) => {
      for (const [color, width] of [
        [edge, 4],
        [ink, 2],
      ])
        image +=
          '<path transform="translate(' +
          offset +
          " " +
          offset +
          ") scale(" +
          factor +
          ')" stroke="' +
          color +
          '" stroke-width="' +
          width +
          '" fill="none" d="' +
          paths[name] +
          '"/>';
    };
    if (shape === "Arrow") arrow(1);
    else if (["Original", "NormalPointer"].includes(shape)) arrow(1.45);
    else if (["Crosshair", "Ring", "grab"].includes(shape)) {
      glyph(
        { Crosshair: "crosshair", Ring: "circle-dot", grab: "hand-grab" }[
          shape
        ],
      );
      x = y = Math.floor(size / 2);
    } else if (Object.hasOwn(actions, shape)) {
      glyph(actions[shape], 0.86, 11);
      arrow(1);
    } else if (shape !== "System") {
      glyph("hand-" + shape.toLowerCase());
      x = Math.floor((size * 12) / 32);
      y = Math.floor((size * 4) / 32);
    }
    const property = "--world-cursor-" + key;
    if (!image) {
      if (root.style.getPropertyValue(property) !== fallback)
        root.style.setProperty(property, fallback);
      images.delete(key);
      return;
    }
    const markup =
      '<svg xmlns="http://www.w3.org/2000/svg" width="' +
      size +
      '" height="' +
      size +
      '" viewBox="0 0 32 32" stroke-linecap="round" stroke-linejoin="round">' +
      image +
      "</svg>";
    const url = URL.createObjectURL(
      new Blob([markup], { type: "image/svg+xml" }),
    );
    root.style.setProperty(
      property,
      'url("' + url + '") ' + x + " " + y + ", " + fallback,
    );
    images.set(key, { key: cacheKey, url });
  }
  function sync() {
    const style = getComputedStyle(root);
    const ink = style.getPropertyValue("--text").trim();
    const edge = style.getPropertyValue("--bar").trim();
    syncScroll(ink);
    normalSize.disabled = normal.value === "System";
    root.classList.toggle("customPointer", !normalSize.disabled);
    set(
      "pointer",
      normal.value,
      normalSize.valueAsNumber,
      "default",
      ink,
      edge,
    );
    set("touch", hand.value, touchSize.valueAsNumber, "pointer", ink, edge);
    for (const key of Object.keys(actions))
      set(key, key, 32, "pointer", ink, edge);
    sample.style.cursor = "var(--world-cursor-pointer)";
    handSample.style.cursor = "var(--world-cursor-touch)";
  }
  window.addEventListener("resize", sync);
  return sync;

  // The innermost list wins, as in ui/scroll_area.rs. Browsers reserve
  // middle clicks on links, input fields and the world's camera controls.
  function middleScrolling(enabled) {
    let run;
    const marker = node("span", "");
    marker.id = "scrollAnchor";
    marker.setAttribute("aria-hidden", "true");
    function stop() {
      if (!run) return;
      cancelAnimationFrame(run.frame);
      run.owner.classList.remove("autoScrollTarget");
      marker.remove();
      run = null;
    }
    function speed(distance) {
      return (
        Math.sign(distance) * 2 * Math.max(Math.abs(distance) - 10, 0) ** 1.4
      );
    }
    function frame(now) {
      const r = run;
      if (!r) return;
      const el = r.el;
      if (
        !enabled.checked ||
        !el.getClientRects().length ||
        (el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight)
      )
        return stop();
      const dt = Math.max(0, Math.min(0.1, (now - r.time) / 1000));
      r.time = now;
      // Keep fractional movement even where the browser rounds scroll offsets.
      for (const axis of r.axes) {
        const delta = speed(axis.offset / r.zoom) * dt + axis.carry;
        const shift = Math.trunc(delta);
        axis.carry = delta - shift;
        if (shift) el[axis.prop] += shift;
      }
      r.frame = requestAnimationFrame(frame);
    }
    window.addEventListener("pointerdown", (e) => {
      if (run) {
        stop();
        if (e.button === 1) e.preventDefault();
        return;
      }
      if (
        !enabled.checked ||
        e.defaultPrevented ||
        e.button !== 1 ||
        e.pointerType !== "mouse" ||
        e.target.closest(
          "button,a,input,textarea,select,canvas,[contenteditable=true],[role=tab],[data-resize]",
        )
      )
        return;
      const owner = e.target.closest(".floater");
      if (!owner) return;
      for (let el = e.target; el && el !== owner; el = el.parentElement) {
        const css = getComputedStyle(el);
        const x =
          el.scrollWidth > el.clientWidth &&
          /^(auto|scroll)$/.test(css.overflowX);
        const y =
          el.scrollHeight > el.clientHeight &&
          /^(auto|scroll)$/.test(css.overflowY);
        if (!x && !y) continue;
        e.preventDefault();
        const time = performance.now(),
          axes = [];
        if (x) axes.push({ prop: "scrollLeft", offset: 0, carry: 0 });
        if (y) axes.push({ prop: "scrollTop", offset: 0, carry: 0 });
        const zoom = el.getBoundingClientRect().width / el.offsetWidth || 1;
        run = {
          el,
          owner,
          x: e.clientX,
          y: e.clientY,
          axes,
          time,
          started: time,
          zoom,
          frame: requestAnimationFrame(frame),
        };
        const glyphs = [];
        if (x) glyphs.push("left", "right");
        if (y) glyphs.push("up", "down");
        marker.replaceChildren(
          ...glyphs.map((direction) => {
            const caret = node("i", "");
            caret.className = direction;
            return caret;
          }),
        );
        Object.assign(marker.style, {
          left: e.clientX + "px",
          top: e.clientY + "px",
          width: 24 * zoom + "px",
          height: 24 * zoom + "px",
        });
        owner.classList.add("autoScrollTarget");
        document.getElementById("windowLayer").append(marker);
        break;
      }
    });
    window.addEventListener(
      "pointermove",
      (e) => {
        if (!run || e.pointerType !== "mouse") return;
        if (run.latched ? !run.owner.contains(e.target) : !(e.buttons & 4))
          return stop();
        for (const axis of run.axes)
          axis.offset =
            axis.prop === "scrollTop" ? e.clientY - run.y : e.clientX - run.x;
      },
      true,
    );
    window.addEventListener(
      "pointerup",
      (e) => {
        if (!run || run.latched || e.button !== 1) return;
        if (
          performance.now() - run.started > 500 ||
          Math.hypot(e.clientX - run.x, e.clientY - run.y) > 10 * run.zoom
        )
          return stop();
        run.latched = true;
      },
      true,
    );
    window.addEventListener(
      "keydown",
      (e) => {
        if (!run || e.key !== "Escape") return;
        e.preventDefault();
        e.stopPropagation();
        stop();
      },
      true,
    );
    window.addEventListener("wheel", stop, { passive: true, capture: true });
    window.addEventListener("pointercancel", stop, true);
    window.addEventListener("blur", stop);
    document.addEventListener("visibilitychange", stop);
    document.documentElement.addEventListener("pointerleave", stop);
    return stop;
  }
}
