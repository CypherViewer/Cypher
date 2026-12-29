"use strict";

// Window chrome follows aurora-viewer ui/widgets.rs Floater and ui/layout.rs.
// Keep the desktop title bar reachable when a phone rotates or a display shrinks.
function createFloaters(onChange) {
  const layer = document.getElementById("windowLayer");
  const windows = new Map(),
    stack = [];
  const resized = new ResizeObserver(layout);
  const viewport = document.getElementById("scene");
  const small = matchMedia("(max-width: 700px)");
  const byId = (id) => document.getElementById(id);
  const clamp = (v, min, max) => Math.min(max, Math.max(min, v));
  const key = (name) =>
    "cypher.window.1." + (small.matches ? "phone." : "desktop.") + name;
  let area, drag;
  const icon = (id) => byId("floater-" + id).content.cloneNode(true);
  // Cypher ui/widgets/title_buttons.rs keeps per-window choices when sync is on.
  // Hidden actions remain available on the title bar's context menu.
  const menu = document.createElement("div");
  menu.id = "titleMenu";
  menu.popover = "auto";
  layer.append(menu);
  const buttonKey = "cypher.window.buttons.1";
  let buttons = {};
  try {
    const data = JSON.parse(localStorage.getItem(buttonKey));
    if (data && typeof data === "object" && !Array.isArray(data))
      buttons = data;
  } catch {}
  function shown(w, name) {
    return (
      (!buttons.sync ? buttons[w.name + "." + name] : undefined) ??
      buttons[name] ??
      true
    );
  }
  function applyButtons(w) {
    for (const b of w.header.querySelectorAll("button")) {
      const action = b.dataset.float;
      const key = action === "collapse" && w.collapsed ? "expand" : action;
      b.hidden = action !== "close" && !shown(w, key);
    }
  }
  function saveButtons() {
    try {
      localStorage.setItem(buttonKey, JSON.stringify(buttons));
    } catch {}
    for (const item of windows.values()) applyButtons(item);
    document.dispatchEvent(new Event("cypher-title-buttons"));
  }
  function titleButtons(update) {
    const prefs = {
      sync: false,
      collapse: true,
      expand: true,
      maximize: true,
      reset: true,
    };
    if (update?.resetAll) buttons = {};
    for (const key of Object.keys(prefs)) {
      if (typeof update?.[key] === "boolean") buttons[key] = update[key];
      if (typeof buttons[key] === "boolean") prefs[key] = buttons[key];
    }
    if (update) saveButtons();
    return prefs;
  }
  let positionTitleMenu;
  function titleMenu(e, w) {
    e.preventDefault();
    raise(w, true);
    if (menu.matches(":popover-open")) menu.hidePopover();
    menu.replaceChildren();
    const choices = document.createElement("details");
    const summary = document.createElement("summary");
    summary.append(icon("settings-filled"), "Title bar buttons");
    choices.append(summary);
    const names = {
      collapse: "Collapse",
      expand: "Expand",
      maximize: "Maximize",
      reset: "Reset position and size",
      sync: "Sync to every window",
    };
    for (const [key, text] of Object.entries(names)) {
      const row = document.createElement("label");
      const input = document.createElement("input");
      input.type = "checkbox";
      input.name = key;
      input.checked = key === "sync" ? !!buttons.sync : shown(w, key);
      input.onchange = () => {
        if (key === "sync" && input.checked) {
          for (const name of Object.keys(names))
            if (name !== "sync") buttons[name] = shown(w, name);
        }
        buttons[key === "sync" || buttons.sync ? key : w.name + "." + key] =
          input.checked;
        saveButtons();
        for (const other of choices.querySelectorAll("input"))
          if (other.name !== "sync") other.checked = shown(w, other.name);
      };
      row.append(input, text);
      choices.append(row);
    }
    for (const kind of ["collapse", "maximize", "reset", "close"]) {
      if (w.collapsed && kind === "maximize") continue;
      if (kind === "close") menu.append(choices);
      const original = w.header.querySelector('[data-float="' + kind + '"]');
      const b = document.createElement("button");
      b.type = "button";
      b.dataset.action = kind;
      b.append(original.firstElementChild.cloneNode(true), original.title);
      b.onclick = () => {
        menu.hidePopover();
        action(w, kind);
      };
      menu.append(b);
    }
    const position = () => {
      const { left, bottom } = w.header.getBoundingClientRect();
      menu.style.left =
        clamp(e.clientX || left, 0, innerWidth - menu.offsetWidth) + "px";
      menu.style.top =
        clamp(e.clientY || bottom, 0, innerHeight - menu.offsetHeight) + "px";
    };
    positionTitleMenu = position;
    choices.ontoggle = position;
    menu.onkeydown = (event) => {
      if (event.altKey || event.ctrlKey || event.metaKey) return;
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        menu.hidePopover();
        w.header.focus({ preventScroll: true });
        return;
      }
      const items = [
        ...menu.querySelectorAll("button,summary,details[open] input"),
      ];
      const at = items.indexOf(event.target);
      const go = {
        ArrowUp: at - 1,
        ArrowDown: at + 1,
        Home: 0,
        End: items.length - 1,
      }[event.key];
      if (!Number.isInteger(go)) return;
      event.preventDefault();
      event.stopPropagation();
      items[(go + items.length) % items.length].focus();
    };
    menu.showPopover();
    position();
    menu.querySelector("button").focus({ preventScroll: true });
  }
  function load(name) {
    try {
      const rect = JSON.parse(localStorage.getItem(key(name)));
      if (
        Array.isArray(rect) &&
        rect.length === 4 &&
        rect.every(Number.isFinite)
      )
        return rect;
    } catch {
      /* Device storage may be disabled. */
    }
  }
  function save(w, rect) {
    w.rect = rect;
    try {
      if (rect) localStorage.setItem(key(w.name), JSON.stringify(rect));
      else localStorage.removeItem(key(w.name));
    } catch {
      /* Never lose the current window if the quota is full. */
    }
  }
  function bounds() {
    const full =
      document.fullscreenElement === viewport ||
      viewport.classList.contains("expanded");
    const parent = full ? viewport : document.body;
    if (layer.parentNode !== parent) parent.append(layer);
    const anchor = byId("workspace");
    const active =
      anchor.clientHeight > 0 &&
      document.body.classList.contains("worldActive");
    const box = active ? anchor.getBoundingClientRect() : null;
    const inset = small.matches ? 4 : 8;
    const top = full || !box ? inset : Math.max(inset, box.top);
    // Keep the stream affordances reachable even under a maximized floater.
    const controls = byId("streamBar");
    const bottom = controls.offsetHeight
      ? Math.min(innerHeight, controls.getBoundingClientRect().top)
      : Math.min(innerHeight, box?.bottom ?? innerHeight);
    const size = {
      x: inset,
      y: top,
      width: Math.max(1, innerWidth - inset * 2),
      height: Math.max(1, bottom - top - inset),
    };
    Object.assign(layer.style, {
      top: top + "px",
      left: inset + "px",
      width: size.width + "px",
      height: size.height + "px",
    });
    area = size;
  }
  function limit(w) {
    return [Math.min(w.minW, area.width), Math.min(w.minH, area.height)];
  }
  function fit(w) {
    const [minW, minH] = limit(w);
    const [ox, oy, ow, oh] = w.rect || [];
    const width = clamp(
      Math.max(ow ?? w.width, w.fitWidth ?? 0),
      minW,
      area.width,
    );
    const height = clamp(oh ?? w.height, minH, area.height);
    const dx = area.width - width,
      dy = area.height - height;
    const offset = small.matches ? 0 : 12;
    const x =
      ox ??
      (w.align === "left"
        ? offset
        : w.align === "right"
          ? dx - offset
          : dx / 2);
    const y =
      oy ??
      (w.bottom ? dy - offset : w.top === undefined ? dy / 2 : w.top - area.y);
    return [clamp(x, 0, dx), clamp(y, 0, dy), width, height];
  }
  function setBox(w, rect) {
    const [x, y, width, height] = rect;
    w.box = rect;
    Object.assign(w.frame.style, {
      left: x + "px",
      top: y + "px",
      width: width + "px",
      height: height + "px",
    });
  }
  function place(w) {
    let rect = w.maximized ? [0, 0, area.width, area.height] : fit(w);
    if (w.collapsed) {
      const width = Math.min(200, rect[2]),
        height = Math.min(area.height, 38);
      const pos = w.mini ?? rect;
      let x = clamp(pos[0], 0, area.width - width),
        y = clamp(pos[1], 0, area.height - height);
      if (!w.mini) {
        // Avoid hiding another collapsed title when several windows are put away together.
        const occupied = stack.filter((o) => o !== w && o.collapsed && o.mini);
        for (let i = 0; i < occupied.length; i++) {
          if (
            !occupied.some(
              (o) =>
                Math.abs(o.box[0] - x) < width &&
                Math.abs(o.box[1] - y) < height,
            )
          )
            break;
          y += height + 4;
          if (y > area.height - height) y = 0;
        }
      }
      w.mini = [x, y];
      rect = [x, y, width, height];
    }
    setBox(w, rect);
  }
  function layout() {
    bounds();
    for (const w of stack) place(w);
    if (menu.matches(":popover-open")) positionTitleMenu?.();
  }
  function reorder() {
    stack.forEach((w, i) => {
      w.frame.style.zIndex = i + 1;
      w.frame.classList.toggle("front", i === stack.length - 1);
    });
  }
  function raise(w, focus = false) {
    if (!w || w.frame.hidden) return;
    if (stack.at(-1) !== w) {
      stack.splice(stack.indexOf(w), 1);
      stack.push(w);
      reorder();
    }
    if (focus) w.frame.focus({ preventScroll: true });
  }
  function label(button, title) {
    button.title = title;
    button.setAttribute("aria-label", title);
  }
  function decorate(w) {
    w.frame.classList.toggle("collapsed", w.collapsed);
    w.frame.classList.toggle("maximized", w.maximized);
    w.body.hidden = w.collapsed;
    applyButtons(w);
    w.collapse.replaceChildren(icon(w.collapsed ? "square" : "minus"));
    label(w.collapse, w.collapsed ? "Expand" : "Collapse");
    w.collapse.setAttribute("aria-expanded", String(!w.collapsed));
    label(w.max, w.maximized ? "Restore size" : "Maximize");
    w.max.replaceChildren(
      icon(w.maximized ? "arrows-minimize" : "arrows-maximize"),
    );
    place(w);
  }
  function reset(w) {
    detach(w);
    save(w, null);
    w.maximized = w.collapsed = false;
    w.mini = null;
    decorate(w);
  }
  function action(w, kind, notify = true) {
    if (kind === "close") {
      if (w.frame.hidden) return;
      if (w.name === "prefs" && notify) {
        onChange("prefsClose");
        return;
      }
      const restoreFocus =
        w.frame.contains(document.activeElement) ||
        (stack.at(-1) === w && document.activeElement === document.body);
      detach(w);
      stack.splice(stack.indexOf(w), 1);
      w.frame.hidden = true;
      w.collapsed = false;
      w.mini = null;
      reorder();
      if (restoreFocus) {
        const next = stack.at(-1)?.frame;
        const opener = w.opener;
        const focus =
          opener?.isConnected &&
          !opener.disabled &&
          !opener.closest("[hidden]") &&
          (!next || next.contains(opener))
            ? opener
            : next;
        focus?.focus({ preventScroll: true });
      }
      w.opener = null;
    } else {
      detach(w);
      if (kind === "reset") reset(w);
      if (kind === "collapse") w.collapsed = !w.collapsed;
      if (kind === "maximize") w.maximized = !w.maximized;
      if (!w.collapsed) w.mini = null;
      decorate(w);
      if (
        notify &&
        w.collapsed &&
        (w.body.contains(document.activeElement) ||
          w.collapse.hidden ||
          document.activeElement === document.body)
      ) {
        w.header.focus({ preventScroll: true });
      }
    }
    if (notify) onChange();
  }
  function add(name, title, source, settings) {
    const [width, height, minW, minH, align, top, bottom, glyph] = settings;
    const frame = document.createElement("section");
    const header = document.createElement("header"),
      body = document.createElement("div");
    const heading = document.createElement("h2");
    frame.className = "floater";
    frame.id = "window-" + name;
    frame.setAttribute("role", "dialog");
    frame.setAttribute("aria-labelledby", "windowTitle-" + name);
    frame.dataset.window = name;
    frame.hidden = true;
    frame.tabIndex = -1;
    header.className = "floaterTitle";
    header.tabIndex = 0;
    header.setAttribute("aria-labelledby", "windowTitle-" + name);
    header.setAttribute("aria-keyshortcuts", "Shift+F10 Enter");
    heading.id = "windowTitle-" + name;
    heading.textContent = title;
    header.append(icon(glyph), heading);
    body.className = "floaterBody";
    body.id = "windowBody-" + name;
    for (const id of source) {
      const element = byId(id);
      body.append(element);
      if (id !== "prefs") element.hidden = false;
    }
    frame.append(header, body);
    layer.append(frame);
    const w = {
      name,
      frame,
      header,
      body,
      width,
      height,
      minW,
      minH,
      align,
      top,
      bottom,
      rect: load(name),
      collapsed: false,
      maximized: false,
    };
    windows.set(name, w);
    function control(kind, description, glyph) {
      const b = document.createElement("button");
      b.type = "button";
      b.dataset.float = kind;
      label(b, description);
      b.append(icon(glyph));
      b.onclick = () => action(w, kind);
      header.append(b);
      return b;
    }
    control("reset", "Reset position and size", "restore");
    w.max = control("maximize", "Maximize", "arrows-maximize");
    w.collapse = control("collapse", "Collapse", "minus");
    w.collapse.setAttribute("aria-controls", body.id);
    control("close", "Close", "x");
    frame.addEventListener("focusin", () => raise(w));
    header.oncontextmenu = (e) => titleMenu(e, w);
    header.ondblclick = (e) => {
      if (!e.target.closest("button")) action(w, "collapse");
    };
    header.onclick = (e) => {
      // A hidden Expand button must never strand a touch user.
      if (
        w.collapsed &&
        w.collapse.hidden &&
        e.pointerType === "touch" &&
        !w.moved &&
        !e.target.closest("button")
      )
        action(w, "collapse");
    };
    frame.addEventListener(
      "pointerdown",
      (e) => {
        raise(w);
        if (!e.target.closest("[data-drive]"))
          document.dispatchEvent(new Event("cypher-floater-focus"));
      },
      true,
    );
    header.onpointerdown = (e) => {
      if (!e.target.closest("button")) begin(e, w, "move");
    };
    for (const edge of ["n", "s", "e", "w", "nw", "ne", "sw", "se"]) {
      const grip = document.createElement("div");
      grip.dataset.resize = edge;
      grip.onpointerdown = (e) => begin(e, w, edge);
      frame.append(grip);
    }
    frame.onkeydown = (e) => {
      if (e.defaultPrevented || e.isComposing) return;
      const onTitle = e.target === frame || e.target === header;
      if (
        (onTitle || header.contains(e.target)) &&
        (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey))
      ) {
        titleMenu(e, w);
        e.stopPropagation();
        return;
      }
      if (e.target === header && (e.key === "Enter" || e.key === " ")) {
        e.preventDefault();
        if (!e.repeat) action(w, "collapse");
        return;
      }
      if (
        e.key === "Escape" &&
        !e.defaultPrevented &&
        !e.target.closest(
          "input:not([type=range],[type=checkbox],[type=radio]),textarea,select,[contenteditable=true]",
        ) &&
        !document.querySelector(
          "dialog[open],:popover-open,#cypherMenu[open],#sessionMenu[open]",
        )
      ) {
        action(w, "close");
        e.preventDefault();
      } else if (
        onTitle &&
        e.altKey &&
        e.key.startsWith("Arrow") &&
        !w.maximized &&
        !w.collapsed
      ) {
        const [x, y, width, height] = fit(w);
        const dx = { ArrowLeft: -10, ArrowRight: 10 }[e.key] || 0,
          dy = { ArrowUp: -10, ArrowDown: 10 }[e.key] || 0;
        w.rect = e.shiftKey
          ? [x, y, width + dx, height + dy]
          : [x + dx, y + dy, width, height];
        place(w);
        save(w, w.box);
        e.preventDefault();
      }
    };
  }
  function open(name, toggle = false) {
    const w = windows.get(name);
    if (!w) return;
    if (toggle && stack.at(-1) === w && !w.collapsed) {
      action(w, "close");
      return;
    }
    bounds();
    if (w.frame.hidden) {
      const opener = document.activeElement;
      w.opener =
        opener && opener !== document.body && !opener.matches("canvas")
          ? opener
          : null;
      w.frame.hidden = false;
      stack.push(w);
    }
    w.collapsed = false;
    w.mini = null;
    decorate(w);
    reorder();
    raise(w, true);
    onChange();
  }
  // Match Cypher ui/snap.rs and ui/layout/gesture.rs. Window positions
  // persist, links are transient and require an intentional snap to form.
  const links = new Set();
  const landing = document.createElement("div");
  landing.className = "snapLanding";
  landing.hidden = true;
  landing.setAttribute("aria-hidden", "true");
  landing.append(document.createElement("i"), document.createElement("i"));
  layer.append(landing);
  const snapping = () => byId("prefsSnapWindows")?.checked !== false;
  const end = (r, i) => r[i] + r[i + 2];
  const overlap = (a, b, i) =>
    Math.min(end(a, i), end(b, i)) - Math.max(a[i], b[i]);
  const touching = (a, b) =>
    [0, 1].some(
      (i) =>
        overlap(a, b, 1 - i) > 1 &&
        (Math.abs(a[i] - end(b, i)) <= 1 || Math.abs(end(a, i) - b[i]) <= 1),
    );
  const expanded = (w) => !w.frame.hidden && !w.maximized && !w.collapsed;
  function detach(w) {
    for (const pair of links) if (pair.includes(w)) links.delete(pair);
  }
  function group(w, moveTogether) {
    const members = new Map([[w, w.box]]);
    if (!snapping()) links.clear();
    for (const pair of links) {
      const [a, b] = pair;
      if (!expanded(a) || !expanded(b) || !touching(a.box, b.box))
        links.delete(pair);
    }
    // Map iteration visits newly added neighbors, including chained links.
    if (moveTogether)
      for (const item of members.keys())
        for (const [a, b] of links) {
          if (a === item) members.set(b, b.box);
          if (b === item) members.set(a, a.box);
        }
    return members;
  }
  function bars() {
    const docks = [];
    for (const el of document.querySelectorAll(
      ".edgeDock:not(.emptyDock),#tabs,#quickChat",
    )) {
      const r = el.getBoundingClientRect();
      if (r.width && r.height)
        docks.push({ box: [r.x - area.x, r.y - area.y, r.width, r.height] });
    }
    return docks;
  }
  function snapAlong(rect, i, others) {
    const { edge, w } = drag,
      near = edge === "move" || edge.includes("wn"[i]),
      far = edge === "move" || edge.includes("es"[i]);
    if (!near && !far) return;
    const min = limit(w)[i],
      max = i ? area.height : area.width,
      prev = drag.snap[i];
    let best, kept;
    // Adjacent beats work-area and aligned at equal distance. Retain
    // an existing guide for four extra pixels to avoid flicker.
    function offer(other, rank, high, line) {
      if (high ? !far : !near) return;
      const delta = line - (high ? end(rect, i) : rect[i]),
        d = Math.abs(delta);
      if (d > 14) return;
      const start = rect[i] + (edge === "move" || !high ? delta : 0),
        finish = end(rect, i) + (edge === "move" || high ? delta : 0);
      if (start < 0 || finish > max || finish - start < min) return;
      const candidate = { other, rank, high, line, delta, d };
      if (
        prev &&
        prev.other === other &&
        prev.rank === rank &&
        prev.high === high
      )
        kept = candidate;
      if (
        d <= 10 &&
        (!best || d < best.d || (d === best.d && rank < best.rank))
      )
        best = candidate;
    }
    for (const o of others) {
      const b = o.box,
        j = 1 - i;
      if (overlap(rect, b, j) > -10) {
        offer(o, 0, false, end(b, i));
        offer(o, 0, true, b[i]);
      }
      if (
        Math.abs(rect[j] - end(b, j)) <= 10 ||
        Math.abs(end(rect, j) - b[j]) <= 10
      ) {
        offer(o, 2, false, b[i]);
        offer(o, 2, true, end(b, i));
      }
    }
    offer(null, 1, false, 0);
    offer(null, 1, true, max);
    return kept && (!best || best.d + 4 >= kept.d) ? kept : best;
  }
  function guide(rect, enabled) {
    const { w, edge } = drag;
    const others = enabled
      ? [...stack.filter((o) => o !== w && expanded(o)), ...drag.bars]
      : [];
    const targets = (drag.snap = enabled
      ? [0, 1].map((i) => snapAlong(rect, i, others))
      : []);
    landing.hidden = !targets.some(Boolean);
    if (landing.hidden) return rect;
    const result = rect.slice();
    targets.forEach((s, i) => {
      if (!s) return;
      if (edge === "move" || !s.high) result[i] += s.delta;
      if (edge !== "move") result[i + 2] += s.high ? s.delta : -s.delta;
    });
    const px = (n) => n + "px";
    landing.classList.toggle("resizing", edge !== "move");
    Object.assign(landing.style, {
      left: px(result[0]),
      top: px(result[1]),
      width: px(result[2]),
      height: px(result[3]),
      zIndex: stack.length + 1,
    });
    targets.forEach((s, i) => {
      const line = landing.children[i];
      line.hidden = !s;
      if (!s) return;
      const b = s.other?.box || [0, 0, area.width, area.height],
        j = 1 - i;
      const a = Math.min(result[j], b[j]),
        span = Math.max(end(result, j), end(b, j)) - a;
      Object.assign(line.style, {
        left: px((i ? a : s.line) - result[0]),
        top: px((i ? s.line : a) - result[1]),
        width: px(i ? span : 2),
        height: px(i ? 2 : span),
      });
    });
    return result;
  }
  function begin(e, w, edge) {
    if (e.button !== 0 || drag || (w.maximized && !w.collapsed)) return;
    e.preventDefault();
    raise(w, true);
    const target = e.currentTarget;
    w.moved = false;
    drag = {
      w,
      edge,
      id: e.pointerId,
      members: group(w, edge === "move"),
      bars: bars(),
      snap: [],
      rect: w.box,
      x: e.clientX,
      y: e.clientY,
    };
    target.setPointerCapture(e.pointerId);
    target.onpointermove = move;
    target.onlostpointercapture =
      target.onpointercancel =
      target.onpointerup =
        finish;
  }
  function move(e) {
    if (!drag || e.pointerId !== drag.id) return;
    const {
      w,
      edge,
      rect: [x, y, width, height],
    } = drag;
    const dx = e.clientX - drag.x,
      dy = e.clientY - drag.y;
    if (edge === "move") {
      if (Math.hypot(dx, dy) > 5) w.moved = true;
      const { members } = drag;
      const alt = !w.collapsed && e.altKey && snapping();
      if (alt && !drag.detached) {
        detach(w);
        for (const [other, initial] of members) {
          if (other === w) continue;
          if (other.box !== initial) save(other, other.box);
          members.delete(other);
        }
        drag.detached = true;
      }
      let tx = dx,
        ty = dy;
      for (const [a, b, c, d] of members.values()) {
        tx = clamp(tx, -a, area.width - c - a);
        ty = clamp(ty, -b, area.height - d - b);
      }
      for (const [item, [a, b, c, d]] of members)
        setBox(item, [a + tx, b + ty, c, d]);
      drag.landing = guide(w.box, alt);
      return;
    }
    const [minW, minH] = limit(w);
    const left = edge.includes("w") ? clamp(x + dx, 0, x + width - minW) : x;
    const top = edge.includes("n") ? clamp(y + dy, 0, y + height - minH) : y;
    const right = edge.includes("e")
      ? clamp(x + width + dx, x + minW, area.width)
      : x + width;
    const bottom = edge.includes("s")
      ? clamp(y + height + dy, y + minH, area.height)
      : y + height;
    drag.raw = [left, top, right - left, bottom - top];
    setBox(w, guide(drag.raw, !e.altKey && snapping()));
  }
  function finish(e) {
    if (!drag || drag.id !== e.pointerId) return;
    const { w, edge, members, snap } = drag;
    const attach =
      e.type === "pointerup" &&
      expanded(w) &&
      snapping() &&
      (edge === "move" ? e.altKey : !e.altKey);
    if (edge === "move" && attach && drag.landing) setBox(w, drag.landing);
    if (edge !== "move" && !attach && drag.raw) setBox(w, drag.raw);
    if (attach)
      for (const target of snap) {
        const other = target?.other;
        if (
          target?.rank === 0 &&
          other?.frame &&
          expanded(other) &&
          touching(w.box, other.box) &&
          !Array.from(links).some(
            (pair) => pair.includes(w) && pair.includes(other),
          )
        )
          links.add([w, other]);
      }
    landing.hidden = true;
    drag = null;
    if (w.collapsed) w.mini = w.box.slice(0, 2);
    else
      for (const [item, initial] of members)
        if (item.box !== initial) save(item, item.box);
    e.currentTarget.onpointermove = null;
  }
  function close(name, notify = true) {
    action(windows.get(name), "close", notify);
  }
  // The People detail sheet borrows space only while open.
  function fitWidth(name, width) {
    const w = windows.get(name);
    w.fitWidth = width;
    if (!w.frame.hidden) place(w);
  }
  function clear(keep = []) {
    if (menu.matches(":popover-open")) menu.hidePopover();
    for (const w of [...stack])
      if (!keep.includes(w.name)) close(w.name, false);
  }
  function minimize() {
    for (const w of stack) if (!w.collapsed) action(w, "collapse", false);
    onChange();
  }
  function visible() {
    return new Set(stack.filter((w) => !w.collapsed).map((w) => w.name));
  }
  document.addEventListener("cypher-reset-windows", () => {
    for (const w of windows.values()) {
      for (const mode of ["phone", "desktop"])
        try {
          localStorage.removeItem("cypher.window.1." + mode + "." + w.name);
        } catch {}
      reset(w);
    }
    onChange();
  });
  small.addEventListener("change", () => {
    links.clear();
    for (const w of windows.values()) {
      w.rect = load(w.name);
      w.mini = null;
    }
    layout();
  });
  window.addEventListener("resize", layout);
  document.addEventListener("fullscreenchange", layout);
  new MutationObserver(layout).observe(viewport, {
    attributes: true,
    attributeFilter: ["class", "hidden"],
  });
  for (const name of ["workspace", "streamBar", "identity", "bottomBar"])
    resized.observe(byId(name));
  bounds();
  return {
    add,
    open,
    close,
    clear,
    minimize,
    visible,
    layout,
    titleButtons,
    fitWidth,
  };
}
