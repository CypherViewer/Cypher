"use strict";
// The monitor owns no simulator connection. All coordinates are relative
// to the selected avatar. East, north and up are +X, +Y and +Z.
function createMonitor(container, read, send, usePreview, addWaypoint) {
  const canvas = container.querySelector("canvas");
  const label = container.querySelector("output");
  const native = graphics.mode === "native";
  let key = "",
    timer,
    device,
    drag,
    last,
    heading = 0,
    pitch = 0.52,
    distance = 16;
  const add = (a, b) => a.map((v, i) => v + b[i]);
  const sub = (a, b) => a.map((v, i) => v - b[i]);
  const scale = (a, s) => a.map((v) => v * s);
  const cross = ([a, b, c], [x, y, z]) => [
    b * z - c * y,
    c * x - a * z,
    a * y - b * x,
  ];
  const unit = (a) => scale(a, 1 / (Math.hypot(...a) || 1));
  function rotate(q, v) {
    const u = q.slice(0, 3);
    const t = scale(cross(u, v), 2);
    return add(v, add(scale(t, q[3]), cross(u, t)));
  }
  function camera() {
    const f = [
      Math.sin(heading) * Math.cos(pitch),
      Math.cos(heading) * Math.cos(pitch),
      -Math.sin(pitch),
    ];
    const r = [Math.cos(heading), -Math.sin(heading), 0];
    return { f, r, u: cross(r, f), eye: add(focusOffset, scale(f, -distance)) };
  }
  let snapshot,
    selected,
    start,
    pending,
    held,
    renewal,
    touching = false,
    sequence = Promise.resolve();
  const picked = container.querySelector("#picked"),
    touch = container.querySelector("#touch");
  function select(target, message) {
    selected = target;
    touch.disabled = !target || touching;
    picked.textContent = message || "";
  }
  // Intersect only reported terrain cells. Missing patches must not yield
  // invented ground coordinates on a new region or high in a skybox.
  function groundHit(eye, direction, limit) {
    const { land, origin } = snapshot;
    if (!land?.cm) return;
    const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    const points = land.cm.map((z, i) =>
      z === null
        ? null
        : sub(
            [
              land.x + (i % land.side) * land.step,
              land.y + Math.floor(i / land.side) * land.step,
              z * 0.01,
            ],
            origin,
          ),
    );
    let best = limit;
    function test(a, b, c) {
      if (!a || !b || !c) return;
      const ab = sub(b, a),
        ac = sub(c, a),
        normal = cross(direction, ac);
      const det = dot(ab, normal);
      if (Math.abs(det) < 1e-7) return;
      const relative = sub(eye, a),
        u = dot(relative, normal) / det;
      if (u < 0 || u > 1) return;
      const q = cross(relative, ab),
        v = dot(direction, q) / det;
      if (v < 0 || u + v > 1) return;
      const t = dot(ac, q) / det;
      if (t > 0 && t < best) best = t;
    }
    for (let i = 0; i < points.length - land.side; i++) {
      if (i % land.side === land.side - 1) continue;
      const a = points[i],
        b = points[i + 1],
        c = points[i + land.side],
        d = points[i + land.side + 1];
      test(a, b, c);
      test(b, d, c);
    }
    return best < limit ? best : undefined;
  }
  const byId = (id) => container.querySelector("#" + id);
  const objectMenu = byId("objectMenu");
  let contextPick, pressTimer;
  function closeMenu() {
    contextPick = null;
    if (objectMenu.matches(":popover-open")) objectMenu.hidePopover();
  }
  // ui/context/pie.rs gives Touch the north slice, Sit north-west and
  // More south on objects. Ground has Zoom north and More west. Inspect,
  // focus and location actions use the directions left free on the web.
  const entries = () =>
    Array.from(objectMenu.querySelectorAll("button:not([hidden]):enabled"));
  function validSelection(pick) {
    return (
      pick &&
      key &&
      key === pick.scope &&
      generation === pick.generation &&
      pick.region === current?.status?.region
    );
  }
  function showActions(more = false, inspecting = false) {
    if (!validSelection(contextPick)) return closeMenu();
    const { body: hit, point, x, y, grid, region, frame } = contextPick;
    const resident = contextPick.resident;
    const avatar = !!hit?.[3] || !!resident,
      prim = hit && !avatar;
    const pie = contextPick.pie && !inspecting,
      root = pie && !more;
    const location =
      point[0] >= 0 && point[0] < 256 && point[1] >= 0 && point[1] < 256;
    const canMap =
      location &&
      region &&
      Array.isArray(grid) &&
      grid.length === 2 &&
      grid.every(Number.isFinite);
    contextPick.more = more;
    contextPick.inspecting = inspecting;
    objectMenu.classList.toggle("pie", pie);
    objectMenu.classList.toggle("terrain", !hit && !resident);
    objectMenu.classList.toggle("avatar", avatar);
    objectMenu.classList.toggle("more", more);
    objectMenu.classList.toggle("inspect", inspecting);
    objectMenu.setAttribute(
      "aria-label",
      avatar ? "Avatar" : hit ? "Object" : "Land",
    );
    byId("selectionFacts").hidden = !inspecting;
    const available = (name, visible, enabled = true) => {
      const b = byId("context" + name);
      b.hidden = !visible;
      b.disabled = !enabled;
    };
    for (const button of objectMenu.querySelectorAll("button"))
      button.hidden = true;
    objectMenu.classList.toggle("self", !!resident?.self);
    if (resident) {
      // Same directions as ui/context/pie.rs. Social commands open the
      // resident's review form and never send directly from a pick.
      const own = !!resident.self;
      const others = !own && !more;
      const contact = !own && !resident.muted;
      available("Profile", !more);
      available("MyGroups", own);
      available("MyGear", own);
      available("MyLook", own);
      available("MyHeight", own);
      available("MySit", own && resident.posture === "sit");
      available("MyStand", own && resident.posture === "stand");
      available("IM", others, contact);
      available("AddFriend", others, contact && !resident.friend);
      available("Conversation", others, contact);
      available("Block", others, contact);
      available("Offer", !own && !root, contact);
      available("GoTo", !own && !root, contact && !!resident.travel?.target);
      available("Follow", !own && !root, contact && !!resident.travel?.target);
      available("Request", !own && !root, contact);
      available("Focus", !more, !!frame && frame.site !== null);
      available("Zoom", !more, !!frame && frame.site !== null);
      available("More", !own && root);
      available("Back", more);
      available("Close", pie && !more);
      return placeMenu(x, y, pie);
    }
    const groundActions =
      !hit &&
      !!frame &&
      frame.site !== null &&
      nativeInput() &&
      !inspecting &&
      !root;
    for (const name of ["Walk", "Run", "GroundTeleport", "GroundSit"])
      available(name, groundActions);
    available("Touch", prim && !more && !inspecting, !!hit?.[5] && !touching);
    available("Sit", prim && !more && !inspecting, !!hit?.[6]);
    const facts = hit?.[7]?.facts;
    for (const [id, text, fallback] of [
      ["Touch", facts?.touch, "Touch"],
      ["Sit", facts?.sit, "Sit Here"],
    ]) {
      const label = byId("context" + id).querySelector("span");
      const title = text?.trim().replace(/\s+/g, " ") || fallback;
      label.lastChild.textContent =
        pie && title.length > 13 ? title.slice(0, 12) + "…" : title;
      label.title = title;
    }
    available("Inspect", !inspecting && !more);
    const mayBuild =
      !!frame && native && interactive() && !avatar && !more && !inspecting;
    const details = inspecting && prim && !!frame && native && interactive();
    const exact = !!hit?.[7]?.selection;
    available(
      "Edit",
      mayBuild || details,
      prim
        ? !Object.hasOwn(hit[7] || {}, "selection") || exact
        : frame?.site !== null,
    );
    available("Open", (mayBuild || details) && prim && exact && !!hit[7].open);
    byId("contextEdit").querySelector("span").lastChild.textContent = details
      ? "Details"
      : prim
        ? "Edit"
        : "Create";
    available("AboutLand", !hit && !more && !inspecting && native);
    const canFocus = frame && frame.site !== null && (!native || interactive());
    available("Zoom", !more || inspecting, !!canFocus);
    available("Focus", !more || inspecting, !!canFocus);
    available("Camera", !root && !inspecting);
    available("Map", !root && canMap);
    available("Waypoint", !root && !avatar, location);
    available("Copy", !root && region, location);
    available("More", root);
    available("Back", more || inspecting);
    available("Close", inspecting || (pie && !more));
    placeMenu(x, y, pie);
  }
  function placeMenu(x, y, pie) {
    if (!objectMenu.matches(":popover-open")) objectMenu.showPopover();
    function fit(at, length, size) {
      const margin = pie ? 0 : 4;
      return (
        Math.max(
          margin,
          Math.min(at - (pie ? length / 2 : 0), size - length - margin),
        ) + "px"
      );
    }
    objectMenu.style.left = fit(x, objectMenu.offsetWidth, innerWidth);
    objectMenu.style.top = fit(y, objectMenu.offsetHeight, innerHeight);
    objectMenu.scrollTop = 0;
    const items = entries();
    for (const b of objectMenu.querySelectorAll("button")) {
      b.tabIndex = -1;
      b.setAttribute("role", "menuitem");
    }
    if (items[0]) {
      items[0].tabIndex = 0;
      items[0].focus({ preventScroll: true });
    }
  }
  // A newer worker distinguishes "this pixel was not a valid site"
  // (null) from an older worker which only accepted frame coordinates.
  function pickedFrame(e, site) {
    const frame = framePoint(e);
    if (frame && site !== undefined) frame.site = site;
    return frame;
  }
  function menuFor(e, hit, point, resident = null, site = resident?.site) {
    if (!point.every(Number.isFinite)) return;
    contextPick = {
      body: hit,
      resident,
      point,
      scope: key,
      generation,
      x: e.clientX,
      y: e.clientY,
      frame: pickedFrame(e, site),
      region: current?.status?.region,
      grid: current?.status?.grid,
      pie: document.getElementById("menuStyle").value === "pie",
    };
    showActions();
    if (hit?.[7]?.selection && !hit[7].facts) refreshFacts(contextPick);
  }
  async function refreshFacts(pick) {
    for (const delay of [325, 850]) {
      await new Promise((resolve) => setTimeout(resolve, delay));
      if (pick !== contextPick || !validSelection(pick)) return;
      try {
        const { facts } = await send(
          "viewer",
          { action: "inspect_selection", target: pick.body[7].selection },
          pick.scope,
        );
        if (pick !== contextPick || !validSelection(pick)) return;
        if (!facts) continue;
        pick.body[7].facts = facts;
        if (pick.inspecting) drawFacts(pick);
        else {
          const active = document.activeElement;
          showActions(pick.more);
          if (active?.matches("#objectMenu button:not([hidden]):enabled"))
            active.focus({ preventScroll: true });
        }
        return;
      } catch {
        return;
      }
    }
  }
  function dismissMenu() {
    closeMenu();
    canvas.focus({ preventScroll: true });
  }
  function back() {
    if (contextPick?.inspecting) showActions(contextPick.more);
    else if (contextPick?.more) showActions();
    else dismissMenu();
  }
  for (const [name, op] of Object.entries({
    Walk: "walk",
    Run: "run",
    GroundTeleport: "teleport",
    GroundSit: "sit",
  })) {
    byId("context" + name).onclick = () => {
      const choice = contextPick;
      dismissMenu();
      if (
        validSelection(choice) &&
        choice.frame &&
        !choice.body &&
        !choice.resident
      )
        window.cypherGroundAction?.(op, choice.frame);
    };
  }
  for (const [name, action] of Object.entries({
    Profile: "Profile",
    IM: "InstantMessage",
    Offer: "OfferTeleport",
    Request: "RequestTeleport",
    Conversation: "History",
    AddFriend: "AddFriend",
    Block: "Block",
  })) {
    byId("context" + name).onclick = () => {
      const choice = contextPick;
      dismissMenu();
      if (validSelection(choice) && choice.resident)
        residentAction(action, choice.resident);
    };
  }
  for (const [name, tool] of Object.entries({
    MyGroups: "groups",
    MyGear: "wearableFavorites",
    MyLook: "appearance",
    MyHeight: "hoverHeight",
    MySit: "groundSit",
    MyStand: "standUp",
  })) {
    byId("context" + name).onclick = () => {
      const choice = contextPick;
      dismissMenu();
      if (!validSelection(choice) || !choice.resident?.self) return;
      if (tool === "groundSit" || tool === "standUp") byId(tool).click();
      else openTool(tool);
    };
  }
  for (const [name, action] of [
    ["GoTo", "go_to_avatar"],
    ["Follow", "follow"],
  ]) {
    byId("context" + name).onclick = () => {
      const choice = contextPick;
      dismissMenu();
      if (validSelection(choice) && choice.resident && !choice.resident.self)
        window.cypherAvatarTravel?.(action, choice.resident);
    };
  }
  byId("contextClose").onclick = dismissMenu;
  byId("contextMore").onclick = () => showActions(true);
  byId("contextBack").onclick = back;
  objectMenu.oncontextmenu = (e) => {
    e.preventDefault();
    back();
  };
  objectMenu.onclick = (e) => {
    if (e.target === objectMenu && objectMenu.classList.contains("pie"))
      dismissMenu();
  };
  objectMenu.onkeydown = (e) => {
    if (!contextPick || e.altKey || e.ctrlKey || e.metaKey) return;
    const buttons = entries();
    const at = buttons.indexOf(document.activeElement);
    const key = e.key;
    if (
      key === "Backspace" ||
      (key === "ArrowLeft" && (contextPick.more || contextPick.inspecting))
    ) {
      back();
    } else if (
      key === "ArrowRight" &&
      document.activeElement === byId("contextMore")
    ) {
      showActions(true);
    } else if (
      [
        "Home",
        "End",
        "ArrowLeft",
        "ArrowRight",
        "ArrowDown",
        "ArrowUp",
        "Tab",
      ].includes(key)
    ) {
      const step =
        key === "ArrowUp" ||
        key === "ArrowLeft" ||
        (key === "Tab" && e.shiftKey)
          ? -1
          : 1;
      const next =
        key === "Home"
          ? 0
          : key === "End"
            ? buttons.length - 1
            : (at + step + buttons.length) % buttons.length;
      for (const [i, b] of buttons.entries()) b.tabIndex = i === next ? 0 : -1;
      buttons[next]?.focus();
    } else return;
    e.preventDefault();
    e.stopPropagation();
  };
  canvas.addEventListener("keydown", (e) => {
    if (
      !key ||
      e.isComposing ||
      e.repeat ||
      !(e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey))
    )
      return;
    e.preventDefault();
    clearInteraction();
    pickCentre(true);
  });
  function pickCentre(menu) {
    const r = canvas.getBoundingClientRect();
    const e = {
      clientX: r.left + r.width / 2,
      clientY: r.top + r.height / 2,
      button: menu ? 2 : 0,
    };
    if (nativeInput() && current?.status?.camera_surface) {
      if (gesture) return;
      const token = crypto.getRandomValues(new Uint32Array(1))[0] || 1;
      pendingClicks.set(token, {
        event: e,
        menu,
        region: current?.status?.region,
      });
      queue({
        action: "pointer_begin",
        button: e.button,
        token,
        x: 0.5,
        y: 0.5,
      });
      queue({ action: "pointer_end", token, click: true });
    } else pick(e, menu);
  }
  function focusPoint(zoom) {
    const choice = contextPick;
    dismissMenu();
    if (!validSelection(choice) || !choice.frame || (native && !interactive()))
      return;
    const target = choice.body?.[7]?.selection;
    if (target && nativeInput())
      return queue({
        action: zoom ? "zoom_selection" : "focus_selection",
        target,
      });
    if (choice.frame.site !== undefined && nativeInput()) {
      if (!choice.frame.site) return;
      return queue({
        action: zoom ? "zoom_site" : "focus_site",
        target: choice.frame.site,
      });
    }
    const { x, y } = choice.frame;
    monitor.camera("focus", { x, y });
    if (zoom) {
      const size = choice.body?.[1];
      monitor.camera(
        "distance",
        size ? clamp(Math.hypot(...size) * 1.3, 1, 75) : 4,
      );
    }
  }
  let buildPick = null;
  function dispatchBuild(point, create, tab = "transform", surface) {
    if (!point || !native || !interactive()) return;
    openTool("build");
    document.dispatchEvent(
      new CustomEvent("cypher-build-pick", {
        detail: {
          x: point.x,
          y: point.y,
          create,
          tab,
          surface,
          site: point.site,
        },
      }),
    );
  }
  byId("contextEdit").onclick = () => {
    const choice = contextPick;
    dismissMenu();
    if (validSelection(choice))
      dispatchBuild(
        choice.frame,
        !choice.body,
        choice.inspecting ? "general" : "transform",
        choice.body?.[7]?.selection,
      );
  };
  byId("contextOpen").onclick = () => {
    const choice = contextPick;
    dismissMenu();
    const meta = choice?.body?.[7];
    if (validSelection(choice) && meta?.open && meta.selection)
      dispatchBuild(choice.frame, false, "contents", meta.selection);
  };
  byId("contextAboutLand").onclick = () => {
    const choice = contextPick;
    closeMenu();
    if (validSelection(choice)) openTool("land");
  };
  byId("contextFocus").onclick = () => focusPoint(false);
  byId("contextZoom").onclick = () => focusPoint(true);
  byId("contextCamera").onclick = () => {
    const choice = contextPick;
    closeMenu();
    if (validSelection(choice)) openTool("camera");
  };
  byId("contextMap").onclick = () => {
    const choice = contextPick;
    closeMenu();
    if (!validSelection(choice)) return;
    document.dispatchEvent(
      new CustomEvent("cypher-map-position", {
        detail: {
          region: choice.region,
          grid: choice.grid,
          position: choice.point,
        },
      }),
    );
  };
  byId("contextCopy").onclick = async () => {
    const choice = contextPick;
    dismissMenu();
    if (!validSelection(choice)) return;
    const path = choice.point
      .map((v, i) => clamp(Math.round(v), 0, i === 2 ? 4096 : 255))
      .join("/");
    const location =
      "https://maps.secondlife.com/secondlife/" +
      encodeURIComponent(choice.region) +
      "/" +
      path;
    try {
      await navigator.clipboard.writeText(location);
      notice("SLURL copied.");
    } catch {
      notice("Could not copy the location.");
    }
  };
  byId("contextTouch").onclick = () => {
    const target = validSelection(contextPick) ? contextPick.body?.[5] : null;
    dismissMenu();
    if (target && selected === target) touch.click();
  };
  const selectionScope = () => ({
    scope: key,
    generation,
    region: current?.status?.region,
  });
  byId("contextSit").onclick = () => {
    const selection = contextPick;
    closeMenu();
    return requestSeat(selection);
  };
  async function requestSeat(selection) {
    const target = selection?.body?.[6];
    if (!target || !validSelection(selection)) return;
    if (
      !target.startsWith("surface:") &&
      !snapshot?.objects.some((body) => body[6] === target)
    ) {
      select(null, "The seat is no longer available.");
      return;
    }
    if (!confirm("Request a seat on the selected object?")) return;
    try {
      await send("seat", { target }, selection.scope);
      if (generation === selection.generation) select(null, "Seat requested.");
    } catch (err) {
      if (generation === selection.generation) select(null, err.message);
    }
  }
  byId("contextWaypoint").onclick = () => {
    const selection = contextPick;
    closeMenu();
    if (validSelection(selection)) {
      if (document.fullscreenElement === container)
        document.exitFullscreen().catch(() => {});
      container.classList.remove("expanded");
      addWaypoint(selection.point);
    }
  };
  byId("contextInspect").onclick = () => {
    if (!validSelection(contextPick)) return closeMenu();
    drawFacts(contextPick);
    showActions(contextPick.more, true);
  };
  function drawFacts({ body, point, region }) {
    const info = body?.[7]?.facts;
    const format = (a) => a.map((n) => n.toFixed(2)).join(" / ");
    byId("selectionTitle").textContent = body
      ? body[3]
        ? "Avatar"
        : info?.name || "Object"
      : "Land";
    const facts = [
      ["Description", info?.description],
      ["Owner", info?.owner],
      ["Creator", info?.creator],
      ["Region", region],
      ["Position", format(body?.[0] || point) + " m"],
      [
        "Distance",
        Math.hypot(...sub(body?.[0] || point, snapshot.origin)).toFixed(2) +
          " m",
      ],
    ];
    if (body)
      facts.push(
        ["Bounds", body[1] && format(body[1]) + " m"],
        ["Face", Number.isInteger(body[7]?.face) ? String(body[7].face) : null],
        ["Surface", format(point) + " m"],
      );
    byId("selectionDetail").replaceChildren(
      ...facts
        .filter(([, v]) => v)
        .flatMap(([name, v]) => [node("dt", name), node("dd", v)]),
    );
  }
  document.addEventListener(
    "pointerdown",
    (e) => {
      if (!objectMenu.contains(e.target)) closeMenu();
    },
    true,
  );
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && contextPick) {
      e.preventDefault();
      dismissMenu();
    }
  });
  window.addEventListener("resize", closeMenu);
  function pick(e, menu = false, focus = false) {
    if (!snapshot) return;
    const { f, r, u, eye: fallback } = camera(),
      rect = canvas.getBoundingClientRect();
    const h = native
      ? Math.min(rect.height, (rect.width * canvas.height) / canvas.width)
      : rect.height;
    const x = (2 * (e.clientX - rect.left) - rect.width) / h,
      y = (rect.height - 2 * (e.clientY - rect.top)) / h;
    if (!h || Math.abs(y) > 1 || Math.abs(x) > canvas.width / canvas.height) {
      select(null);
      return;
    }
    const view = stream?.view();
    const eye = view ? sub(view[0], snapshot.origin) : fallback;
    const direction = view
      ? unit(
          add(
            view[1],
            add(
              scale(view[2], (x * canvas.height) / canvas.width),
              scale(view[3], y),
            ),
          ),
        )
      : unit(add(f, add(scale(r, x / 1.8), scale(u, y / 1.8))));
    let nearest = Infinity,
      hit;
    // Intersect in the oriented box's local frame. A closer unpickable
    // shape blocks selection, even when the drawing is translucent.
    for (const body of snapshot.objects) {
      const [pos, size, q] = body;
      const inverse = [-q[0], -q[1], -q[2], q[3]];
      const origin = rotate(inverse, sub(eye, sub(pos, snapshot.origin)));
      const ray = rotate(inverse, direction);
      let lo = 0,
        hi = nearest;
      for (let i = 0; i < 3; i++) {
        const half = size[i] / 2;
        if (Math.abs(ray[i]) < 1e-7) {
          if (Math.abs(origin[i]) > half) {
            hi = -1;
            break;
          }
          continue;
        }
        const a = (-half - origin[i]) / ray[i],
          b = (half - origin[i]) / ray[i];
        lo = Math.max(lo, Math.min(a, b));
        hi = Math.min(hi, Math.max(a, b));
      }
      if (lo <= hi && lo < nearest) {
        nearest = lo;
        hit = body;
      }
    }
    const land = groundHit(eye, direction, nearest);
    if (land !== undefined) {
      hit = null;
      nearest = land;
    }
    if (focus) {
      if (Number.isFinite(nearest)) {
        focusOffset = add(eye, scale(direction, nearest));
        distance = clamp(nearest, 0.1, 75);
        device?.draw();
      }
      return;
    }
    const point = Number.isFinite(nearest)
      ? add(snapshot.origin, add(eye, scale(direction, nearest)))
      : null;
    finishPick(e, menu, hit, point);
  }
  function finishPick(e, menu, hit, point, site) {
    if (!snapshot) return;
    if (hit?.[5])
      select(
        hit[5],
        "Object selected · " +
          Math.hypot(...sub(hit[0], snapshot.origin)).toFixed(1) +
          " m away",
      );
    else select(null, hit ? (hit[3] ? "Avatar" : "Object selected") : "");
    // The desktop resolves the link, face and allowed click action.
    // Never infer or activate it from a preview box or a stale screen ray.
    if (
      !menu &&
      hit?.[7]?.primary &&
      !e.ctrlKey &&
      !e.altKey &&
      !e.shiftKey &&
      !e.metaKey
    ) {
      if (hit[7].primary === "touch" && hit[5] === selected) touch.click();
      if (hit[7].primary === "sit" && hit[6])
        requestSeat({ ...selectionScope(), body: hit });
      if (hit[7].primary === "open" && hit[7].open && hit[7].selection)
        dispatchBuild(framePoint(e), false, "contents", hit[7].selection);
      if (hit[7].primary === "zoom") {
        if (hit[7].selection && nativeInput())
          return queue({ action: "zoom_selection", target: hit[7].selection });
        const at = framePoint(e);
        if (at) {
          monitor.camera("focus", { x: at.x, y: at.y });
          monitor.camera(
            "distance",
            hit[1] ? clamp(Math.hypot(...hit[1]) * 1.3, 1, 75) : 4,
          );
        }
      }
    }
    if (menu) {
      if (point) {
        menuFor(e, hit, point, null, site);
      } else select(null, "No surface at this point.");
    }
    if (
      !menu &&
      !hit &&
      !e.ctrlKey &&
      !e.altKey &&
      !e.shiftKey &&
      !e.metaKey &&
      nativeInput()
    )
      window.cypherGroundClick?.(pickedFrame(e, site));
    if (!native) device?.update(mesh(snapshot));
  }
  touch.onclick = async () => {
    if (
      !selected ||
      touching ||
      !key ||
      !confirm("Touch the selected object? This can activate a script.")
    )
      return;
    const id = generation,
      target = selected;
    touching = true;
    select(null, "Sending touch…");
    try {
      await send("touch", { target }, key);
      if (id === generation) select(null, "Touch queued.");
    } catch (e) {
      if (id === generation) select(null, e.message);
    } finally {
      touching = false;
      touch.disabled = !selected;
    }
  };
  // At most one outstanding movement request. Renew only while the same
  // key or pointer is held. Each pulse also expires in the worker.
  const motion = new Map();
  const nativeInput = () => interactive() && current?.status?.camera_gestures;
  const hostSetting = (name, fallback = false) =>
    window.cypherHostSetting?.(name) ?? fallback;
  const chordKey = "MouseChord";
  // Positive side and yaw inputs mean left in the desktop's MoveInput.
  // Keep both components of a diagonal and the vertical axis independent.
  function axesFor(action, source, direction) {
    if (source === motion) {
      const actions = new Set([...motion.values()].map((v) => v.action));
      const axis = (a, b) => Number(actions.has(a)) - Number(actions.has(b));
      const strafe = [...motion.values()].some((v) => v.chord?.shiftKey);
      const left = axis("left", "right");
      return [
        axis("forward", "back"),
        strafe ? left : 0,
        axis("jump", "crouch"),
        strafe ? 0 : left,
      ];
    }
    if (action === "jump" || action === "crouch")
      return [0, 0, action === "jump" ? 1 : -1, 0];
    const angle =
      ((direction ?? { forward: 0, back: 180, left: 90, right: -90 }[action]) *
        Math.PI) /
      180;
    return [Math.round(Math.cos(angle)), Math.round(Math.sin(angle)), 0, 0];
  }
  // Measure press edges before the ordered request queue. The first tap
  // may already be up when a slow request completes. Renewals are levels.
  let lastTap = null;
  function pressMotion(code, value) {
    const { action, chord } = value;
    const lateral = action === "left" || action === "right";
    const eligible =
      !lateral ||
      gesture?.walk ||
      Boolean(chord.shiftKey) !== hostSetting("arrows_strafe");
    let tap;
    if (
      nativeInput() &&
      eligible &&
      !motion.has(code) &&
      ["forward", "back", "left", "right"].includes(action)
    ) {
      const now = performance.now();
      if (lastTap?.action === action)
        tap = [action, now - lastTap.at];
      lastTap = { action, at: now };
    }
    motion.set(code, value);
    keyboardMotion(tap);
  }
  function mouseChord(active) {
    if (active === motion.has(chordKey)) return;
    if (active && gesture && current?.status?.camera_surface)
      queue({ action: "pointer_chord", token: gesture.token, active: true });
    if (active) return pressMotion(chordKey, { action: "forward", chord: {} });
    motion.delete(chordKey);
    keyboardMotion();
  }
  function release(force = false, keepKeys = false) {
    if (!keepKeys) {
      motion.clear();
      lastTap = null;
    }
    const scope = key;
    if (!scope || (!held && !force)) return;
    clearTimeout(renewal);
    const jump = held?.action === "jump" && !held.input;
    held = null;
    document
      .querySelectorAll("[data-drive]")
      .forEach((b) => b.classList.remove("active"));
    if (jump && !force) return;
    sequence = sequence
      .then(() => send("stop", {}, scope))
      .catch((e) => {
        if (key === scope) picked.textContent = e.message;
      });
  }
  function drive(action, source, direction, tap) {
    if (!key) return;
    if (action === "stop") {
      release(true);
      return;
    }
    if (!snapshot) return;
    const input = nativeInput() ? axesFor(action, source, direction) : null;
    // Replacing held levels must not send an intermediate Stop or turn
    // a diagonal into two walks. A release is still ordered after the pulse.
    if (input && held?.input && held.source === source) {
      if (held.input.every((v, i) => v === input[i])) return;
      clearTimeout(renewal);
    } else release(false, source === motion);
    const scope = key,
      id = generation,
      press = {
        source,
        action,
        input,
        shifted: source === motion && Boolean(input?.[1]),
        tap: tap ?? (held?.source === source ? held.tap : undefined),
      };
    held = press;
    document
      .querySelector('[data-drive="' + action + '"]')
      .classList.add("active");
    function pulse() {
      sequence = sequence
        .then(async () => {
          if (id !== generation || held !== press || document.hidden) return;
          if (press.input) {
            const args = {
              input: press.input,
              shifted: press.shifted,
              tap: press.tap,
            };
            press.tap = undefined;
            await send("motion", args, scope);
            if (held === press) renewal = setTimeout(pulse, 220);
            return;
          }
          const offset =
            direction ??
            { forward: 0, back: 180, left: 90, right: -90 }[action];
          if (offset !== undefined)
            await send(
              "walk",
              {
                degrees:
                  (90 - (displayedHeading() * 180) / Math.PI + offset) % 360,
                ms: 600,
              },
              scope,
            );
          else await send(action, {}, scope);
          if (held === press && action !== "jump")
            renewal = setTimeout(pulse, 310);
        })
        .catch((e) => {
          if (held === press) {
            release();
            picked.textContent = e.message;
          }
        });
    }
    pulse();
  }
  for (const button of document.querySelectorAll("[data-drive]")) {
    button.onpointerdown = (e) => {
      if (e.button !== 0) return;
      button.setPointerCapture(e.pointerId);
      drive(button.dataset.drive, e.pointerId);
    };
    button.onpointerup =
      button.onpointercancel =
      button.onlostpointercapture =
        (e) => {
          if (held?.source === e.pointerId) release();
        };
    button.onclick = (e) => {
      if (e.detail !== 0) return;
      drive(button.dataset.drive, button);
      setTimeout(() => {
        if (held?.source === button) release();
      }, 400);
    };
  }
  // Combine the current movement directions. Releasing one side of a
  // diagonal resumes the other, without waiting for keyboard auto-repeat.
  function keyboardMotion(tap) {
    const active = new Set(Array.from(motion.values(), (v) => v.action));
    const vertical = [...active]
      .reverse()
      .find((v) => v === "jump" || v === "crouch");
    if (nativeInput()) {
      const input = axesFor(null, motion);
      if (!input.some(Boolean)) {
        if (held?.source === motion) release(false, true);
      } else {
        drive(vertical || [...active][0], motion, undefined, tap);
        for (const b of document.querySelectorAll("[data-drive]"))
          b.classList.toggle("active", active.has(b.dataset.drive));
      }
      return;
    }
    if (vertical) {
      if (held?.source !== motion || held.action !== vertical)
        drive(vertical, motion);
      return;
    }
    const forward = Number(active.has("forward")) - Number(active.has("back"));
    const left = Number(active.has("left")) - Number(active.has("right"));
    if (!forward && !left) {
      if (held?.source === motion) release(false, true);
      return;
    }
    drive(
      forward
        ? forward > 0
          ? "forward"
          : "back"
        : left > 0
          ? "left"
          : "right",
      motion,
      (Math.atan2(left, forward) * 180) / Math.PI,
    );
    for (const button of document.querySelectorAll("[data-drive]"))
      button.classList.toggle("active", active.has(button.dataset.drive));
  }
  // Match desktop keybinds.rs and the quarter-second ramp in App. No
  // continuous command lives on the server after the last bounded delta.
  const cameraKeys = new Map();
  let keyTimer,
    lastPulse,
    roll = 0,
    mouselook = false,
    locked = false;
  const hasKeys = () => interactive() && current?.status?.camera_keys;
  const mlButtons = [
    document.getElementById("mouselookToggle"),
    document.getElementById("camMouselook"),
  ];
  const objectButton = document.getElementById("camObjectView");
  let objectView = false;
  // app/controls.rs keeps Object view while either Controls window is
  // open, even when collapsed. The frames are created after the monitor.
  const watchControls = new MutationObserver(() => {
    if (controls().every((frame) => frame.hidden)) setObjectView(false);
  });
  function controls() {
    return ["window-camera", "window-cameraControls", "window-move"].map((id) =>
      document.getElementById(id),
    );
  }
  function setObjectView(active) {
    if (objectView === active) return;
    cancelPointers();
    objectView = active;
    objectButton.setAttribute("aria-pressed", String(active));
    canvas.style.cursor = active || mouselook ? "crosshair" : "";
    watchControls.disconnect();
    if (active) {
      select(null);
      for (const frame of controls())
        watchControls.observe(frame, { attributeFilter: ["hidden"] });
    }
  }
  objectButton.onclick = () => {
    if (!key || (native && !interactive())) return;
    setObjectView(!objectView);
    canvas.focus({ preventScroll: true });
  };
  document.addEventListener("cypher-camera-mode", ({ detail }) => {
    if (!nativeInput()) return;
    if (detail === "objectView") objectButton.click();
    if (detail === "mouselook") toggleMouselook(false);
  });
  function updateMouselook(active) {
    mouselook = active;
    if (!active) {
      locked = false;
      if (!dragLock && document.pointerLockElement === canvas)
        document.exitPointerLock();
    }
    const hint = window.cypherBindingLabel?.("mouselook") ?? "M";
    for (const mlButton of mlButtons) {
      const cap = mlButton.querySelector("kbd");
      if (cap) {
        cap.textContent = hint;
        cap.hidden = !hint;
      }
      mlButton.disabled =
        !hasKeys() || (!mouselook && !hostSetting("enable_mouselook", true));
      mlButton.setAttribute("aria-pressed", String(mouselook));
      mlButton.title = hasKeys()
        ? hint
          ? "Mouselook (" + hint + ")"
          : "Mouselook"
        : "Mouselook (enable the host viewport first)";
    }
    canvas.style.cursor = mouselook || objectView ? "crosshair" : "";
  }
  function leaveMouselook() {
    if (!mouselook) return;
    if (gesture?.zoom) finishTool();
    updateMouselook(false);
    cameraQueue = cameraQueue.filter((op) => op.action !== "look");
    queue({ action: "mouselook", active: false });
  }
  async function toggleMouselook(requestLock = true) {
    if (!hasKeys()) return;
    canvas.focus({ preventScroll: true });
    if (mouselook) return leaveMouselook();
    if (!hostSetting("enable_mouselook", true)) return;
    cancelPointers();
    updateMouselook(true);
    queue({ action: "mouselook", active: true });
    if (!requestLock) return;
    // Request during the original gesture. Unsupported or denied locks
    // retain relative motion over the focused canvas with a visible cursor.
    try {
      await canvas.requestPointerLock?.();
    } catch {
      // Escape can temporarily prevent another lock request.
    }
  }
  // Native Alt camera / avatar steering use unbounded relative motion.
  // Only request it after the click has become a drag. Browsers may
  // refuse capture or reserve Escape, in which case ordinary pointer
  // capture still works and no mouse button stays held on the host.
  let dragLock = null;
  function requestDragLock(e) {
    if (
      !nativeInput() ||
      e.pointerType !== "mouse" ||
      !canvas.requestPointerLock ||
      mouselook ||
      dragLock
    )
      return;
    const request = (dragLock = { id: e.pointerId, active: false });
    const fail = () => {
      if (dragLock === request) dragLock = null;
    };
    try {
      canvas.requestPointerLock()?.catch(fail);
    } catch {
      fail();
    }
  }
  document.addEventListener("pointerlockerror", () => {
    if (!dragLock?.active) dragLock = null;
  });
  document.addEventListener("pointerlockchange", () => {
    if (dragLock) {
      if (
        document.pointerLockElement === canvas &&
        drag &&
        drag[2] === dragLock.id &&
        document.activeElement === canvas
      ) {
        dragLock.active = true;
        return;
      }
      if (dragLock.active) {
        dragLock = null;
        clearInteraction();
        return;
      }
    }
    if (document.pointerLockElement === canvas) {
      if (mouselook && document.activeElement === canvas && hasKeys())
        locked = true;
      else document.exitPointerLock();
    } else if (locked) {
      // Browsers may consume Escape without delivering a key event.
      clearInteraction();
    }
  });
  // Focus changes on pointerdown exit mouselook before the click arrives.
  // Remember the pressed state so clicking the active button stays an exit.
  let exiting;
  document.addEventListener(
    "pointerdown",
    (e) => {
      exiting =
        mouselook && mlButtons.find((button) => button.contains(e.target));
    },
    true,
  );
  for (const button of mlButtons)
    button.onclick = (e) => {
      if (e.detail && exiting === button) leaveMouselook();
      else toggleMouselook(e.pointerType !== "touch");
    };
  function cameraKey(e) {
    if (
      !hasKeys() ||
      e.metaKey ||
      e.isComposing ||
      !document.getElementById("keys").checked
    )
      return false;
    const n = window.cypherCameraKey?.(e);
    if (n === "mouselook" || n === "reset") {
      if (!e.repeat) {
        if (n === "reset") reset();
        else toggleMouselook();
      }
      return true;
    }
    if (n === undefined) return false;
    if (!e.repeat && !cameraKeys.has(e.code)) {
      const now = performance.now();
      cameraKeys.set(e.code, { ...binding(e, n), since: now });
      if (!keyTimer) {
        lastPulse = now - 16;
        keyTimer = setInterval(cameraPulse, 45);
        cameraPulse();
      }
    }
    return true;
  }
  function cameraPulse() {
    if (
      !hasKeys() ||
      document.hidden ||
      document.activeElement !== canvas ||
      !cameraKeys.size
    ) {
      endCameraKeys();
      return;
    }
    const now = performance.now(),
      rates = new Array(12).fill(0);
    for (const { action: n, since } of cameraKeys.values())
      rates[n] = Math.min(1, 0.05 + (0.95 * (now - since)) / 250);
    queue({
      action: "keys",
      rates,
      dt: Math.min(0.1, Math.max(0.001, (now - lastPulse) / 1000)),
    });
    lastPulse = now;
  }
  function endCameraKeys() {
    clearInterval(keyTimer);
    keyTimer = null;
    cameraKeys.clear();
    cameraQueue = cameraQueue.filter((op) => op.action !== "keys");
  }
  function cameraCursor(e) {
    if (!key || buildPick !== null || mouselook) return;
    const focusing = e && (e.altKey || objectView || altTool);
    canvas.style.cursor = focusing
      ? e.ctrlKey && e.shiftKey
        ? "move"
        : e.ctrlKey
          ? drag
            ? "grabbing"
            : "grab"
          : "zoom-in"
      : objectView
        ? "crosshair"
        : "";
  }
  // Prevent the browser menu from consuming the user's Alt key release.
  // Modifiers can change midway through one uninterrupted native drag.
  canvas.onkeydown = (e) => {
    if (e.key === "Alt") e.preventDefault();
    if (["Shift", "Alt", "Control"].includes(e.key)) cameraCursor(e);
    if (e.defaultPrevented || window.cypherChatLetter?.(e)) return;
    // Escape cancels the active tool before considering a camera reset.
    // This must also work during Alt+drag, or with movement keys disabled.
    if (
      !e.isComposing &&
      e.key === "Escape" &&
      (drag ||
        gesture ||
        touchPoints.size ||
        pendingClicks.size ||
        buildPick !== null ||
        (mouselook &&
          (e.ctrlKey ||
            e.altKey ||
            e.metaKey ||
            !document.getElementById("keys").checked)))
    ) {
      e.preventDefault();
      // Build also clears its armed-tool indicator on the document event.
      if (buildPick === null) e.stopPropagation();
      clearInteraction();
      return;
    }
    if (cameraKey(e)) {
      e.preventDefault();
      return;
    }
    const action =
      e.code === "Escape" ? "stop" : window.cypherMovementKey?.(e.code, e);
    if (
      !action ||
      e.isComposing ||
      document.activeElement !== canvas ||
      !key ||
      document.hidden ||
      e.ctrlKey ||
      e.altKey ||
      e.metaKey ||
      !document.getElementById("keys").checked
    )
      return;
    e.preventDefault();
    if (!e.repeat) {
      if (e.code === "Escape") reset();
      if (action === "stop") {
        endCameraKeys();
        release(true);
      } else if (snapshot) {
        pressMotion(e.code, binding(e, action));
      }
    }
  };
  function binding({ code, ctrlKey, altKey, shiftKey }, action) {
    return { action, chord: { code, ctrlKey, altKey, shiftKey } };
  }
  // Release only chords that depended on the lifted modifier. Additional
  // modifiers pressed since keydown must not cancel an unrelated held key.
  function lifted(heldKeys, e, resolve) {
    let changed = heldKeys.delete(e.code);
    const modifier = { Control: "ctrlKey", Alt: "altKey", Shift: "shiftKey" }[
      e.key
    ];
    if (!modifier || e[modifier]) return changed;
    for (const [code, { action, chord }] of heldKeys) {
      if (!chord[modifier]) continue;
      chord[modifier] = false;
      if (resolve(chord) !== action) {
        heldKeys.delete(code);
        changed = true;
      }
    }
    return changed;
  }
  canvas.onkeyup = (e) => {
    if (e.key === "Alt") e.preventDefault();
    if (["Shift", "Alt", "Control"].includes(e.key)) cameraCursor(e);
    if (lifted(cameraKeys, e, window.cypherCameraKey)) {
      if (!cameraKeys.size) endCameraKeys();
      else cameraQueue = cameraQueue.filter((op) => op.action !== "keys");
    }
    if (
      lifted(motion, e, (chord) => window.cypherMovementKey(chord.code, chord))
    )
      keyboardMotion();
  };
  canvas.onblur = () => {
    leaveHover();
    lastTap = null;
    endCameraKeys();
    leaveMouselook();
    if (motion.size || held?.source === motion) release();
    cancelPointers();
  };
  function clearInteraction() {
    if (buildPick !== null) attach.pickBuild(null);
    leaveHover();
    endCameraKeys();
    leaveMouselook();
    release();
    closeMenu();
    cancelPointers();
  }
  function bindingHints() {
    for (const button of document.querySelectorAll("[data-drive]")) {
      const hint = window.cypherBindingLabel?.(button.dataset.drive);
      button.title =
        button.textContent.trim() + (hint ? " (" + hint + ")" : "");
    }
    updateMouselook(mouselook);
  }
  document.addEventListener("cypher-bindings", () => {
    endCameraKeys();
    if (motion.size) release();
    bindingHints();
  });
  queueMicrotask(bindingHints);
  window.addEventListener("blur", clearInteraction);
  document.addEventListener("cypher-floater-focus", clearInteraction);
  window.addEventListener("pagehide", clearInteraction);
  function mesh(data) {
    const triangles = [],
      wire = [],
      glass = [];
    const vertex = (dst, p, c) => dst.push(...p, ...c);
    const line = (a, b, c) => {
      vertex(wire, a, c);
      vertex(wire, b, c);
    };
    function face(dst, a, b, c, color, surface) {
      const n = unit(cross(sub(b, a), sub(c, a)));
      const lit = scale(
        color,
        surface?.[5]
          ? 1
          : 0.54 + 0.46 * Math.abs(n[0] * 0.32 + n[1] * 0.5 + n[2] * 0.8),
      );
      if (surface) {
        const highlight =
          (surface[4] / 3) * Math.pow(Math.abs(n[2]), 12) * 0.28 +
          surface[6] / 510;
        for (let i = 0; i < 3; i++) lit[i] = Math.min(1, lit[i] + highlight);
      }
      for (const p of [a, b, c]) vertex(dst, p, lit);
    }
    const land = data.land;
    const points = land.cm.map((z, i) =>
      z === null
        ? null
        : sub(
            [
              land.x + (i % land.side) * land.step,
              land.y + Math.floor(i / land.side) * land.step,
              z * 0.01,
            ],
            data.origin,
          ),
    );
    let surfaces = 0;
    for (let i = 0; i < points.length - land.side; i++) {
      if (i % land.side === land.side - 1) continue;
      const a = points[i],
        b = points[i + 1],
        c = points[i + land.side],
        d = points[i + land.side + 1];
      if (!a || !b || !c || !d) continue;
      surfaces++;
      const color = [0.12, 0.37, 0.24];
      face(triangles, a, b, c, color);
      face(triangles, b, d, c, color);
      for (const p of [b, c])
        line(add(a, [0, 0, 0.02]), add(p, [0, 0, 0.02]), [0.17, 0.46, 0.31]);
    }
    // A short scale reticle marks the agent, even while terrain is pending
    // or when the session is far above the terrain.
    for (const i of [-4, -2, 0, 2, 4]) {
      line(
        [i, -4, -0.92],
        [i, 4, -0.92],
        i === 0 ? [0.3, 0.9, 0.6] : [0.12, 0.32, 0.24],
      );
      line(
        [-4, i, -0.92],
        [4, i, -0.92],
        i === 0 ? [0.4, 0.72, 0.55] : [0.12, 0.32, 0.24],
      );
    }
    function person(center, own) {
      const color = own ? [0.52, 1, 0.63] : [0.58, 0.81, 1];
      // Simplified markers, never derived from appearance or wearable assets.
      const rings = [
        [-0.92, 0.16],
        [-0.12, 0.23],
        [0.39, 0.31],
        [0.52, 0.12],
        [0.58, 0.18],
        [0.79, 0.18],
        [0.9, 0.09],
        [0.92, 0],
      ];
      const point = (r, t) =>
        add(center, [r[1] * Math.cos(t), r[1] * Math.sin(t), r[0]]);
      for (let j = 1; j < rings.length; j++)
        for (let i = 0; i < 10; i++) {
          const a = (i * Math.PI) / 5,
            b = ((i + 1) * Math.PI) / 5;
          const lo = rings[j - 1],
            hi = rings[j];
          face(triangles, point(lo, a), point(lo, b), point(hi, a), color);
          face(triangles, point(lo, b), point(hi, b), point(hi, a), color);
        }
    }
    person([0, 0, 0], true);
    let people = 0;
    const materials = document.getElementById("materials").checked;
    for (const [pos, size, q, avatar, surface, target] of data.objects) {
      const center = sub(pos, data.origin);
      if (avatar) {
        person(center, false);
        people++;
        continue;
      }
      const style = materials && surface ? surface : null;
      const tint = style
        ? style
            .slice(0, 3)
            .map((v) => (Math.pow(v / 255, 1 / 2.2) * style[3]) / 255)
        : [0.16, 0.51, 0.43];
      const edge = target
        ? target === selected
          ? [1, 1, 0.42]
          : [1, 0.63, 0.12]
        : [0.2, 0.67, 0.51];
      const corners = Array.from({ length: 8 }, (_, i) =>
        add(
          center,
          rotate(
            q,
            size.map((s, j) => s * (i & (1 << j) ? 0.5 : -0.5)),
          ),
        ),
      );
      for (let i = 0; i < 8; i++)
        for (const bit of [1, 2, 4])
          if (!(i & bit)) line(corners[i], corners[i | bit], edge);
      for (const ids of [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 3, 7, 5],
      ]) {
        const [a, b, c, d] = ids.map((i) => corners[i]);

        face(glass, a, b, c, tint, style);
        face(glass, a, c, d, tint, style);
      }
    }
    return {
      vertices: new Float32Array([...triangles, ...wire, ...glass]),
      solid: triangles.length / 6,
      edges: wire.length / 6,
      faces: glass.length / 6,
      people,
      surfaces,
    };
  }

  function renderer() {
    const gl = canvas.getContext("webgl2", { alpha: false, antialias: true });
    if (!gl) throw Error("WebGL 2 is unavailable on this device.");
    const program = gl.createProgram();
    function shader(type, src) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS))
        throw Error("Viewport shader unavailable.");
      gl.attachShader(program, s);
      gl.deleteShader(s);
    }
    shader(
      gl.VERTEX_SHADER,
      `#version 300 es
    layout(location=0) in vec3 position;
    layout(location=1) in vec3 color;
    uniform vec3 eye,forward,rightAxis,up;
    uniform float aspect;
    out vec3 tint;
    void main() {
      vec3 p=position-eye;
      float z=dot(p,forward);
      gl_Position=vec4(1.8*dot(p,rightAxis)/aspect,1.8*dot(p,up),z*1.001-.2,z);
      tint=color*clamp(1.1-z*.006,.32,1.);
    }`,
    );
    shader(
      gl.FRAGMENT_SHADER,
      `#version 300 es
    precision mediump float;
    in vec3 tint;
    uniform float opacity;
    out vec4 pixel;
    void main() { pixel=vec4(tint,opacity); }`,
    );
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS))
      throw Error("Unable to initialise viewport.");
    gl.useProgram(program);
    const buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    for (let i = 0; i < 2; i++) {
      gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 24, i * 12);
      gl.enableVertexAttribArray(i);
    }
    const loc = (name) => gl.getUniformLocation(program, name);
    gl.clearColor(0.025, 0.067, 0.046, 1);
    gl.enable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    let counts;
    function draw() {
      const dpr = Math.min(devicePixelRatio, graphics.settings().scale);
      const w = Math.max(1, Math.round(canvas.clientWidth * dpr)),
        h = Math.max(1, Math.round(canvas.clientHeight * dpr));
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      gl.viewport(0, 0, w, h);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      if (!counts) return;
      const { f, r, eye } = camera();
      gl.uniform3fv(loc("eye"), eye);
      gl.uniform3fv(loc("forward"), f);
      gl.uniform3fv(loc("rightAxis"), r);
      gl.uniform3fv(loc("up"), cross(r, f));
      gl.uniform1f(loc("aspect"), w / h);
      gl.uniform1f(loc("opacity"), 1);
      gl.drawArrays(gl.TRIANGLES, 0, counts.solid);
      gl.depthMask(false);
      gl.uniform1f(loc("opacity"), 0.65);
      gl.drawArrays(gl.LINES, counts.solid, counts.edges);
      gl.uniform1f(loc("opacity"), 0.19);
      gl.drawArrays(gl.TRIANGLES, counts.solid + counts.edges, counts.faces);
      gl.depthMask(true);
    }
    return {
      draw,
      update(m) {
        counts = m;
        gl.bufferData(gl.ARRAY_BUFFER, m ? m.vertices : 0, gl.DYNAMIC_DRAW);
        draw();
      },
    };
  }

  // Keep at most one HTTP input transaction in flight. Coalesce only
  // adjacent shifts with the same tool; focus, drag and release stay ordered.
  let cameraQueue = [],
    posting = null,
    latestPose,
    preset = "Rear",
    panX = 0,
    panY = 0;
  let focusOffset = [0, 0, 0],
    altTool = false,
    rightButton = false,
    touchPoints = new Map(),
    pinch;
  const interactive = () => native && key && current?.status?.camera_input;
  const clamp = (n, low, high) => Math.max(low, Math.min(high, n));
  function displayedHeading() {
    const v = interactive() && stream?.view();
    return v ? Math.atan2(v[1][0], v[1][1]) : heading;
  }
  function viewState() {
    const v = interactive() && stream?.view();
    return {
      yaw: displayedHeading(),
      pitch: v ? Math.asin(clamp(-v[1][2], -1, 1)) : pitch,
      distance,
      panX,
      panY,
      roll,
      canRoll: !!hasKeys(),
      preset,
      pan: Boolean(interactive() || !native),
    };
  }
  function queue(event) {
    if (!interactive()) return;
    const tail = cameraQueue.at(-1);
    if (event.action === "hover" && tail?.action === "hover") {
      cameraQueue[cameraQueue.length - 1] = event;
      return posting;
    }
    if (
      tail &&
      tail.action === event.action &&
      ["orbit", "pan", "drag", "look", "pointer_move"].includes(event.action) &&
      tail.token === event.token &&
      tail.ctrl === event.ctrl &&
      tail.shift === event.shift
    ) {
      const limit =
        event.action === "orbit" ? 12 : event.action === "pan" ? 50 : 8192;
      tail.x = clamp(tail.x + event.x, -limit, limit);
      tail.y = clamp(tail.y + event.y, -limit, limit);
      if (event.action === "pointer_move") tail.at = event.at;
    } else if (
      tail &&
      event.action === "distance" &&
      tail.action === "distance"
    ) {
      tail.distance = event.distance;
    } else if (event.action === "keys" && tail?.action === "keys") {
      tail.rates = event.rates;
      tail.dt = Math.min(0.1, tail.dt + event.dt);
    } else if (
      cameraQueue.length < 31 ||
      [
        "end",
        "reset",
        "mouselook",
        "state",
        "restore",
        "pointer_begin",
        "pointer_end",
        "pointer_chord",
      ].includes(event.action)
    )
      cameraQueue.push(event);
    posting ??= sendCamera();
    return posting;
  }
  // Closing the viewport can race an outstanding HTTP press. Retain only
  // its releases and serialize them before the next session's inputs.
  const closingCamera = [];
  function releases() {
    return cameraQueue.filter(
      (op) =>
        (op.action === "pointer_end" && !op.click) ||
        op.action === "end" ||
        (op.action === "mouselook" && !op.active),
    );
  }
  async function sendCamera() {
    try {
      while (closingCamera.length || (cameraQueue.length && interactive())) {
        const { scope, id, input } = closingCamera.shift() ?? {
          scope: key,
          id: generation,
          input: cameraQueue.splice(0, 32),
        };
        try {
          const hoverAtSend = hoverPoint;
          const result = await send("camera", { input }, scope);
          if (scope !== key || id !== generation) continue;
          if (Number.isFinite(result?.roll)) roll = result.roll;
          latestPose = result?.pose;
          // The pick is resolved on the render thread after pointer input.
          // Only use a later state reply at this exact display position.
          if (
            hoverPoint &&
            hoverAtSend === hoverPoint &&
            hovering &&
            !gesture &&
            !drag &&
            !mouselook &&
            result?.cursorAt &&
            input.some((o) => o.action !== "hover") &&
            Math.abs(result.cursorAt[0] - hoverPoint.x) < 1e-5 &&
            Math.abs(result.cursorAt[1] - hoverPoint.y) < 1e-5
          )
            worldCursor(result.worldCursor);
          for (const pointer of result?.pointers || []) resolvePress(pointer);
          for (const op of input)
            if (op.action === "pointer_end") pendingClicks.delete(op.token);
          // A newer toggle may have happened while this request was in flight.
          if (
            hasKeys() &&
            typeof result?.mouselook === "boolean" &&
            !cameraQueue.some((op) =>
              ["mouselook", "reset"].includes(op.action),
            )
          )
            updateMouselook(result.mouselook);
          if (typeof result?.preset === "string") preset = result.preset;
          if (
            result?.distance > 0 &&
            !cameraQueue.length &&
            !input.some(
              (o) => o.action === "distance" || o.action === "restore",
            )
          )
            distance = clamp(result.distance, 0.1, 512);
        } catch (e) {
          if (scope === key && id === generation) {
            picked.textContent = e.message;
            latestPose = undefined;
            cameraQueue = releases();
            // A rejected movement sample cannot leave a hold renewing
            // forever. Release its token once and drop any pending click.
            endCameraKeys();
            cancelPointers();
            updateMouselook(false);
          }
        }
      }
    } finally {
      posting = null;
    }
  }
  async function cameraPose() {
    if (!interactive()) return;
    const id = generation;
    // Keep the snapshot behind all camera input already awaiting delivery.
    await queue({ action: "state" });
    if (id === generation) return latestPose;
  }
  function resetLocal() {
    panX = panY = 0;
    focusOffset = [0, 0, 0];
    heading = 0;
    pitch = native ? 0.25 : 0.52;
    distance =
      document.getElementById("prefsCameraDistance")?.valueAsNumber ||
      (native ? 5.5 : 16);
  }
  function reset() {
    cancelPointers();
    endCameraKeys();
    leaveMouselook();
    resetLocal();
    queue({ action: "reset" });
    if (interactive() && !nativeInput() && Math.abs(distance - 5.5) > 0.001)
      queue({ action: "distance", distance });
    device?.draw();
  }
  document.addEventListener("cypher-reset-camera", reset);
  function cameraAction(action, value) {
    if (action === "state") return viewState();
    if (action === "pose") return cameraPose();
    if (!key) return;
    if (action === "reset") return reset();
    if (action === "roll" && hasKeys()) {
      roll = value;
      queue({ action, angle: value });
      return;
    }
    if (action === "focus") {
      if (interactive())
        queue({ action, x: clamp(value.x, 0, 1), y: clamp(value.y, 0, 1) });
      else if (!native) {
        const rect = canvas.getBoundingClientRect();
        pick(
          {
            clientX: rect.left + value.x * rect.width,
            clientY: rect.top + value.y * rect.height,
          },
          false,
          true,
        );
      }
      return;
    }
    if (action === "preset") {
      preset = value;
      resetLocal();
      heading = { Front: Math.PI, Side: Math.PI / 2 }[preset] || 0;
      queue({ action });
    } else if (action === "distance") {
      distance = clamp(value, 0.1, interactive() ? 512 : 75);
      queue({ action, distance });
    } else if (action === "orbit") {
      heading += value.x;
      pitch = clamp(pitch + value.y, 0.001, 1.57);
      queue({ action, x: value.x, y: value.y });
    } else if (action === "pan") {
      const { r, u } = camera();
      focusOffset = add(focusOffset, add(scale(r, value.x), scale(u, value.y)));
      panX += value.x;
      panY += value.y;
      queue({ action, x: value.x, y: value.y });
    } else if (action === "restore" || action === "above") {
      if (action === "above") {
        pitch = 1.57;
        heading = panX = panY = 0;
      } else {
        heading = value.yaw;
        pitch = clamp(value.pitch, -Math.PI / 2, Math.PI / 2);
        distance = clamp(value.distance, 0.1, interactive() ? 512 : 75);
        panX = clamp(value.panX ?? 0, -128, 128);
        panY = clamp(value.panY ?? 0, -128, 128);
      }
      const { r, u } = camera();
      focusOffset = add(scale(r, panX), scale(u, panY));
      const op = { action, yaw: heading, pitch, distance, x: panX, y: panY };
      if (action === "restore") {
        if (value.offset) op.offset = value.offset;
        if (Number.isFinite(value.roll)) op.roll = roll = value.roll;
      }
      queue(op);
    }
    device?.draw();
  }
  function zoom(delta, e = {}) {
    distance = clamp(
      distance * delta,
      interactive() ? 0.1 : 3,
      interactive() ? 512 : 75,
    );
    queue({
      action: "wheel",
      clicks: clamp((Math.log(delta) / Math.log(2)) * 4, -20, 20),
      ctrl: !!e.ctrlKey,
      shift: !!e.shiftKey,
    });
    device?.draw();
  }
  // Account for the letterboxing of the server's frame inside the canvas.
  function framePoint(e) {
    const rect = canvas.getBoundingClientRect(),
      aspect = canvas.width / canvas.height;
    const h = native ? Math.min(rect.height, rect.width / aspect) : rect.height,
      w = h * aspect;
    const x = 0.5 + (e.clientX - rect.left - rect.width / 2) / w,
      y = 0.5 + (e.clientY - rect.top - rect.height / 2) / h;
    return x >= 0 && x <= 1 && y >= 0 && y <= 1 ? { x, y, width: w } : null;
  }
  // The viewer decides what was pressed, using rendered depth and the
  // actual tag rectangles. A delayed result may only finish its own click.
  const pendingClicks = new Map();
  let gesture, keepTimer, deferredTap;
  // Native pointer_begin chooses between the primary action and the
  // resident/object menu immediately. Defer the first touch until we
  // know its intent so a pinch never presses the avatar underneath.
  function commitTap(menu = false) {
    if (!deferredTap) return;
    const { event, point } = deferredTap;
    deferredTap = null;
    beginPress(event, point, false, menu ? 2 : 0);
  }
  function beginPress(e, point, zoom = false, button = e.button) {
    const token = crypto.getRandomValues(new Uint32Array(1))[0] || 1;
    gesture = { token, zoom, pointer: e.pointerId, chord: false, walk: false };
    queue({
      action: "pointer_begin",
      token,
      x: point.x,
      y: point.y,
      hold:
        e.pointerType === "mouse" &&
        button === 0 &&
        !e.metaKey &&
        !e.altKey &&
        !e.ctrlKey &&
        !e.shiftKey,
      ctrl: e.ctrlKey,
      shift: e.shiftKey,
      button,
    });
    keepTimer = setInterval(() => {
      if (!gesture || gesture.token !== token || !key || document.hidden)
        return;
      if (!cameraQueue.some((op) => op.token === token))
        queue({ action: "pointer_keep", token });
    }, 450);
  }
  function endPress(event) {
    clearInterval(keepTimer);
    if (!gesture) return;
    const { token, chord } = gesture;
    gesture = null;
    mouseChord(false);
    if (event && !chord)
      pendingClicks.set(token, {
        event,
        menu: rightButton,
        region: current?.status?.region,
      });
    queue({ action: "pointer_end", token, click: !!event && !chord });
  }
  function resolvePress(reply) {
    if (reply.start) {
      if (gesture?.token === reply.token) {
        gesture.walk = reply.walk;
        if (gesture.chord && gesture.walk) mouseChord(true);
      }
      return;
    }
    const pending = pendingClicks.get(reply.token);
    pendingClicks.delete(reply.token);
    if (
      !reply.click ||
      !pending ||
      document.hidden ||
      document.activeElement !== canvas ||
      pending.region !== current?.status?.region
    )
      return;
    const { event, menu } = pending;
    if (reply.kind === "world") {
      if (menu && (drag || contextPick)) return;
      if (Object.hasOwn(reply, "point")) {
        // The desktop picked a posed surface exactly once. Never replace
        // an occluder, sky or vanished object with a box behind it.
        if (!reply.point) {
          select(null, "No surface at this point.");
          return;
        }
        // A valid native hit can be absent from the lightweight scene
        // (e.g. linked children or a distant root). Keep read-only actions
        // without assigning an unrelated preview target or treating it as land.
        const hit =
          reply.body ||
          (reply.blocked
            ? [
                reply.point,
                null,
                null,
                false,
                null,
                null,
                null,
                { readonly: true },
              ]
            : null);
        finishPick(event, menu, hit, reply.point, hit ? undefined : reply.site);
      } else pick(event, menu);
    } else if (reply.action === "Menu" && reply.id) {
      if (!drag) menuFor(event, null, [0, 0, 0], reply);
    } else if (reply.id && reply.action) residentAction(reply.action, reply);
  }
  function residentAction(action, { id, name, self }) {
    if (!id) return;
    if (action === "InstantMessage" && !self)
      document.dispatchEvent(
        new CustomEvent("cypher-im", { detail: { id, name: name || "" } }),
      );
    const intent = {
      OfferTeleport: "offer",
      RequestTeleport: "requestTeleport",
      History: "history",
      AddFriend: "friend",
      Block: "block",
    }[action];
    if (action === "Profile" || (intent && !self))
      document.dispatchEvent(
        new CustomEvent("cypher-resident-profile", {
          detail: intent ? { id, [intent]: true } : { id },
        }),
      );
  }
  function capturePointer(e) {
    try {
      canvas.setPointerCapture(e.pointerId);
      return true;
    } catch {
      // The pointer vanished or the browser installed pointer lock.
      return false;
    }
  }
  function freePointer(id) {
    if (id != null && canvas.hasPointerCapture(id))
      canvas.releasePointerCapture(id);
  }
  function cancelPointers() {
    // App::drop_clicks and on_left_release on focus loss. Native results
    // already in transit must not activate a prim behind another window.
    pendingClicks.clear();
    finishTool();
    // In particular, a queued pointer_keep can start a native object hold.
    // Never initiate the hold when focus has already moved elsewhere.
    const unsent = new Set();
    cameraQueue = cameraQueue.filter((op) => {
      if (op.action === "pointer_begin") unsent.add(op.token);
      if (unsent.has(op.token)) return false;
      if (op.action === "pointer_end") op.click = false;
      return !["pointer_move", "pointer_keep", "pointer_chord"].includes(
        op.action,
      );
    });
    for (const id of touchPoints.keys()) freePointer(id);
    touchPoints.clear();
    pinch = null;
  }
  function finishTool(keepCapture = false) {
    const id = drag?.[2] ?? gesture?.pointer;
    if (dragLock) {
      dragLock = null;
      if (!mouselook && document.pointerLockElement === canvas)
        document.exitPointerLock();
    }
    endPress();
    if (altTool) queue({ action: "end" });
    altTool = rightButton = false;
    drag = start = deferredTap = null;
    cameraCursor(null);
    clearTimeout(pressTimer);
    if (!keepCapture) {
      touchPoints.delete(id);
      freePointer(id);
    }
  }
  function aimCentre(e) {
    if (objectView || e.altKey) cameraAction("focus", { x: 0.5, y: 0.5 });
    else pickCentre(false);
  }
  canvas.oncontextmenu = (e) => e.preventDefault();
  canvas.onpointerdown = (e) => {
    forgetCursor();
    if (!key || ![0, 1, 2].includes(e.button)) return;
    if (buildPick !== null) {
      const create = buildPick;
      attach.pickBuild(null);
      e.preventDefault();
      if (e.button === 0) dispatchBuild(framePoint(e), create);
      return;
    }
    canvas.focus({ preventScroll: true });
    closeMenu();
    clearTimeout(pressTimer);
    // Pointer lock fixes client coordinates at the previous cursor position
    // and forbids pointer capture. Aim down the centre of the rendered frame.
    if (mouselook && nativeInput() && e.button === 2) {
      if (e.altKey) {
        if (hostSetting("mouselook_alt_right_menu")) {
          release();
          leaveMouselook();
          pickCentre(true);
        }
      } else if (!gesture) {
        if (document.pointerLockElement !== canvas && !capturePointer(e))
          return;
        beginPress(e, { x: 0.5, y: 0.5 }, true);
      }
      return;
    }
    const lockedToView = document.pointerLockElement === canvas;
    if (
      lockedToView ||
      (mouselook && nativeInput() && e.pointerType === "mouse")
    ) {
      if (e.button === 0) aimCentre(e);
      if (e.button === 2) {
        release();
        leaveMouselook();
        pickCentre(true);
      }
      return;
    }
    const finger = e.pointerType === "touch";
    if (drag && (!finger || !touchPoints.has(drag[2]))) return;
    if (!finger && touchPoints.size) return;
    const point = framePoint(e);
    if ((!point && !touchPoints.size) || !capturePointer(e)) return;
    if (finger) {
      touchPoints.set(e.pointerId, [e.clientX, e.clientY]);
      if (touchPoints.size >= 2) {
        // Keep both fingers captured across the viewport boundary.
        finishTool(true);
        pinch = touchPoints.size === 2 ? touchGeometry() : null;
        return;
      }
    }
    start = [e.clientX, e.clientY];
    drag = [...start, e.pointerId, e.button];
    rightButton = e.button === 2;
    if (finger && mouselook && nativeInput()) {
      // A stationary hold is the native right-button zoom. Swiping turns
      // the view, while a deliberate tap aims at the crosshair.
      pressTimer = setTimeout(() => {
        if (!start || drag?.[2] !== e.pointerId || !mouselook || !nativeInput())
          return;
        start = null;
        beginPress(e, { x: 0.5, y: 0.5 }, true, 2);
      }, 550);
      return;
    }
    const focus = e.altKey || (objectView && e.button === 0);
    altTool = !rightButton && (focus || e.button === 1);
    if (altTool) {
      e.preventDefault();
      cameraCursor(e);
      if (focus) {
        if (interactive()) queue({ action: "focus", x: point.x, y: point.y });
        else if (!native) pick(e, false, true);
      }
      queue({ action: "begin" });
    }
    if (!altTool && nativeInput() && !mouselook) {
      if (finger) deferredTap = { event: e, point };
      else beginPress(e, point);
    }
    if (e.pointerType === "touch" && !altTool)
      pressTimer = setTimeout(() => {
        if (!start || drag?.[2] !== e.pointerId || !key) return;
        release();
        commitTap(true);
        if (gesture) {
          rightButton = true;
          endPress(e);
        } else pick(e, true);
        finishTool();
      }, 550);
  };
  function touchGeometry() {
    const [a, b] = touchPoints.values();
    return {
      x: (a[0] + b[0]) / 2,
      y: (a[1] + b[1]) / 2,
      d: Math.max(2, Math.hypot(a[0] - b[0], a[1] - b[1])),
    };
  }
  let lastHover = -Infinity,
    hoverTimer,
    cursorTimer,
    cursorRetry,
    hoverPoint,
    hovering = false;
  function worldCursor(kind) {
    canvas.classList.toggle("canTouch", kind === "touch");
    if (
      [
        "sit",
        "buy",
        "pay",
        "open",
        "play",
        "pause",
        "media",
        "zoom",
        "grab",
      ].includes(kind)
    ) {
      if (canvas.dataset.worldCursor !== kind)
        canvas.dataset.worldCursor = kind;
    } else if (canvas.dataset.worldCursor) delete canvas.dataset.worldCursor;
  }
  function forgetCursor() {
    clearTimeout(cursorTimer);
    clearTimeout(cursorRetry);
    hoverPoint = null;
    worldCursor(null);
  }
  function leaveHover() {
    clearTimeout(hoverTimer);
    forgetCursor();
    if (hovering && current?.status?.camera_hover_leave)
      queue({ action: "hover", away: true });
    hovering = false;
  }
  canvas.onpointerleave = leaveHover;
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) leaveHover();
  });
  window.addEventListener("blur", leaveHover);
  // Keep the final position too. A fast move followed by a stationary
  // pointer over a nameplate must still trigger its native hover state.
  function hoverAt(p) {
    clearTimeout(hoverTimer);
    forgetCursor();
    if (!p) return leaveHover();
    const id = generation;
    const send = () => {
      if (
        id !== generation ||
        !nativeInput() ||
        gesture ||
        drag ||
        mouselook ||
        document.hidden
      )
        return;
      lastHover = performance.now();
      hovering = true;
      hoverPoint = p;
      queue({ action: "hover", x: p.x, y: p.y });
      if (current?.status?.camera_cursor) {
        const settle = () => {
          if (
            hoverPoint === p &&
            id === generation &&
            nativeInput() &&
            !gesture &&
            !drag &&
            !mouselook &&
            !document.hidden
          )
            queue({ action: "state" });
        };
        cursorTimer = setTimeout(settle, 145);
        // The first GPU query may still be in flight on a saturated host.
        cursorRetry = setTimeout(settle, 550);
      }
    };
    const wait = 80 - (performance.now() - lastHover);
    if (wait <= 0) send();
    else hoverTimer = setTimeout(send, wait);
  }
  canvas.onpointermove = (e) => {
    // A mouse reports only the final release as pointerup. End steering,
    // orbit or zoom as soon as its initiating button is released, even
    // while the other button remains down (App::on_left_release).
    if (e.pointerType === "mouse") {
      const button =
        drag?.[2] === e.pointerId
          ? drag[3]
          : gesture?.zoom && gesture.pointer === e.pointerId
            ? 2
            : null;
      if (button !== null && !(e.buttons & [1, 4, 2][button])) {
        finishTool();
        return;
      }
    }
    if (e.pointerType === "mouse" && (altTool || e.altKey || objectView))
      cameraCursor(e);
    // A single coalesced position is enough for the viewer's head and eye
    // tracking. No continuous idle polling, clicks or forwarding over windows.
    if (
      nativeInput() &&
      !gesture &&
      !drag &&
      !mouselook &&
      !e.buttons &&
      e.pointerType === "mouse" &&
      !document.hidden
    )
      hoverAt(e.altKey || e.ctrlKey || e.shiftKey || objectView || altTool ? null : framePoint(e));
    if (
      mouselook &&
      hasKeys() &&
      !e.altKey &&
      !drag &&
      e.pointerType === "mouse" &&
      document.activeElement === canvas
    ) {
      const sensitivity =
        document.getElementById("prefsSensitivity")?.valueAsNumber || 1;
      const sign = document.getElementById("prefsInvertY")?.checked ? -1 : 1;
      if (e.movementX || e.movementY)
        queue({
          action: "look",
          x: e.movementX,
          y: e.movementY * sign,
          sensitivity,
        });
      return;
    }
    if (touchPoints.has(e.pointerId)) {
      touchPoints.set(e.pointerId, [e.clientX, e.clientY]);
      if (pinch && touchPoints.size === 2) {
        const next = touchGeometry(),
          factor = distance / Math.max(canvas.clientHeight, 1);
        zoom(pinch.d / next.d);
        if (!mouselook)
          cameraAction("pan", {
            x: (pinch.x - next.x) * factor,
            y: (next.y - pinch.y) * factor,
          });
        pinch = next;
        return;
      }
    }
    if (!drag || drag[2] !== e.pointerId) return;
    // Pointer Events reports a second mouse button as a move, not a
    // second pointerdown. Do not walk over an object just because both
    // buttons were held. Wait for the viewer to classify the press.
    if (gesture && e.pointerType === "mouse") {
      const chord = (e.buttons & 3) === 3;
      if (chord !== gesture.chord) {
        gesture.chord = chord;
        start = null;
        mouseChord(chord && gesture.walk);
      }
    }
    if (start && Math.hypot(e.clientX - start[0], e.clientY - start[1]) < 5)
      return;
    start = null;
    clearTimeout(pressTimer);
    commitTap();
    const sensitivity =
      document.getElementById("prefsSensitivity")?.valueAsNumber || 1;
    const sign = document.getElementById("prefsInvertY")?.checked ? -1 : 1;
    const relative = dragLock?.active && document.pointerLockElement === canvas;
    const dx = relative ? e.movementX : e.clientX - drag[0],
      dy = (relative ? e.movementY : e.clientY - drag[1]) * sign;
    if (!relative && (altTool || gesture?.walk || rightButton) && (dx || dy))
      requestDragLock(e);
    const width = clamp(framePoint(e)?.width || canvas.clientWidth, 1, 16384);
    if (mouselook && nativeInput() && e.pointerType === "touch") {
      if (dx || dy) queue({ action: "look", x: dx, y: dy, sensitivity });
    } else if (altTool) {
      const middle = drag[3] === 1,
        ctrl = middle || e.ctrlKey,
        shift = middle || e.shiftKey;
      if (interactive()) {
        queue({
          action: "drag",
          x: dx,
          y: dy,
          width,
          sensitivity,
          ctrl,
          shift,
        });
      } else if (ctrl && shift) {
        cameraAction("pan", {
          x: (-dx * distance * 3) / width,
          y: (dy * distance * 3) / width,
        });
      } else {
        cameraAction("orbit", {
          x: ((-dx * 2 * Math.PI) / width) * sensitivity,
          y: ctrl ? ((dy * 2 * Math.PI) / width) * sensitivity : 0,
        });
        if (!ctrl) zoom(Math.exp(dy * 0.01 * sensitivity));
      }
    } else if (gesture) {
      const at = relative ? null : framePoint(e);
      if (dx || dy)
        queue({
          action: "pointer_move",
          token: gesture.token,
          at: at ? [at.x, at.y] : null,
          ctrl: e.ctrlKey,
          shift: e.shiftKey,
          x: dx,
          y: dy,
          width,
        });
    } else
      cameraAction("orbit", {
        x: dx * 0.0042 * sensitivity,
        y: dy * 0.0042 * sensitivity,
      });
    drag = [e.clientX, e.clientY, e.pointerId, drag[3]];
  };
  canvas.onpointerup = (e) => {
    if (gesture?.zoom && gesture.pointer === e.pointerId) {
      finishTool();
      return;
    }
    if (touchPoints.delete(e.pointerId))
      pinch = touchPoints.size === 2 ? touchGeometry() : null;
    if (drag?.[2] !== e.pointerId) return;
    if (
      start &&
      !altTool &&
      Math.hypot(e.clientX - start[0], e.clientY - start[1]) < 5
    ) {
      commitTap();
      if (mouselook && nativeInput() && e.pointerType === "touch") aimCentre(e);
      else if (gesture) {
        if (rightButton) release();
        endPress(e);
      } else if (rightButton) {
        release();
        // Windows sends contextmenu after pointerup. Let that event finish
        // before opening a pie directly beneath the cursor.
        const id = generation;
        requestAnimationFrame(() => {
          if (
            id === generation &&
            key &&
            !drag &&
            document.activeElement === canvas
          )
            pick(e, true);
        });
      } else pick(e);
    }
    finishTool();
  };
  canvas.onpointercancel = canvas.onlostpointercapture = (e) => {
    // Installing pointer lock itself relinquishes ordinary capture.
    if (
      e.type === "lostpointercapture" &&
      dragLock?.id === e.pointerId &&
      document.pointerLockElement === canvas
    )
      return;
    if (
      touchPoints.has(e.pointerId) ||
      drag?.[2] === e.pointerId ||
      gesture?.pointer === e.pointerId
    )
      cancelPointers();
  };
  canvas.onwheel = (e) => {
    e.preventDefault();
    if (document.getElementById("prefsWheelOff")?.checked) return;
    const speed = document.getElementById("prefsZoomSpeed")?.valueAsNumber || 1;
    zoom(2 ** (Math.sign(e.deltaY) * 0.25 * speed), e);
  };
  canvas.onwebglcontextlost = (e) => {
    e.preventDefault();
    device = null;
  };
  const capture = container.querySelector("[data-camera=capture]");
  const stream = native
    ? hostStream(
        canvas,
        () => ({
          yaw: heading % (2 * Math.PI),
          pitch: clamp(pitch, 0, 1.58),
          distance: clamp(distance, 3, 75),
        }),
        label,
        capture,
        nativeInput,
      )
    : null;
  capture.onclick = () => {
    if ((!device && !native) || !key || capture.disabled) return;
    const id = generation;
    // Read during this draw. WebGL can discard the buffer after presentation.
    device?.draw();
    canvas.toBlob(
      (blob) => {
        if (id !== generation || !blob) return;
        usePreview(blob);
        capture.textContent = "Preview saved";
        setTimeout(() => {
          capture.textContent = "Use as card preview";
        }, 1600);
      },
      "image/webp",
      0.9,
    );
  };
  container.querySelector("[data-camera=reset]").onclick = reset;
  container.querySelector("[data-camera=above]").onclick = () =>
    cameraAction("above");
  container.querySelector("[data-camera=near]").onclick = () => zoom(0.8);
  container.querySelector("[data-camera=far]").onclick = () => zoom(1.25);
  container.querySelector("[data-camera=expand]").onclick = async () => {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await container.requestFullscreen();
    } catch {
      container.classList.toggle("expanded");
    }
  };
  new ResizeObserver(() => {
    if (key) device?.draw();
  }).observe(canvas);
  let generation = 0;
  async function poll(id) {
    if (!key || id !== generation) return;
    try {
      if (!native && !device) {
        pending ||= graphics.create(canvas, camera, renderer).finally(() => {
          pending = null;
        });
        device = await pending;
        if (id !== generation) return;
      }
      const data = await read();
      if (id !== generation) return;
      const before = performance.now();
      data.objects = data.objects
        .filter((b) => b[3] || b[4]?.[3] !== 0)
        .slice(0, graphics.settings().objects);
      snapshot = data;
      if (contextPick?.body) {
        const old = contextPick.body;
        if (
          !old[7] &&
          (old[5] || old[6]) &&
          !data.objects.some(
            (b) => (!old[5] || b[5] === old[5]) && (!old[6] || b[6] === old[6]),
          )
        )
          closeMenu();
      }
      if (
        selected &&
        !selected.startsWith("surface:") &&
        !data.objects.some((b) => b[5] === selected)
      )
        select(null);
      if (native) {
        timer = setTimeout(() => poll(id), 650);
        return;
      }
      const m = mesh(data);
      device.update(m);
      graphics.sample(performance.now() - before);
      capture.disabled = false;
      label.textContent =
        data.objects.length +
        " / " +
        data.nearby +
        " nearby shapes · " +
        m.people +
        " other avatars · " +
        (m.surfaces ? "Terrain" : "Awaiting terrain") +
        " · " +
        data.origin.map((v) => v.toFixed(1)).join(" / ");
    } catch (e) {
      if (id !== generation) return;
      clearInteraction();
      snapshot = null;
      select(null);
      capture.disabled = true;
      device?.update(null);
      label.textContent = e.message;
    }
    if (id === generation)
      timer = setTimeout(() => poll(id), graphics.settings().delay);
  }
  function attach(next) {
    last = next;
    if (document.hidden) next = "";
    if (key === next) return;
    forgetCursor();
    clearInteraction();
    setObjectView(false);
    snapshot = null;
    select(null);
    drag = null;
    start = null;
    if (key && posting) {
      const input = releases();
      if (input.length)
        closingCamera.push({ scope: key, id: generation, input });
    }
    cameraQueue = [];
    stream?.stop();
    latestPose = undefined;
    key = next;
    objectButton.disabled = !key || (native && !interactive());
    updateMouselook(false);
    clearTimeout(timer);
    generation++;
    capture.disabled = true;
    device?.update(null);
    if (!key) {
      container.classList.remove("expanded");
      if (document.fullscreenElement === container)
        document.exitFullscreen().catch(() => {});
      return;
    }
    resetLocal();
    queue({ action: "state" });
    label.textContent = "Reading scene…";
    stream?.start(key);
    poll(generation);
  }
  document.addEventListener("visibilitychange", () => attach(last || ""));
  attach.pickBuild = (create) => {
    buildPick = null;
    delete canvas.dataset.buildPick;
    if (create === null) return true;
    if (!key || !native || !interactive() || !snapshot || mouselook)
      return false;
    cancelPointers();
    buildPick = !!create;
    canvas.dataset.buildPick = create ? "create" : "edit";
    return true;
  };
  attach.captureFrame = () => {
    if (!key || capture.disabled || (!device && !native)) return;
    device?.draw();
    return canvas;
  };
  // Quick Chat deliberately handles only the navigation block; letters
  // and modifier chords stay available to the text editor. A blur releases
  // only keys that originated in that field, never a later canvas press.
  attach.chatArrow = (e) => {
    if (!e) {
      lastTap = null;
      let changed = false;
      for (const code of motion.keys())
        if (code.startsWith("chat:")) changed = motion.delete(code) || changed;
      if (changed) keyboardMotion();
      return changed;
    }
    const code = "chat:" + e.code;
    if (e.type === "keyup") {
      if (!motion.delete(code)) return false;
      keyboardMotion();
      return true;
    }
    if (
      e.type !== "keydown" ||
      !interactive() ||
      !key ||
      !snapshot ||
      document.hidden ||
      e.isComposing ||
      e.ctrlKey ||
      e.altKey ||
      e.metaKey ||
      !document.getElementById("keys").checked ||
      !document.getElementById("quickChat")?.contains(document.activeElement) ||
      ![
        "ArrowUp",
        "ArrowDown",
        "ArrowLeft",
        "ArrowRight",
        "PageUp",
        "PageDown",
      ].includes(e.code)
    )
      return false;
    const action = window.cypherMovementKey?.(e.code, e);
    if (!action || action === "stop") return false;
    if (!e.repeat && !motion.has(code)) {
      pressMotion(code, binding(e, action));
    }
    return true;
  };
  attach.camera = cameraAction;
  const pad = {};
  attach.inMouselook = () => mouselook;
  attach.gamepad = (action, degrees) => {
    if (!action) {
      if (held?.source === pad) release();
      return;
    }
    if (
      !key ||
      !snapshot ||
      motion.size ||
      (held && held.source !== pad) ||
      document.activeElement !== canvas ||
      document.hidden
    )
      return false;
    if (action === "look") {
      if (
        !mouselook ||
        !hasKeys() ||
        !Number.isFinite(degrees?.x) ||
        !Number.isFinite(degrees?.y)
      )
        return false;
      queue({ action: "look", x: degrees.x, y: degrees.y, sensitivity: 1 });
      return true;
    }
    drive(action, pad, degrees);
    return held?.source === pad;
  };
  attach.heading = () => (key ? displayedHeading() : null);
  attach.mapView = () => (key && interactive() ? stream?.view() : null);
  return attach;
}
