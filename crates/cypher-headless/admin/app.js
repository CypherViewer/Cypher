"use strict";
const $ = (id) => document.getElementById(id);
const show = (id, yes) => {
  $(id).hidden = !yes;
};
const put = (id, text) => {
  $(id).textContent = text;
};
const node = (tag, text) => {
  const el = document.createElement(tag);
  el.textContent = text;
  return el;
};
const pretty = (phase) =>
  phase.replaceAll("_", " ").replace(/^./, (c) => c.toUpperCase());
const online = (p) => ["in_world", "demo"].includes(p.status.phase);
let latest;
let selected = "main",
  current,
  replace = false,
  busy = false;
let noticeTimer,
  refreshing = false,
  lastProfiles = "";

// The desktop brand_animation asset is an index of 176 independent WebP frames.
// Only decode the displayed frame. Opening runs once, then the 96-frame loop.
let frames,
  inManager = false,
  cardKey = "",
  playing = false;
const reduced = () => document.body.classList.contains("reduced");
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
function motion(value) {
  document.body.classList.toggle("reduced", value);
  $("motion").checked = value;
}
motion(
  localStorage.getItem("cypher-motion") === null
    ? matchMedia("(prefers-reduced-motion: reduce)").matches
    : localStorage.getItem("cypher-motion") === "reduce",
);
$("menuStyle").value =
  localStorage.getItem("cypher-menu") === "pie" ? "pie" : "list";
$("menuStyle").onchange = () =>
  localStorage.setItem("cypher-menu", $("menuStyle").value);
let preferences = false,
  viewportEnabled = false,
  pendingViewport = null;
function showPreferences(open, page) {
  if (
    !open &&
    (graphics.engine !== $("backend").value ||
      graphics.mode !== $("renderMode").value)
  ) {
    location.reload();
    return;
  }
  if (open) {
    $("sessionMenu").open = false;
    // Activating an already visible window must preserve its draft values.
    if (!preferences) {
      put("address", location.origin);
      show("hostSettings", !!latest?.options);
      show("diagnostics", !!latest);
      show("prefsHint", !latest?.options);
      for (const [name, value] of Object.entries(latest?.options || {})) {
        const input = $("hostSettings").elements.namedItem(name);
        if (input) input.value = value;
      }
    }
    preferences = true;
    show("prefs", true);
    desktop.open("prefs");
  } else {
    preferences = false;
    show("prefs", false);
    desktop.close("prefs", false);
    if (latest) render(latest);
  }
  document.dispatchEvent(
    new CustomEvent("cypher-preferences", { detail: { open, page } }),
  );
}
$("settings").onclick = () => showPreferences(true);
$("returnView").onclick = $("donePrefs").onclick = () => showPreferences(false);
$("hostSettings").onsubmit = (e) => {
  e.preventDefault();
  const options = Object.fromEntries(new FormData(e.target));
  for (const name of ["retries", "cpu", "reserve", "memory"])
    options[name] = Number(options[name]);
  run(async () => {
    await api("settings", options);
    latest.options = options;
    notice("Host settings saved.");
  });
};
$("about").onclick = () => $("help").showModal();
$("motion").onchange = () => {
  motion($("motion").checked);
  localStorage.setItem("cypher-motion", reduced() ? "reduce" : "allow");
  window.dispatchEvent(new Event("resize"));
};
async function intro() {
  if (reduced() || playing || document.hidden) return;
  playing = true;
  // Dismantle only the visible card. Avoid copying any form fields into fragments.
  const source = inManager ? $("login") : $("gate");
  if (source.getBoundingClientRect().height) {
    const anim = source.animate(
      [
        { opacity: 1, clipPath: "inset(0)" },
        { opacity: 0.6, clipPath: "inset(10% 0 18%)" },
        {
          opacity: 0,
          transform: "translateY(-8px)",
          clipPath: "inset(46% 0 54%)",
        },
      ],
      { duration: 265, easing: "ease-in", fill: "forwards" },
    );
    await anim.finished;
    anim.cancel();
  }
  const canvas = $("intro").querySelector("canvas");
  const ctx = canvas.getContext("2d");
  ctx.clearRect(0, 0, 640, 360);
  $("intro").classList.remove("done");
  show("intro", true);
  try {
    if (!frames) {
      const res = await fetch("/cypher-animation.frames", {
        signal: AbortSignal.timeout(5000),
      });
      if (!res.ok) return;
      frames = await res.arrayBuffer();
    }
    const view = new DataView(frames);
    const start = performance.now();
    let previous = -1;
    while (!reduced() && !document.hidden) {
      const elapsed = performance.now() - start;
      if (elapsed >= 3850) break;
      const n = Math.floor((elapsed * 24) / 1000);
      const index = n < 80 ? n : 80 + ((n - 80) % 96);
      if (index !== previous) {
        const begin = view.getUint32(index * 4, true),
          end = view.getUint32((index + 1) * 4, true);
        const frame = await createImageBitmap(
          new Blob([frames.slice(begin, end)], { type: "image/webp" }),
        );
        ctx.drawImage(frame, 0, 0, 640, 360);
        frame.close();
        previous = index;
      }
      await wait(12);
    }
  } catch {
    frames = undefined;
  } finally {
    $("intro").classList.add("done");
    if (!reduced()) await wait(270);
    show("intro", false);
    playing = false;
  }
}
function manage(name) {
  selected = name;
  inManager = true;
  render(latest);
  window.scrollTo(0, 0);
}
$("back").onclick = () => {
  clearForms();
  inManager = false;
  render(latest);
  window.scrollTo(0, 0);
};
$("manage").onclick = () => manage(selected);
$("addHome").onclick = () => $("new").showModal();
const pictures = new Map();
for (const kind of ["cover", "portrait"]) {
  const picker = $(kind + "File");
  picker.onchange = () => {
    const file = picker.files[0];
    picker.value = "";
    if (!file) return;
    if (
      !["image/png", "image/jpeg", "image/webp"].includes(file.type) ||
      file.size > 8000000
    ) {
      notice("Choose a PNG, JPEG or WebP file under 8 MB.");
      return;
    }
    const key = selected + "/" + kind;
    if (pictures.has(key)) URL.revokeObjectURL(pictures.get(key));
    pictures.set(key, URL.createObjectURL(file));
    cardKey = "";
    updatePictures();
    notice("Card preview updated. Select Accounts to see it.");
  };
}
function clearPictures(name) {
  for (const kind of ["portrait", "cover"]) {
    const key = name + "/" + kind;
    if (pictures.has(key)) URL.revokeObjectURL(pictures.get(key));
    pictures.delete(key);
  }
  cardKey = "";
}
$("clearPictures").onclick = () => {
  clearPictures(selected);
  updatePictures();
  notice("Card preview cleared");
};
function setPicture(image, url) {
  if (!url) {
    image.hidden = true;
    image.removeAttribute("src");
    return;
  }
  if (image.src !== url) {
    image.onerror = () => {
      image.hidden = true;
    };
    image.src = url;
    image.hidden = false;
  }
}
function updatePictures() {
  for (const button of $("profiles").children)
    setPicture(
      button.querySelector("img"),
      pictures.get(button.dataset.profile + "/portrait"),
    );
  setPicture(
    $("placePreview").querySelector(".cover img"),
    pictures.get(selected + "/cover"),
  );
  setPicture(
    $("placePreview").querySelector(".badge img"),
    pictures.get(selected + "/portrait"),
  );
}
function centerCard() {
  const list = $("cards"),
    active = list.querySelector(".active");
  if (!active) return;
  const x =
    active.getBoundingClientRect().left - list.getBoundingClientRect().left;
  list.scrollTo({
    left: list.scrollLeft + x - (list.clientWidth - active.offsetWidth) / 2,
    behavior: reduced() ? "instant" : "smooth",
  });
}
window.addEventListener("resize", centerCard);
function step(amount) {
  const list = latest.profiles;
  const idx = list.findIndex((p) => p.name === selected);
  selected = list[(idx + amount + list.length) % list.length].name;
  render(latest);
}
$("prev").onclick = () => step(-1);
$("next").onclick = () => step(1);
document.addEventListener("keydown", (e) => {
  if (
    preferences ||
    !latest ||
    inManager ||
    document.querySelector("dialog[open]") ||
    busy
  )
    return;
  if (["ArrowLeft", "ArrowRight"].includes(e.key)) {
    e.preventDefault();
    step(e.key === "ArrowLeft" ? -1 : 1);
  }
});
function home(profiles) {
  show("panel", inManager);
  document.body.classList.toggle("managing", inManager);
  show("welcome", !inManager);
  show("accounts", !inManager);
  put(
    "version",
    "Cypher Viewer" +
      (current.status.version ? " v" + current.status.version : ""),
  );
  if (inManager) return;
  const key = JSON.stringify([
    selected,
    profiles.map((p) => [
      p.name,
      p.saved,
      p.username,
      p.status.avatar,
      p.status.region,
      p.status.phase,
      p.desired,
    ]),
  ]);
  if (key === cardKey) return;
  cardKey = key;
  const list = $("cards");
  list.replaceChildren(
    ...profiles.map((p) => {
      const card = $("card").content.firstElementChild.cloneNode(true);
      const s = p.status;
      const active = selected === p.name;
      card.classList.toggle("active", active);
      card.querySelector("h2").textContent = s.avatar || p.username || "New account";
      card.querySelector("small span").textContent =
        s.region || "Last visited place";
      card.querySelector(".cardLocation span").textContent = online(p)
        ? "In world"
        : p.desired
          ? pretty(s.phase)
          : "Last location";
      for (const kind of ["cover", "portrait"]) {
        const src = pictures.get(p.name + "/" + kind);
        if (!src) continue;
        const image = card.querySelector(
          kind === "cover" ? ".cover img" : ".badge img",
        );
        image.onerror = () => {
          image.hidden = true;
        };
        image.src = src;
        image.hidden = false;
      }
      const button = card.querySelector("button");
      button.querySelector("span").textContent = online(p)
        ? "Open session"
        : p.desired
          ? "View status"
          : !s.instance
            ? "Start account"
            : "Log in";
      button.onclick = (e) => {
        e.stopPropagation();
        if (busy) return;
        manage(p.name);
        if (!s.instance) run(() => command("start"));
        else if (p.saved && !p.desired && s.phase === "idle")
          run(async () => {
            await command("login");
            await intro();
          });
        else if (!online(p) && !p.desired)
          $("login").scrollIntoView({ block: "center" });
      };
      card.onclick = () => {
        selected = p.name;
        render(latest);
      };
      return card;
    }),
  );
  for (const id of ["prev", "next"]) show(id, profiles.length > 1);
  centerCard();
}

function notice(message) {
  put("notice", message);
  show("notice", true);
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => show("notice", false), 6000);
}
function end() {
  sessionStorage.removeItem("cypher");
  location.replace("/");
}
async function api(path, data) {
  const headers = { "Content-Type": "application/json" };
  if (sessionStorage.cypher)
    headers.Authorization = "Bearer " + sessionStorage.cypher;
  const response = await fetch("/api/" + path, {
    headers,
    method: data ? "POST" : "GET",
    body: data ? JSON.stringify(data) : undefined,
    signal: AbortSignal.timeout(35000),
  });
  if (response.status === 401) end();
  const body = await response.json();
  if (!response.ok) throw Error(body.error || "Request failed");
  return body;
}
function command(op, data = {}) {
  return api("action", {
    ...data,
    name: current.name,
    instance: current.status.instance,
    op,
  });
}
const avatarTools = createController(command, notice);
const pathing = createPathing(command, notice);
const avatarWindows = createAvatarTools(command, notice);
const slt = new Intl.DateTimeFormat("en-US", {
  timeZone: "America/Los_Angeles",
  hour: "numeric",
  minute: "2-digit",
});
const footerActions = $("exit").parentElement;
function windowsChanged(kind) {
  if (kind === "prefsClose") {
    showPreferences(false);
    return;
  }
  if (latest) {
    render(latest);
    refresh();
  }
}
function toggleControl(button, value) {
  $(button).setAttribute("aria-expanded", String(value));
  $(button).classList.toggle("selected", value);
}
function updateShell() {
  const attached = inManager;
  const active = attached && online(current);
  const visible = desktop.visible();
  const menuVisible = active
    ? $("sessionMenu").querySelector(".menu")
    : attached
      ? $("tools")
      : footerActions;
  const location = active ? $("tabs") : $("tools");
  if (
    active
      ? !$("settings").closest("#tabs,[data-tool-dock]")
      : $("settings").parentElement !== location
  )
    location.append($("settings"));
  document.body.classList.toggle("worldActive", active);
  document.body.classList.toggle(
    "nativeWindowsAvailable",
    active && !!current.status.desktop,
  );
  $("worldClock").textContent =
    window.cypherClock?.() ?? slt.format(new Date()) + " SLT";
  $("takeStill").disabled = false;
  $("takeStill").title = viewportEnabled
    ? "Snapshot"
    : "Snapshot (enable viewport to capture)";
  if ($("exit").parentElement !== menuVisible) menuVisible.append($("exit"));
  document.body.classList.toggle("inViewer", attached);
  show("viewerMenus", active);
  toggleControl("toggleRoster", visible.has("roster"));
  const move = visible.has("move"),
    camera = visible.has("camera");
  show("drive", viewportEnabled);
  $("cameraToggle").disabled = !viewportEnabled;
  toggleControl("cameraToggle", camera);
  toggleControl("streamCamera", camera);
  toggleControl("moveToggle", move);
  toggleControl("streamMove", move);
  toggleControl("settings", visible.has("prefs"));
  for (const b of document.querySelectorAll("#bottomBar [data-tab]")) {
    b.classList.toggle("selected", visible.has(b.dataset.tab));
    b.setAttribute("aria-pressed", String(visible.has(b.dataset.tab)));
  }
}
function openTool(name, toggle = false) {
  if (!inManager || !online(current)) return;
  if (name === "scene") {
    desktop.minimize();
    const target = viewportEnabled
      ? $("scene").querySelector("canvas")
      : $("enableViewport");
    target.focus({ preventScroll: true });
    return;
  }
  if (name === "camera" && !viewportEnabled) return;
  desktop.open(name, toggle);
  if (name === "chat" && desktop.visible().has("chat")) nearby.focus();
}
$("toggleRoster").onclick = () => desktop.open("roster", true);
$("moveToggle").onclick = $("streamMove").onclick = () =>
  openTool("move", true);
$("cameraToggle").onclick = $("streamCamera").onclick = () =>
  openTool("camera", true);
$("viewerMenus").onclick = (e) => {
  const entry = e.target.closest("button[data-open]");
  if (!entry) return;
  const key = entry.dataset.open;
  const keep = viewerActions.keepOpen(key) && !entry.closest(".filtered");
  if (!keep) $("cypherMenu").open = false;
  if (viewerActions.run(key, keep)) return;
  if (key === "graphicsPrefs") return showPreferences(true, "graphics");
  if (key === "performance") return $("openPerformance").click();
  if (key === "build-edit" || key === "build-create") {
    if (!viewportEnabled)
      return notice("Enable the viewport to pick a location.");
    openTool("build");
    if (!monitor.pickBuild(key === "build-create"))
      notice("Wait for the native viewer to be ready.");
    return;
  }
  if (key === "favorites" || key === "places") {
    openTool("places");
    document.dispatchEvent(
      new CustomEvent("cypher-places-tab", {
        detail: key === "places" ? "landmarks" : "favorites",
      }),
    );
    return;
  }
  if (key === "set-home") {
    openTool("land");
    document.dispatchEvent(new Event("cypher-set-home"));
    return;
  }
  if (key === "profile") {
    document.dispatchEvent(
      new CustomEvent("cypher-resident-profile", { detail: {} }),
    );
    return;
  }
  if (key === "camera" && !viewportEnabled)
    return notice("Enable the viewport to control the camera.");

  const action = {
    prefs: "settings",
    about: "about",
    home: "mapHome",
    sit: "groundSit",
    stand: "standUp",
  }[key];
  if (action) $(action).click();
  else openTool(key);
};
// Use the same native menu command and title glyph for keyboard, touch and
// mouse navigation. The toolbar editor also discovers these command buttons.
function addViewerCommand(anchor, key, label, glyph, after = false) {
  const next = $("nativeCommands").querySelector(
    '[data-open="' + anchor + '"]',
  );
  const item = document.createElement("button");
  item.type = "button";
  item.dataset.open = key;
  item.append(
    $("floater-" + glyph).content.cloneNode(true),
    document.createTextNode(label),
  );
  if (after) next.after(item);
  else next.before(item);
}
window.cypherOpenTool = openTool;
addViewerCommand(
  "experiences",
  "appearance",
  "Appearance",
  "shirt-filled",
  false,
);
addViewerCommand("experiences", "profile", "Profile", "user-filled", false);
addViewerCommand("prefs", "movelock", "Movement Lock", "lock-filled", false);
addViewerCommand(
  "prefs",
  "toolbar",
  "Customize interface",
  "layout-navbar-filled",
  false,
);
addViewerCommand("people", "gestures", "Gestures", "hand-stop", false);
addViewerCommand("people", "groups", "Groups", "users", true);
addViewerCommand("groups", "blocked", "Block List", "user-off", true);
addViewerCommand(
  "search",
  "history",
  "Teleport History",
  "clock-filled",
  false,
);
addViewerCommand("search", "places", "Places", "map-pin-filled", false);
addViewerCommand("search", "favorites", "Favorites", "bookmark-filled", false);
addViewerCommand("search", "land", "About Land", "flag-filled", false);
addViewerCommand("search", "region", "Region / Estate", "world-filled", false);
addViewerCommand(
  "search",
  "set-home",
  "Set Home to Here",
  "home-filled",
  false,
);
addViewerCommand("minimap", "beacons", "Beacons", "bulb-filled", true);
addViewerCommand("beacons", "environment", "Environment", "world-filled", true);
addViewerCommand(
  "environment",
  "lighting",
  "Personal Lighting",
  "sun-filled",
  true,
);
addViewerCommand("lighting", "weather", "Cypher Weather", "cloud-filled", true);
addViewerCommand("weather", "camera", "Camera Tools", "video-filled", true);
addViewerCommand("camera", "cameraControls", "Camera Controls", "video-filled", true);
addViewerCommand("camera", "move", "Movement Controls", "walk", true);
addViewerCommand("folders", "ao", "Animation Override", "walk", true);
addViewerCommand(
  "folders",
  "nativeInventory",
  "Viewer Inventory",
  "briefcase-filled",
  true,
);
addViewerCommand(
  "people",
  "notifications",
  "Notifications",
  "bell-filled",
  false,
);
addViewerCommand("move", "photo", "Snapshot", "camera-filled", true);
addViewerCommand("photo", "director", "Director", "video-filled", true);
const viewerActions = createViewerActions(command, notice);
addViewerCommand(
  "prefs",
  "nativePreferences",
  "Viewer Preferences",
  "settings-filled",
  false,
);
addViewerCommand("prefs", "sound", "Sound", "volume", false);
addViewerCommand(
  "prefs",
  "quickprefs",
  "Quick preferences",
  "adjustments-filled",
  false,
);
addViewerCommand(
  "blocked",
  "avatarRender",
  "Avatar Render Settings",
  "eye-filled",
  true,
);
addViewerCommand("beacons", "soundExplorer", "Sound Explorer", "volume", true);
addViewerCommand(
  "minimap",
  "regionTracker",
  "Region Tracker",
  "map-pin-filled",
  true,
);
addViewerCommand("blocked", "assetBlacklist", "Asset Blacklist", "ban", true);
addViewerCommand(
  "ao",
  "animationExplorer",
  "Animation Explorer",
  "movie",
  true,
);
addViewerCommand(
  "profile",
  "wearableFavorites",
  "Favorite Wearables",
  "hanger-2-filled",
  true,
);
addViewerCommand(
  "camera",
  "cameraPosition",
  "Camera Position",
  "focus-2",
  true,
);
addViewerCommand("land", "ownedLand", "My Land", "map", true);
addViewerCommand("weather", "worldlook", "World Filters", "color-filter", true);
addViewerCommand("blocked", "groupTitles", "Group titles", "tags-filled", true);
addViewerCommand("messages", "omniFilter", "Omnifilter", "filter-filled", true);
addViewerCommand(
  "about",
  "bumps",
  "Bumps, pushes & hits",
  "bounce-right-filled",
  true,
);
addViewerCommand(
  "minimap",
  "streamTitle",
  "Stream title",
  "playlist-filled",
  true,
);
addViewerCommand(
  "appearance",
  "hoverHeight",
  "Hover height",
  "arrows-move-vertical",
  true,
);
// Cypher ui/menu.rs opens the neighboring submenu under a mouse pointer.
// Touch devices and narrow layouts keep the same commands inline.
const flyouts = matchMedia(
  "(min-width: 760px) and (min-height: 440px) and (hover: hover)",
);
for (const group of $("nativeCommands").querySelectorAll("details")) {
  const heading = group.querySelector("summary");
  heading.onpointerenter = (e) => {
    if (
      e.pointerType === "mouse" &&
      flyouts.matches &&
      !$("commandFilter").value.trim()
    )
      group.open = true;
  };
  heading.onclick = (e) => {
    if (
      flyouts.matches &&
      e.detail &&
      group.open &&
      !$("commandFilter").value.trim()
    )
      e.preventDefault();
  };
  group.onkeydown = (e) => {
    if (e.key === "ArrowRight" && e.target === heading) {
      group.open = true;
      group.querySelector("button:not([hidden])")?.focus();
      e.preventDefault();
    }
    if (e.key === "ArrowLeft") {
      group.open = false;
      heading.focus();
      e.preventDefault();
    }
  };
}
$("cypherMenu").ontoggle = () => {
  if (!$("cypherMenu").open) return;
  $("commandFilter").value = "";
  $("commandFilter").oninput();
  for (const g of $("nativeCommands").querySelectorAll("details"))
    g.open = false;
};
$("commandFilter").oninput = () => {
  const q = $("commandFilter").value.trim().toLowerCase();
  $("nativeCommands").classList.toggle("filtered", !!q);
  for (const g of $("nativeCommands").querySelectorAll("details")) {
    const group = g
      .querySelector("summary")
      .textContent.toLowerCase()
      .includes(q);
    for (const b of g.querySelectorAll("button"))
      b.hidden =
        !group &&
        !b.textContent.toLowerCase().includes(q) &&
        !b.closest(".viewerBranch")?.dataset.group.toLowerCase().includes(q);
    g.hidden = !g.querySelector("button:not([hidden])");
    if (q) g.removeAttribute("name");
    else g.name = "viewer-category";
    g.open = !!q && !g.hidden;
  }
};
$("accountsLink").onclick = () => $("back").click();
$("openPlaces").onclick = () => openTool("places");
$("openPerformance").onclick = () => {
  showPreferences(true, "performance");
};
$("sitMenu").onclick = () => {
  const seat = $("seatChoices");
  if (seat.matches(":popover-open")) seat.hidePopover();
  else {
    seat.showPopover();
    const rect = $("sitMenu").getBoundingClientRect();
    seat.style.left =
      Math.max(4, Math.min(rect.left, innerWidth - seat.offsetWidth - 4)) +
      "px";
    seat.style.top = Math.max(4, rect.top - seat.offsetHeight - 6) + "px";
  }
};
$("seatChoices").onclick = (e) => {
  const action = e.target.closest("button")?.dataset.action;
  if (action) {
    $("seatChoices").hidePopover();
    $(action).click();
  }
};
document.addEventListener("cypher-show-path", () => openTool("pathing"));
document.addEventListener("cypher-im", (e) => {
  if (!e.detail?.id || busy || !inManager || !online(current)) return;
  conversations.select(e.detail.id, e.detail.name, false);
  openTool("messages");
  $("compose").elements.message.focus({ preventScroll: true });
});
document.addEventListener("cypher-show-map", () => openTool("map"));
document.addEventListener("cypher-group-profile", () =>
  openTool("groupProfile"),
);
const monitor = createMonitor(
  $("scene"),
  () => command("scene"),
  (op, args, scope) => {
    const [name, instance] = scope.split("/");
    return api("action", { ...args, name, instance, op });
  },
  (blob) => {
    const id = selected + "/cover";
    if (pictures.has(id)) URL.revokeObjectURL(pictures.get(id));
    pictures.set(id, URL.createObjectURL(blob));
    cardKey = "";
    updatePictures();
    notice(
      "Still preview saved for this page. Select Accounts to see the card.",
    );
  },
  (position) => {
    if (!current?.status.region || !inManager || busy || !online(current))
      return;
    document.dispatchEvent(
      new CustomEvent("cypher-waypoint", {
        detail: { region: current.status.region, position },
      }),
    );
    openTool("pathing");
  },
);
// Install once. The scene keeps canvas focus, while each tool owns its form,
// scroll position and independent lifetime. Never duplicate a profile secret.
const desktop = createFloaters(windowsChanged);
const specs = {
  follow: [
    "Follow",
    ["panel-follow"],
    [362, 244, 274, 196, "center", 86, false, "current-location-filled"],
  ],
  hoverHeight: [
    "Hover height",
    ["panel-hoverHeight"],
    [580, 395, 315, 217, "center", 88, false, "arrows-move-vertical"],
  ],
  streamHistory: [
    "Recently played",
    ["panel-streamHistory"],
    [424, 278, 322, 175, "center", 130, false, "history"],
  ],
  streamTitle: [
    "Now playing",
    ["panel-streamTitle"],
    [415, 136, 235, 132, "center", 56, false, "playlist-filled"],
  ],
  bumps: [
    "Bumps, pushes & hits",
    ["panel-bumps"],
    [494, 268, 300, 150, "center", 82, false, "bounce-right-filled"],
  ],
  omniFilter: [
    "Omnifilter rules editor",
    ["panel-omniFilter"],
    [896, 600, 400, 275, "center", 75, false, "filter-filled"],
  ],
  groupTitles: [
    "Group titles",
    ["panel-groupTitles"],
    [660, 575, 420, 280, "center", 70, false, "tags-filled"],
  ],
  worldlook: [
    "World Filters",
    ["worldLook"],
    [340, 620, 312, 280, "center", 110, false, "color-filter"],
  ],
  ownedLand: [
    "My Land",
    ["panel-ownedLand"],
    [665, 448, 460, 240, "center", 90, false, "map"],
  ],
  cameraControls: [
    "Camera Controls",
    ["panel-cameraControls"],
    [400, 510, 320, 250, "right", 80, false, "video-filled"],
  ],
  cameraPosition: [
    "Camera Position",
    ["panel-cameraPosition"],
    [398, 283, 330, 222, "center", 80, false, "focus-2"],
  ],
  wearableFavorites: [
    "Favorite Wearables",
    ["wearableFavorites"],
    [390, 480, 260, 220, "center", 68, false, "hanger-2-filled"],
  ],
  animationExplorer: [
    "Animation Explorer",
    ["animationExplorer"],
    [680, 475, 340, 230, "center", 60, false, "movie"],
  ],
  groupProfile: [
    "Group Profile",
    ["groupProfile"],
    [570, 610, 330, 300, "center", 75, false, "users"],
  ],
  assetBlacklist: [
    "Asset Blacklist",
    ["panel-assetBlacklist"],
    [940, 450, 715, 300, "center", 80, false, "ban"],
  ],
  regionTracker: [
    "Region Tracker",
    ["panel-regionTracker"],
    [660, 470, 440, 310, "center", 80, false, "map-pin-filled"],
  ],
  soundExplorer: [
    "Sound Explorer",
    ["panel-soundExplorer"],
    [830, 490, 610, 350, "center", 80, false, "volume"],
  ],
  avatarRender: [
    "Avatar Render Settings",
    ["panel-avatarRender"],
    [640, 450, 490, 310, "center", 80, false, "eye-filled"],
  ],
  sound: [
    "Sound",
    ["soundTools"],
    [360, 304, 290, 200, "right", 56, false, "volume"],
  ],
  director: [
    "Director",
    ["directorTools"],
    [360, 550, 300, 260, "left", 56, false, "video-filled"],
  ],
  photo: [
    "Snapshot",
    ["photoTools"],
    [396, 600, 310, 276, "left", 56, false, "camera-filled"],
  ],
  build: [
    "Build",
    ["buildTools"],
    [380, 565, 320, 400, "right", 65, false, "hammer"],
  ],
  notifications: [
    "Notifications",
    ["nativeNotifications"],
    [420, 530, 305, 260, "right", 64, false, "bell-filled"],
  ],
  toolbar: [
    "Customize interface",
    ["toolbarButtons"],
    [
      innerWidth < 1408 ? 760 : 820,
      Math.min(600, Math.max(360, innerHeight - 180)),
      320,
      320,
      "center",
      74,
      false,
      "layout-navbar-filled",
    ],
  ],
  blocked: [
    "Block List",
    ["blocked"],
    [420, 400, 300, 240, "center", 80, false, "user-off"],
  ],
  groups: [
    "Groups",
    ["groups"],
    [470, 480, 310, 280, "center", 65, false, "users"],
  ],
  profile: [
    "Profile",
    ["residentProfile"],
    [510, 580, 320, 280, "center", 70, false, "user-filled"],
  ],
  region: [
    "Region / Estate",
    ["regionInfo"],
    [1000, 720, 480, 480, "center", 80, false, "world-filled"],
  ],
  land: [
    "About Land",
    ["aboutLand"],
    [1000, 720, 500, 600, "center", 80, false, "flag-filled"],
  ],
  history: [
    "Teleport History",
    ["placeHistory"],
    [400, 588, 320, 360, "center", 75, false, "clock-filled"],
  ],
  places: [
    "Places",
    ["places"],
    [400, 588, 320, 360, "center", 68, false, "map-pin-filled"],
  ],
  environment: [
    "Environment",
    ["panel-environment"],
    [510, 394, 305, 260, "center", 100, false, "world-filled"],
  ],
  weather: [
    "Cypher Weather",
    ["panel-weather"],
    [720, 895, 365, 320, "center", 56, false, "cloud-filled"],
  ],
  lighting: [
    "Personal Lighting",
    ["panel-lighting"],
    [446, 626, 300, 310, "right", 75, false, "sun-filled"],
  ],
  beacons: [
    "Beacons",
    ["panel-beacons"],
    [336, 536, 260, 250, "right", 65, false, "bulb-filled"],
  ],
  quickprefs: [
    "Quick preferences",
    ["quickPreferences"],
    [560, 490, 310, 245, "right", 60, false, "adjustments-filled"],
  ],
  nativePreferences: [
    "Viewer Preferences",
    ["panel-nativePreferences"],
    [1120, 720, 640, 420, "center", 60, false, "settings-filled"],
  ],
  prefs: [
    "Preferences",
    ["prefs"],
    [1120, 720, 640, 420, "center", 60, false, "settings-filled"],
  ],
  map: [
    "World Map",
    ["map"],
    [1040, 640, 330, 300, "center", 60, false, "map"],
  ],
  people: [
    "People",
    ["people"],
    [520, 560, 280, 210, "left", 56, false, "users"],
  ],
  minimap: [
    "Mini-Map",
    ["miniMap"],
    [220, 228, 172, 184, "right", 56, false, "compass-filled"],
  ],
  nativeInventory: [
    "Viewer Inventory",
    ["panel-nativeInventory"],
    [460, 570, 320, 270, "right", 56, false, "briefcase-filled"],
  ],
  folders: [
    "Inventory",
    ["inventory"],
    [440, 570, 300, 260, "right", 56, false, "briefcase-filled"],
  ],
  search: [
    "Search",
    ["searchPanel"],
    [900, 600, 720, 440, "center", undefined, false, "search-filled"],
  ],
  area: [
    "Area Search",
    ["areaSearch"],
    [800, 760, 680, 520, "center", undefined, false, "zoom-scan-filled"],
  ],
  experiences: [
    "Experiences",
    ["experiences"],
    [520, 400, 300, 260, "center", undefined, false, "flask-filled"],
  ],
  gestures: [
    "Gestures",
    ["gestures"],
    [460, 510, 300, 260, "center", undefined, false, "hand-stop"],
  ],
  appearance: [
    "Appearance",
    ["appearance"],
    [615, 545, 310, 280, "center", undefined, false, "shirt-filled"],
  ],
  ao: [
    "Animation Override",
    ["ao"],
    [550, 430, 290, 230, "center", undefined, false, "walk"],
  ],
  movelock: [
    "Movement Lock",
    ["movelock"],
    [470, 420, 290, 200, "center", undefined, false, "lock-filled"],
  ],
  pathing: [
    "Pathing",
    ["pathing"],
    [470, 760, 320, 320, "right", 68, false, "route"],
  ],
  account: [
    "Account",
    ["account"],
    [390, 500, 300, 260, "right", 60, false, "user-filled"],
  ],
  roster: [
    "Accounts",
    ["roster"],
    [284, 440, 210, 170, "left", 60, false, "users"],
  ],
  move: [
    "Movement",
    ["panel-move", "drive", "movement"],
    [376, 310, 300, 191, "center", undefined, true, "walk"],
  ],
  camera: [
    "Camera",
    ["cameraTools"],
    [324, 396, 268, 190, "right", undefined, true, "video-filled"],
  ],
  chat: [
    "Nearby chat",
    ["chat-feed"],
    [394, 332, 250, 150, "center", undefined, false, "messages-filled"],
  ],
  messages: [
    "Conversations",
    ["feed"],
    [700, 440, 300, 230, "center", undefined, false, "messages-filled"],
  ],
};
for (const [name, [title, source, settings]] of Object.entries(specs))
  desktop.add(name, title, source, settings);
// Raise the companion without closing either window. The web search,
// settings draft and inventory selection belong to the existing floater.
for (const [web, native] of [
  ["prefs", "nativePreferences"],
  ["folders", "nativeInventory"],
  ["camera", "cameraControls"],
]) {
  for (const [from, to] of [
    [web, native],
    [native, web],
  ]) {
    const button = document.createElement("button");
    const label = to === native ? "Native" : "Web";
    button.type = "button";
    button.className = "windowSwitch";
    button.title = "Open " + label + " " + specs[web][0];
    button.setAttribute("aria-label", button.title);
    button.setAttribute("aria-controls", "window-" + to);
    button.append($("floater-exchange").content.cloneNode(true), label);
    button.onclick = () => {
      if (!inManager || !online(current) || !current.status.desktop) return;
      if (to === "prefs" && !preferences) showPreferences(true);
      else openTool(to);
    };
    $("windowTitle-" + from).after(button);
  }
}
const nativePanels = createNativePanels(command, openTool, (key) =>
  desktop.close(key),
);
document.addEventListener("cypher-resident-profile", () => openTool("profile"));
document.addEventListener("cypher-social-open", (e) => {
  if (["groups", "blocked"].includes(e.detail?.name)) openTool(e.detail.name);
});
const placeWindows = createPlaces(command, notice);
const socialWindows = createSocial(command, notice);
const bell = $("viewerBell");
bell.prepend($("floater-bell-filled").content.cloneNode(true));
document.addEventListener("cypher-script-dialog", () =>
  openTool("notifications"),
);
document.addEventListener("cypher-group-im", () => openTool("messages"));
document.addEventListener("cypher-notification-count", (e) => {
  const count = Number(e.detail?.count) || 0;
  const badge = bell.querySelector("b");
  badge.hidden = count <= 0;
  badge.textContent = count > 99 ? "99+" : String(count);
  bell.title = count ? count + " notifications" : "Notifications";
});
// The icon and its label follow the same slice rotation in a pie.
for (const [action, glyph] of Object.entries({
  GoTo: "walk",
  Follow: "current-location-filled",
  MyGroups: "users",
  MyGear: "hanger-2-filled",
  MySit: "armchair",
  MyStand: "man-filled",
  MyLook: "shirt-filled",
  MyHeight: "arrows-move-vertical",
  AddFriend: "user-plus",
  Request: "map-pin-filled",
  Conversation: "history",
  Block: "user-off",
  Open: "box",
  Edit: "hammer",
  AboutLand: "flag-filled",
})) {
  $("context" + action)
    .querySelector("span")
    .prepend($("floater-" + glyph).content.cloneNode(true));
}
const notifications = createNotifications(command, notice);
const buildTools = createBuildTools(command, notice, monitor);
const directorTools = createDirector(command, notice, monitor);
$("viewerAudio").append($("floater-volume").content.cloneNode(true));
const soundTools = window.createViewerAudio(command, notice);
const ground = window.createGround(command, notice);
const nearby = createNearbyChat({
  showingWorld: () => Boolean(monitor.mapView?.()),
  command,
  open: () => openTool("chat"),
  read: () => command("chat"),
  send: (message, wire = message) =>
    window.cypherCommand?.(message) ?? command("say", { message: wire }),
  notice,
});
const conversations = createConversations({
  command,
  read: () => command("messages"),
  send: (to, message) => command("im", { to, message }),
  notice,
});
const people = createPeople({
  command,
  read: () => command("people"),
  readRecent: () => command("social", { action: "recent" }),
  fit: (open) => desktop.fitWidth("people", open ? 860 : 0),
  notice,
});
document.addEventListener("cypher-inspect-resident", (e) => {
  if (!inManager || !online(current) || !e.detail?.id) return;
  openTool("people");
  people.inspect(e.detail);
});
async function accessOptions() {
  const options = await api("access");
  show("tailscale", options.tailscale);
  if (!options.tailscale) {
    $("gate").querySelector("details").open = true;
    $("gate").querySelector("summary").textContent = "Pair this browser";
  }
}
accessOptions().catch(() => notice("Could not read sign-in options."));
$("enableViewport").onclick = () => {
  if (current.status.desktop) {
    viewportEnabled = true;
    render(latest);
    return;
  }
  if (pendingViewport === current.name) return;
  const name = current.name;
  pendingViewport = name;
  notice("Starting the full viewport. The account will reconnect automatically.");
  command("enable_full_viewport").catch((error) => {
    if (pendingViewport === name) pendingViewport = null;
    notice(error.message);
  }).finally(refresh);
};
$("disableViewport").onclick = () => {
  viewportEnabled = false;
  pendingViewport = null;
  desktop.close("move", false);
  desktop.close("camera", false);
  desktop.close("cameraControls", false);
  render(latest);
  $("enableViewport").focus({ preventScroll: true });
};
function clearForms() {
  viewportEnabled = false;
  desktop.clear(["prefs"]);
  nearby.reset();
  for (const id of ["sessionMenu", "pictures", "activity"]) $(id).open = false;
  $("login").reset();
  conversations.reset();
  replace = false;
}
// Only the foreground session can claim a request. The host binds a
// single-use key to the current login and rejects late or duplicate claims.
const presentableWindows = new Set([
  "nativeInventory",
  "nativePreferences",
  "map",
  "minimap",
  "search",
  "area",
  "people",
  "cameraPosition",
  "ownedLand",
  "regionTracker",
  "beacons",
  "lighting",
  "environment",
  "soundExplorer",
  "groupTitles",
  "omniFilter",
  "assetBlacklist",
  "avatarRender",
  "bumps",
  "streamTitle",
  "streamHistory",
  "director",
]);
let claimingWindow = "";
async function presentWindow(offer, profile, instance) {
  if (
    !offer ||
    !presentableWindows.has(offer.window) ||
    !offer.key ||
    claimingWindow ||
    document.hidden
  )
    return;
  claimingWindow = offer.key;
  try {
    const reply = await command("viewer", {
      action: "window_claim",
      target: offer.key,
    });
    if (
      reply.key !== offer.key ||
      reply.window !== offer.window ||
      document.hidden ||
      current?.name !== profile ||
      current?.status.instance !== instance
    )
      return;
    openTool(reply.window);
  } catch {
    // Another tab may have collected it. Never replay input on a new profile.
  } finally {
    claimingWindow = "";
  }
}
function render(state) {
  latest = state;
  const m = state.metrics,
    profiles = state.profiles;
  const p = profiles.find((x) => x.name === selected) || profiles[0],
    s = p.status;
  if (
    !current ||
    current.name !== p.name ||
    current.status.instance !== s.instance ||
    current.saved !== p.saved ||
    online(current) !== online(p)
  )
    clearForms();
  selected = p.name;
  if (pendingViewport && pendingViewport !== selected) pendingViewport = null;
  if (pendingViewport === selected && s.desktop && online(p)) {
    viewportEnabled = true;
    pendingViewport = null;
  }
  if (pendingViewport === selected && p.issue && !p.desired) pendingViewport = null;
  const profileChanged =
    current?.name !== p.name ||
    current?.status.instance !== s.instance ||
    (current && online(current) !== online(p)) ||
    current?.status.desktop !== s.desktop;
  current = p;
  if (preferences || profileChanged)
    document.dispatchEvent(new Event("cypher-profile"));
  show("gate", false);
  home(profiles);
  show("exit", true);
  put("link", "● " + (state.options?.label || "Connected"));
  put("online", profiles.filter(online).length + " / " + profiles.length);
  put("count", profiles.filter((x) => x.desired).length + " auto-login");
  put("cpu", (m.cpu ?? 0) + "%");
  $("line").setAttribute(
    "points",
    state.samples
      .map((x, i) =>
        [132 - 3 * (state.samples.length - 1 - i), 23 - x * 0.22].join(","),
      )
      .join(" "),
  );
  put("memory", (m.free / 1024).toFixed(1) + " GiB");
  put("ram", "of " + (m.total / 1024).toFixed(1) + " GiB");
  put("traffic", "↓ " + Math.round(m.rx) + " ↑ " + Math.round(m.tx));
  put(
    "estimate",
    "Estimated room for " +
      m.extra +
      " more sessions · " +
      m.cores +
      " logical CPUs · up " +
      Math.floor(m.uptime / 3600) +
      "h",
  );
  const listKey = JSON.stringify([
    selected,
    profiles.map((x) => [x.name, x.username, x.status.avatar, x.status.phase]),
  ]);
  if (lastProfiles !== listKey) {
    lastProfiles = listKey;
    $("profiles").replaceChildren(
      ...profiles.map((x) => {
        const button = node("button", "");
        button.dataset.profile = x.name;
        const name = x.status.avatar || x.username || "New account";
        const portrait = $("placePreview")
          .querySelector(".badge")
          .cloneNode(true);
        const detail = node("span", "");
        detail.append(
          node("span", name),
          node("small", pretty(x.status.phase)),
        );
        button.title = name;
        button.append(portrait, detail);
        button.classList.toggle("selected", selected === x.name);
        button.classList.toggle("online", online(x));
        button.setAttribute("aria-current", String(selected === x.name));
        button.onclick = () => {
          if (!busy) {
            selected = x.name;
            render(latest);
            refresh();
          }
        };
        return button;
      }),
    );
    updatePictures();
    $("profiles")
      .querySelector(".selected")
      ?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  put("profile", s.avatar || p.username || "New account");
  $("phase").classList.toggle("online", online(p));
  put("phase", pretty(s.phase));
  $("phase").classList.toggle("error", !!p.issue && !p.desired);
  put(
    "policy",
    (p.saved ? "Saved account" : "No saved account") +
      " · Auto-login " +
      (p.desired ? "on" : "off"),
  );
  put("issue", p.retry ? "Next attempt in " + p.retry + "s" : p.issue);
  put(
    "info",
    s.version
      ? "Worker " +
          s.version +
          " · Running for " +
          Math.floor(s.uptime_s / 60) +
          " min"
      : "",
  );
  const active =
    online(p) || ["logging_in", "connecting", "logging_out"].includes(s.phase);
  const flags = {
    start: s.phase === "offline",
    logout: (active || p.desired) && !s.demo,
    restart: !!s.instance,
    forget: p.saved && !active && !p.desired,
    remove: p.name !== "main" && !p.saved && !active,
  };
  for (const b of $("actions").children) b.hidden = !flags[b.dataset.op];
  show("login", !!s.instance && !active && !p.desired);
  show("disconnected", !online(p) && (!s.instance || active || p.desired));
  show("startAvatar", s.phase === "offline");
  put(
    "connectionHint",
    s.phase === "offline"
      ? "Start this account to connect the avatar."
      : p.desired
        ? "Waiting for the grid…"
        : pretty(s.phase) + "…",
  );
  const rejected = s.phase === "credentials_required";
  const editing = !p.saved || replace || rejected;
  show("replace", p.saved && !rejected);
  show("fields", editing);
  for (const input of $("fields").querySelectorAll("input")) {
    input.required = editing;
    input.disabled = !editing;
  }
  if (rejected && p.saved && !p.desired)
    put(
      "issue",
      "The grid rejected this login. Check the username and password. Automatic retries are paused.",
    );
  put(
    "loginTitle",
    s.phase === "mfa_required"
      ? "Enter a fresh MFA code"
      : rejected
        ? "Update login"
        : "Connect an avatar",
  );
  put("replace", replace ? "Use saved login" : "Change login");
  put("submit", editing ? "Save and connect" : "Connect saved avatar");
  show("world", online(p));
  const attached = inManager && online(p);
  if (!attached) viewportEnabled = false;
  show("idleScene", attached && !viewportEnabled);
  show("scene", viewportEnabled);
  show("mcpActivity", attached && viewportEnabled && s.desktop && s.mcp_activity === true);
  updateShell();
  monitor(viewportEnabled ? selected + "/" + s.instance : "");
  const activeTools = attached ? desktop.visible() : new Set();
  nearby.update(
    attached ? selected + "/" + s.instance : "",
    activeTools.has("chat"),
  );
  people.update(
    attached ? selected + "/" + s.instance : "",
    activeTools.has("people"),
  );
  conversations.update(
    attached ? selected + "/" + s.instance : "",
    activeTools.has("messages"),
    s.avatar,
  );
  pathing.update(
    activeTools.has("pathing") ? "pathing" : "",
    selected,
    current,
  );
  avatarWindows.update(
    activeTools,
    attached ? selected + "/" + s.instance : "",
    attached ? current : null,
  );
  $("panel-move").hidden = !(attached && s.desktop);
  nativePanels.update(
    activeTools,
    attached && s.desktop ? selected + "/" + s.instance : "",
  );
  placeWindows.update(
    activeTools,
    attached ? selected + "/" + s.instance : "",
    attached ? current : null,
  );
  socialWindows.update(
    activeTools,
    attached ? selected + "/" + s.instance : "",
    attached ? current : null,
  );
  bell.hidden = !(attached && s.desktop);
  notifications.update(
    activeTools,
    attached && s.desktop ? selected + "/" + s.instance : "",
    attached && s.desktop ? current : null,
  );
  viewerActions.update(
    attached && s.desktop ? selected + "/" + s.instance : "",
  );
  if (attached && s.desktop)
    void presentWindow(s.window_offer, selected, s.instance);
  buildTools.update(
    activeTools,
    attached ? selected + "/" + s.instance : "",
    attached ? current : null,
  );
  directorTools.update(
    activeTools,
    attached ? selected + "/" + s.instance : "",
    attached ? current : null,
  );
  soundTools.update(
    activeTools,
    attached && s.desktop ? selected + "/" + s.instance : "",
    attached && s.desktop ? current : null,
  );
  $("viewerAudio").hidden = !(attached && s.desktop);
  ground.update(
    attached && s.desktop ? selected + "/" + s.instance : "",
    attached && s.desktop ? current : null,
  );
  avatarTools.update(
    activeTools,
    attached ? selected + "/" + s.instance : "",
    attached ? s : null,
  );
  show("regionLink", online(p) && !!s.region);
  put("currentPlace", s.region || "");
  put("currentCoords", (s.position || []).map((v) => Math.round(v)).join(", "));
  put("region", s.region || "Region unavailable");
  put(
    "coords",
    (s.position || []).map((x) => x.toFixed(1)).join(" / ") +
      (s.moving ? " · Walking" : ""),
  );
  const events = state.events.filter((e) => e.profile === selected);
  $("events").replaceChildren(
    ...events.map((e) => {
      const row = node("div", "");
      row.append(
        node("small", new Date(e.time * 1000).toLocaleTimeString()),
        node("span", e.text),
      );
      return row;
    }),
  );
  if (!events.length) put("events", "No activity yet.");
}
$("cancelMcpActivity").onclick = async () => {
  if (!current?.status.mcp_activity || !inManager) return;
  const profile = current.name;
  const instance = current.status.instance;
  const button = $("cancelMcpActivity");
  button.disabled = true;
  try {
    await command("viewer", { action: "cancel_mcp_activity" });
    if (current?.name === profile && current.status.instance === instance) {
      show("mcpActivity", false);
    }
    await refresh();
  } catch (e) {
    notice(e.message);
  } finally {
    button.disabled = false;
  }
};
async function refresh() {
  if (!sessionStorage.cypher || refreshing || busy) return;
  refreshing = true;
  try {
    const state = await api("state");
    if (!busy) {
      render(state);
    }
  } catch (e) {
    put("link", "Reconnecting…");
    show("mcpActivity", false);
    notice(e.message);
  } finally {
    refreshing = false;
  }
}
async function run(fn) {
  if (busy) return;
  busy = true;
  $("submit").disabled = true;
  try {
    await fn();
  } catch (e) {
    notice(e.message);
  } finally {
    busy = false;
    $("submit").disabled = false;
    refresh();
  }
}
$("tailscale").onclick = () =>
  run(async () => {
    sessionStorage.cypher = (await api("tailscale", {})).token;
    await intro();
  });
$("pair").onsubmit = (e) => {
  e.preventDefault();
  const code = $("pair").elements.code.value;
  $("pair").reset();
  run(async () => {
    sessionStorage.cypher = (await api("pair", { code })).token;
    await intro();
  });
};
$("exit").onclick = async () => {
  try {
    await api("logout", {});
  } finally {
    end();
  }
};
$("add").onclick = () => $("new").showModal();
$("cancel").onclick = () => $("new").close();
$("create").onsubmit = (e) => {
  e.preventDefault();
  $("new").close();
  run(async () => {
    const result = await api("action", { op: "add_account" });
    selected = result.name;
    inManager = true;
    $("create").reset();
  });
};
$("replace").onclick = () => {
  replace = !replace;
  $("login").reset();
  refresh();
};
$("login").onsubmit = (e) => {
  e.preventDefault();
  const fields = Object.fromEntries(new FormData(e.target));
  const enroll = !$("fields").hidden;
  e.target.reset();
  run(async () => {
    await command(
      enroll ? "enroll" : "login",
      enroll ? fields : { mfa: fields.mfa },
    );
    await intro();
  });
};
document.addEventListener("click", (e) => {
  if (!$("viewerMenus").contains(e.target))
    for (const menu of $("viewerMenus").children) menu.open = false;
  if (!$("sessionMenu").contains(e.target)) $("sessionMenu").open = false;
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape")
    for (const menu of $("viewerMenus").children) menu.open = false;
  if (e.key === "Escape" && $("sessionMenu").open) {
    $("sessionMenu").open = false;
    $("sessionMenu").querySelector("summary").focus();
  }
});
$("windowLayer").onclick = $("session").onclick = (e) => {
  if (e.currentTarget === $("session") && $("windowLayer").contains(e.target))
    return;
  const button = e.target.closest("button");
  if (
    !button ||
    button.closest(
      "#inventory,#map,#miniMap,#people,#travelControls,#searchPanel,#areaSearch,#experiences,#pathing,#objectMenu",
    )
  )
    return;
  const { op, angle, tab: next } = button.dataset;
  if (op || next) $("sessionMenu").open = false;
  if (next)
    openTool(next, button.id !== "imBadge" && !!button.closest("#bottomBar"));
  if (angle !== undefined)
    run(() =>
      command("walk", {
        degrees: Number(angle),
        ms: Number($("duration").value),
      }),
    );
  if (op === "stop") {
    command(op).catch((e) => notice(e.message));
    return;
  }
  if (!op) return;
  const question = {
    logout: "Log out this avatar and turn off automatic login?",
    restart: "Restart this account session? This interrupts any active session.",
    forget: "Delete the saved login for this account?",
    remove: "Remove this account?",
  }[op];
  if (!question || confirm(question))
    run(async () => {
      await command(op);
      if (op === "forget" || op === "remove") clearPictures(selected);
    });
};
refresh();
setInterval(refresh, 3000);

// Cypher Matrix material preview. Keep its stream spacing, speed and three-step falloff.
function rain(canvas) {
  const ctx = canvas.getContext("2d");
  const alphabet = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ<>[]{}+-=/";
  const colors = getComputedStyle(document.documentElement);
  const palette = ["--dark", "--accent", "--green"].map((key) =>
    colors.getPropertyValue(key).trim(),
  );
  // Tint the same 46 bitmap glyphs as the desktop background once per theme.
  const atlas = new Image();
  let strips;
  atlas.onload = () => {
    strips = palette.map((color) => {
      const strip = document.createElement("canvas");
      strip.width = 460;
      strip.height = 14;
      const c = strip.getContext("2d");
      c.drawImage(atlas, 0, 0);
      c.globalCompositeOperation = "source-in";
      c.fillStyle = color;
      c.fillRect(0, 0, 460, 14);
      return strip;
    });
    repaint();
  };
  atlas.src = "/cypher-rain-atlas.png";
  const random = Math.random;
  let streams,
    last = 0,
    time = 0,
    frameId;
  let paused;
  function resize() {
    paused = reduced() || !canvas.clientWidth || !canvas.clientHeight;
    const w = canvas.clientWidth,
      h = canvas.clientHeight,
      scale = Math.min(2, devicePixelRatio);
    canvas.width = w * scale;
    canvas.height = h * scale;
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    const size = Math.max(12, Math.min(16, w / 90));
    streams = Array.from({ length: Math.floor(w / size) }, (_, i) => ({
      x: (i + 0.5) * size,
      y: random() * h,
      speed: 25 + random() * 72,
      len: 5 + Math.floor(random() * 16),
      size,
      phase: random() * 100,
      seed: random() * 3600,
    }));
    repaint();
  }
  function draw(now) {
    if (!paused && !document.hidden) frameId = requestAnimationFrame(draw);
    if (last && now - last < 33) return;
    const dt = last ? Math.min((now - last) / 1000, 0.05) : 0;
    last = now;
    time += dt;
    const w = canvas.clientWidth,
      h = canvas.clientHeight;
    ctx.clearRect(0, 0, w, h);
    ctx.textAlign = "center";
    ctx.shadowColor = palette[1];
    for (const s of streams) {
      s.y += s.speed * dt;
      if (s.y - s.len * s.size > h) {
        s.y = -random() * h * 0.4;
        s.speed = 25 + random() * 72;
      }
      ctx.font = s.size - 1 + "px ui-monospace,Consolas,monospace";
      for (let k = 0; k < s.len; k++) {
        const y = s.y - k * s.size;
        if (y < 0 || y > h + s.size) continue;
        const index =
          Math.floor((s.seed + k * 23 + Math.floor(time * 3 + s.phase)) * 13) %
          alphabet.length;
        ctx.fillStyle = palette[k === 0 ? 2 : k < 4 ? 1 : 0];
        ctx.globalAlpha =
          (k === 0 ? 0.97 : 0.86) * Math.pow(1 - k / s.len, 1.8);
        ctx.shadowBlur = k === 0 ? 7 : 0;
        if (strips)
          ctx.drawImage(
            strips[k === 0 ? 2 : k < 4 ? 1 : 0],
            index * 10 + 1,
            1,
            8,
            12,
            s.x - s.size * 0.325,
            y,
            s.size * 0.65,
            s.size * 0.9,
          );
        else ctx.fillText(alphabet[index], s.x, y);
      }
    }
  }
  function repaint() {
    cancelAnimationFrame(frameId);
    last = 0;
    draw(performance.now());
  }
  window.addEventListener("resize", resize);
  document.addEventListener("visibilitychange", repaint);
  new ResizeObserver(resize).observe(canvas);
  resize();
}
rain($("rain"));
rain($("idleRain"));
