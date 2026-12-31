"use strict";

// Mirrors the World and Advanced command groups in ui/bars.rs. The element
// remains the source of truth for both the searchable menu and dock pins.
function createViewerActions(command, notice) {
  const id = (name) => document.getElementById(name);
  const root = id("nativeCommands");
  const find = (key) => root.querySelector('[data-open="' + key + '"]');
  const icon = (key) => id("floater-" + key).content.cloneNode(true);
  const loaded = new Map(),
    groups = [];
  let instance = "",
    state = {},
    stamp = 0,
    epoch = 0,
    pending = false;
  function decorate(source, glyph) {
    source.prepend(icon(glyph));
    return source;
  }
  const branch = (at, text, glyph, after = false) => {
    const trigger = decorate(document.createElement("button"), glyph);
    trigger.type = "button";
    trigger.className = "branchLabel";
    trigger.setAttribute("aria-haspopup", "true");
    trigger.setAttribute("aria-expanded", "false");
    const arrow = document.createElement("span");
    arrow.textContent = "›";
    trigger.append(document.createTextNode(text), arrow);
    const fly = document.createElement("div");
    fly.className = "viewerBranch";
    fly.dataset.group = text;
    const anchor = find(at);
    if (after) anchor.after(trigger, fly);
    else anchor.before(trigger, fly);
    const group = { trigger, fly };
    groups.push(group);
    const opened = () => trigger.getAttribute("aria-expanded") === "true";
    function show() {
      if (root.classList.contains("filtered")) return;
      hide();
      trigger.setAttribute("aria-expanded", "true");
      if (!wide()) return;
      fly.popover = "manual";
      fly.showPopover();
      const r = trigger.getBoundingClientRect();
      const left =
        r.right + fly.offsetWidth < innerWidth - 4
          ? r.right - 1
          : Math.max(4, r.left - fly.offsetWidth);
      fly.style.left = left + "px";
      fly.style.top =
        Math.max(4, Math.min(r.top - 4, innerHeight - 4 - fly.offsetHeight)) +
        "px";
    }
    trigger.onpointerenter = (e) => {
      if (wide() && e.pointerType === "mouse") show();
    };
    trigger.onclick = (e) => {
      if (!opened()) show();
      else if (!e.detail || !wide()) hide();
    };
    trigger.onkeydown = (e) => {
      if (e.key === "ArrowRight") {
        e.preventDefault();
        e.stopPropagation();
        show();
        fly.querySelector("button")?.focus();
      }
    };
    fly.onkeydown = (e) => {
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        e.stopPropagation();
        hide();
        trigger.focus();
      }
    };
    return fly;
  };
  function wide() {
    return matchMedia(
      "(min-width: 760px) and (min-height: 440px) and (hover: hover)",
    ).matches;
  }
  function hide() {
    for (const { fly, trigger } of groups) {
      if (fly.matches(":popover-open")) fly.hidePopover();
      fly.removeAttribute("popover");
      trigger.setAttribute("aria-expanded", "false");
    }
  }
  function action(dst, key, text, glyph, how = "run", value) {
    const b = decorate(document.createElement("button"), glyph);
    b.type = "button";
    b.append(document.createTextNode(text));
    const token = "viewer-" + key + (value === undefined ? "" : "-" + value);
    b.dataset.open = token;
    b.setAttribute("aria-label", text);
    if (dst instanceof HTMLButtonElement) dst.before(b);
    else dst.append(b);
    loaded.set(token, { b, key, how, value });
  }
  for (const [key, glyph] of [
    ["build", "hammer"],
    ["build-edit", "tools"],
    ["build-create", "hammer"],
    ["performance", "adjustments-filled"],
    ["graphicsPrefs", "settings-filled"],
  ])
    decorate(find(key), glyph);
  decorate(id("advancedHeading"), "adjustments-filled");
  const ban = branch("history", "Ban Lines", "barrier-block-filled");
  action(ban, "ban_lines", "Hidden", "eye-off", "fixed", 0);
  action(ban, "ban_lines", "On Collision", "alert-triangle-filled", "fixed", 1);
  action(ban, "ban_lines", "Nearby", "radar-filled", "fixed", 2);
  const tips = branch("history", "Hover Tips", "pointer-filled");
  action(
    tips,
    "hover_tips_enabled",
    "Show Hover Tips",
    "pointer-filled",
    "switch",
  );
  action(tips, "hover_tips_land", "On Land", "map-pin-filled", "switch");
  action(tips, "hover_tips_all_objects", "On All Objects", "cube", "switch");
  const hud = branch("history", "HUDs", "eye-filled");
  action(hud, "huds", "Show HUD Attachments", "eye-filled", "switch");
  action(hud, "hud_zoom", "Normal Size", "square", "fixed", 1);
  action(hud, "hud_zoom", "Zoom In", "arrows-maximize", "zoom", 1.2);
  action(hud, "hud_zoom", "Zoom Out", "arrows-minimize", "zoom", 0.8);
  const sky = branch("environment", "Environment", "sun-filled");
  action(
    sky,
    "environment",
    "Use Shared Environment",
    "world-filled",
    "fixed",
    0,
  );
  for (const [n, label] of [
    [1, "Sunrise"],
    [2, "Midday"],
    [5, "Midday (Legacy)"],
    [3, "Sunset"],
    [4, "Midnight"],
  ]) {
    action(
      sky,
      "environment",
      label,
      n === 4 ? "moon-filled" : "sun-filled",
      "fixed",
      n,
    );
  }
  for (const key of ["environment", "lighting", "weather"]) {
    const b = find(key);
    if (key === "environment") b.lastChild.textContent = "Environment Picker";
    sky.append(b);
  }
  const show = branch("beacons", "Show More", "eye-filled");
  show.append(find("beacons"));
  for (const [key, text, glyph] of [
    ["property_lines", "Property Lines", "map"],
    ["land_owners", "Land Owners", "flag-filled"],
    ["transparency", "Highlight Transparent", "eye-filled"],
    ["hide_particles", "Hide Particles", "bulb-filled"],
  ])
    action(show, key, text, glyph, "switch");
  action(find("history"), "resync", "Resync Animations", "restore");
  action(
    find("movelock"),
    "face_nearest",
    "Face Nearest Avatar",
    "user-filled",
  );
  action(find("prefs"), "quickjump", "Quick Jump", "walk", "switch");
  action(find("prefs"), "stop_animations", "Stop Animating Me", "square");
  action(find("prefs"), "show_balance", "Show Balance", "eye-filled", "switch");
  const speed = branch(
    "graphicsPrefs",
    "Animation Speed",
    "player-play-filled",
    true,
  );
  // The same order, icons and positive checks as Cypher's render_types_menu.
  const draw = branch(
    "graphicsPrefs",
    "Rendering Types",
    "stack-2-filled",
    true,
  );
  const layers = [
    ["terrain", "Terrain", "mountain-filled"],
    ["water", "Water", "droplet-filled"],
    ["sky", "Sky", "sun-filled"],
    ["clouds", "Clouds", "cloud-filled"],
    ["objects", "Objects", "box"],
    ["avatars", "Avatars", "user-filled"],
    ["animesh", "Animesh", "run"],
    ["trees", "Trees", "tree"],
    ["grass", "Grass", "seedling-filled"],
    ["particles", "Particles", "sparkles-filled"],
    ["unloaded", "Load Objects", "download"],
  ];
  for (const [key, text, glyph] of layers)
    action(draw, "draw_" + key, text, glyph, "switch");
  action(draw, "draw_all", "Show All", "eye-filled");
  action(speed, "speed", "Faster", "player-play-filled", "step", 0.1);
  action(speed, "speed", "Slower", "minus", "step", -0.1);
  action(speed, "speed", "Reset", "restore", "fixed", 1);
  action(
    speed,
    "slow_motion",
    "Slow Motion Animations",
    "clock-filled",
    "switch",
  );
  action(
    find("performance").parentElement,
    "release_keys",
    "Release Keys",
    "hand-stop",
  );
  root.addEventListener("pointerover", (e) => {
    const row = e.target.closest("button,summary");
    if (row && !row.closest(".viewerBranch,.branchLabel")) hide();
  });
  root.addEventListener("scroll", hide);
  for (const menu of root.querySelectorAll("details>div"))
    menu.addEventListener("scroll", () => {
      if (wide()) hide();
    });
  id("cypherMenu").addEventListener("toggle", (e) => {
    if (!e.target.open) hide();
    else refresh();
  });
  id("commandFilter").addEventListener("input", hide);
  window.addEventListener("resize", hide);
  const balance = id("viewerBalance");
  function display() {
    for (const { b, key, how, value } of loaded.values()) {
      if (key === "hover_tips_land" || key === "hover_tips_all_objects")
        b.disabled = state.hover_tips_enabled === false;
      if (key === "draw_all")
        b.disabled = !layers.some(([k]) => state["draw_" + k] === false);
      if (how === "switch" || key === "environment" || key === "ban_lines") {
        const active =
          how === "switch" ? state[key] === true : value === state[key];
        b.classList.toggle("checked", active);
        b.setAttribute("aria-pressed", String(active));
      }
    }
    balance.hidden =
      !instance || !state.show_balance || !Number.isFinite(state.balance);
    balance.textContent = balance.hidden
      ? ""
      : "L$ " + state.balance.toLocaleString();
    balance.title = "Balance · click to refresh";
    // Share just the menu choices, never the balance or account details.
    const { environment, show_balance, quickjump } = state;
    document.dispatchEvent(
      new CustomEvent("cypher-viewer", {
        detail: { environment, show_balance, quickjump },
      }),
    );
  }
  async function refresh(item) {
    if (!instance || (pending && !item)) return;
    const version = ++epoch;
    pending = true;
    try {
      const action = item?.key || "state";
      const data = { action };
      if (item) {
        const { key, value, how } = item;
        if (
          (how === "switch" || how === "zoom" || how === "step") &&
          state[key] === undefined
        ) {
          state = await command("viewer", { action: "state" });
          if (version !== epoch) return;
        }
        if (how === "switch") data.enabled = !state[key];
        if (how === "zoom") data.target = Math.min(1, state[key] * value);
        if (how === "step")
          data.target = Math.max(
            0.1,
            Math.min(2, Math.round((state[key] + value) * 10) / 10),
          );
        if (how === "fixed") data.target = value;
      }
      const response = await command("viewer", data);
      if (version !== epoch) return;
      state = response;
      if (
        action.startsWith("hover_tips_") ||
        action === "ban_lines" ||
        action === "draw_all" ||
        action === "draw_particles" ||
        action === "hide_particles"
      )
        document.dispatchEvent(new Event("cypher-native-settings-changed"));
      stamp = Date.now();
      display();
    } catch (error) {
      if (item && version === epoch) notice(error.message);
    } finally {
      if (version === epoch) pending = false;
    }
  }
  // Serialize rapid checkmark changes so the second click sees the first
  // reply, even if two gestures landed within the same streamed frame.
  let writes = Promise.resolve();
  balance.onclick = () => refresh();
  document.addEventListener("cypher-viewer-refresh", () =>
    refresh({ key: "state" }),
  );
  return {
    get environment() {
      return state.environment;
    },
    setEnvironment(value) {
      if (Number.isInteger(value) && value >= 0 && value <= 5)
        return refresh({ key: "environment", how: "fixed", value });
    },
    keepOpen(key) {
      const item = loaded.get(key);
      return item?.how === "switch" && item.key.startsWith("draw_");
    },
    run(key, keep = false) {
      const item = loaded.get(key);
      if (!keep) hide();
      if (!item) return false;
      if (!instance) notice("Connect to a native viewer for this command.");
      else if (!item.b.disabled) {
        const owner = instance;
        writes = writes.then(() => {
          if (owner === instance) return refresh(item);
        });
      }
      return true;
    },
    update(session) {
      if (session !== instance) {
        epoch++;
        instance = session;
        pending = false;
        stamp = 0;
        state = {};
        display();
        hide();
      }
      if (instance && !document.hidden && Date.now() - stamp > 15000) refresh();
    },
  };
}
