// Waypoint sets default to this device. The worker only receives an explicitly
// confirmed walk or teleport. Editing the preview never moves the avatar.
function createPathing(command, notice) {
  const root = document.getElementById("pathing");
  root.innerHTML = `
<div class="pathRow"><select id="pathSet" aria-label="Waypoint set"></select><button id="pathNew">New</button><button id="pathRename">Rename</button><button id="pathDelete">Delete</button></div>
<details id="pathHost">
  <summary>Host copies</summary>
  <div class="pathRow"><select id="pathLibrary" aria-label="Host copy"></select><button id="pathImport">Copy to device</button><button id="pathRemove">Delete</button></div>
  <div class="pathRow"><button id="pathSave">Save current to host</button><button id="pathRefresh">Refresh</button></div>
  <small id="pathStorage" role="status"></small>
</details>
<div id="pathWalk" class="pathRow">
  <span id="pathProgress" role="status"></span>
  <button id="pathStart" disabled>Start…</button>
  <button id="pathStop" class="danger" disabled>Stop</button>
</div>
<dialog id="pathConfirm" aria-labelledby="pathSummary" aria-describedby="pathLimits">
  <h2 id="pathSummary"></h2>
  <p id="pathLimits">The avatar walks on the ground, ignores waypoint height and tries short detours around visible obstacles. The walk continues after you close this page. Manual movement, a blocked path or the 10-minute limit stops it.</p>
  <div class="pathRow"><button id="pathCancel" autofocus>Cancel</button><button class="primary" id="pathAccept">Start walking</button></div>
</dialog>
<canvas id="pathView" aria-label="Waypoint preview in 3D. Drag to orbit, scroll to zoom or click a waypoint."></canvas>
<div class="pathRow"><span id="pathInfo"></span><button id="pathFit">Fit</button></div>
<small id="pathScale"></small>
<div id="pathList" aria-label="Waypoints"></div>
<div class="pathRow"><button id="pathHere">Add current</button><button id="pathMap">World map</button><button id="pathGo">Teleport…</button></div>
<form id="pathForm">
<label>Region<input name="region" maxlength="64" required></label>
<label>Label<input name="label" maxlength="48" placeholder="Optional"></label>
<div class="pathRow">${["X", "Y", "Z"].map((k, i) => "<label>" + k + '<input type="number" name="' + k + '" min="0" max="' + (i === 2 ? 4096 : 255.99) + '" step="0.01" required></label>').join("")}</div>
<div class="pathRow"><button id="pathAdd" type="submit">Add waypoint</button><button id="pathApply" type="submit">Update selected</button></div>
</form>
<small>Saved on this device · Drag to orbit, scroll to zoom</small>`;
  const el = (id) => root.querySelector("#path" + id),
    canvas = el("View"),
    ctx = canvas.getContext("2d"),
    form = el("Form"),
    field = (k) => form.elements.namedItem(k);
  let key = "",
    sets = [],
    index = 0,
    row = -1,
    status,
    visible = false,
    yaw = -0.42,
    tilt = 0.87,
    zoom = 1,
    hits = [],
    drag = null,
    session,
    walk,
    pending,
    reported;
  const points = () => sets[index].points;
  const same = (a, b) => a.toLowerCase() === b.toLowerCase();
  const grid = (g) =>
    Array.isArray(g) &&
    g.length === 2 &&
    g.every((n) => Number.isInteger(n) && n >= 0 && n <= 65535);
  const valid = (p) =>
    typeof p?.region === "string" &&
    p.region.trim() &&
    p.region.length <= 64 &&
    Array.isArray(p.position) &&
    p.position.length === 3 &&
    p.position.every(
      (v, i) => Number.isFinite(v) && v >= 0 && (i === 2 ? v <= 4096 : v < 256),
    );
  // A running plan belongs to the session. Editing the local set, closing
  // this window or reconnecting this browser never submits another walk.
  const confirmWalk = el("Confirm");
  let prepared;
  const sameCell = (a, b) => a[0] === b[0] && a[1] === b[1];
  const gap = (a, b) => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]);
  const stamp = () =>
    JSON.stringify([
      session,
      key,
      status?.grid,
      status?.region,
      index,
      sets[index],
    ]);
  function walkIssue() {
    if (!session || !["in_world", "demo"].includes(status?.phase) || !walk)
      return "Walking unavailable";
    if (status.flying) return "Land before walking";
    if (status.moving || status.travel === "Teleport requested")
      return "Wait for movement to finish";
    if (!points().length) return "Choose a path to walk";
    if (points().length > 32) return "Walk up to 32 waypoints at once";
    if (!status.region || !grid(status.grid))
      return "Current region unavailable";
    let prev = status.grid;
    for (const p of points()) {
      const home = same(p.region.trim(), status.region.trim());
      const cell = home ? status.grid : p.grid;
      if (
        home &&
        p.grid !== undefined &&
        (!grid(p.grid) || !sameCell(p.grid, status.grid))
      )
        return "Waypoint does not match the current region";
      if (!home && grid(cell) && sameCell(cell, status.grid))
        return "Check the current region name";
      if (grid(prev) && grid(cell) && gap(prev, cell) > 1)
        return "Add a waypoint in each adjoining region";
      prev = cell;
    }
    return "";
  }
  function refreshWalk() {
    const issue = walkIssue();
    const active = Boolean(walk?.active);
    el("Start").disabled = Boolean(pending || active || issue);
    el("Stop").disabled = !active || pending?.op === "stop";
    el("Go").disabled = row < 0 || active || Boolean(pending);
    if ((!visible || active || issue) && confirmWalk.open) confirmWalk.close();
    const message =
      pending?.op === "stop"
        ? "Stopping…"
        : active
          ? (walk.crossing
              ? "Crossing region"
              : walk.detour
                ? "Detour"
                : "Walking") +
            " · waypoint " +
            walk.current +
            " of " +
            walk.total
          : pending
            ? pending.op === "map"
              ? "Checking regions…"
              : "Starting…"
            : issue || walk?.reason || "Walk this path once";
    if (el("Progress").textContent !== message)
      el("Progress").textContent = message;
  }
  async function run(op, data) {
    const request = { op };
    pending = request;
    refreshWalk();
    try {
      const result = await command(op, data);
      if (pending !== request) return;
      walk =
        result.route ??
        (op === "stop" ? { active: false, reason: "Stopped" } : walk);
    } catch (e) {
      if (pending === request) notice(e.message);
    } finally {
      if (pending === request) {
        pending = null;
        refreshWalk();
      }
    }
  }
  // Map replies arrive asynchronously. Never carry a map result or a
  // confirmation across a profile switch, edit or change of current region.
  el("Start").onclick = async () => {
    if (!visible || pending || walk?.active || walkIssue()) return;
    const token = { op: "map" },
      initial = stamp(),
      set = sets[index];
    const current = () =>
      pending === token &&
      visible &&
      stamp() === initial &&
      !walk?.active &&
      !walkIssue();
    pending = token;
    refreshWalk();
    prepared = null;
    const verified = [],
      regions = new Map();
    let previous = status.grid;
    try {
      for (const p of set.points) {
        const name = p.region.trim(),
          norm = name.toLowerCase();
        let cell = p.grid;
        if (!same(name, status.region.trim())) {
          let match = regions.get(norm);
          if (!match) {
            const lookup = grid(cell) ? { center: cell } : { query: name };
            for (let attempt = 0; attempt < 5 && !match; attempt++) {
              if (attempt)
                await new Promise((resolve) => setTimeout(resolve, 450));
              if (!current()) return;
              const result = await command("map", {
                ...lookup,
                refresh: attempt < 2,
              });
              if (!current()) return;
              match = [...result.cells, ...result.results].find(
                (r) => same(r.name, name) && grid(r.grid),
              );
            }
            if (!match?.allowed)
              throw Error(
                "Check region access on the World Map for " + name + ".",
              );
            regions.set(norm, match);
          }
          if (
            cell !== undefined &&
            (!grid(cell) || !sameCell(cell, match.grid))
          )
            throw Error("Waypoint region changed. Check the World Map.");
          cell = match.grid;
          if (sameCell(cell, status.grid))
            throw Error("Check the current region name.");
        }
        if (gap(previous, cell ?? status.grid) > 1)
          throw Error("Add a waypoint in each adjoining region.");
        previous = cell ?? status.grid;
        verified.push({
          region: name,
          grid: cell,
          position: p.position.slice(),
        });
      }
      if (!current()) return;
      prepared = { stamp: initial, data: { points: verified } };
      if (regions.size) prepared.data.cross_regions = true;
      const count = verified.length;
      el("Summary").textContent =
        "Walk “" +
        set.name +
        "” once (" +
        count +
        (count === 1 ? " waypoint" : " waypoints") +
        ")? " +
        (regions.size
          ? "Cross on foot from " +
            status.region +
            " into " +
            Array.from(regions.values(), (r) => r.name).join(", ") +
            ". No teleports."
          : "Stay in " + status.region + ".");
      confirmWalk.showModal();
    } catch (e) {
      if (current()) notice(e.message);
    } finally {
      if (pending === token) {
        pending = null;
        refreshWalk();
      }
    }
  };
  el("Cancel").onclick = () => confirmWalk.close();
  el("Accept").onclick = () => {
    if (!confirmWalk.open) return;
    confirmWalk.close();
    if (
      !visible ||
      pending ||
      walk?.active ||
      walkIssue() ||
      prepared?.stamp !== stamp()
    )
      return;
    run("route", prepared.data);
    prepared = null;
  };
  el("Stop").onclick = () => {
    if (visible && walk?.active && pending?.op !== "stop") run("stop");
  };
  // Device sets never sync automatically. A host copy is a snapshot, scoped
  // by the worker to the active avatar. Saving or loading never starts a walk.
  const host = el("Host"),
    library = el("Library");
  let stored, reading;
  const connected = () =>
    session && ["in_world", "demo"].includes(status?.phase);
  const currentCopy = () => stored?.routes[library.selectedIndex];
  const validText = (s, limit) =>
    typeof s === "string" &&
    s.length <= limit &&
    !/[\u0000-\u001f\u007f\ud800-\udfff]/u.test(s);
  const named = (s) => validText(s, 64) && s.trim();
  const hostSet = (s) =>
    named(s?.name) &&
    Object.keys(s).length === 2 &&
    Array.isArray(s.points) &&
    s.points.length > 0 &&
    s.points.length <= 32 &&
    s.points.every(
      (p) =>
        valid(p) &&
        named(p.region) &&
        Object.keys(p).every((k) =>
          ["region", "position", "grid", "label"].includes(k),
        ) &&
        (p.grid === undefined || grid(p.grid)) &&
        (p.label === undefined || validText(p.label, 48)),
    );
  function refreshStorage() {
    const ready = connected() && !reading;
    el("Refresh").disabled = !ready;
    library.disabled =
      el("Import").disabled =
      el("Remove").disabled =
        !ready || !currentCopy();
    el("Save").disabled = !ready || !stored || !hostSet(sets[index]);
    if (!connected())
      el("Storage").textContent = "Connect an avatar to use host copies.";
  }
  function closeStorage() {
    stored = reading = null;
    host.open = false;
    library.replaceChildren();
    el("Storage").textContent = "";
    refreshStorage();
  }
  async function requestCopies(action, changes = {}) {
    if (!visible || !host.open || !connected() || reading) return;
    const token = {};
    reading = token;
    refreshStorage();
    el("Storage").textContent = "Working…";
    try {
      const result = await command("routes", {
        action,
        ...(action === "list" ? {} : { revision: stored.revision }),
        ...changes,
      });
      if (reading !== token) return;
      if (
        !Array.isArray(result?.routes) ||
        result.routes.length > 32 ||
        !result.routes.every(hostSet) ||
        typeof result.revision !== "string"
      )
        throw Error("Unexpected host response.");
      stored = result;
      library.replaceChildren(
        ...stored.routes.map((s, i) => new Option(s.name, i)),
      );
      if (changes.route)
        library.selectedIndex = stored.routes.findIndex(
          (s) => s.name === changes.route.name,
        );
      el("Storage").textContent =
        action === "save"
          ? "Saved a copy on the host."
          : action === "delete"
            ? "Removed the host copy."
            : stored.routes.length
              ? "Copy a set to this device to edit or walk it."
              : "No host copies. Save a set with 1–32 waypoints.";
    } catch (err) {
      if (reading !== token) return;
      stored = null;
      library.replaceChildren();
      el("Storage").textContent = err.message || "Could not load host copies.";
    } finally {
      if (reading === token) {
        reading = null;
        refreshStorage();
      }
    }
  }
  host.ontoggle = () => (host.open ? requestCopies("list") : closeStorage());
  el("Refresh").onclick = () => requestCopies("list");
  el("Save").onclick = () => {
    if (!stored || !hostSet(sets[index])) return;
    const route = sets[index];
    const replace = stored.routes.some((s) =>
      same(s.name.trim(), route.name.trim()),
    );
    if (
      confirm(
        (replace ? "Replace the host copy of “" : "Save a copy of “") +
          route.name +
          "” on the host for this avatar?",
      )
    )
      requestCopies("save", { route });
  };
  el("Import").onclick = () => {
    const copy = currentCopy();
    if (!copy || !visible || !host.open || reading || !connected()) return;
    let name = copy.name;
    if (sets.some((s) => same(name, s.name))) {
      name = prompt("Choose a new name for the local copy", name)?.trim();
      if (!name) return;
      if (!named(name) || sets.some((s) => same(name, s.name))) {
        el("Storage").textContent = "Choose a unique name up to 64 characters.";
        return;
      }
    }
    index = sets.push({ name, points: structuredClone(copy.points) }) - 1;
    persist();
    zoom = 1;
    choose(points().length - 1);
    el("Storage").textContent = "Copied to the local list.";
  };
  el("Remove").onclick = () => {
    const copy = currentCopy();
    if (copy && confirm("Delete only the host copy of “" + copy.name + "”?"))
      requestCopies("delete", { routeName: copy.name });
  };
  function persist() {
    try {
      localStorage.setItem(key, JSON.stringify(sets));
    } catch {
      notice("Device storage unavailable. Changes are temporary.");
    }
  }
  function fill(p) {
    field("region").value = p?.region ?? "";
    field("label").value = p?.label ?? "";
    ["X", "Y", "Z"].forEach(
      (k, i) => (field(k).value = p?.position?.[i] ?? [128, 128, 30][i]),
    );
  }
  function newSet() {
    return { name: "Waypoints", points: [] };
  }
  function choose(i) {
    row = i;
    fill(points()[row] ?? status);
    render();
  }
  function render() {
    if (confirmWalk.open) confirmWalk.close();
    el("Set").replaceChildren(
      ...sets.map((s, i) => new Option(s.name, i, false, i === index)),
    );
    el("Apply").disabled = row < 0;
    refreshWalk();
    refreshStorage();
    const list = el("List");
    list.replaceChildren();
    if (!points().length)
      list.textContent =
        "Add your position, pick a destination on the map or enter coordinates below.";
    points().forEach((p, i) => {
      const wrap = document.createElement("div");
      wrap.className = "pathRow";
      function action(text, title, fn, disabled = false) {
        const b = document.createElement("button");
        b.type = "button";
        b.textContent = text;
        b.title = title;
        b.ariaLabel = title;
        b.disabled = disabled;
        b.onclick = fn;
        wrap.append(b);
        return b;
      }
      const label =
        i +
        1 +
        ". " +
        (p.label ? p.label + " · " : "") +
        p.region +
        "  " +
        p.position.join(", ");
      const item = action(label, label, () => choose(i));
      item.setAttribute("aria-pressed", i === row);
      function move(j) {
        const a = points();
        [a[i], a[j]] = [a[j], a[i]];
        persist();
        choose(j);
      }
      action("↑", "Move up", () => move(i - 1), i === 0);
      action("↓", "Move down", () => move(i + 1), i === points().length - 1);
      action("×", "Remove waypoint", () => {
        points().splice(i, 1);
        persist();
        choose(Math.min(i, points().length - 1));
      });
      list.append(wrap);
    });
    const active = list.querySelector('[aria-pressed="true"]');
    if (active)
      list.scrollTop = Math.max(
        0,
        active.parentElement.offsetTop - list.clientHeight / 2,
      );
    draw();
  }
  function save(raw, replace = false) {
    if (!key || !valid(raw)) {
      notice("Enter a region and valid local coordinates.");
      return;
    }
    const region = raw.region.trim(),
      known = grid(raw.grid)
        ? raw.grid
        : status?.region && same(region, status.region)
          ? status.grid
          : points().find((p) => same(p.region, region) && grid(p.grid))?.grid;
    const p = {
      region,
      position: raw.position.map((v, i) =>
        Math.min(i === 2 ? 4096 : 255.99, Math.round(v * 100) / 100),
      ),
      label: String(raw.label ?? "")
        .trim()
        .slice(0, 48),
    };
    if (grid(known)) p.grid = known;
    const i = replace ? row : points().length;
    if (i < 0) return;
    points()[i] = p;
    persist();
    zoom = 1;
    choose(i);
  }
  document.addEventListener("cypher-waypoint", (e) => {
    if (status && key) save(e.detail);
  });
  form.onsubmit = (e) => {
    e.preventDefault();
    save(
      {
        region: field("region").value,
        label: field("label").value,
        position: ["X", "Y", "Z"].map((k) => field(k).valueAsNumber),
      },
      e.submitter === el("Apply"),
    );
  };
  el("Here").onclick = () => save(status);
  el("Map").onclick = () => window.cypherOpenTool("map");
  el("Set").onchange = (e) => {
    index = Number(e.target.value);
    zoom = 1;
    choose(points().length - 1);
  };
  function nameSet(create) {
    const name = prompt("Waypoint set name", create ? "" : sets[index].name)
      ?.trim()
      .slice(0, 64);
    if (!name) return;
    if (sets.some((s, i) => (create || i !== index) && same(name, s.name)))
      return notice("That set name is in use.");
    if (create) {
      index = sets.push({ name, points: [] }) - 1;
      choose(-1);
    } else {
      sets[index].name = name;
      render();
    }
    persist();
  }
  el("New").onclick = () => nameSet(true);
  el("Rename").onclick = () => nameSet(false);
  el("Delete").onclick = () => {
    if (confirm("Delete the waypoint set “" + sets[index].name + "”?")) {
      sets.splice(index, 1);
      if (!sets.length) sets.push(newSet());
      index = 0;
      persist();
      choose(points().length - 1);
    }
  };
  el("Go").onclick = async () => {
    const p = points()[row],
      owner = key,
      id = session;
    if (
      !p ||
      !(window.cypherConfirmTeleport || confirm)(
        "Teleport to " + p.region + " (" + p.position.join(", ") + ")?",
      )
    )
      return;
    try {
      const data = await command(
        "map",
        grid(p.grid) ? { center: p.grid } : { query: p.region },
      );
      if (
        owner !== key ||
        id !== session ||
        !visible ||
        el("Go").disabled ||
        p !== points()[row]
      )
        return;
      const target = [...data.cells, ...data.results].find(
        (r) =>
          same(r.name, p.region) &&
          (!grid(p.grid) || r.grid.every((n, i) => n === p.grid[i])),
      );
      if (!target?.allowed)
        return notice(
          "Destination unavailable. Check the world map and try again.",
        );
      await command("teleport", {
        region: target.name,
        center: target.grid,
        position: p.position,
      });
      notice("Teleport requested.");
    } catch (e) {
      notice(e.message);
    }
  };
  function draw() {
    const w = canvas.clientWidth,
      h = canvas.clientHeight;
    if (!visible || !w || !h || !sets.length) return;
    const d = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = w * d;
    canvas.height = h * d;
    ctx.scale(d, d);
    const styles = getComputedStyle(root),
      color = (k) => styles.getPropertyValue("--" + k).trim();
    const a = points(),
      regions = new Map(),
      id = (p) => p.region.toLowerCase();
    for (const p of a)
      if (!regions.has(id(p)) || grid(p.grid)) regions.set(id(p), p);
    const known = Array.from(regions.values()).every((p) => grid(p.grid));
    const cells = new Map();
    let j = 0;
    for (const [k, p] of regions) cells.set(k, known ? p.grid : [j++, 0]);
    const n = cells.size;
    if (!n) cells.set("", [0, 0]);
    const coords = a.map((p) => {
      const [x, y] = cells.get(id(p));
      return [x * 256 + p.position[0], y * 256 + p.position[1], p.position[2]];
    });
    let length = 0;
    for (let i = 1; i < a.length; i++)
      if (known || same(a[i].region, a[i - 1].region))
        length += Math.hypot(...coords[i].map((v, k) => v - coords[i - 1][k]));
    el("Info").textContent =
      a.length +
      " point" +
      (a.length === 1 ? "" : "s") +
      " · " +
      n +
      " region" +
      (n === 1 ? "" : "s") +
      (a.length > 1 && (known || n === 1)
        ? " · " + length.toFixed(1) + " m"
        : "");
    el("Scale").textContent =
      !known && n > 1 ? "Region layout is schematic until mapped." : "";
    const bounds = coords.length
      ? coords
      : [
          [0, 0, 0],
          [256, 256, 0],
        ];
    const lo = [0, 1, 2].map((i) => Math.min(...bounds.map((p) => p[i]))),
      hi = [0, 1, 2].map((i) => Math.max(...bounds.map((p) => p[i])));
    const mid = lo.map((v, i) => (v + hi[i]) / 2),
      span = Math.max(
        coords.length > 1 ? 18 : 160,
        Math.hypot(...hi.map((v, i) => v - lo[i])),
      );
    const floor = lo[2] - span * 0.065,
      scale = (zoom * Math.min(w, h) * 0.72) / span;
    const project = ([x, y, z]) => {
      x -= mid[0];
      y -= mid[1];
      z -= mid[2];
      const depth = x * Math.sin(yaw) + y * Math.cos(yaw);
      return [
        w / 2 + scale * (x * Math.cos(yaw) - y * Math.sin(yaw)),
        h / 2 - scale * (depth * Math.sin(tilt) + z * Math.cos(tilt)),
      ];
    };
    function line(a, b, ink, width = 1, dashed = false) {
      ctx.beginPath();
      ctx.setLineDash(dashed ? [5, 4] : []);
      ctx.moveTo(...a);
      ctx.lineTo(...b);
      ctx.lineWidth = width;
      ctx.strokeStyle = ink;
      ctx.stroke();
      ctx.setLineDash([]);
    }
    const edge = color("edge"),
      accent = color("accent"),
      green = color("green"),
      ink = color("ink"),
      soft = color("soft");
    for (const [gx, gy] of cells.values()) {
      const x = gx * 256,
        y = gy * 256;
      for (let i = 0; i <= 256; i += span < 80 ? 8 : 32) {
        const border = i === 0 || i === 256;
        ctx.globalAlpha = border ? 0.85 : 0.52;
        line(
          project([x + i, y, floor]),
          project([x + i, y + 256, floor]),
          border ? accent : edge,
        );
        line(
          project([x, y + i, floor]),
          project([x + 256, y + i, floor]),
          border ? accent : edge,
        );
      }
    }
    ctx.globalAlpha = 1;
    hits = coords.map(project);
    coords.forEach(([x, y], i) => {
      const ground = project([x, y, floor]);
      line(ground, hits[i], soft, 1, true);
      if (i)
        line(
          hits[i - 1],
          hits[i],
          green,
          2.5,
          !same(a[i].region, a[i - 1].region),
        );
    });
    ctx.font = "bold 11px system-ui";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    const dot = (i) => {
      const [x, y] = hits[i];
      ctx.beginPath();
      ctx.arc(x, y, i === row ? 11 : 9, 0, Math.PI * 2);
      ctx.fillStyle = i === row ? green : accent;
      ctx.fill();
      ctx.strokeStyle = ink;
      ctx.lineWidth = 1.5;
      ctx.stroke();
      ctx.fillStyle = ink;
      ctx.fillText(i + 1, x, y, 18);
    };
    hits.forEach((_, i) => {
      if (i !== row) dot(i);
    });
    if (row >= 0) dot(row);
    ctx.fillStyle = soft;
    ctx.font = "11px system-ui";
    if (!a.length) {
      ctx.fillText("3D path preview", w / 2, h / 2);
    } else {
      ctx.textAlign = "left";
      ctx.fillText("Z " + lo[2] + " – " + hi[2] + " m", 9, h - 12);
    }
  }
  el("Fit").onclick = () => {
    zoom = 1;
    yaw = -0.42;
    tilt = 0.87;
    draw();
  };
  canvas.onpointerdown = (e) => {
    canvas.setPointerCapture(e.pointerId);
    drag = { x: e.clientX, y: e.clientY, yaw, tilt };
  };
  canvas.onpointermove = (e) => {
    if (!drag) return;
    yaw = drag.yaw + (e.clientX - drag.x) * 0.012;
    tilt = Math.min(
      1.55,
      Math.max(0.05, drag.tilt + (e.clientY - drag.y) * 0.012),
    );
    draw();
  };
  canvas.onpointerup = (e) => {
    if (drag && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 5) {
      const i = hits.findIndex(
        ([x, y]) => Math.hypot(x - e.offsetX, y - e.offsetY) < 13,
      );
      if (i !== -1) choose(i);
    }
    drag = null;
  };
  canvas.onlostpointercapture = () => (drag = null);
  canvas.onwheel = (e) => {
    e.preventDefault();
    zoom = Math.min(8, Math.max(0.2, zoom * Math.exp(-e.deltaY * 0.001)));
    draw();
  };
  new ResizeObserver(draw).observe(canvas);
  return {
    update(tab, selected, current) {
      const next = current && selected ? "cypher.paths.v1." + selected : "";
      const changed = next !== key,
        opening = !visible && tab === "pathing";
      visible = tab === "pathing";
      status = current?.status;
      const switched = changed || session !== status?.instance;
      if (!visible && pending?.op === "map") pending = null;
      if (switched) {
        prepared = null;
        pending = null;
        if (confirmWalk.open) confirmWalk.close();
      }
      session = status?.instance;
      if (switched || (host.open && (!visible || !connected()))) closeStorage();
      // Renders between polls reuse the previous profile. Keep a newer reply
      // from Start or Stop until the next worker snapshot arrives.
      if (switched || reported !== status?.route)
        walk = reported = status?.route;
      if (changed) {
        key = next;
        index = 0;
        sets = [];
        if (key)
          try {
            const data = JSON.parse(localStorage.getItem(key));
            if (Array.isArray(data))
              sets = data.filter(
                (s) =>
                  typeof s?.name === "string" &&
                  Array.isArray(s.points) &&
                  s.points.every(valid),
              );
          } catch {
            notice("Could not load local paths.");
          }
        if (!sets.length) sets = [newSet()];
        zoom = 1;
        choose(points().length - 1);
      }
      if (opening && sets.length) {
        if (row < 0) fill(status);
        render();
      }
      el("Here").disabled = !valid(status);
      if (sets.length) refreshWalk();
    },
  };
}
