"use strict";

// Numeric editor in build/ui/object.rs. This view never supplies an object
// ID or a ray target. The native viewer picks against its own current scene.
function createBuildTools(command, notice, monitor) {
  const root = document.getElementById("buildTools");
  // Tabler, inlined from assets/tabler-icons for offline use.
  const symbols = {
    angle:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-angle" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M21 19h-18l9 -15" /> <path d="M20.615 15.171h.015" /> <path d="M19.515 11.771h.015" /> <path d="M17.715 8.671h.015" /> <path d="M15.415 5.971h.015" /> </svg>',
    "caret-left":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-caret-left" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M13.883 5.007l.058 -.005h.118l.058 .005l.06 .009l.052 .01l.108 .032l.067 .027l.132 .07l.09 .065l.081 .073l.083 .094l.054 .077l.054 .096l.017 .036l.027 .067l.032 .108l.01 .053l.01 .06l.004 .057l.002 .059v12c0 .852 -.986 1.297 -1.623 .783l-.084 -.076l-6 -6a1 1 0 0 1 -.083 -1.32l.083 -.094l6 -6l.094 -.083l.077 -.054l.096 -.054l.036 -.017l.067 -.027l.108 -.032l.053 -.01l.06 -.01z" /> </svg>',
    "caret-right":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-caret-right" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M9 6c0 -.852 .986 -1.297 1.623 -.783l.084 .076l6 6a1 1 0 0 1 .083 1.32l-.083 .094l-6 6l-.094 .083l-.077 .054l-.096 .054l-.036 .017l-.067 .027l-.108 .032l-.053 .01l-.06 .01l-.057 .004l-.059 .002l-.059 -.002l-.058 -.005l-.06 -.009l-.052 -.01l-.108 -.032l-.067 -.027l-.132 -.07l-.09 -.065l-.081 -.073l-.083 -.094l-.054 -.077l-.054 -.096l-.017 -.036l-.027 -.067l-.032 -.108l-.01 -.053l-.01 -.06l-.004 -.057l-.002 -12.059z" /> </svg>',
    "map-pin":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-map-pin" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M18.364 4.636a9 9 0 0 1 .203 12.519l-.203 .21l-4.243 4.242a3 3 0 0 1 -4.097 .135l-.144 -.135l-4.244 -4.243a9 9 0 0 1 12.728 -12.728zm-6.364 3.364a3 3 0 1 0 0 6a3 3 0 0 0 0 -6" /> </svg>',
    flag: '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-flag" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M4 5a1 1 0 0 1 .3 -.714a6 6 0 0 1 8.213 -.176l.351 .328a4 4 0 0 0 5.272 0l.249 -.227c.61 -.483 1.527 -.097 1.61 .676l.005 .113v9a1 1 0 0 1 -.3 .714a6 6 0 0 1 -8.213 .176l-.351 -.328a4 4 0 0 0 -5.136 -.114v6.552a1 1 0 0 1 -1.993 .117l-.007 -.117v-16z" /> </svg>',
    "zoom-in":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-zoom-in" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M14 3.072a8 8 0 0 1 2.617 11.424l4.944 4.943a1.5 1.5 0 0 1 -2.008 2.225l-.114 -.103l-4.943 -4.944a8 8 0 0 1 -12.49 -6.332l-.006 -.285l.005 -.285a8 8 0 0 1 11.995 -6.643zm-4 2.928a1 1 0 0 0 -.993 .883l-.007 .117v2h-2l-.117 .007a1 1 0 0 0 0 1.986l.117 .007h2v2l.007 .117a1 1 0 0 0 1.986 0l.007 -.117v-2h2l.117 -.007a1 1 0 0 0 0 -1.986l-.117 -.007h-2v-2l-.007 -.117a1 1 0 0 0 -.993 -.883z" /> </svg>',
    "clipboard-text":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-clipboard-text" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M17.997 4.17a3 3 0 0 1 2.003 2.83v12a3 3 0 0 1 -3 3h-10a3 3 0 0 1 -3 -3v-12a3 3 0 0 1 2.003 -2.83a4 4 0 0 0 3.997 3.83h4a4 4 0 0 0 3.98 -3.597zm-2.997 10.83h-6a1 1 0 0 0 0 2h6a1 1 0 0 0 0 -2m0 -4h-6a1 1 0 0 0 0 2h6a1 1 0 0 0 0 -2m-1 -9a2 2 0 1 1 0 4h-4a2 2 0 1 1 0 -4z" /> </svg>',
    "clipboard-data":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-clipboard-data" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M17.997 4.17a3 3 0 0 1 2.003 2.83v12a3 3 0 0 1 -3 3h-10a3 3 0 0 1 -3 -3v-12a3 3 0 0 1 2.003 -2.83a4 4 0 0 0 3.997 3.83h4a4 4 0 0 0 3.98 -3.597zm-8.997 7.83a1 1 0 0 0 -1 1v4a1 1 0 0 0 2 0v-4a1 1 0 0 0 -1 -1m3 3a1 1 0 0 0 -1 1v1a1 1 0 0 0 1 1l.117 -.007a1 1 0 0 0 .883 -.993v-1a1 1 0 0 0 -1 -1m3 -1a1 1 0 0 0 -1 1v2a1 1 0 0 0 2 0v-2a1 1 0 0 0 -1 -1m-1 -12a2 2 0 1 1 0 4h-4a2 2 0 1 1 0 -4z" /> </svg>',
    copy: '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-copy" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M20.926 7.074a3.67 3.67 0 0 1 1.074 2.593v8.666a3.667 3.667 0 0 1 -3.667 3.667h-8.666a3.667 3.667 0 0 1 -3.667 -3.667v-8.666q 0 -.053 .005 -.102a3.66 3.66 0 0 1 3.662 -3.565h8.666c.973 0 1.905 .386 2.593 1.074" /> <path d="M17.374 3.514a1 1 0 1 1 -1.748 .972c-.221 -.398 -.342 -.486 -.626 -.486h-10c-.548 0 -1 .452 -1 1v9.998c0 .36 .194 .692 .507 .87a1 1 0 1 1 -.99 1.738a3 3 0 0 1 -1.517 -2.606v-10c0 -1.652 1.348 -3 3 -3h10c1.094 0 1.828 .533 2.374 1.514" /> </svg>',
    cube: '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-cube" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M21 16.008v-8.018a1.98 1.98 0 0 0 -1 -1.717l-7 -4.008a2.016 2.016 0 0 0 -2 0l-7 4.008c-.619 .355 -1 1.01 -1 1.718v8.018c0 .709 .381 1.363 1 1.717l7 4.008a2.016 2.016 0 0 0 2 0l7 -4.008c.619 -.355 1 -1.01 1 -1.718" /> <path d="M12 22v-10" /> <path d="M12 12l8.73 -5.04" /> <path d="M3.27 6.96l8.73 5.04" /> </svg>',
    pointer:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-pointer" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M3.039 4.277l3.904 13.563c.185 .837 .92 1.516 1.831 1.642l.17 .016a2.2 2.2 0 0 0 1.982 -1.006l.045 -.078l1.4 -2.072l4.05 4.05a2.067 2.067 0 0 0 2.924 0l1.047 -1.047c.388 -.388 .606 -.913 .606 -1.461l-.008 -.182a2.067 2.067 0 0 0 -.598 -1.28l-4.047 -4.048l2.103 -1.412c.726 -.385 1.18 -1.278 1.053 -2.189a2.2 2.2 0 0 0 -1.701 -1.845l-13.524 -3.89a1 1 0 0 0 -1.236 1.24z" /> </svg>',
    restore:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-restore" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M3.06 13a9 9 0 1 0 .49 -4.087" /> <path d="M3 4.001v5h5" /> <path d="M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> </svg>',
    "grid-dots":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-grid-dots" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M4 5a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M11 5a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M18 5a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M4 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M18 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M4 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M11 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M18 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> </svg>',
    "square-plus":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-square-plus" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M9 12h6" /> <path d="M12 9v6" /> <path d="M3 5a2 2 0 0 1 2 -2h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14" /> </svg>',
    edit: '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-edit" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M8 7a1 1 0 0 1 -1 1h-1a1 1 0 0 0 -1 1v9a1 1 0 0 0 1 1h9a1 1 0 0 0 1 -1v-1a1 1 0 0 1 2 0v1a3 3 0 0 1 -3 3h-9a3 3 0 0 1 -3 -3v-9a3 3 0 0 1 3 -3h1a1 1 0 0 1 1 1" /> <path d="M14.596 5.011l4.392 4.392l-6.28 6.303a1 1 0 0 1 -.708 .294h-3a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 .294 -.708zm6.496 -2.103a3.097 3.097 0 0 1 .165 4.203l-.164 .18l-.693 .694l-4.387 -4.387l.695 -.69a3.1 3.1 0 0 1 4.384 0" /> </svg>',
    lock: '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-lock" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 2a5 5 0 0 1 5 5v3a3 3 0 0 1 3 3v6a3 3 0 0 1 -3 3h-10a3 3 0 0 1 -3 -3v-6a3 3 0 0 1 3 -3v-3a5 5 0 0 1 5 -5m0 12a2 2 0 0 0 -1.995 1.85l-.005 .15a2 2 0 1 0 2 -2m0 -10a3 3 0 0 0 -3 3v3h6v-3a3 3 0 0 0 -3 -3" /> </svg>',
  };
  function node(tag, cls = "", label = "") {
    const el = document.createElement(tag);
    el.className = cls;
    el.textContent = label;
    return el;
  }
  function icon(name) {
    const el = node("span", "buildIcon");
    el.setAttribute("aria-hidden", "true");
    el.innerHTML = symbols[name];
    return el;
  }
  function button(label, glyph, fn) {
    const b = node("button", "", label);
    b.type = "button";
    b.prepend(icon(glyph));
    b.onclick = fn;
    return b;
  }
  const toolbar = node("div", "buildBar"),
    body = node("div", "buildBody"),
    footer = node("div", "buildBar");
  const apply = button("Apply", "edit", commit),
    reset = button("Revert", "restore", () => draw(data, panel, frame));
  const choose = button("Edit", "pointer", () => arm(false)),
    place = button("Create", "square-plus", () => arm(true));
  const hint = node("small", "buildHint");
  hint.setAttribute("role", "status");
  toolbar.append(choose, place);
  footer.append(reset, apply);
  apply.className = "buildApply";
  root.append(toolbar, body, hint, footer);
  let scope = "",
    active = false,
    serial = 0,
    epoch = 0,
    busy = false,
    data = null,
    fields = {},
    shape = null,
    vectors = {},
    faceState = null,
    decimals = 5,
    panel = "transform",
    frame = "region",
    basis = null,
    geometryMode = false,
    stale = false,
    verifying = false,
    refreshTimer = 0,
    calculation = null;
  const labels = {
    position: "Position",
    size: "Size",
    rotation: "Rotation",
    cut: "Path cut",
    slice: "Slice",
    hollow: "Hollow (%)",
    twist: "Twist (°)",
    hole: "Hollow shape",
    skew: "Skew",
    top: "Bevel",
    shear: "Shear",
    taper: "Taper",
    radius: "Radius",
    turns: "Revolutions",
  };
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  function mode(create) {
    choose.setAttribute("aria-pressed", create === false);
    place.setAttribute("aria-pressed", create === true);
  }
  function release() {
    if (data?.object)
      command("build", { action: "clear", target: data.target }).catch(
        () => {},
      );
  }
  function clear(text) {
    closeCalculation();
    body.inert = false;
    clearTimeout(refreshTimer);
    serial++;
    geometryMode = false;
    verifying = stale = false;
    data = basis = null;
    faceState = null;
    frame = "region";
    fields = {};
    shape = null;
    mode(null);
    hint.textContent = "";
    body.replaceChildren();
    if (text) body.append(node("div", "buildEmpty", text));
    footer.hidden = true;
    choose.disabled = place.disabled = busy;
  }
  function idle() {
    clear(
      busy
        ? "Waiting for simulator confirmation…"
        : "Choose Edit and click an object in the viewport, or choose Create and click bare terrain.",
    );
  }
  function arm(create) {
    if (!active || busy) return;
    if (!discard()) return;
    if (!monitor.pickBuild(create))
      return notice("Enable the native viewport and leave mouselook first.");
    release();
    clear(
      create
        ? "Click bare terrain to choose a building site."
        : "Click an object to inspect its linkset.",
    );
    mode(create);
    hint.textContent = "Press Esc to cancel.";
  }
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && active && !busy && !data) {
      pickRoot = false;
      monitor.pickBuild(null);
      idle();
    }
  });
  function discard() {
    return (
      (!Object.values(fields).some(changed) &&
        !shape?.selectedIndex &&
        !calculation) ||
      window.confirm("Discard these unapplied changes?")
    );
  }
  async function pick({ x, y, create, area, part, tab, surface, site }) {
    if (!active || busy || verifying || !scope) return;
    let payload;
    if (surface != null) {
      if (
        typeof surface !== "string" ||
        !surface.startsWith("selection:") ||
        create
      )
        return;
      payload = {
        action: tab === "contents" ? "open_surface" : "surface",
        target: surface,
      };
    } else if (typeof area === "string" && area)
      payload = { action: "area", target: area };
    else if (
      Number.isInteger(part) &&
      !stale &&
      !data?.object?.changed &&
      data?.object &&
      part >= 0 &&
      part < data.object.parts
    ) {
      payload = { action: "part", target: data.target, input: { part } };
    } else if ([x, y].every((v) => Number.isFinite(v) && v >= 0 && v <= 1)) {
      if (create && site === null) return;
      payload = {
        action: create ? "terrain" : "pick",
        input: { x, y, ...(create && site !== undefined ? { site } : {}) },
      };
    } else return;
    if (!discard()) return;
    const stepping = payload.action === "part";
    const adding = pickRoot && !create;
    pickRoot = false;
    const space = stepping ? frame : "region";
    const focus =
      stepping && root.contains(document.activeElement)
        ? document.activeElement.closest(".buildParts button")?.dataset.step ||
          "select"
        : null;
    monitor.pickBuild(null);
    if (payload.action !== "part") release();
    clear(create ? "Checking land permissions…" : "Reading object properties…");
    mode(!!create);
    const n = serial;
    try {
      let reply = await command("build", payload);
      for (let i = 0; reply.pending && i < 24; i++) {
        await sleep(400);
        if (n !== serial) return;
        reply = await command("build", {
          action: "inspect",
          target: reply.target,
        });
      }
      if (n !== serial) return;
      if (!reply.target || !(reply.object || reply.ground))
        throw Error("No properties received. Select again.");
      if (
        !stepping &&
        tab === "contents" &&
        !(reply.object?.general?.contents && reply.object.editable)
      ) {
        throw Error("Contents are unavailable for this selection.");
      }
      draw(
        reply,
        stepping
          ? panel
          : adding
            ? "links"
            : ["general", "contents"].includes(tab)
              ? tab
              : "transform",
        space,
      );
      // Keep keyboard navigation in the floater, but never steal focus
      // from a different editor opened while the viewer queried this part.
      if (focus && document.activeElement === document.body)
        body
          .querySelector(
            focus === "select"
              ? ".buildParts select"
              : '.buildParts button[data-step="' + focus + '"]',
          )
          ?.focus({ preventScroll: true });
    } catch (e) {
      if (n === serial) clear(e.message);
    }
  }
  document.addEventListener("cypher-build-pick", (e) => pick(e.detail ?? {}));

  // This draft updates one field. Only the existing, separately reviewed
  // Apply/Create path is allowed to change the selected prim.
  function closeCalculation() {
    if (!calculation) return;
    calculation.remove();
    calculation = null;
    body.inert = footer.inert = false;
  }
  function expression(source, text, select = false) {
    if (calculation || !active || source.disabled || busy || stale || verifying)
      return;
    const editor = node("div", "buildExpression");
    calculation = editor;
    const name = source.getAttribute("aria-label");
    const input = node("input");
    input.setAttribute("aria-label", name + " expression");
    input.autocomplete = "off";
    input.spellcheck = false;
    input.maxLength = 96;
    input.value = text;
    const result = node("small", "", name);
    result.setAttribute("role", "status");
    input.oninput = () => {
      result.textContent = name;
    };
    const use = node("button", "", "=");
    use.type = "button";
    use.setAttribute("aria-label", "Calculate");
    const cancel = node("button", "", "Cancel");
    cancel.type = "button";
    const close = () => {
      closeCalculation();
      source.focus({ preventScroll: true });
    };
    cancel.onclick = close;
    const valid = () =>
      editor === calculation && !source.disabled && active && !stale;
    use.onclick = async () => {
      if (!valid() || input.readOnly || !input.value.trim()) return;
      input.readOnly = use.disabled = true;
      try {
        const reply = await command("build", {
          action: "calculate",
          target: data.target,
          input: { text: input.value },
        });
        if (!valid()) return;
        if (!Number.isFinite(reply.value))
          throw Error("Enter a finite number or calculation.");
        source.value = String(
          Number(reply.value.toFixed(originalAxis.has(source) ? 7 : 4)),
        );
        close();
        source.dispatchEvent(new Event("input", { bubbles: true }));
      } catch (error) {
        if (!valid()) return;
        result.textContent = name + " — " + error.message;
        input.readOnly = use.disabled = false;
        input.focus();
      }
    };
    editor.onkeydown = (e) => {
      if (e.isComposing || !["Escape", "Enter"].includes(e.key)) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape" || e.target === cancel) close();
      else use.click();
    };
    editor.append(result, input, use, cancel);
    body.inert = footer.inert = true;
    root.insertBefore(editor, footer);
    input.focus();
    if (select) input.select();
    else input.setSelectionRange(text.length, text.length);
  }
  // Mirrors native Build spin_key_scale. Only a focused field takes the
  // wheel, so the rest of a long Build window still scrolls normally.
  const precision = (e) =>
    e.altKey ? 10 : e.ctrlKey ? 0.1 : e.shiftKey ? 0.01 : 1;
  // Keep the inspected float independent from the rounded field text. A
  // nudge, copy or sibling-axis edit must not quantize the other axes.
  const originalAxis = new WeakMap();
  // A deliberate snap can match the rounded display and still change
  // the actual value. Compare edited axes with their unrounded original.
  function setAxis(input, value) {
    input.value = String(value);
    input.defaultValue = String(originalAxis.get(input));
  }
  function untouched(input) {
    return input.type === "number"
      ? input.valueAsNumber === Number(input.defaultValue)
      : input.value === input.defaultValue;
  }
  function numericValue(input) {
    return originalAxis.has(input) && untouched(input)
      ? originalAxis.get(input)
      : input.valueAsNumber;
  }
  function formatAxis(input) {
    const value = originalAxis.get(input);
    const rounded = Number(value.toFixed(decimals));
    // A short precision must never make a legal small size look invalid.
    const display =
      (input.min && rounded < Number(input.min)) ||
      (input.max && rounded > Number(input.max))
        ? value
        : rounded;
    input.defaultValue = input.value = String(display);
  }
  function spin(input, value) {
    if (
      !Number.isFinite(value) ||
      input.disabled ||
      busy ||
      stale ||
      verifying ||
      calculation
    )
      return;
    const min = input.min ? Number(input.min) : -Infinity;
    const max = input.max ? Number(input.max) : Infinity;
    const next = Math.max(
      min,
      Math.min(max, Number(value.toFixed(originalAxis.has(input) ? 7 : 4))),
    );
    if (next === numericValue(input)) return;
    input.value = String(next);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }
  function number(name, v, step, disabled) {
    const input = node("input");
    input.type = "number";
    input.setAttribute("aria-label", name);
    input.step = "any";
    input.value = String(Number(v.toFixed(4)));
    input.defaultValue = input.value;
    input.disabled = disabled;
    input.oninput = dirty;
    if (!disabled)
      input.title =
        "Double-click or press = for calculations. Alt ×10, Ctrl ×0.1, Shift ×0.01.";
    input.ondblclick = () => expression(input, input.value, true);
    input.onpaste = (e) => {
      const text = e.clipboardData?.getData("text/plain").trim();
      if (
        !text ||
        text.length > 96 ||
        !/[+*/^%()=]/.test(text) ||
        (text.includes(",") && !text.includes("("))
      )
        return;
      e.preventDefault();
      e.stopPropagation();
      expression(input, text);
    };
    input.onkeydown = (e) => {
      if (e.defaultPrevented || e.isComposing) return;
      if (
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey &&
        ["=", "+", "*", "/", "^", "%", "("].includes(e.key)
      ) {
        e.preventDefault();
        e.stopPropagation();
        expression(
          input,
          e.key === "="
            ? input.value
            : (e.key === "(" ? "" : input.value) + e.key,
          e.key === "=",
        );
        return;
      }
      if (!["ArrowUp", "ArrowDown"].includes(e.key)) return;
      e.preventDefault();
      e.stopPropagation();
      spin(
        input,
        numericValue(input) +
          (e.key === "ArrowUp" ? 1 : -1) * step * precision(e),
      );
    };
    input.addEventListener(
      "wheel",
      (e) => {
        if (
          document.activeElement !== input ||
          e.metaKey ||
          !e.deltaY ||
          !e.cancelable
        )
          return;
        e.preventDefault();
        e.stopPropagation();
        spin(
          input,
          numericValue(input) - Math.sign(e.deltaY) * step * precision(e),
        );
      },
      { passive: false },
    );
    return input;
  }
  // Native Build keeps one clipboard per transform row. System paste
  // is explicit and accepts only a finite numeric vector, never commands.
  function vectorActions(block, name) {
    const row = node("span", "buildVectorActions");
    const kind = labels[name].toLowerCase();
    function action(text, glyph, fn) {
      const el = button("", glyph, fn);
      el.title = text;
      el.setAttribute("aria-label", text);
      row.append(el);
      return el;
    }
    const n = serial;
    function paste(v) {
      if (n !== serial || stale || busy || verifying || calculation || !v)
        return;
      fields[name].forEach((el, i) => setAxis(el, v[i]));
      const lock = block.querySelector(".buildUniform input");
      if (lock) lock.checked = false;
      dirty();
    }
    function parse(text) {
      if (n !== serial || !text) return;
      const tokens = text
        .trim()
        .replace(/^<|>$/g, "")
        .split(",")
        .map((t) => t.trim());
      if (
        tokens.length !== 3 ||
        !tokens.every(
          (t) =>
            /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(t) &&
            Number.isFinite(Number(t)),
        )
      ) {
        notice("Expected three numbers, e.g. <1, 2, 3>.");
        return;
      }
      paste(tokens.map(Number));
    }
    const system = action(
      "Paste " + kind + " from system clipboard",
      "clipboard-text",
      async () => {
        try {
          parse(await navigator.clipboard.readText());
        } catch {
          if (n === serial)
            parse(window.prompt("Paste " + kind + " as <X, Y, Z>"));
        }
      },
    );
    block.addEventListener("paste", (e) => {
      const text = e.clipboardData?.getData("text/plain");
      if (!text?.includes(",")) return;
      e.preventDefault();
      parse(text);
    });
    const stored = action("Paste stored " + kind, "clipboard-data", () =>
      paste(vectors[name]),
    );
    stored.disabled = !vectors[name];
    const copy = action("Copy " + kind, "copy", async () => {
      const inputs = fields[name];
      if (
        inputs.some(
          (f) => !f.validity.valid || !Number.isFinite(f.valueAsNumber),
        )
      )
        return;
      vectors[name] = inputs.map(numericValue);
      stored.disabled = false;
      const text =
        "<" + vectors[name].map((v) => v.toFixed(decimals)).join(", ") + ">";
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        if (n === serial)
          notice("Stored " + kind + " in Build. System clipboard unavailable.");
      }
    });
    block.firstChild.append(row);
    // Native vec_block's context menu. Keep the browser's own editing menu
    // inside text fields and the clipboard buttons usable on touch screens.
    block.oncontextmenu = (e) => {
      if (
        e.target.closest("input,.buildUniform,.buildVectorMenu") ||
        n !== serial ||
        stale ||
        verifying ||
        busy ||
        calculation
      )
        return;
      const menu = node("div", "buildVectorMenu");
      if (!menu.showPopover) return;
      e.preventDefault();
      e.stopPropagation();
      menu.popover = "auto";
      menu.setAttribute("role", "menu");
      menu.setAttribute("aria-label", labels[name]);
      for (const [source, title] of [
        [copy, "Copy vector"],
        [stored, "Paste the copied vector"],
        [system, "Paste from the system clipboard"],
      ]) {
        const item = node("button", "", title);
        item.type = "button";
        item.setAttribute("role", "menuitem");
        item.prepend(source.firstChild.cloneNode(true));
        item.disabled = source.disabled;
        item.onclick = () => {
          menu.hidePopover();
          if (
            n === serial &&
            active &&
            !stale &&
            !busy &&
            !verifying &&
            !calculation
          )
            source.click();
        };
        menu.append(item);
      }
      menu.ontoggle = () => {
        if (!menu.matches(":popover-open")) menu.remove();
      };
      menu.onkeydown = (event) => {
        if (!["ArrowUp", "ArrowDown", "Escape"].includes(event.key)) return;
        event.preventDefault();
        event.stopPropagation();
        if (event.key === "Escape") {
          menu.hidePopover();
          copy.focus({ preventScroll: true });
          return;
        }
        const items = [...menu.querySelectorAll("button:enabled")];
        const index = items.indexOf(document.activeElement);
        items[
          (index + items.length + (event.key === "ArrowDown" ? 1 : -1)) %
            items.length
        ]?.focus();
      };
      block.append(menu);
      menu.showPopover();
      const rect = row.getBoundingClientRect();
      menu.style.left =
        Math.max(
          4,
          Math.min(e.clientX || rect.left, innerWidth - menu.offsetWidth - 4),
        ) + "px";
      menu.style.top =
        Math.max(
          4,
          Math.min(
            e.clientY || rect.bottom,
            innerHeight - menu.offsetHeight - 4,
          ),
        ) + "px";
      menu.firstChild.focus({ preventScroll: true });
    };
  }
  function axisDrag(label, input, step) {
    label.className = "buildAxis";
    label.title = "Drag the axis to adjust. Alt ×10, Ctrl ×0.1, Shift ×0.01.";
    let start;
    label.onpointerdown = (e) => {
      if (
        e.target !== label ||
        e.button !== 0 ||
        !e.isPrimary ||
        !Number.isFinite(input.valueAsNumber) ||
        input.disabled
      )
        return;
      e.preventDefault();
      label.setPointerCapture(e.pointerId);
      start = {
        x: e.clientX,
        value: numericValue(input),
        id: e.pointerId,
        scale: precision(e),
      };
      input.focus({ preventScroll: true });
    };
    label.onpointermove = (e) => {
      if (start?.id !== e.pointerId || !label.hasPointerCapture(e.pointerId))
        return;
      const dx = e.clientX - start.x;
      spin(input, start.value + dx * step * 0.25 * start.scale);
    };
    label.onpointercancel = () => {
      if (start) spin(input, start.value);
    };
    label.onlostpointercapture = () => {
      start = null;
    };
  }
  function vector(name, values, disabled) {
    const block = node("div", "buildVector");
    block.append(
      node(
        "strong",
        "",
        labels[name] + (name === "rotation" ? " (°)" : " (m)"),
      ),
    );
    block.addEventListener(
      "input",
      (event) => {
        const input = event.target;
        if (originalAxis.has(input))
          input.defaultValue = String(originalAxis.get(input));
      },
      true,
    );
    if (name === "size" && !disabled) {
      const toggle = node("label", "buildUniform");
      const lock = node("input");
      lock.type = "checkbox";
      toggle.append(lock, "Uniform");
      block.firstChild.append(toggle);
      block.addEventListener(
        "input",
        (e) => {
          const i = fields.size.indexOf(e.target);
          if (
            !lock.checked ||
            i < 0 ||
            !Number.isFinite(e.target.valueAsNumber)
          )
            return;
          const factor = numericValue(e.target) / values[i];
          fields.size.forEach((el, j) => {
            if (i !== j)
              setAxis(
                el,
                factor === 1
                  ? values[j]
                  : Number((values[j] * factor).toFixed(7)),
              );
          });
          dirty();
        },
        true,
      );
    }
    if (!disabled) vectorActions(block, name);
    fields[name] = values.map((value, i) => {
      const axis = "XYZ"[i],
        label = node("label", "", axis);
      const input = number(
        labels[name] + " " + axis,
        value,
        name === "rotation" ? 1 : 0.01,
        disabled,
      );
      if (name === "size") {
        input.min = data.min;
        input.max = data.max;
      }
      if (name === "rotation") {
        input.min = -9999;
        input.max = 9999;
      }
      originalAxis.set(input, value);
      formatAxis(input);
      if (!disabled) axisDrag(label, input, name === "rotation" ? 1 : 0.01);
      label.append(input);
      block.append(label);
      return input;
    });
    return block;
  }
  function changed(inputs) {
    return inputs.some(
      (f) =>
        !f.disabled &&
        (f.type === "checkbox"
          ? f.checked !== f.defaultChecked
          : !untouched(f)),
    );
  }
  function dirty() {
    if (panel === "texture" && data?.object) {
      const inputs = fields.face || [];
      const locked =
        !faceState?.editable || !inputs.length || busy || stale || verifying;
      footer.hidden = !faceState?.editable;
      reset.disabled = locked || !changed(inputs);
      apply.disabled =
        reset.disabled ||
        inputs.some(
          (input) =>
            !input.validity.valid ||
            (input.type === "number" && !Number.isFinite(input.valueAsNumber)),
        );
      return;
    }
    if (panel === "features" && data?.object) {
      const features = data.object.features;
      const material = fields.material[0],
        light = fields.light?.[0];
      const editingMaterial =
        features.canMaterial && material.value !== material.defaultValue;
      const controls = fields.light || [];
      if (light) {
        light.disabled = editingMaterial || busy || stale;
        for (const field of controls.slice(1))
          field.disabled = light.disabled || !light.checked;
      }
      const editingLight = controls.some((field) => changed([field]));
      material.disabled =
        !features.canMaterial || editingLight || busy || stale;
      const valid = editingMaterial
        ? Number.isInteger(Number(material.value)) &&
          Number(material.value) >= 0 &&
          Number(material.value) <= 6
        : editingLight &&
          controls.every((input) => input.disabled || input.validity.valid);
      apply.disabled = !valid || stale || busy;
      reset.disabled = (!editingLight && !editingMaterial) || stale || busy;
      if (!stale && editingLight)
        hint.textContent =
          "Apply the light change before changing the physics material.";
      else if (!stale && features.canMaterial)
        hint.textContent =
          "Physics material affects collisions and sounds. Textures stay unchanged.";
      return;
    }
    if (panel === "general" && data?.object?.editable) {
      const name = fields.name[0],
        description = fields.description[0];
      const current =
        name.value !== name.defaultValue
          ? name
          : description.value !== description.defaultValue
            ? description
            : null;
      name.disabled = stale || current === description;
      description.disabled = stale || current === name;
      const invalid =
        current &&
        (!/^[ -~]*$/.test(current.value) ||
          current.value.includes("|") ||
          (current === name && !current.value.trim()));
      if (!stale)
        hint.textContent = invalid
          ? "Use printable ASCII without the pipe character. Names cannot be blank."
          : current
            ? "Apply one property at a time."
            : "";
      apply.disabled = !current || invalid || stale || busy;
      reset.disabled = !current || stale || busy;
      return;
    }
    if (geometryMode && fields.hole) {
      const hole = fields.hole[0];
      if (!stale) {
        hole.disabled = fields.hollow[0].valueAsNumber <= 0;
        if (hole.disabled) hole.value = hole.defaultValue;
      }
    }
    const invalid = Object.values(fields)
      .flat()
      .some(
        (f) =>
          !f.disabled &&
          (!f.validity.valid || !Number.isFinite(Number(f.value)) || !f.value),
      );
    const edited = Object.values(fields).some(changed);
    const badCut = [fields.cut, fields.slice].some(
      (pair) =>
        pair && pair[1].valueAsNumber - pair[0].valueAsNumber < 0.019999,
    );
    if (geometryMode && !stale)
      hint.textContent = badCut
        ? "Cuts must span at least 0.02."
        : "Shape changes can affect faces and textures.";
    apply.disabled =
      invalid ||
      badCut ||
      (!data?.ground && !edited) ||
      busy ||
      stale ||
      verifying;
    reset.disabled = stale || verifying || (!edited && !shape?.selectedIndex);
  }
  // Browser construction preferences mirror build/ui/floaters.rs. Only
  // refresh untouched fields, never reinterpret a draft or an open review.
  function decimalPrecision() {
    const value = window.cypherBuildSetting?.("decimal_precision");
    return Number.isInteger(value) && value >= 0 && value <= 7 ? value : 5;
  }
  function rotationStep() {
    const value = window.cypherBuildSetting?.("rotation_step");
    return Number.isFinite(value) && value >= 0.01 && value <= 359.99
      ? value
      : 1;
  }
  document.addEventListener("cypher-build-settings", () => {
    if (
      panel !== "transform" ||
      !data ||
      stale ||
      busy ||
      verifying ||
      calculation
    )
      return;
    decimals = decimalPrecision();
    for (const input of Object.values(fields).flat())
      if (
        originalAxis.has(input) &&
        untouched(input) &&
        document.activeElement !== input
      )
        formatAxis(input);
    const step = body.querySelector(".buildAngle input");
    if (step && untouched(step) && document.activeElement !== step)
      step.defaultValue = step.value = String(rotationStep());
  });
  function grid(rotation = false) {
    const row = node("div", "buildGrid"),
      step = rotation
        ? number("Angle (degrees)", rotationStep(), 0.1, false)
        : number("Grid resolution", data.grid || 0.5, 0.01, false);
    if (rotation) row.classList.add("buildAngle");
    step.min = rotation ? 0.01 : 0.001;
    step.max = rotation ? 359.99 : 1024;
    step.oninput = () =>
      (snap.disabled =
        stale || !step.validity.valid || !(step.valueAsNumber > 0));
    const snap = button(
      rotation ? "Snap to angle" : "Snap to grid",
      rotation ? "angle" : "grid-dots",
      () => {
        const tile = step.valueAsNumber;
        if (
          stale ||
          busy ||
          verifying ||
          calculation ||
          !step.validity.valid ||
          !(tile > 0)
        )
          return;
        for (const f of rotation ? fields.rotation : fields.position) {
          const value = numericValue(f);
          if (Number.isFinite(value))
            setAxis(
              f,
              Number(
                (
                  Math.sign(value) *
                  Math.round(Math.abs(value) / tile) *
                  tile
                ).toFixed(7),
              ),
            );
        }
        dirty();
      },
    );
    snap.title = rotation
      ? "Round all three rotation angles in the draft to the nearest increment."
      : "Round all three position coordinates in the draft to the nearest grid line.";
    row.append(snap, step, rotation ? "°" : "m");
    return row;
  }
  const holeShapes = {
    0: "Default",
    16: "Circle",
    32: "Square",
    48: "Triangle",
  };
  function geometryForm(g) {
    const form = node("div", "buildGeometry");
    form.append(
      node("strong", "", g.name),
      node("small", "", "Begin"),
      node("small", "", "End"),
    );
    labels.slice =
      g.type === 3 ? "Hollow cut" : g.angle === 360 ? "Profile cut" : "Slice";
    labels.top = g.type >= 4 ? "Hole size" : "Bevel";
    function row(key, step, min, max, axes = false) {
      if (!g[key]) return;
      form.append(node("span", "", labels[key]));
      fields[key] = g[key].map((v, i) => {
        const input = number(
          labels[key] +
            (axes
              ? i === 0
                ? " X"
                : " Y"
              : g[key].length > 1
                ? i === 0
                  ? " begin"
                  : " end"
                : ""),
          v,
          step,
          false,
        );
        input.min = min;
        input.max = Array.isArray(max) ? max[i] : max;
        form.append(input);
        return input;
      });
      if (g[key].length === 1) form.append(node("span"));
    }
    row("cut", 0.025, 0, 1);
    row("hollow", 5, 0, 95);
    if (g.hole) {
      const hole = node("select");
      hole.setAttribute("aria-label", labels.hole);
      for (const [value, label] of Object.entries(holeShapes))
        hole.append(new Option(label, value));
      hole.value = hole.defaultValue = String(g.hole[0]);
      hole.onchange = dirty;
      fields.hole = [hole];
      form.append(node("span", "", labels.hole), hole);
    }
    row("skew", 0.05, -0.95, 0.95);
    row("twist", g.angle / 20, -g.angle, g.angle);
    row("slice", 0.025, 0, 1);
    if (g.top) {
      form.append(node("span"), node("small", "", "X"), node("small", "", "Y"));
      row(
        "top",
        0.05,
        g.type >= 4 ? 0.05 : g.type === 3 ? 0 : -1,
        g.type >= 4 ? [1, 0.5] : 1,
        true,
      );
      row("shear", 0.05, -0.5, 0.5, true);
      if (g.type !== 0) row("taper", 0.05, -1, 1, true);
      row("radius", 0.05, -1, 1);
      row("turns", 0.1, 1, 4);
    }
    return form;
  }
  function rights(record) {
    return (
      ["move", "modify", "copy", "transfer"]
        .filter((key) => record[key])
        .map((key) => key[0].toUpperCase() + key.slice(1))
        .join(" · ") || "None"
    );
  }
  function generalForm(object) {
    const g = object.general;
    const form = node("dl", "buildGeneral");
    const row = (label, value) =>
      form.append(node("dt", "", label), node("dd", "", value));
    if (object.editable) {
      for (const [key, caption, limit] of [
        ["name", "Name", 63],
        ["description", "Description", 127],
      ]) {
        const input = node("input");
        input.type = "text";
        input.autocomplete = "off";
        input.maxLength = limit;
        input.value = input.defaultValue = object[key] || "";
        input.setAttribute("aria-label", "Object " + key);
        input.oninput = dirty;
        fields[key] = [input];
        const holder = node("dd");
        holder.append(input);
        form.append(node("dt", "", caption), holder);
      }
    }
    row("Creator", g.creator || "Unknown");
    row(
      "Owner",
      object.owned ? "You" : g.group ? "Group" : g.owner || "Unknown",
    );
    if (g.created)
      row("Created", new Date(g.created * 1000).toLocaleDateString());
    row("Permissions", rights(g));
    row("Price", g.price == null ? "Not for sale" : "L$" + g.price);
    row("Scripted", g.scripted ? "Yes" : "No");
    row("Touch", g.touch ? "Yes" : "No");
    row(
      "Region position",
      object.position.map((v) => Number(v.toFixed(3))).join(", ") + " m",
    );
    return form;
  }
  // build/ui/mod.rs::step_link walks the root followed by its children.
  // The hosted root is a whole-linkset transform, never a root-only move.
  function stepPart(direction) {
    const object = data?.object;
    if (
      !active ||
      stale ||
      busy ||
      verifying ||
      calculation ||
      object?.changed ||
      !object?.general ||
      !(object.parts > 1)
    )
      return;
    const part = ((object.part || 0) + direction + object.parts) % object.parts;
    pick({ part, tab: panel });
  }
  root.addEventListener("keydown", (e) => {
    if (
      e.defaultPrevented ||
      e.isComposing ||
      !e.ctrlKey ||
      e.altKey ||
      e.metaKey ||
      e.shiftKey ||
      ![",", "."].includes(e.key) ||
      !body.querySelector(".buildParts")
    )
      return;
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) stepPart(e.key === "." ? 1 : -1);
  });
  function links(object) {
    const row = node("div", "buildShape buildParts");
    const select = node("select");
    select.setAttribute("aria-label", "Edit linked parts");
    select.add(new Option("Whole linkset", "0"));
    for (let i = 1; i < object.parts; i++)
      select.add(new Option("Child " + i, String(i)));
    select.value = String(object.part || 0);
    select.disabled = !!object.changed;
    select.onchange = () => {
      const part = Number(select.value);
      select.value = String(object.part || 0);
      if (!calculation && part !== Number(select.value))
        pick({ part, tab: panel });
    };
    row.append(node("span", "", "Edit linked"), select);
    for (const [step, glyph, title, key] of [
      [-1, "caret-left", "Previous linked part", ","],
      [1, "caret-right", "Next linked part", "."],
    ]) {
      const arrow = button("", glyph, () => stepPart(step));
      arrow.disabled = !!object.changed;
      arrow.dataset.step = String(step);
      arrow.setAttribute("aria-label", title);
      arrow.setAttribute("aria-keyshortcuts", "Control+" + key);
      const target = ((object.part || 0) + step + object.parts) % object.parts;
      arrow.title =
        title +
        " (Ctrl+" +
        key +
        ") · " +
        (target ? "Child " + target : "Whole linkset");
      row.append(arrow);
    }
    return row;
  }
  // The Texture tab edits a numbered face of the chosen prim. Whole
  // linkset mode addresses its root only, never its children's surfaces.
  const hasFaces = (o) =>
    o?.editable &&
    !o.changed &&
    Number.isInteger(o.faceCount) &&
    o.faceCount > 0 &&
    o.faceCount <= 64;
  function tintHex(rgb) {
    return "#" + rgb.map((v) => v.toString(16).padStart(2, "0")).join("");
  }
  const transparency = (alpha) => Number(((1 - alpha) * 100).toFixed(2));
  function textureForm(info, initial) {
    const n = serial;
    const o = info.object;
    const wrap = node("div", "buildFace");
    const row = node("div", "buildShape buildParts");
    const select = node("select");
    select.setAttribute("aria-label", "Texture face");
    for (let i = 0; i < o.faceCount; i++)
      select.add(new Option("Face " + i, String(i)));
    row.append(
      node(
        "span",
        "",
        o.part ? "Child " + o.part : o.parts > 1 ? "Root only" : "Select face",
      ),
      select,
    );
    const detail = node("div");
    wrap.append(row, detail);
    const valid = () =>
      n === serial && active && !busy && !stale && info === data;
    function step(dir) {
      if (
        valid() &&
        !verifying &&
        !select.disabled &&
        o.faceCount > 1 &&
        discard()
      )
        read((faceState.index + dir + o.faceCount) % o.faceCount);
    }
    for (const [dir, glyph, title] of [
      [-1, "caret-left", "Previous face"],
      [1, "caret-right", "Next face"],
    ]) {
      const b = button("", glyph, () => step(dir));
      b.setAttribute("aria-label", title);
      b.title = title + (dir > 0 ? " (Ctrl+.)" : " (Ctrl+,)");
      row.append(b);
    }
    wrap.onkeydown = (e) => {
      if (
        e.defaultPrevented ||
        e.isComposing ||
        !e.ctrlKey ||
        e.metaKey ||
        e.shiftKey ||
        e.altKey ||
        ![",", "."].includes(e.key)
      )
        return;
      e.preventDefault();
      e.stopPropagation();
      if (!e.repeat) step(e.key === "." ? 1 : -1);
    };
    select.onchange = () => {
      const index = Number(select.value);
      select.value = String(faceState.index);
      if (
        valid() &&
        !verifying &&
        !select.disabled &&
        index !== faceState.index &&
        discard()
      )
        read(index);
    };
    async function read(index) {
      faceState = { index };
      fields = {};
      select.value = String(index);
      row
        .querySelectorAll("select,button")
        .forEach((el) => (el.disabled = true));
      detail.replaceChildren(node("small", "", "Reading face properties…"));
      hint.textContent = "";
      dirty();
      try {
        const reply = await command("build", {
          action: "face_read",
          target: info.target,
          input: { face: index },
        });
        if (!valid()) return;
        if (
          reply.face !== index ||
          reply.count !== o.faceCount ||
          !reply.revision ||
          !reply.values
        )
          throw Error("Face selection changed. Select the object again.");
        const form = node("dl", "buildGeneral");
        const editable = reply.editable === true && !reply.water && !reply.pbr;
        const values = reply.values;
        const tint = node("input");
        tint.type = "color";
        tint.value = tint.defaultValue = tintHex(values.rgb);
        const amount = number(
          "Transparency (%)",
          transparency(values.alpha),
          2,
          !editable,
        );
        amount.min = 0;
        amount.max = 100;
        const glow = number(
          "Glow",
          Number(values.glow.toFixed(3)),
          0.1,
          !editable,
        );
        glow.min = 0;
        glow.max = 1;
        const full = node("input");
        full.type = "checkbox";
        full.checked = full.defaultChecked = values.fullbright;
        const output = node("output", "", tint.value);
        function field(name, input) {
          const cell = node("dd");
          cell.append(input);
          input.disabled = !editable;
          input.setAttribute("aria-label", name);
          if (input === tint) cell.append(output);
          form.append(node("dt", "", name), cell);
        }
        tint.oninput = () => {
          output.textContent = tint.value;
          dirty();
        };
        full.onchange = dirty;
        field("Tint", tint);
        field("Transparency (%)", amount);
        field("Fullbright", full);
        field("Glow", glow);
        fields.face = [tint, amount, full, glow];
        faceState = { index, revision: reply.revision, editable };
        detail.replaceChildren(form);
        hint.textContent = reply.pbr
          ? "Read only. This face uses a PBR material."
          : reply.water
            ? "Read only. This face is used to occlude water."
            : editable
              ? "Only this face will change. Texture and material assets stay in the viewer."
              : "This face is read only.";
        dirty();
      } catch (error) {
        if (valid()) detail.replaceChildren(node("small", "", error.message));
      } finally {
        if (valid())
          row
            .querySelectorAll("select,button")
            .forEach((el) => (el.disabled = o.faceCount < 2));
      }
    }
    read(initial < o.faceCount ? initial : 0);
    return wrap;
  }
  async function reviewFace() {
    if (!faceState?.editable || verifying || stale || calculation) return;
    const n = serial,
      generation = epoch,
      target = data.target,
      object = data.object;
    const { index, revision } = faceState;
    const [tint, amount, full, glow] = fields.face;
    const patch = {};
    if (changed([tint]))
      patch.rgb = tint.value
        .slice(1)
        .match(/../g)
        .map((v) => parseInt(v, 16));
    if (changed([amount])) patch.alpha = (100 - amount.valueAsNumber) / 100;
    if (changed([full])) patch.fullbright = full.checked;
    if (changed([glow])) patch.glow = glow.valueAsNumber;
    body.inert = verifying = choose.disabled = place.disabled = true;
    dirty();
    try {
      const reply = await command("build", {
        action: "face_review",
        target,
        input: { face: index, revision },
        changes: patch,
      });
      if (n !== serial || !active || stale || generation !== epoch) return;
      if (
        !reply.review ||
        reply.face !== index ||
        !reply.before ||
        !reply.after
      )
        throw Error("Cannot review that face. Select it again.");
      const { before, after } = reply;
      const lines = [
        "Apply changes to face " +
          index +
          " of " +
          (object.name || "this object") +
          "?",
        data.region +
          (object.part
            ? " · Child " + object.part
            : object.parts > 1
              ? " · Root only"
              : ""),
      ];
      function compare(label, a, b) {
        if (a !== b) lines.push(label + "   " + a + " → " + b);
      }
      compare("Tint", tintHex(before.rgb), tintHex(after.rgb));
      compare(
        "Transparency",
        transparency(before.alpha) + "%",
        transparency(after.alpha) + "%",
      );
      compare(
        "Fullbright",
        before.fullbright ? "On" : "Off",
        after.fullbright ? "On" : "Off",
      );
      compare("Glow", before.glow.toFixed(3), after.glow.toFixed(3));
      if (lines.length === 2)
        return notice("No change at simulator precision.");
      if (
        !window.confirm(lines.join("\n")) ||
        n !== serial ||
        stale ||
        generation !== epoch
      )
        return;
      await sendEdit(
        generation,
        {
          action: "face_apply",
          target,
          input: { face: index, review: reply.review },
          enabled: true,
        },
        "Face confirmed.",
      );
    } catch (error) {
      if (n === serial) notice(error.message);
    } finally {
      if (n === serial) {
        body.inert = verifying = choose.disabled = place.disabled = false;
        dirty();
      }
    }
  }
  function featuresForm(object) {
    const f = object.features;
    const form = node("dl", "buildGeneral");
    function row(name, value) {
      const cell = node("dd");
      cell.append(value);
      form.append(node("dt", "", name), cell);
    }
    const format = (value) =>
      Number.isFinite(value) ? String(Number(value.toFixed(3))) : "—";
    const material = node("select");
    material.setAttribute("aria-label", "Physics material");
    for (const [index, name] of f.materials.entries()) {
      if (index < 7 || index === f.material)
        material.append(new Option(name, String(index)));
    }
    if (!f.materials[f.material])
      material.append(new Option("Unknown", String(f.material)));
    material.value = material.defaultValue = String(f.material);
    material.disabled = !object.editable || !f.canMaterial;
    material.onchange = dirty;
    fields.material = [material];
    row("Material", material);
    for (const [name, on] of [
      ["Physical", f.physical],
      ["Temporary", f.temporary],
      ["Phantom", f.phantom],
      ["Flexible", !!f.flexible],
      ...(!f.canLight ? [["Light", !!f.light]] : []),
    ]) {
      const check = node("input");
      check.type = "checkbox";
      check.checked = !!on;
      check.disabled = true;
      check.setAttribute("aria-label", name);
      row(name, check);
    }
    if (f.flexible) {
      row("Softness", format(f.flexible.softness));
      row("Gravity", format(f.flexible.gravity));
      row("Drag", format(f.flexible.drag));
      row("Wind", format(f.flexible.wind));
      row("Tension", format(f.flexible.tension));
    }
    if (f.canLight && object.editable) {
      // Native Features uses linear light values on the simulator and
      // sRGB for the swatch. Never send the projector or an unchanged color.
      const settings = f.light || { intensity: 1, radius: 10, falloff: 0.75 };
      const active = node("input");
      active.type = "checkbox";
      active.checked = active.defaultChecked = !!f.light;
      active.setAttribute("aria-label", "Light");
      active.onchange = dirty;
      row("Light", active);
      const color = node("input");
      color.type = "color";
      color.value = color.defaultValue =
        "#" +
        (settings.color || [255, 255, 255])
          .map((v) => v.toString(16).padStart(2, "0"))
          .join("");
      color.setAttribute("aria-label", "Light color");
      color.oninput = dirty;
      row("Color", color);
      fields.light = [active, color];
      for (const [name, label, step, max] of [
        ["intensity", "Intensity", 0.1, 1],
        ["radius", "Radius (m)", 0.1, 20],
        ["falloff", "Falloff", 0.25, 2],
      ]) {
        const field = number(label, settings[name], step, false);
        field.required = true;
        field.min = 0;
        field.max = max;
        field.dataset.light = name;
        fields.light.push(field);
        row(label, field);
      }
    } else if (f.light) {
      row("Intensity", format(f.light.intensity));
      row("Radius", format(f.light.radius) + " m");
      row("Falloff", format(f.light.falloff));
      row("Projector", f.light.projector ? "Yes" : "No");
    }
    return form;
  }
  function contents(info) {
    const container = node("div", "buildContents");
    const list = node("div", "buildItems"),
      nav = node("div", "buildBar");
    const position = node("small");
    const n = serial;
    let page = 0,
      reader = 0;
    const reload = button("Refresh", "restore", () => load(0, true));
    const prev = button("Previous", "clipboard-data", () => load(page - 64));
    const next = button("Next", "clipboard-data", () => load(page + 64));
    nav.append(reload, prev, next);
    container.append(nav, position, list);
    const types = {
      0: "Texture",
      1: "Sound",
      2: "Calling card",
      3: "Landmark",
      5: "Clothing",
      6: "Object",
      7: "Notecard",
      10: "Script",
      13: "Body part",
      20: "Animation",
      21: "Gesture",
      56: "Settings",
      57: "Material",
    };
    async function read(item, btn) {
      const request = ++reader,
        key = scope;
      const valid = () =>
        n === serial &&
        request === reader &&
        active &&
        !stale &&
        scope === key &&
        btn.isConnected;
      const label = btn.textContent;
      const buttons = list.querySelectorAll(".buildRead");
      buttons.forEach((b) => (b.disabled = true));
      btn.textContent = "Reading…";
      try {
        let ticket;
        for (let i = 0; i < 42 && valid(); i++) {
          const answer = await command("build", {
            action: "contents",
            target: info.target,
            input: { item: item.read, ...(ticket ? { ticket } : {}) },
          });
          if (!valid()) return;
          if (!answer.pending) {
            if (typeof answer.text !== "string")
              throw Error("Preview unavailable.");
            window.cypherContentPreview(
              key,
              { name: item.name, type: item.type },
              answer,
            );
            return;
          }
          if (!answer.ticket || (ticket && ticket !== answer.ticket))
            throw Error("Preview expired.");
          ticket = answer.ticket;
          await sleep(550);
        }
        if (valid()) notice("No preview received.");
      } catch (e) {
        if (valid()) notice(e.message);
      } finally {
        if (valid()) {
          btn.textContent = label;
          buttons.forEach((b) => (b.disabled = false));
        }
      }
    }
    async function load(offset, refresh = false) {
      reader++;
      prev.disabled = next.disabled = reload.disabled = true;
      list.replaceChildren();
      position.textContent = "Reading contents…";
      try {
        for (let i = 0; i < 28; i++) {
          if (n !== serial || stale) return;
          const result = await command("build", {
            action: "contents",
            target: info.target,
            input: { offset, refresh: refresh && i === 0 },
          });
          if (n !== serial || stale) return;
          if (result.pending) {
            await sleep(500);
            continue;
          }
          page = result.offset;
          const end = page + result.rows.length;
          position.textContent = result.total
            ? page + 1 + "–" + end + " of " + result.total
            : "No items.";
          prev.disabled = page === 0;
          next.disabled = end >= result.total;
          for (const item of result.rows) {
            const box = node("div", "buildItem");
            box.append(
              node("strong", "", item.name),
              node(
                "small",
                "",
                (types[item.type] || "Item") + " · " + rights(item),
              ),
            );
            if (
              item.read &&
              item.copy &&
              item.modify &&
              item.transfer &&
              [7, 10].includes(item.type) &&
              typeof window.cypherContentPreview === "function"
            ) {
              const btn = node(
                "button",
                "buildRead",
                item.type === 7 ? "Open notecard" : "View script",
              );
              btn.type = "button";
              btn.onclick = () => read(item, btn);
              box.append(btn);
            }
            list.append(box);
          }
          return;
        }
        throw Error("No contents received.");
      } catch (e) {
        position.textContent = e.message;
      } finally {
        if (n === serial && !stale) reload.disabled = false;
      }
    }
    load(0);
    return container;
  }
  // A root gets into this list only through a confirmed viewer property
  // read. The browser never constructs an object ID from a pick or name.
  const roots = new Map();
  let rootToken = null,
    rootRegion = "",
    pickRoot = false;
  function forgetLinks() {
    roots.clear();
    rootToken = null;
    rootRegion = "";
    pickRoot = false;
  }
  function rootDescription(row) {
    const xyz = row.position.map((v) => Number(v.toFixed(3))).join(", ");
    return (
      (row.name || "Object").replace(/[\r\n]/g, " ") +
      " · " +
      row.parts +
      (row.parts === 1 ? " prim" : " prims") +
      " · " +
      xyz +
      " m"
    );
  }
  function linkEditor(info) {
    const object = info.object,
      container = node("div", "buildLinkEditor");
    const n = serial;
    function valid() {
      return active && !busy && !stale && n === serial && data === info;
    }
    function control(text, run) {
      const b = node("button", "", text);
      b.type = "button";
      b.onclick = () => {
        if (valid() && !verifying) run();
      };
      return b;
    }
    async function review(action, input) {
      if (!valid() || verifying) return;
      const target = info.target;
      body.inert = verifying = choose.disabled = place.disabled = true;
      try {
        const reply = await command("build", { action, target, input });
        if (!valid()) return;
        if (action === "link_add") {
          if (!reply.token || !Array.isArray(reply.position))
            throw Error("Cannot inspect this root.");
          if (roots.has(reply.token))
            return notice("This object is already selected.");
          roots.set(reply.token, reply);
          rootRegion = JSON.stringify(info.gridCell);
          draw(info, "links");
          return;
        }
        const linking = action === "link_review";
        const items = reply.roots;
        if (
          !reply.review ||
          !Array.isArray(items) ||
          !items.length ||
          (linking &&
            (items.length !== roots.size ||
              items[0].token !== rootToken ||
              items.some(
                (item, i) => item.token !== [input.root, ...input.others][i],
              ))) ||
          (!linking &&
            (items.length !== 1 ||
              reply.detached !==
                (input.all ? object.parts - 1 : input.children.length)))
        )
          throw Error("Selection changed. Choose the objects again.");
        const lines = linking
          ? [
              "Link these objects into " + reply.parts + " prims?",
              "Root · " + rootDescription(items[0]),
              ...items.slice(1).map((row) => "Add · " + rootDescription(row)),
              "All linked parts of each source will move into this linkset.",
            ]
          : [
              input.all
                ? "Unlink all " + object.parts + " prims?"
                : "Unlink the selected children?",
              "Root · " + rootDescription(items[0]),
              input.all
                ? "Every prim will become an independent object."
                : "Detach children " +
                  input.children.join(", ") +
                  ". The root will retain " +
                  reply.parts +
                  (reply.parts === 1 ? " prim." : " prims."),
            ];
        if (!window.confirm([info.region, ...lines].join("\n")) || !valid())
          return;
        await sendEdit(
          epoch,
          {
            action: "link_apply",
            target,
            input: { review: reply.review },
            enabled: true,
          },
          linking ? "Link confirmed." : "Unlink confirmed.",
        );
      } catch (error) {
        if (valid()) notice(error.message);
      } finally {
        if (n === serial)
          body.inert = verifying = choose.disabled = place.disabled = false;
      }
    }
    const total = [...roots.values()].reduce(
      (sum, item) => sum + item.parts,
      0,
    );
    const heading = node(
      "strong",
      "",
      "Selection · " +
        roots.size +
        (roots.size === 1 ? " object" : " objects") +
        " · " +
        total +
        (total === 1 ? " prim" : " prims"),
    );
    const tools = node("div", "buildBar");
    const add = control("Add selected", () => review("link_add", {}));
    add.disabled = !!object.part || !object.editable || object.changed;
    const another = control("Pick another", () => {
      pickRoot = true;
      arm(false);
    });
    const clearList = control("Clear", () => {
      forgetLinks();
      draw(info, "links");
    });
    clearList.disabled = !roots.size;
    tools.append(add, another, clearList);
    container.append(heading, tools);
    const help = node(
      "small",
      "",
      object.part
        ? "Select Whole linkset to add this object."
        : "Add each object, then choose its destination root. Selections expire after two minutes.",
    );
    container.append(help);
    const list = node("div", "buildLinkList");
    for (const [token, row] of roots) {
      const entry = node("div", "buildLinkRow");
      const label = node("label");
      const radio = node("input");
      radio.type = "radio";
      radio.name = "buildLinkRoot";
      radio.checked = rootToken === token;
      radio.setAttribute("aria-label", "Use as root · " + rootDescription(row));
      radio.onchange = () => {
        if (valid() && !verifying && radio.checked) {
          rootToken = token;
          updateLink();
        }
      };
      const name = node("span", "", row.name || "Object");
      name.append(
        node(
          "small",
          "",
          row.parts +
            (row.parts === 1 ? " prim" : " prims") +
            " · " +
            row.position.map((v) => Number(v.toFixed(3))).join(", ") +
            " m",
        ),
      );
      label.append(radio, name);
      const remove = control("Remove", () => {
        roots.delete(token);
        if (rootToken === token) rootToken = null;
        draw(info, "links");
      });
      entry.append(label, remove);
      list.append(entry);
    }
    const link = control("Link", () =>
      review("link_review", {
        root: rootToken,
        others: [...roots.keys()].filter((t) => t !== rootToken),
      }),
    );
    function updateLink() {
      link.disabled = roots.size < 2 || !roots.has(rootToken) || total > 256;
    }
    updateLink();
    if (roots.size) {
      const destination = node("div", "buildBar buildRootChoice");
      destination.append(node("strong", "", "Choose root"), link);
      container.append(destination, list);
      if (total > 256)
        container.append(node("small", "", "Select at most 256 prims."));
    }
    if (object.parts > 1) {
      const selected = new Set();
      const parts = node("div", "buildDetachList");
      const unlink = control("Unlink selected", () =>
        review("unlink_review", {
          children: [...selected].sort((a, b) => a - b),
        }),
      );
      unlink.disabled = true;
      for (let i = 1; i < object.parts; i++) {
        const label = node("label");
        const box = node("input");
        box.type = "checkbox";
        box.onchange = () => {
          if (box.checked) selected.add(i);
          else selected.delete(i);
          unlink.disabled = !selected.size;
        };
        if (i === object.part) {
          box.checked = true;
          box.onchange();
        }
        label.append(box, "Child " + i);
        parts.append(label);
      }
      const buttons = node("div", "buildBar");
      buttons.append(
        unlink,
        control("Unlink all", () => review("unlink_review", { all: true })),
      );
      container.append(
        node("strong", "", "Unlink · current linkset"),
        parts,
        buttons,
      );
    }
    return container;
  }
  function tabs(info) {
    const tabs = node("div", "buildBar buildTabs");
    const list = ["transform"],
      o = info.object;
    if (o.general) list.unshift("general");
    if (o.geometry && o.editable && o.parts === 1) list.push("shape");
    if (o.features) list.push("features");
    if (hasFaces(o)) list.push("texture");
    if (o.links && o.editable && !o.changed) list.push("links");
    if (o.general?.contents && o.editable) list.push("contents");
    for (const value of list) {
      const tab = node("button", "", value[0].toUpperCase() + value.slice(1));
      tab.type = "button";
      tab.onclick = () => {
        if (stale || verifying || value === panel || !discard()) return;
        draw(info, value);
      };
      tab.setAttribute("aria-pressed", value === panel);
      tabs.append(tab);
    }
    return tabs;
  }
  function observe(n) {
    refreshTimer = setTimeout(async () => {
      if (n !== serial || !active || !data?.object || stale) return;
      if (verifying || document.hidden) return observe(n);
      try {
        const reply = await command("build", {
          action: "inspect",
          target: data.target,
        });
        if (n !== serial) return;
        if (reply.target !== data.target || !reply.object)
          throw Error("Select this object again.");
        if (JSON.stringify(reply.object) !== JSON.stringify(data.object)) {
          if (Object.values(fields).some(changed) || verifying || calculation)
            throw Error("Selection changed. Select again to edit.");
          draw(reply, panel, frame);
          return;
        }
        observe(n);
      } catch (e) {
        if (n !== serial) return;
        stale = true;
        closeCalculation();
        hint.textContent = e.message;
        body
          .querySelectorAll("input,button,select")
          .forEach((el) => (el.disabled = true));
        dirty();
      }
    }, 1800);
  }
  function coordinateFrame(info) {
    const row = node("label", "buildShape buildCoordinates");
    const select = node("select");
    select.setAttribute("aria-label", "Coordinate frame");
    select.append(new Option("Region", "region"));
    if (info.object.editable)
      select.append(
        new Option("World offsets", "offset"),
        new Option("Local offsets", "local"),
      );
    if (info.object.part && info.object.local)
      select.append(new Option("Linkset root", "parent"));
    select.value = frame;
    select.onchange = () => {
      const space = select.value;
      select.value = frame;
      if (!stale && !busy && !verifying && discard()) draw(info, panel, space);
    };
    row.append("Coordinates", select);
    return row;
  }
  function draw(info, requested = "transform", space = "region") {
    if (!info) return;
    const face = info.target === data?.target ? (faceState?.index ?? 0) : 0;
    if (roots.size && rootRegion !== JSON.stringify(info.gridCell))
      forgetLinks();
    clear("");
    panel = requested;
    if (
      (panel === "general" && !info.object?.general) ||
      (panel === "texture" && !hasFaces(info.object)) ||
      (panel === "links" &&
        (!info.object?.links ||
          !info.object.editable ||
          info.object.changed)) ||
      (panel === "features" && !info.object?.features) ||
      (panel === "contents" &&
        !(info.object?.general?.contents && info.object.editable)) ||
      (panel === "shape" &&
        !(
          info.object?.geometry &&
          info.object.editable &&
          info.object.parts === 1
        ))
    )
      panel = "transform";
    geometryMode = panel === "shape";
    data = info;
    decimals = decimalPrecision();
    const { ground, object } = data;
    mode(!!ground);
    const entry = ground || object;
    frame = panel === "transform" && object?.frames ? space : "region";
    if (
      (frame === "parent" && !(object?.part && object.local)) ||
      (frame !== "parent" && !object?.editable)
    )
      frame = "region";
    basis =
      frame === "region"
        ? entry
        : frame === "parent"
          ? { ...object, ...object.local }
          : { ...object, position: [0, 0, 0], rotation: [0, 0, 0] };
    const heading = node("div", "buildTitle");
    heading.append(
      icon(ground || object.editable ? "cube" : "lock"),
      node("strong", "", ground ? "Create primitive" : object.name || "Object"),
    );
    if (object && info.gridCell) {
      const shortcuts = node("span", "buildVectorActions");
      function addAction(title, glyph, run) {
        const b = button("", glyph, run);
        b.title = title;
        b.setAttribute("aria-label", title);
        shortcuts.append(b);
      }
      addAction("Zoom to object", "zoom-in", async () => {
        const n = serial;
        try {
          await command("build", { action: "zoom", target: info.target });
        } catch (e) {
          if (n === serial) notice(e.message);
        }
      });
      const location = () => ({
        region: info.region,
        grid: [...info.gridCell],
        position: [...object.position],
      });
      addAction("Show on map", "map-pin", () =>
        document.dispatchEvent(
          new CustomEvent("cypher-map-position", { detail: location() }),
        ),
      );
      addAction("Add waypoint", "flag", () => {
        document.dispatchEvent(
          new CustomEvent("cypher-waypoint", { detail: location() }),
        );
        openTool("pathing");
      });
      heading.append(shortcuts);
    }
    body.append(heading);
    if (ground) {
      const label = node("label", "buildShape", "Shape");
      shape = node("select");
      shape.setAttribute("aria-label", "Shape");
      ground.shapes.forEach((name, i) => shape.add(new Option(name, i)));
      shape.onchange = dirty;
      label.append(shape);
      body.append(
        node(
          "small",
          "",
          info.region +
            " • " +
            ground.position.map((n) => n.toFixed(2)).join(", "),
        ),
        label,
      );
    } else {
      body.append(
        node(
          "small",
          "",
          [
            info.region,
            object.owned ? "Owned by you" : "Other owner",
            object.parts > 1 ? object.parts + " linked prims" : "1 prim",
          ].join(" • "),
        ),
      );
      if (object.description && (panel !== "general" || !object.editable))
        body.append(node("div", "buildDescription", object.description));
      if (object.parts > 1 && object.general) body.append(links(object));
      if (
        object.general ||
        object.features ||
        (object.geometry && object.editable && object.parts === 1)
      )
        body.append(tabs(info));
      if (panel === "general") body.append(generalForm(object));
      else if (panel === "texture") body.append(textureForm(info, face));
      else if (panel === "links") body.append(linkEditor(info));
      else if (panel === "features") body.append(featuresForm(object));
      else if (panel === "contents") body.append(contents(info));
      else if (geometryMode) body.append(geometryForm(object.geometry));
      else {
        if (object.frames && (object.editable || (object.part && object.local)))
          body.append(coordinateFrame(info));
        body.append(vector("position", basis.position, !object.editable));
        if (object.editable) body.append(grid());
      }
      observe(serial);
    }
    if (panel === "transform")
      body.append(
        vector(
          "size",
          entry.size,
          !ground && (!object.editable || (object.parts !== 1 && !object.part)),
        ),
      );
    if (!ground && panel === "transform") {
      body.append(vector("rotation", basis.rotation, !object.editable));
      if (object.editable) body.append(grid(true));
    }
    hint.textContent = ground
      ? "Creates a new prim on this parcel."
      : object.changed
        ? "Object changed. Select again to edit."
        : !object.editable
          ? "Read only. This selection cannot be edited."
          : panel === "contents"
            ? ""
            : object.part
              ? "Editing this child only. Position and rotation use region coordinates."
              : object.parts > 1
                ? "Position and rotation affect the whole linkset. Size shows the root prim."
                : "";
    if (frame !== "region" && object.editable && !object.changed) {
      const subject = object.part
        ? "Child only. "
        : object.parts > 1
          ? "Whole linkset. "
          : "";
      hint.textContent =
        subject +
        (frame === "parent"
          ? "Position and rotation relative to the root prim."
          : frame === "local"
            ? "Move and rotate along the prim’s original axes."
            : "Move and rotate along the region axes.");
    }
    if (panel === "features" && !object.changed) {
      hint.textContent = object.features.canMaterial
        ? "Physics material affects collisions and sounds. Textures stay unchanged."
        : "Read only. Material changes require a single stationary, editable prim.";
    }
    if (panel === "texture") hint.textContent = "";
    if (panel === "links")
      hint.textContent =
        "Review the selection before confirming. Link and unlink cannot be undone here.";
    footer.hidden =
      !ground &&
      (!object.editable ||
        panel === "links" ||
        panel === "contents" ||
        (panel === "features" && !object.features.canMaterial));
    apply.replaceChildren(
      icon(ground ? "square-plus" : "edit"),
      ground ? "Create" : "Apply",
    );
    dirty();
  }
  function changes() {
    if (panel === "features" && fields.light && changed(fields.light)) {
      const [light, color, ...params] = fields.light;
      const edit = { enabled: light.checked };
      if (!edit.enabled) return edit;
      if (changed([color]))
        edit.color = color.value
          .slice(1)
          .match(/../g)
          .map((s) => parseInt(s, 16));
      for (const f of params)
        if (changed([f])) edit[f.dataset.light] = f.valueAsNumber;
      return edit;
    }
    if (panel === "features")
      return {
        before: data.object.features.material,
        value: Number(fields.material[0].value),
      };
    if (panel === "general") {
      const field = changed(fields.name) ? "name" : "description";
      const input = fields[field][0];
      return { field, before: input.defaultValue, value: input.value };
    }
    const payload = {};
    if (data.ground) payload.shape = Number(shape.value);
    if (frame !== "region") payload.frame = frame;
    for (const [name, inputs] of Object.entries(fields)) {
      if (!data.ground && !changed(inputs)) continue;
      const original = (geometryMode ? data.object.geometry : basis)[name];
      payload[name] = inputs.map((input, i) =>
        untouched(input) ? original[i] : Number(input.value),
      );
    }
    return payload;
  }
  async function commit() {
    if (!active || busy || !data || apply.disabled) return;
    if (panel === "texture") return reviewFace();
    const payload = changes(),
      target = data.target,
      generation = epoch;
    const create = !!data.ground,
      geometry = geometryMode,
      property = panel === "general",
      light = panel === "features" && Object.hasOwn(payload, "enabled"),
      material = panel === "features" && !light;
    let reviewed = payload;
    if (geometry || payload.frame) {
      verifying = true;
      dirty();
      const n = serial;
      try {
        const preview = await command("build", {
          action: geometry ? "preview" : "coordinates",
          target,
          changes: payload,
        });
        if (n !== serial || stale || generation !== epoch) return;
        if (JSON.stringify(payload) !== JSON.stringify(changes())) return;
        reviewed = !geometry
          ? Object.fromEntries(
              ["position", "size", "rotation"]
                .filter((k) => Object.hasOwn(payload, k))
                .map((k) => {
                  const v = preview[k];
                  if (
                    !Array.isArray(v) ||
                    v.length !== 3 ||
                    !v.every(Number.isFinite)
                  )
                    throw Error(
                      "Cannot review these coordinates. Select the object again.",
                    );
                  return [k, v];
                }),
            )
          : Object.fromEntries(
              Object.entries(preview.geometry).filter(
                ([name, value]) =>
                  Array.isArray(value) &&
                  (Object.hasOwn(payload, name) ||
                    JSON.stringify(data.object.geometry[name]) !==
                      JSON.stringify(value)),
              ),
            );
      } catch (e) {
        if (n === serial) notice(e.message);
        return;
      } finally {
        if (n === serial) {
          verifying = false;
          dirty();
        }
      }
    }
    const subject = create
      ? "Create " +
        shape.selectedOptions[0].textContent +
        " at " +
        data.ground.position.map((v) => v.toFixed(2)).join(", ") +
        "?"
      : "Apply changes to " +
        (data.object.name || "this object") +
        (data.object.part
          ? " (child " + data.object.part + " only)"
          : data.object.parts > 1
            ? property
              ? " (root only)"
              : " and its linked parts"
            : "") +
        "?";
    const values = light
      ? [
          payload.enabled ? "Point light on" : "Point light off",
          ...fields.light
            .slice(1)
            .filter((f) => changed([f]))
            .map(
              (f) =>
                f.getAttribute("aria-label") +
                "   " +
                f.defaultValue +
                " → " +
                f.value,
            ),
        ]
      : material
        ? [
            "Physics material   " +
              data.object.features.materials[payload.before] +
              " → " +
              data.object.features.materials[payload.value],
          ]
        : property
          ? [
              (payload.field === "name" ? "Name" : "Description") +
                "   " +
                JSON.stringify(payload.before) +
                " → " +
                JSON.stringify(payload.value),
            ]
          : Object.entries(reviewed)
              .filter(([k]) => k !== "shape")
              .map(([k, v]) =>
                k === "hole"
                  ? "Hollow shape   " +
                    holeShapes[data.object.geometry.hole[0]] +
                    " → " +
                    holeShapes[v[0]]
                  : labels[k] +
                    "   " +
                    (create
                      ? ""
                      : (geometry ? data.object.geometry : data.object)[k]
                          .map((n) => Number(n.toFixed(7)))
                          .join(", ") + " → ") +
                    v.map((n) => Number(n.toFixed(7))).join(", "),
              );
    if (
      !window.confirm(
        [
          subject,
          data.region,
          ...(payload.frame ? ["Result in region coordinates"] : []),
          ...(geometry
            ? ["Changing geometry can affect faces and textures."]
            : []),
          ...values,
        ].join("\n"),
      ) ||
      generation !== epoch
    )
      return;
    await sendEdit(
      generation,
      {
        action: light
          ? "light"
          : material
            ? "material"
            : create
              ? "create"
              : property
                ? "text"
                : geometry
                  ? "shape"
                  : "apply",
        target,
        enabled: true,
        changes: payload,
      },
      light
        ? "Light confirmed."
        : material
          ? "Material confirmed."
          : create
            ? "Primitive created."
            : property
              ? "Property confirmed."
              : geometry
                ? "Shape confirmed."
                : "Transform confirmed.",
    );
  }
  async function sendEdit(generation, request, success) {
    busy = true;
    forgetLinks();
    idle();
    // Retries only poll the receipt. Never resubmit an uncertain write.
    try {
      const { ticket } = await command("build", request);
      if (!ticket)
        throw Error(
          "No edit receipt received. Check the object before trying again.",
        );
      for (let i = 0; i < 36; i++) {
        await sleep(500);
        if (generation !== epoch) return;
        const reply = await command("build", {
          action: "status",
          target: ticket,
        });
        if (generation !== epoch) return;
        if (reply.pending) continue;
        if (!reply.confirmed) break;
        notice(success);
        return;
      }
      throw Error(
        "No simulator confirmation. Check the object before trying again.",
      );
    } catch (e) {
      if (generation === epoch) notice(e.message);
    } finally {
      if (generation === epoch) {
        busy = false;
        idle();
      }
    }
  }
  return {
    update(tools, key, current) {
      const visible = !!key && !!current && tools.has("build");
      if (key !== scope) {
        forgetLinks();
        epoch++;
        busy = false;
        scope = key;
        vectors = {};
        decimals = 5;
        idle();
      }
      if (active && !visible) {
        forgetLinks();
        release();
        monitor.pickBuild(null);
        clear("");
      }
      if (!active && visible) idle();
      active = visible;
    },
  };
}
