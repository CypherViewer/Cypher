"use strict";
// The desktop Controls window (ui/controls.rs) uses two 88px sticks with
// a 25% dead zone, a zoom rail and four views from camera/settings.rs.
(() => {
  const tools = $("cameraTools");
  const shots = $("camShot");
  const views = [...$("camViews").querySelectorAll("button")];
  const sticks = [...tools.querySelectorAll(".camStick")];
  const zoom = $("camZoom");
  function zoomBounds() {
    return graphics.mode === "native" && current?.status.camera_input
      ? [0.1, 512]
      : [3, 75];
  }
  let held,
    animation,
    last = 0,
    applying = false;
  const state = () => monitor.camera?.("state");
  const available = () =>
    monitor.heading?.() != null &&
    !document.hidden &&
    !!tools.getClientRects().length;
  function refresh() {
    if (!available()) return;
    const s = state();
    $("camViews").hidden = $("camShots").hidden = zoom.hidden = !s;
    $("camRoll").hidden = !s?.canRoll;
    sticks[0].hidden = !s;
    sticks[1].hidden = !s?.pan;
    $("cameraLens").classList.toggle("single", !!s && !s.pan);
    if (!s) return;
    shots.disabled = $("camSave").disabled = applying;
    if (!zoom.matches(":active")) {
      const [min, max] = zoomBounds();
      zoom.value = Math.round(
        (1 - Math.log(s.distance / min) / Math.log(max / min)) * 1000,
      );
      zoom.setAttribute("aria-valuetext", s.distance.toFixed(1) + " m");
      zoom.title = s.distance.toFixed(1) + " m";
    }
    if (s.canRoll)
      $("camLevel").textContent =
        "Roll " +
        Math.round(
          (((((s.roll * 180) / Math.PI + 180) % 360) + 360) % 360) - 180,
        ) +
        "°";
    for (const b of views) {
      b.setAttribute("aria-pressed", String(s.preset === b.dataset.view));
      b.disabled = applying;
    }
  }
  function stop() {
    if (held) {
      held.knob.style.removeProperty("transform");
      held = null;
    }
    cancelAnimationFrame(animation);
  }
  function step(now) {
    if (!held || !available()) {
      stop();
      return;
    }
    const dt = Math.min(0.055, (now - last) / 1000);
    last = now;
    const { action, x, y } = held;
    if (x || y) {
      const speed =
        action === "pan" ? Math.max(1, state().distance * 0.45) : 1.25;
      monitor.camera(action, { x: x * dt * speed, y: y * dt * speed });
      shots.value = "";
      $("camDelete").disabled = true;
    }
    animation = requestAnimationFrame(step);
  }
  for (const stick of sticks) {
    const button = stick.querySelector("button");
    const knob = stick.querySelector(".camKnob");
    const action = stick.dataset.stick;
    function move(e) {
      if (held?.id !== e.pointerId) return;
      const rect = button.getBoundingClientRect();
      const dx = (2 * (e.clientX - rect.left)) / rect.width - 1;
      const dy = 1 - (2 * (e.clientY - rect.top)) / rect.height;
      const len = Math.hypot(dx, dy);
      const speed = len <= 0.25 ? 0 : Math.min(1, (len - 0.25) / 0.75) / len;
      held.x = dx * speed;
      held.y = dy * speed;
      if (speed) held.moved = true;
      knob.style.transform =
        "translate(" + held.x * 26 + "px," + -held.y * 26 + "px)";
    }
    button.onpointerdown = (e) => {
      if (e.button !== 0 || !available() || held) return;
      e.preventDefault();
      button.setPointerCapture(e.pointerId);
      held = { id: e.pointerId, action, knob, moved: false };
      move(e);
      last = performance.now() - 40;
      step(performance.now());
    };
    button.onpointermove = move;
    button.onpointerup = (e) => {
      if (held?.id !== e.pointerId) return;
      if (!held.moved && action === "orbit") monitor.camera("reset");
      stop();
      refresh();
    };
    button.onpointercancel = button.onlostpointercapture = (e) => {
      if (held?.id === e.pointerId) stop();
    };
    button.onkeydown = (e) => {
      const dir = {
        ArrowUp: [0, 1],
        ArrowDown: [0, -1],
        ArrowLeft: [-1, 0],
        ArrowRight: [1, 0],
      }[e.key];
      if (!dir || !available()) return;
      e.preventDefault();
      const amount = action === "orbit" ? 0.09 : 0.35;
      monitor.camera(action, { x: dir[0] * amount, y: dir[1] * amount });
    };
    button.onclick = (e) => {
      if (!e.detail && action === "orbit" && available())
        monitor.camera("reset");
    };
  }
  // The viewport owns single clicks. Sustain the same zoom while held.
  for (const button of tools.querySelectorAll(
    "[data-camera=near],[data-camera=far]",
  )) {
    let delay, repeat;
    function release() {
      clearTimeout(delay);
      clearInterval(repeat);
    }
    button.onpointerdown = (e) => {
      if (e.button !== 0 || !available()) return;
      release();
      button.setPointerCapture(e.pointerId);
      delay = setTimeout(() => {
        repeat = setInterval(() => {
          if (available()) button.click();
          else release();
        }, 110);
      }, 275);
    };
    button.onpointerup =
      button.onpointercancel =
      button.onlostpointercapture =
        release;
    window.addEventListener("blur", release);
  }
  window.addEventListener("blur", stop);
  document.addEventListener("visibilitychange", stop);
  zoom.oninput = () => {
    if (!available()) return;
    const [min, max] = zoomBounds();
    const distance = min * Math.pow(max / min, 1 - zoom.valueAsNumber / 1000);
    monitor.camera("distance", distance);
    zoom.setAttribute("aria-valuetext", distance.toFixed(1) + " m");
  };
  // ui/controls.rs::roll_held accelerates from 5% to 45 degrees per
  // second over 250 ms. Integrate locally, sending absolute angles so
  // acknowledgements of earlier frames cannot undo a later rotation.
  let rolling;
  function stopRoll() {
    clearInterval(rolling);
    rolling = undefined;
  }
  window.addEventListener("blur", stopRoll);
  document.addEventListener("visibilitychange", stopRoll);
  for (const [id, direction] of [
    ["camLeft", -1],
    ["camRight", 1],
  ]) {
    const button = $(id);
    button.onpointerdown = (e) => {
      if (e.button !== 0 || !available() || !state()?.canRoll || rolling)
        return;
      button.setPointerCapture(e.pointerId);
      const start = performance.now();
      let previous = start - 16,
        angle = state().roll;
      const turn = () => {
        if (!available() || !state()?.canRoll) return stopRoll();
        const now = performance.now();
        const speed =
          ((0.05 + Math.min(1, (now - start) / 250) * 0.95) * Math.PI) / 4;
        angle += direction * speed * Math.min(0.1, (now - previous) / 1000);
        previous = now;
        monitor.camera("roll", angle);
        refresh();
      };
      rolling = setInterval(turn, 40);
      turn();
    };
    button.onpointercancel =
      button.onpointerup =
      button.onlostpointercapture =
        stopRoll;
    button.onclick = (e) => {
      if (!e.detail && available() && state()?.canRoll)
        monitor.camera("roll", state().roll + (direction * Math.PI) / 36);
      refresh();
    };
  }
  $("camLevel").onclick = () => {
    stopRoll();
    if (available() && state()?.canRoll) monitor.camera("roll", 0);
    refresh();
  };
  async function chooseView(name, shot) {
    if (!available() || applying || !state()) return;
    const profile = current.name,
      instance = current.status.instance;
    applying = true;
    refresh();
    try {
      if (name && name !== "Custom") await window.cypherCameraPreset(name);
      if (
        !available() ||
        current.name !== profile ||
        current.status.instance !== instance
      )
        return;
      if (shot) monitor.camera("restore", shot);
    } catch (error) {
      notice(error.message);
    } finally {
      applying = false;
      refresh();
    }
  }
  for (const b of views) b.onclick = () => chooseView(b.dataset.view);
  $("camMove").onclick = () => openTool("move", true);
  $("camSettings").onclick = () => showPreferences(true, "camera");
  $("camPosition").onclick = () => {
    if (graphics.mode === "native" && current?.status.camera_editor)
      openTool("cameraPosition", true);
    else showPreferences(true, "camera");
  };
  const saved = new Map(),
    key = "cypher.camera.positions.1";
  // Positions are relative to the avatar. No region or session data is saved.
  function valid(shot) {
    return (
      shot &&
      [shot.yaw, shot.pitch, shot.distance, shot.panX, shot.panY].every(
        Number.isFinite,
      ) &&
      shot.distance >= 0.1 &&
      shot.distance <= 512 &&
      Math.abs(shot.pitch) <= Math.PI / 2 &&
      Math.abs(shot.yaw) <= 10000 &&
      Math.max(Math.abs(shot.panX), Math.abs(shot.panY)) <= 128 &&
      (shot.offset === undefined ||
        (Array.isArray(shot.offset) &&
          shot.offset.length === 3 &&
          shot.offset.every((v) => Number.isFinite(v) && Math.abs(v) <= 4096) &&
          Number.isFinite(shot.roll) &&
          Math.abs(shot.roll) <= 1000)) &&
      (shot.preset == null ||
        ["Rear", "Front", "Side", "Shoulder", "Custom"].includes(shot.preset))
    );
  }
  try {
    for (const [name, shot] of JSON.parse(localStorage.getItem(key) || "[]")) {
      if (typeof name === "string" && name.trim() && valid(shot))
        saved.set(name, shot);
    }
  } catch {}
  let library = [],
    libraryLocked = false,
    libraryOwner = "",
    libraryEpoch = 0;
  const editorOwner = () =>
    current?.status.camera_editor && graphics.mode === "native"
      ? current.status.instance
      : "";
  function list(name = "") {
    shots.querySelectorAll("optgroup").forEach((g) => g.remove());
    shots.options.length = 1;
    for (const id of saved.keys()) shots.add(new Option(id, id));
    if (library.length) {
      const group = document.createElement("optgroup");
      group.label = "Viewer presets";
      group.disabled = libraryLocked;
      for (const [target, title] of library) {
        const entry = new Option(title, "viewer:" + target);
        entry.dataset.target = target;
        group.append(entry);
      }
      shots.append(group);
    }
    shots.value = name;
    $("camDelete").disabled = !shots.value;
  }
  async function viewerPresets(action = "camera_views", target) {
    const owner = editorOwner();
    const epoch = ++libraryEpoch;
    if (!owner || !available()) return;
    const changing = action !== "camera_views";
    if (changing) applying = true;
    refresh();
    try {
      const result = await command("viewer", {
        action,
        target,
        enabled: action === "delete_camera_view",
      });
      if (owner !== editorOwner() || epoch !== libraryEpoch) return;
      const selected = shots.value;
      library = Array.isArray(result.views) ? result.views : [];
      libraryLocked = result.locked;
      list(selected);
      if (shots.selectedIndex < 0) shots.selectedIndex = 0;
      if (result.warning)
        notice("Some parts of that camera preset could not be applied.");
      if (changing) {
        document.dispatchEvent(new Event("cypher-native-settings-changed"));
        monitor.camera("state");
      }
    } catch (error) {
      if (changing && owner === editorOwner()) notice(error.message);
    } finally {
      if (changing) applying = false;
      refresh();
    }
  }
  function syncLibrary() {
    if (!available()) return;
    const owner = editorOwner();
    if (owner !== libraryOwner) {
      libraryOwner = owner;
      library = [];
      libraryEpoch++;
      list(saved.has(shots.value) ? shots.value : "");
      if (owner) viewerPresets();
    }
  }
  document.addEventListener("cypher-viewer-refresh", () => {
    if (!applying) viewerPresets();
  });
  function persist() {
    try {
      localStorage.setItem(key, JSON.stringify([...saved]));
    } catch {
      notice("Camera presets are only available for this visit.");
    }
  }
  list();
  shots.onchange = () => {
    const target = shots.selectedOptions[0]?.dataset.target;
    if (target) {
      $("camDelete").disabled = libraryLocked;
      return viewerPresets("camera_view", target);
    }
    const shot = saved.get(shots.value);
    $("camDelete").disabled = !shot;
    if (shot) chooseView(shot.preset, shot);
  };
  $("camSave").onclick = async () => {
    if (!available() || !state() || applying) return;
    const { yaw, pitch, distance, panX = 0, panY = 0, preset } = state();
    const shot = {
      yaw,
      pitch: Math.max(-1.57, Math.min(1.57, pitch)),
      distance,
      panX,
      panY,
      preset,
    };
    if (graphics.mode === "native" && current.status.camera_input) {
      // Only the viewer knows the actual focus after Alt-click, camera keys
      // and a drag. Store its avatar-relative target, never a world position.
      const profile = current.name,
        instance = current.status.instance;
      applying = true;
      refresh();
      try {
        const pose = await monitor.camera("pose");
        if (
          !available() ||
          current?.name !== profile ||
          current.status.instance !== instance ||
          graphics.mode !== "native"
        )
          return;
        if (!pose?.offset) {
          notice("The viewer could not return the current camera position.");
          return;
        }
        Object.assign(shot, {
          yaw: pose.yaw,
          pitch: Math.max(-Math.PI / 2, Math.min(Math.PI / 2, pose.pitch)),
          distance: pose.distance,
          offset: pose.offset,
          roll: pose.roll,
          panX: 0,
          panY: 0,
        });
      } catch (error) {
        notice(error.message);
        return;
      } finally {
        applying = false;
        refresh();
      }
    }
    if (!valid(shot)) {
      notice("This camera position is outside the supported range.");
      return;
    }
    editPosition(shot);
  };
  $("camDelete").onclick = () => {
    if (!shots.value || applying) return;
    const option = shots.selectedOptions[0];
    const target = option?.dataset.target;
    if (target) {
      if (
        !libraryLocked &&
        window.confirm("Delete the viewer preset “" + option.textContent + "”?")
      )
        viewerPresets("delete_camera_view", target);
    } else editPosition();
  };
  function editPosition(shot) {
    window.cypherEditPreset({
      kind: "camera position",
      initial: shots.selectedOptions[0]?.dataset.target ? "" : shots.value,
      remove: !shot,
      exists: (name) => saved.has(name),
      commit: (name) => {
        if (shot) saved.set(name, shot);
        else saved.delete(name);
        persist();
        list(shot ? name : "");
      },
      closed: () => {
        if (available())
          (shot ? $("camSave") : shots.value ? $("camDelete") : shots).focus({
            preventScroll: true,
          });
      },
    });
  }
  let timer;
  function visibility() {
    clearInterval(timer);
    if (!available()) {
      stop();
      return;
    }
    refresh();
    // The viewport may have moved via the mouse or keyboard in the meantime.
    syncLibrary();
    timer = setInterval(() => {
      syncLibrary();
      refresh();
    }, 200);
  }
  new ResizeObserver(visibility).observe(tools);
  document.addEventListener("visibilitychange", visibility);
  visibility();
})();
