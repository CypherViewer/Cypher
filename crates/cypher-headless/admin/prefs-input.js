"use strict";

// Standard Gamepad axes and buttons have stable physical positions across
// browsers. Movement goes through the same renewable lease as the keyboard.
// The browser must never resume a held stick on focus or worker changes.
(() => {
  const scene = $("scene");
  const canvas = scene.querySelector("canvas");
  const enabled = $("prefsPadEnabled");
  const select = $("prefsPadStart").querySelector("[data-pad-device]");
  const device = $("prefsPadDevice");
  const calibrate = $("padCalibrate");
  const guidance = $("padCalibration");
  const intro = guidance.textContent;
  const value = (id) => Number($("pad" + id).value);
  const checked = (id) => $("pad" + id).checked;
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(v, hi));
  let identity = "",
    selected = "",
    owner = "",
    mode = "",
    ready = false;
  let direction,
    motion = "",
    lastMove = 0,
    lastFrame = 0,
    resetHeld = false;
  let frame = 0,
    timer = 0,
    samples;
  function stop() {
    if (motion) monitor.gamepad();
    motion = "";
    direction = undefined;
    lastMove = 0;
  }
  function release() {
    stop();
    ready = false;
    lastFrame = 0;
    resetHeld = false;
  }
  function available() {
    return (
      enabled.checked &&
      document.hasFocus() &&
      !document.hidden &&
      document.activeElement === canvas &&
      !scene.hidden &&
      monitor.heading?.() != null
    );
  }
  function devices() {
    try {
      return Array.from(navigator.getGamepads()).filter(
        (p) => p?.connected && p.mapping === "standard",
      );
    } catch {
      return null;
    }
  }
  function inspect(pads) {
    const list = JSON.stringify(pads?.map((p) => [p.index, p.id]) ?? null);
    if (list !== identity) {
      identity = list;
      const preferred = select.value;
      select.replaceChildren(new Option("Automatic", ""));
      for (const p of pads ?? []) select.add(new Option(p.id, String(p.index)));
      if (pads?.some((p) => String(p.index) === preferred))
        select.value = preferred;
      select.disabled = !pads?.length;
      enabled.disabled = !pads;
    }
    const current =
      select.value === ""
        ? pads?.[0]
        : pads?.find((p) => String(p.index) === select.value);
    const id = current ? current.index + "/" + current.id : "";
    if (selected !== id) {
      release();
      selected = id;
      samples = null;
      guidance.textContent = intro;
    }
    const status = !pads
      ? "Controller access is unavailable. Use a browser with Gamepad support over HTTPS."
      : current?.id ||
        "Connect a standard controller and press a button to detect it.";
    if ($("padDeviceStatus").textContent !== status)
      $("padDeviceStatus").textContent = status;
    calibrate.disabled = !current || !!samples;
    return current;
  }
  // game_control/device.rs::computeModifiedValue uses a signed 16-bit
  // reading, then offset and inversion, and finally an unscaled dead zone.
  function axes(pad) {
    return [0, 1, 2, 3].map((i) => {
      const v = pad.axes[i];
      return Number.isFinite(v)
        ? Math.round(clamp(v, -1, 1) * (v < 0 ? 32768 : 32767))
        : 0;
    });
  }
  function adjust(raw, i) {
    const n = clamp(
      (raw + value("Offset" + i)) * (checked("Invert" + i) ? -1 : 1),
      -32768,
      32767,
    );
    return Math.abs(n) < value("Dead" + i) ? 0 : n;
  }
  function updateAxis(id, n) {
    const field = $("pad" + id);
    field.value = n;
    field.dispatchEvent(new Event("change", { bubbles: true }));
  }
  function sample(raw) {
    samples.push(raw);
    if (samples.length < 5) return;
    const batch = samples;
    samples = null;
    let count = 0;
    for (const [i, start] of batch[0].entries()) {
      if (!batch.every((s) => s[i] === start)) continue;
      const offset = clamp(-start, -16384, 16384);
      updateAxis("Offset" + i, offset);
      updateAxis("Dead" + i, clamp(2 * Math.abs(offset), 2048, 16384));
      count++;
    }
    guidance.textContent =
      count + " of 4 axes calibrated. Moving axes kept their settings.";
  }
  function readings(pad, raw) {
    if (samples && pad) sample(raw);
    for (let i = 0; i < 4; i++) {
      const out = $("padRaw" + i);
      const text = pad ? "Raw " + raw[i] + " → " + adjust(raw[i], i) : "—";
      if (out.textContent !== text) out.textContent = text;
    }
    const buttons = $("padButtons");
    const labels = $("padReset").options;
    const text = pad
      ? Array.from(pad.buttons, (b, i) =>
          b.pressed ? labels[i]?.text || "Button " + (i + 1) : "",
        )
          .filter(Boolean)
          .join(" · ") || "—"
      : "No device";
    if (buttons.textContent !== text) buttons.textContent = text;
  }
  function move(now, button, stick) {
    const [x, y] = stick("Move");
    let action = button("Jump") ? "jump" : button("Crouch") ? "crouch" : "";
    let degrees;
    if (!action && Math.hypot(x, y) > 0.15) {
      degrees = Math.round((Math.atan2(-x, -y) * 180) / Math.PI);
      action =
        Math.abs(x) > Math.abs(y)
          ? x < 0
            ? "left"
            : "right"
          : y < 0
            ? "forward"
            : "back";
    }
    if (!action) {
      stop();
      return;
    }
    if (
      motion === action &&
      (degrees === undefined || Math.abs(degrees - direction) < 6)
    )
      return;
    // Bound direction changes. The existing drive loop renews held keys.
    if (
      motion &&
      degrees !== undefined &&
      direction !== undefined &&
      now - lastMove < 125
    )
      return;
    if (!monitor.gamepad(action, degrees)) {
      release();
      return;
    }
    motion = action;
    direction = degrees;
    lastMove = now;
  }
  function control(now, pad, raw) {
    const next = monitor.inMouselook?.() ? "Look" : "Avatar";
    const scope = current?.name + "/" + current?.status?.instance;
    if (
      mode !== next ||
      owner !== scope ||
      (lastFrame && now - lastFrame > 350)
    ) {
      release();
      mode = next;
      owner = scope;
    }
    if (!checked(mode + "Enabled")) {
      release();
      return;
    }
    const values = raw.map((v, i) => adjust(v, i) / 32768);
    if (!ready) {
      ready =
        values.every((v) => Math.abs(v) <= 0.15) &&
        !pad.buttons.some((b) => b.pressed);
      lastFrame = now;
      return;
    }
    const dt = clamp((now - lastFrame) / 1000, 0, 0.1);
    lastFrame = now;
    const button = (key) => pad.buttons[value(mode + key)]?.pressed || false;
    const stick = (key) => {
      const i = value(mode + key);
      return i < 0 ? [0, 0] : [values[i], values[i + 1]];
    };
    move(now, button, stick);
    if (!ready) return;
    const reset = pad.buttons[value("Reset")]?.pressed;
    if (reset && !resetHeld) monitor.camera("reset");
    resetHeld = reset;
    if (reset) return;
    const [sx, sy] = stick("Camera");
    const gain = (n, axis) =>
      Math.abs(n) <= 0.15
        ? 0
        : n *
          value(mode + axis) *
          value(mode + "Speed") *
          dt *
          (checked(mode + "Invert" + axis) ? -1 : 1);
    const x = gain(sx, "X"),
      y = gain(sy, "Y");
    if (x || y) {
      if (mode === "Look")
        monitor.gamepad("look", { x: x / 0.0042, y: y / 0.0042 });
      else monitor.camera("orbit", { x, y });
    }
    const zoom = Number(button("Out")) - Number(button("In"));
    if (zoom)
      monitor.camera(
        "distance",
        monitor.camera("state").distance * Math.exp(zoom * dt * 1.5),
      );
    if (mode === "Avatar") {
      const right = Number(button("Right")) - Number(button("Left"));
      const up = Number(button("Up")) - Number(button("Down"));
      if (right || up)
        monitor.camera("pan", { x: right * dt * 3, y: up * dt * 3 });
    }
  }
  function tick(now = performance.now()) {
    frame = timer = 0;
    if (document.hidden) {
      release();
      return;
    }
    const moving = available();
    const options = !$("prefs").hidden;
    const live = options && !device.hidden;
    if (!moving) release();
    if (!moving && !options) return;
    const pad = inspect(devices());
    if (!live && samples) {
      samples = null;
      guidance.textContent = intro;
    }
    const raw = pad ? axes(pad) : [];
    if (live) readings(pad, raw);
    if (pad && moving) control(now, pad, raw);
    if (frame) return;
    if (pad && (moving || live)) frame = requestAnimationFrame(tick);
    else timer = setTimeout(tick, 500);
  }
  function wake() {
    clearTimeout(timer);
    cancelAnimationFrame(frame);
    release();
    frame = requestAnimationFrame(tick);
  }
  calibrate.onclick = () => {
    samples = [];
    guidance.textContent = "Reading axes…";
    calibrate.disabled = true;
    wake();
  };
  $("padRestore").onclick = () => {
    samples = null;
    guidance.textContent = intro;
    for (let i = 0; i < 4; i++) {
      updateAxis("Offset" + i, 0);
      updateAxis("Dead" + i, 2048);
      const invert = $("padInvert" + i);
      if (invert.checked) invert.click();
    }
  };
  select.onchange = wake;
  for (const name of [
    "blur",
    "focus",
    "gamepadconnected",
    "gamepaddisconnected",
  ])
    window.addEventListener(name, wake);
  for (const name of [
    "visibilitychange",
    "cypher-input-settings",
    "cypher-preferences",
    "pointerlockchange",
    "cypher-floater-focus",
  ])
    document.addEventListener(name, wake);
  canvas.addEventListener("focus", wake);
  canvas.addEventListener("blur", wake);
  canvas.addEventListener(
    "keydown",
    (e) => {
      if (!e.repeat) release();
    },
    true,
  );
  new MutationObserver(wake).observe(scene, {
    attributes: true,
    attributeFilter: ["hidden"],
  });
  new MutationObserver(wake).observe(device, {
    attributes: true,
    attributeFilter: ["hidden"],
  });
  wake();
})();
