"use strict";
// The window and settings navigation follow ui/options.rs in the desktop viewer.
// hostSettings is a separate, explicit submit. Browser resets never touch accounts,
// the host's settings, or which avatar is online.
(() => {
  const prefs = $("prefs");
  const pages = [...$("prefPages").querySelectorAll("button")];

  const query = $("prefQuery");
  const about = {
    aurora: "Choose how Cypher displays windows, avatars and the world.",
    graphics: "Image quality, light, reflections, water and smoothness.",
    sound: "Play this avatar’s sounds here and adjust the viewer’s audio mix.",
    rendering: "Rendering location, viewport resolution and streaming rate.",
    camera: "Viewpoint, movements and behavior.",
    build: "Defaults for creating and editing objects.",
    controls: "Sensitivity, camera movement and movement keys.",
    shortcuts:
      "Click a shortcut to change it. Right-click or press Delete to clear it. Escape cancels.",
    appearance: "Font, text size, colors and skin.",
    layout: "Bars, windows and the right-click menu.",
    accessibility: "Settings to make the interface easier to see and read.",
    chat: "Nearby chat, instant messages and typing.",
    avatars: "Name tags, names, look-at targets and animations.",
    protections: "Manage message floods and session blocks in this browser.",
    inventory: "Choose how to sort and display this profile’s inventory.",
    system: "Host configuration, activity and estimated capacity.",
    network: "Simulator bandwidth, downloads and the remote connection.",
    fun: "Optional effects for Cypher name plates.",
    modified:
      "Settings that differ from their defaults in this browser or on the host.",
    privacy:
      "Choose what the hosted viewer shares with other residents and scripts.",
    confirmations: "Choose when Cypher asks you to confirm an action.",
    commands: "Use nearby chat to control the hosted viewer.",
    gamepad: "Configure controller mappings and camera controls.",
    "game-controls":
      "Set controller modes and adjust the sticks on this device.",
  };
  const title = (key) =>
    pages
      .find((button) => button.dataset.prefPage === key)
      .querySelector("span").textContent;
  const documentRoot = document.documentElement;
  const storeKey = "cypher-preferences-v1";
  let values;
  try {
    values = JSON.parse(localStorage.getItem(storeKey));
  } catch {
    /* Defaults below */
  }
  if (!values || typeof values !== "object" || Array.isArray(values))
    values = {};
  const existing = new Set([
    "renderMode",
    "quality",
    "backend",
    "keys",
    "materials",
    "motion",
    "menuStyle",
  ]);
  let undo, undoTimer, undoQuality;
  function save() {
    try {
      localStorage.setItem(storeKey, JSON.stringify(values));
    } catch {
      $("prefHint").textContent =
        "Browser storage unavailable. Changes apply to this visit.";
    }
  }

  // ui/options/pages/shortcuts.rs presents two slots per action. Keep the
  // native action order, including the 12 continuous camera rates on the wire.
  const movement = {
    forward: ["Move forward", "ArrowUp", "KeyW"],
    back: ["Move backward", "ArrowDown", "KeyS"],
    left: ["Strafe left", "ArrowLeft", "KeyA"],
    right: ["Strafe right", "ArrowRight", "KeyD"],
    jump: ["Jump", "PageUp", "KeyE"],
    crouch: ["Crouch", "PageDown", "KeyC"],
    stop: ["Stop moving (brake)", "Space"],
  };
  const cameraRates = {
    orbitClockwise: ["Orbit clockwise", "Alt+ArrowLeft"],
    orbitCounterclockwise: ["Orbit counterclockwise", "Alt+ArrowRight"],
    orbitAbove: ["Move above", "Alt+PageUp", "Ctrl+Alt+ArrowUp"],
    orbitBelow: ["Move below", "Alt+PageDown", "Ctrl+Alt+ArrowDown"],
    zoomIn: ["Zoom camera in", "Alt+ArrowUp"],
    zoomOut: ["Move camera farther away", "Alt+ArrowDown"],
    panLeft: ["Pan view left", "Ctrl+Alt+Shift+ArrowLeft"],
    panRight: ["Pan view right", "Ctrl+Alt+Shift+ArrowRight"],
    panUp: ["Pan view up", "Ctrl+Alt+Shift+ArrowUp"],
    panDown: ["Pan view down", "Ctrl+Alt+Shift+ArrowDown"],
    rollLeft: ["Roll left", "KeyR"],
    rollRight: ["Roll right", "KeyT"],
  };
  const cameraShortcuts = {
    mouselook: ["Mouselook", "KeyM"],
    reset: ["Return to avatar", "Escape"],
    camera: ["Camera controls", "Ctrl+Shift+KeyC"],
    ...cameraRates,
  };
  const communication = { typeChat: ["Type in chat", "Enter", "NumpadEnter"] };
  // keybinds::is_chat is a separate scope. A chat input owns its
  // keystrokes, e.g. Alt+Up can still zoom when the world has focus.
  const typing = {
    chatNewLine: ["New line", "Shift+Enter", "Ctrl+Shift+Enter"],
    chatShout: ["Shout in nearby chat"],
    chatWhisper: ["Whisper in nearby chat"],
    chatOoc: ["Send as ((OOC))", "Alt+Enter"],
    chatHistoryPrevious: ["Previous sent message", "Ctrl+ArrowUp"],
    chatHistoryNext: ["Next sent message", "Ctrl+ArrowDown"],
    chatNextConversation: ["Next conversation", "Ctrl+Tab", "Alt+ArrowDown"],
    chatPreviousConversation: [
      "Previous conversation",
      "Ctrl+Shift+Tab",
      "Alt+ArrowUp",
    ],
  };
  const typingGroup = node("section", "");
  typingGroup.dataset.settings = "shortcuts";
  typingGroup.dataset.subpage = "Communication";
  typingGroup.hidden = true;
  const typingRows = node("div", "");
  typingRows.id = "prefTypingBindings";
  const typingNote = node(
    "p",
    "Enter sends. Ctrl+F and Ctrl+W stay reserved. Some browsers reserve Ctrl+Tab, so Alt+Up and Alt+Down also switch conversations.",
  );
  typingNote.className = "bindingNote";
  typingGroup.append(node("h3", "Chat (while typing)"), typingRows, typingNote);
  $("prefChatBindings").closest("section").after(typingGroup);
  const windowShortcuts = {
    chat: ["Nearby chat", "Ctrl+KeyH"],
    messages: ["Conversations", "Ctrl+KeyT"],
    people: ["People", "Ctrl+Shift+KeyA"],
    friends: ["Friends", "Ctrl+Shift+KeyF"],
    groups: ["Groups", "Ctrl+Shift+KeyG"],
    blocked: ["Block List"],
    profile: ["Profile"],
    appearance: ["Appearance", "Ctrl+KeyO"],
    gestures: ["Gestures", "Ctrl+KeyG"],
    folders: ["Inventory", "Ctrl+KeyI"],
    minimap: ["Mini-map", "Ctrl+Shift+KeyM"],
    map: ["World map", "Ctrl+KeyM"],
    search: ["Search", "Ctrl+KeyF"],
    history: ["Teleport History", "Alt+KeyH"],
    region: ["Region / Estate", "Alt+KeyR"],
    area: ["Area Search"],
    places: ["Places"],
    favorites: ["Favorites"],
    land: ["About Land"],
    "viewer-hover_tips_enabled": ["Hover tips", "Ctrl+Shift+KeyT"],
    environment: ["Environment"],
    weather: ["Cypher Weather"],
    lighting: ["Personal Lighting"],
    worldlook: ["World filters"],
    experiences: ["Experiences"],
    move: ["Movement Controls"],
    movelock: ["Movement Lock window"],
    ao: ["Animation Override"],
    director: ["Director"],
    toolbar: ["Customize interface"],
    quickprefs: ["Quick preferences"],
    prefs: ["Preferences", "Ctrl+KeyP"],
    openPerformance: ["Performance"],
    account: ["Account"],
    pathing: ["Pathing"],
    scene: ["Viewport"],
  };
  const sections = {
    prefBindings: movement,
    prefCameraBindings: cameraShortcuts,
    prefChatBindings: communication,
    prefTypingBindings: typing,
    prefWindowBindings: windowShortcuts,
  };
  // ui/options/pages/shortcuts.rs groups the small sections under Other.
  // Keep the menu command ids so keys follow the same session gates, native
  // permission checks and checked state as a menu click or pinned button.
  const hudBindings = ["KeyH", "KeyC"].map((code) => "Alt+Shift+" + code);
  const otherShortcuts = {
    HUDs: {
      "viewer-huds": ["Show / hide HUDs", ...hudBindings],
    },
    Appearance: {
      "viewer-stop_animations": ["Stop animating me", "Alt+Shift+KeyA"],
      "viewer-resync": ["Resync animations", "Ctrl+KeyS"],
    },
    Environment: {
      "viewer-environment-1": ["Sunrise", "Ctrl+Shift+KeyU"],
      "viewer-environment-2": ["Midday", "Ctrl+Shift+KeyY"],
      "viewer-environment-3": ["Sunset", "Ctrl+Shift+KeyN"],
      "viewer-environment-4": ["Midnight", "Ctrl+Shift+KeyX"],
      "viewer-environment-0": ["Use shared environment", "Ctrl+Shift+KeyJ"],
    },
    Photo: {
      photo: ["Snapshot", "Ctrl+Shift+KeyS"],
      takeStill: ["Snapshot to disk", "Ctrl+Backquote"],
    },
    Debug: {
      "viewer-transparency": ["Show transparency", "Ctrl+Alt+KeyT"],
      beacons: ["Beacons", "Ctrl+Alt+Shift+KeyN"],
      "viewer-property_lines": ["Property lines", "Ctrl+Alt+Shift+KeyP"],
      "viewer-land_owners": ["Parcel owners", "Ctrl+Alt+KeyO"],
      "viewer-hide_particles": ["Hide particles", "Ctrl+Alt+Shift+Equal"],
      "viewer-draw_trees": ["Rendering type · Trees", "Ctrl+Alt+Shift+Digit3"],
      "viewer-draw_avatars": [
        "Rendering type · Avatars",
        "Ctrl+Alt+Shift+Digit4",
      ],
      "viewer-draw_terrain": [
        "Rendering type · Terrain",
        "Ctrl+Alt+Shift+Digit5",
      ],
      "viewer-draw_sky": ["Rendering type · Sky", "Ctrl+Alt+Shift+Digit6"],
      "viewer-draw_water": ["Rendering type · Water", "Ctrl+Alt+Shift+Digit7"],
      "viewer-draw_objects": [
        "Rendering type · Objects",
        "Ctrl+Alt+Shift+Digit9",
      ],
      "viewer-draw_grass": ["Rendering type · Grass", "Ctrl+Alt+Shift+Digit0"],
      "viewer-draw_clouds": ["Rendering type · Clouds", "Ctrl+Alt+Shift+Minus"],
    },
  };
  // keybinds::inventory_defaults and inventory_accepts. Keep these local
  // to the active list and leave clipboard, editing and selection keys alone.
  const inventoryShortcuts = {
    "inv-back": ["Back", "Alt+ArrowLeft"],
    "inv-forward": ["Forward", "Alt+ArrowRight"],
    "inv-up": ["Up one level", "Alt+ArrowUp", "Backspace"],
    "inv-root": ["Go to top", "Alt+Home"],
    "inv-refresh": ["Reload folder", "F5"],
    "inv-edit-path": ["Type a path", "Ctrl+KeyL", "Alt+KeyD"],
    "inv-search": ["Search the inventory", "F3"],
    "inv-filter": ["Filter the folder", "Ctrl+Alt+KeyF"],
    "inv-preview": ["Show the preview pane", "Alt+KeyP"],
    "inv-view-large": ["Large thumbnails", "Ctrl+Shift+Digit1"],
    "inv-view-medium": ["Medium thumbnails", "Ctrl+Shift+Digit2"],
    "inv-view-small": ["Small thumbnails", "Ctrl+Shift+Digit3"],
    "inv-view-compact": ["Compact view", "Ctrl+Shift+Digit4"],
    "inv-view-details": ["Details view", "Ctrl+Shift+Digit5"],
    "inv-view-tiles": ["Tiles view", "Ctrl+Shift+Digit6"],
    "inv-select-all": ["Select all", "Ctrl+KeyA"],
    "inv-invert-selection": ["Invert selection", "Ctrl+Shift+KeyA"],
    "inv-toggle-selection": ["Select or deselect row in focus", "Ctrl+Space"],
    "inv-new-folder": ["New folder", "Ctrl+Shift+KeyN"],
    "inv-properties": ["Properties", "Alt+Enter"],
    "inv-context-menu": ["Open the menu of the selection", "Shift+F10"],
    "inv-new-tab": ["New tab", "Ctrl+KeyT"],
    "inv-close-tab": ["Close tab", "Ctrl+KeyW"],
    "inv-next-tab": ["Next tab", "Ctrl+Tab"],
    "inv-previous-tab": ["Previous tab", "Ctrl+Shift+Tab"],
  };
  const otherActions = Object.assign({}, ...Object.values(otherShortcuts));
  let after = $("prefWindowBindings").closest("section");
  for (const [name, actions] of Object.entries({
    Inventory: inventoryShortcuts,
    ...otherShortcuts,
  })) {
    const group = node("section", "");
    group.dataset.settings = "shortcuts";
    group.dataset.subpage = name === "Inventory" ? "Inventory" : "Other";
    group.hidden = true;
    const rows = node("div", "");
    rows.id = "prefBind" + name;
    group.append(node("h3", name), rows);
    if (name === "Inventory") {
      const note = node(
        "p",
        "Inventory shortcuts apply inside the list. Browsers often reserve tab and address shortcuts. Use the second slot to set an alternative.",
      );
      note.className = "bindingNote";
      group.append(note);
    }
    after.after(group);
    after = group;
    sections[rows.id] = actions;
  }
  const bindings = Object.assign({}, ...Object.values(sections));
  const rates = Object.keys(cameraRates);
  const bound = new Map();
  const chatBound = new Map();
  const inventoryBound = new Map();
  const bindingScope = (action) =>
    Object.hasOwn(typing, action)
      ? chatBound
      : Object.hasOwn(inventoryShortcuts, action)
        ? inventoryBound
        : bound;
  const typingChord = (code) => code.replace(/NumpadEnter$/, "Enter");
  const bindingCode = (action, code) =>
    bindingScope(action) !== bound ? typingChord(code) : code;
  const slots = [];
  let listening;
  const windowKey = (action) =>
    action === "camera" ||
    Object.hasOwn(windowShortcuts, action) ||
    Object.hasOwn(otherActions, action);
  const keyNames = {
    ArrowUp: "↑",
    ArrowDown: "↓",
    ArrowLeft: "←",
    ArrowRight: "→",
    PageUp: "PgUp",
    PageDown: "PgDn",
    Escape: "Esc",
    NumpadEnter: "Num Enter",
    Minus: "−",
    Equal: "=",
    Backquote: "`",
  };
  const keyLabel = (part) =>
    keyNames[part] ||
    part.replace(/^(Key|Digit)([A-Z0-9])$/, "$2").replace(/^Numpad/, "Num ");
  const buttonLabel = (code) => code.split("+").map(keyLabel).join("+");
  const chord = (e) =>
    (e.ctrlKey ? "Ctrl+" : "") +
    (e.altKey ? "Alt+" : "") +
    (e.shiftKey ? "Shift+" : "") +
    e.code;
  function validKey(action, code) {
    if (code === "") return true;
    if (Object.hasOwn(inventoryShortcuts, action)) {
      if (/^Ctrl\+(Key[CXV]|ArrowUp|ArrowDown)$/.test(code) || code === "F2")
        return false;
      if (
        /^(Shift\+)?(F([1-9]|1[0-2])|Backspace)$/.test(code) ||
        code === "Shift+Enter"
      )
        return true;
      return /^(Ctrl\+(Alt\+)?|Alt\+)(Shift\+)?(Key[A-Z]|Digit[0-9]|Numpad[0-9]|Space|Arrow(Up|Down|Left|Right)|Page(Up|Down)|Home|End|Enter|Tab|BracketLeft|BracketRight|F([1-9]|1[0-2]))$/.test(
        code,
      );
    }
    if (Object.hasOwn(typing, action)) {
      if (["Enter", "NumpadEnter", "Ctrl+KeyW", "Ctrl+KeyF"].includes(code))
        return false;
      if (/^(Ctrl\+)?(Alt\+)?(Shift\+)?(Numpad)?Enter$/.test(code)) return true;
      if (/^Ctrl\+(Shift\+)?Tab$/.test(code)) return true;
    }
    if (windowKey(action))
      return /^(Ctrl\+(Alt\+)?|Alt\+)(Shift\+)?(Key[A-Z]|Digit[0-9]|Backquote|Minus|Equal)$/.test(
        code,
      );
    if (Object.hasOwn(movement, action) && /^(Ctrl|Alt)\+/.test(code))
      return false;
    if (code === "Enter" || code === "NumpadEnter")
      return action === "typeChat";
    return /^(Ctrl\+)?(Alt\+)?(Shift\+)?(Key[A-Z]|Digit[0-9]|Numpad[0-9]|Space|Arrow(Up|Down|Left|Right)|Page(Up|Down)|Home|End)$/.test(
      code,
    );
  }
  function keyAction(e) {
    if (e.isComposing || e.metaKey || listening) return;
    return bound.get(chord(e))?.dataset.action;
  }
  document.addEventListener("keydown", (e) => {
    if (
      e.defaultPrevented ||
      (!e.ctrlKey && !e.altKey) ||
      e.getModifierState("AltGraph") ||
      e.target.closest("input,select,textarea,[contenteditable=true]") ||
      document.querySelector("dialog[open],:popover-open")
    )
      return;
    const key = keyAction(e);
    if (!windowKey(key)) return;
    const direct = key === "openPerformance" || key === "takeStill";
    const hostedCommand = key.startsWith("viewer-");
    if (hostedCommand && !hostKey()) return;
    const menuAction =
      hostedCommand || key === "favorites" || key === "profile";
    if (direct && (!$(key) || $(key).disabled)) return;
    if (
      key !== "scene" &&
      !direct &&
      !menuAction &&
      !$("window-" + (key === "friends" ? "people" : key))
    )
      return;
    if (
      (key !== "prefs" && !(inManager && current && online(current))) ||
      (key === "camera" && !viewportEnabled)
    )
      return;
    e.preventDefault();
    if (e.repeat) return;
    if (key === "prefs") showPreferences(prefs.hidden);
    else if (key === "takeStill")
      document.dispatchEvent(new Event("cypher-save-photo"));
    else if (direct) $(key).click();
    else if (menuAction)
      $("nativeCommands")
        .querySelector('[data-open="' + key + '"]')
        ?.click();
    else if (key === "friends") {
      openTool("people");
      document.querySelector('[data-people="friends"]')?.click();
    } else openTool(primaryTool(key), true);
  });

  function paintBinding(button) {
    const name = bindings[button.dataset.action][0];
    const label = buttonLabel(button.value);
    button.title = label || "Unassigned";
    button.setAttribute(
      "aria-label",
      name + ", shortcut " + button.dataset.slot + ", " + button.title,
    );
    button.replaceChildren();
    if (!button.value) button.textContent = "—";
    else
      for (const part of button.value.split("+"))
        button.append(node("kbd", keyLabel(part)));
  }
  function cancelBinding() {
    if (!listening) return;
    delete listening.dataset.listening;
    const hint = listening.closest(".prefRow").querySelector("small");
    hint.hidden = true;
    hint.textContent = "";
    paintBinding(listening);
    listening = null;
  }
  function assign(button, code) {
    cancelBinding();
    if (button.value === code) return;
    button.value = code;
    button.dispatchEvent(new Event("change", { bubbles: true }));
  }
  function makeSlot(action, index, hint) {
    const button = node("button", "");
    button.type = "button";
    button.id = "bind-" + action + (index === 2 ? "-2" : "");
    button.dataset.action = action;
    button.dataset.slot = index;
    button.value = button.dataset.default = bindings[action][index] || "";
    slots.push(button);
    // Keep an emergency stop even when every other slot is cleared.
    if (button.value === "Escape") {
      button.disabled = true;
      return button;
    }
    button.onclick = () => {
      if (listening === button) return cancelBinding();
      cancelBinding();
      listening = button;
      button.focus();
      button.dataset.listening = "yes";
      button.textContent = "Press a key…";
      hint.hidden = false;
      hint.textContent = Object.hasOwn(inventoryShortcuts, action)
        ? "Choose a function key or a combination with Ctrl or Alt. Clipboard and list navigation keys are reserved."
        : Object.hasOwn(typing, action)
          ? "Choose a key to use while typing. A plain letter will no longer type that letter."
          : windowKey(action)
            ? "Press Ctrl or Alt with a letter, number, backtick, minus or equals. Shift is optional."
            : Object.hasOwn(movement, action)
              ? "Choose a key, optionally with Shift."
              : "Press a key or a combination with Ctrl, Alt or Shift.";
    };
    button.onblur = cancelBinding;
    button.oncontextmenu = (e) => {
      e.preventDefault();
      assign(button, "");
    };
    button.onkeydown = (e) => {
      if (e.isComposing) return;
      if (e.key === "Delete" && !e.repeat) {
        e.preventDefault();
        e.stopPropagation();
        return assign(button, "");
      }
      if (
        listening !== button ||
        (e.key === "Tab" && !(e.ctrlKey && bindingScope(action) !== bound))
      )
        return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return cancelBinding();
      if (e.repeat || e.metaKey || ["Control", "Alt", "Shift"].includes(e.key))
        return;
      if (e.key === "Backspace" && bindingScope(action) !== inventoryBound)
        return assign(button, "");
      const code = bindingCode(action, chord(e));
      if (!validKey(action, code)) {
        hint.textContent =
          "That key is unavailable. Choose another key or press Escape.";
        return;
      }
      const other = bindingScope(action).get(code);
      if (other && other !== button) {
        hint.textContent =
          buttonLabel(code) +
          " is already assigned to " +
          bindings[other.dataset.action][0] +
          ".";
        return;
      }
      assign(button, code);
    };
    return button;
  }
  for (const [id, section] of Object.entries(sections)) {
    for (const [action, [name]] of Object.entries(section)) {
      const row = node("div", "");
      row.className = "prefRow";
      const label = node("span", name);
      const hint = node("small", "");
      hint.setAttribute("role", "status");
      hint.hidden = true;
      label.append(hint);
      const pair = node("div", "");
      pair.className = "prefKeyPair";
      pair.append(makeSlot(action, 1, hint), makeSlot(action, 2, hint));
      row.append(label, pair);
      $(id).append(row);
    }
  }
  // Earlier browsers stored a single movement letter and fixed arrows.
  if (!values.twoKeySlots) {
    for (const key of Object.keys(movement)) {
      const id = "bind-" + key;
      if (Object.hasOwn(values, id)) {
        values[id + "-2"] = values[id];
        delete values[id];
      }
    }
    values.twoKeySlots = true;
  }
  function updateBindings() {
    bound.clear();
    chatBound.clear();
    inventoryBound.clear();
    // Honour saved custom keys before new defaults when upgrading.
    for (const custom of [true, false]) {
      for (const b of slots) {
        if ((b.value !== b.dataset.default) !== custom) continue;
        const scope = bindingScope(b.dataset.action);
        const code = bindingCode(b.dataset.action, b.value);
        if (code && scope.has(code)) b.value = "";
        if (b.value) scope.set(code, b);
        paintBinding(b);
      }
    }
    for (const b of slots) {
      if (b.dataset.slot === "1") b.closest(".prefRow").dataset.terms = "";
      b.closest(".prefRow").dataset.terms +=
        " " + b.value + " " + buttonLabel(b.value);
    }
    document.dispatchEvent(new Event("cypher-bindings"));
  }
  window.cypherMovementKey = (code, e = { code }) => {
    if (code === "Escape") return "stop";
    let action = keyAction(e);
    if (!action && e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey)
      action = bound.get(code)?.dataset.action;
    return Object.hasOwn(movement, action) ? action : undefined;
  };
  // keybinds::chat_bar_moves applies only to the bottom bar. Let the
  // viewport validate the active session and configured navigation keys
  // before consuming an event that would otherwise edit or recall text.
  const quickInput = $("quickChat").querySelector("input");
  window.cypherInventoryAction = (e) => {
    if (e.isComposing || listening) return "";
    if (e.key === "ContextMenu" || e.code === "ContextMenu")
      return "context-menu";
    const code = e.metaKey
      ? chord({
          code: e.code,
          shiftKey: e.shiftKey,
          altKey: e.altKey,
          ctrlKey: true,
        })
      : chord(e);
    return inventoryBound.get(typingChord(code))?.dataset.action.slice(4) || "";
  };
  window.cypherChatAction = (e) => {
    if (e.isComposing || e.metaKey || listening) return;
    return chatBound.get(typingChord(chord(e)))?.dataset.action;
  };
  function chatMovement(e) {
    if (
      e.defaultPrevented ||
      (e.type === "keydown" && window.cypherChatAction(e)) ||
      (e.type === "keydown" &&
        quickInput.value &&
        !$("prefsChatArrows").checked)
    )
      return;
    if (!monitor.chatArrow?.(e)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  }
  quickInput.addEventListener("keydown", chatMovement, true);
  quickInput.addEventListener("keyup", chatMovement, true);
  quickInput.addEventListener("blur", () => monitor.chatArrow?.(null));
  quickInput.addEventListener("input", () => {
    if (quickInput.value && !$("prefsChatArrows").checked)
      monitor.chatArrow?.(null);
  });
  window.cypherCameraKey = (e) => {
    if (e.code === "Escape") return;
    const action = keyAction(e);
    if (action === "mouselook" || action === "reset") return action;
    const rate = rates.indexOf(action);
    if (rate !== -1) return rate;
  };
  // Match app.rs letter_keys_move. Only a printable canvas key can start
  // a draft. Never take Ctrl/Alt commands, text composition or another field.
  window.cypherChatLetter = (e) =>
    !$("prefsLetterKeysMove").checked &&
    e.target === $("scene").querySelector("canvas") &&
    !e.ctrlKey &&
    !e.altKey &&
    !e.metaKey &&
    !e.isComposing &&
    /^.$/u.test(e.key)
      ? e.key
      : "";
  window.cypherChatKey = (e) => keyAction(e) === "typeChat";
  window.cypherBindingLabel = (action) => {
    return slots
      .filter((b) => b.dataset.action === action && b.value)
      .map((b) => buttonLabel(b.value))
      .join(" / ");
  };

  // Both the title-bar context menu and Preferences edit the same choices.
  const titleControls = new Map(
    ["Sync", "Collapse", "Expand", "Maximize", "Reset"].map((label) => [
      label.toLowerCase(),
      $("prefsTitle" + label),
    ]),
  );
  function titleChoices() {
    const buttons = desktop.titleButtons();
    const sample = $("prefTitleSample");
    sample.replaceChildren();
    for (const [key, el] of titleControls) {
      el.checked = buttons[key];
      const example = $("window-prefs").querySelector(
        '[data-float="' + key + '"] svg',
      );
      if (example && el.checked) sample.append(example.cloneNode(true));
    }
    sample.append(
      $("window-prefs")
        .querySelector('[data-float="close"] svg')
        .cloneNode(true),
    );
  }
  for (const [key, el] of titleControls) {
    existing.add(el.id);
    el.onchange = () => desktop.titleButtons({ [key]: el.checked });
  }
  titleChoices();
  document.addEventListener("cypher-title-buttons", () => {
    titleChoices();
    updateCounts();
  });
  $("prefsResetTitles").onclick = async () => {
    if (
      await confirmPreference(
        "Reset title bar buttons",
        "Restore all title bar buttons, including individual window choices?",
        "Reset",
      )
    )
      desktop.titleButtons({ resetAll: true });
  };

  // Controller uses Cypher's joystick mappings. Game controls owns mode
  // enablement, speed and the signed 16-bit axes in game_control/device.rs.
  function controllerGroup(owner, tab, title, anchor = "prefsPadMappings") {
    const section = node("section", "");
    section.dataset.settings = owner;
    section.dataset.subpage = tab;
    section.hidden = true;
    section.append(node("h3", title));
    $(anchor).before(section);
    return section;
  }
  function padOption(section, id, text, kind, initial) {
    return localOption(section, "pad" + id, text, kind, initial);
  }
  function localOption(section, id, text, kind, initial, help) {
    const row = node("label", "");
    row.className = "prefRow";
    const caption = node("span", text);
    if (help) caption.append(node("small", help));
    row.append(caption);
    const el = node(kind instanceof Map ? "select" : "input", "");
    el.id = id;
    if (kind instanceof Map) {
      for (const [v, name] of kind)
        el.add(new Option(name, v, v === initial, v === initial));
      el.dataset.default = initial;
      row.append(el);
    } else if (kind === "color") {
      el.type = "color";
      el.defaultValue = initial;
      row.append(el);
    } else if (kind?.type === "number") {
      Object.assign(el, kind, {
        required: true,
        defaultValue: String(initial),
      });
      row.append(el);
    } else if (kind) {
      const [min, max, step, unit = ""] = kind;
      Object.assign(el, {
        type: "range",
        min,
        max,
        step,
        defaultValue: String(initial),
      });
      const wrap = node("span", ""),
        out = node("output", "");
      wrap.className = "prefRange";
      out.htmlFor.add(el.id);
      out.dataset.unit = unit;
      wrap.append(el, out);
      row.append(wrap);
    } else {
      el.type = "checkbox";
      el.defaultChecked = initial;
      el.setAttribute("role", "switch");
      row.append(el);
    }
    section.append(row);
    return el;
  }
  const buttons = new Map(
    [
      "South",
      "East",
      "West",
      "North",
      "Left bumper",
      "Right bumper",
      "Left trigger",
      "Right trigger",
      "Back",
      "Start",
      "Left stick",
      "Right stick",
      "D-pad up",
      "D-pad down",
      "D-pad left",
      "D-pad right",
    ].map((name, n) => [String(n), name]),
  );
  buttons.set("-1", "None");
  const sticks = new Map([
    ["0", "Left stick"],
    ["2", "Right stick"],
    ["-1", "None"],
  ]);
  const common = controllerGroup("gamepad", "Map controls", "Controller");
  padOption(common, "Reset", "Reset view (all modes)", buttons, "3");
  for (const [mode, caption, tab, gain] of [
    ["Avatar", "Avatar mode", "When moving avatar", 4],
    ["Look", "First person", "When in mouselook", 1.875],
  ]) {
    const tuning = controllerGroup("gamepad", "Settings", caption);
    const map = controllerGroup("gamepad", "Map controls", caption);
    const group = controllerGroup("game-controls", tab, caption);
    padOption(group, mode + "Enabled", "Mode enabled", null, true);
    padOption(group, mode + "Speed", "Speed", [0.5, 2, 0.05], 1);
    for (const [key, label] of [
      ["X", "horizontal"],
      ["Y", "vertical"],
    ])
      padOption(
        tuning,
        mode + key,
        "Camera " + label + " sensitivity",
        [0, 20, 0.025],
        gain,
      );
    for (const [key, label] of [
      ["X", "horizontal"],
      ["Y", "vertical"],
    ])
      padOption(
        tuning,
        mode + "Invert" + key,
        "Invert " + label + " camera movement",
        null,
        false,
      );
    padOption(map, mode + "Move", "Move avatar", sticks, "0");
    padOption(map, mode + "Camera", "Move camera", sticks, "2");
    const mappings = [
      ["Jump", "Jump", 1],
      ["Crouch", "Crouch", 2],
      ["In", "Zoom in", 7],
      ["Out", "Zoom out", 6],
    ];
    if (mode === "Avatar")
      mappings.push(
        ["Up", "Pan up", 12],
        ["Down", "Pan down", 13],
        ["Left", "Pan left", 14],
        ["Right", "Pan right", 15],
      );
    for (const [id, label, button] of mappings)
      padOption(map, mode + id, label, buttons, String(button));
  }
  const axes = $("prefsPadDevice");
  for (const [i, name] of [
    "Left stick ↔",
    "Left stick ↕",
    "Right stick ↔",
    "Right stick ↕",
  ].entries()) {
    const title = node("h4", name),
      live = node("span", "—");
    live.id = "padRaw" + i;
    title.append(live);
    axes.append(title);
    padOption(axes, "Offset" + i, "Offset", [-16384, 16384, 1], 0);
    padOption(axes, "Invert" + i, "Invert", null, false);
    padOption(axes, "Dead" + i, "Dead zone", [0, 16384, 1], 2048);
  }

  // The hosted display and calculator commands are opt-in on the web.
  // Parse only valid syntax and never reinterpret a script channel as a
  // command. A recognized command stays local even if the host rejects it.
  window.cypherConfirmTeleport = (message) =>
    !$("prefsConfirmTeleports").checked || window.confirm(message);
  const aliases = [...prefs.querySelectorAll("[data-command]")];
  function syncCommandFields() {
    for (const el of aliases) el.disabled = !$("prefsCommands").checked;
  }
  for (const input of aliases) {
    input.addEventListener("change", () => {
      const name = input.value.trim();
      const invalid =
        !/^\/?[\p{L}_][\p{L}\p{N}_-]{0,23}$/u.test(name) ||
        /^\/(?:shout|whisper)/i.test(name) ||
        aliases.some((other) => other !== input && other.value === name);
      const status = $("prefsCommandStatus");
      input.value = invalid ? (values[input.id] ?? input.defaultValue) : name;
      status.hidden = !invalid;
      status.textContent = invalid
        ? "Use a unique word, optionally starting with /. Channel and volume prefixes are reserved."
        : "";
    });
  }
  async function runCommand(action, argument) {
    const key = hostKey();
    if (!key)
      throw Error(
        "Connect a hosted viewer to use this command. Nothing was sent to chat.",
      );
    if (action === "calc" || action === "rolld") {
      const result = await command("calculate", {
        query: action + (argument ? " " + argument : ""),
      });
      if (key !== hostKey()) return;
      if (!Array.isArray(result?.lines) || !result.lines.length)
        throw Error("Command unavailable on this viewer.");
      notice(result.lines.join("\n"));
      return;
    }
    if (pending && key === graphicsSession)
      throw Error("Viewer settings are busy. Try again.");
    // A second browser may have changed the base for a relative adjustment.
    if (key !== graphicsSession || !nativeState || /^[+-]/.test(argument))
      await loadGraphics(true);
    if (key !== hostKey()) return;
    const v = nativeState?.values;
    if (!Number.isFinite(v?.[action === "fps" ? "fps_limit" : "draw_distance"]))
      throw Error("Command unavailable on this viewer.");
    const relative = /^[+-]/.test(argument);
    const amount = (base, min, max) =>
      Math.max(min, Math.min(max, Number(argument) + (relative ? base : 0)));
    const changes =
      action === "distance"
        ? { draw_distance: amount(v.draw_distance, 32, 1024) }
        : !relative && Number(argument) === 0
          ? { fps_cap: false }
          : { fps_cap: true, fps_limit: amount(v.fps_limit, 10, 360) };
    if (!(await changeGraphics({ changes })))
      throw Error(
        $("nativeGraphicsStatus").textContent || "Viewer settings unavailable.",
      );
    if (key !== hostKey()) return;
    const after = nativeState.values;
    notice(
      action === "distance"
        ? "Draw distance · " + after.draw_distance + " m"
        : after.fps_cap
          ? "Frame rate limit · " + after.fps_limit + " FPS"
          : "Frame rate limit off",
    );
  }
  window.cypherCommand = (text) => {
    if (!$("prefsCommands").checked) return;
    const line = text.trim();
    if (/^\/(?:[-\d/]|whisper|shout)/i.test(line)) return;
    const token = line.split(/\s/, 1)[0];
    const action = aliases.find((input) => input.value === token)?.dataset
      .command;
    if (!action) return;
    let argument = line.slice(token.length).trimStart();
    // cmdline/mod.rs accepts the leading distance number. The fps token
    // must be a whole signed 32-bit value with nothing after it.
    if (action === "distance") {
      argument = argument.match(
        /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/,
      )?.[0];
      if (!Number.isFinite(Number(argument))) return;
    }
    if (
      action === "fps" &&
      (!/^[+-]?\d+$/.test(argument) ||
        Number(argument) < -2147483648 ||
        Number(argument) > 2147483647)
    )
      return;
    if (action === "calc" && !argument) return;
    return runCommand(action, argument);
  };

  // Port of ui/crosshair.rs. This overlay belongs to the local display, so
  // neither the mark nor a picture chosen here reaches captures or the host.
  function crosshairPreferences() {
    const group = node("section", "");
    group.dataset.settings = "camera";
    group.dataset.subpage = "Mouselook";
    group.hidden = true;
    group.append(node("h3", "Crosshair"));
    $("prefsZoomSpeed").closest("section").after(group);
    const option = (id, ...args) =>
      localOption(group, "prefsCrosshair" + id, ...args);
    const show = option(
        "Show",
        "Show the crosshair",
        null,
        true,
        "A mark where you aim and click in mouselook.",
      ),
      shape = option(
        "Shape",
        "Shape",
        new Map([
          ["dot", "Dot"],
          ["cross", "Cross"],
          ["circle", "Circle"],
          ["legacy", "Legacy"],
          ["image", "Image"],
        ]),
        "dot",
      ),
      preview = node("div", "");
    preview.className = "prefRow";
    preview.append(node("span", "Preview"));
    const swatch = node("span", "");
    swatch.className = "crosshairSwatch";
    swatch.setAttribute("aria-hidden", "true");
    preview.append(swatch);
    group.append(preview);
    const size = option("Size", "Size", [4, 128, 1, " px"], 16),
      diameter = option("Dot", "Dot size", [1, 16, 1, " px"], 4),
      width = option("Thickness", "Line thickness", [1, 8, 1, " px"], 2),
      gap = option(
        "Gap",
        "Gap",
        [0, 32, 1, " px"],
        6,
        "The empty space in the middle of the cross.",
      ),
      center = option("Center", "Dot in the middle", null, false),
      color = option("Color", "Color", "color", "#ffffff"),
      opacity = option("Opacity", "Opacity", [0, 100, 1, "%"], 90),
      outline = option(
        "Outline",
        "Dark outline",
        null,
        true,
        "A thin dark border keeps the crosshair visible over bright scenes.",
      );
    const imageRow = node("div", ""),
      label = node("span", "Crosshair image"),
      hint = node("small", "PNG, JPEG, GIF or WebP. Saved on this device."),
      image = node("input", ""),
      pick = node("button", "Choose image…"),
      source = node("input", "");
    imageRow.className = "prefRow";
    label.append(hint);
    image.type = "hidden";
    image.id = "prefsCrosshairImage";
    pick.type = "button";
    source.type = "file";
    source.accept = "image/png,image/jpeg,image/gif,image/webp";
    source.hidden = true;
    imageRow.append(label, image, pick, source);
    group.append(imageRow);
    pick.onclick = () => source.click();
    const help = hint.textContent;
    source.onchange = async () => {
      const file = source.files[0];
      if (!file) return;
      source.value = "";
      try {
        if (
          file.size > 8 * 1024 * 1024 ||
          !source.accept.split(",").includes(file.type)
        )
          throw new Error();
        const bitmap = await createImageBitmap(file);
        // Store only a bounded, rasterized copy. No filename or metadata.
        const picture = node("canvas", "");
        const scale = 128 / Math.max(bitmap.width, bitmap.height);
        picture.width = Math.max(1, Math.round(bitmap.width * scale));
        picture.height = Math.max(1, Math.round(bitmap.height * scale));
        picture
          .getContext("2d")
          .drawImage(bitmap, 0, 0, picture.width, picture.height);
        bitmap.close();
        image.value = picture.toDataURL("image/png").split(",")[1];
        image.dispatchEvent(new Event("change", { bubbles: true }));
        hint.textContent = help;
      } catch {
        hint.textContent =
          "Choose a readable PNG, JPEG, GIF or WebP up to 8 MB.";
      }
    };
    const scene = $("scene"),
      world = scene.querySelector("canvas"),
      mark = node("span", "");
    mark.id = "worldCrosshair";
    mark.hidden = true;
    mark.setAttribute("aria-hidden", "true");
    const toggle = $("mouselookToggle");
    const leave = node("button", "");
    leave.id = "leaveMouselook";
    leave.type = "button";
    leave.hidden = true;
    leave.tabIndex = -1;
    leave.setAttribute("aria-label", "Return to world view");
    leave.onpointerdown = (e) => e.preventDefault();
    leave.onclick = () => {
      if (toggle.getAttribute("aria-pressed") === "true") toggle.click();
    };
    scene.append(mark, leave);
    // The stream uses object-fit: contain. Keep the crosshair and the
    // native exit hint inside the fitted image, leaving click rays alone.
    const align = () => {
      if (mark.hidden && leave.hidden) return;
      const width = world.offsetWidth,
        height = world.offsetHeight;
      const fitted =
        world.classList.contains("native") && world.width
          ? Math.min(height, (width * world.height) / world.width)
          : height;
      mark.style.left = leave.style.left = world.offsetLeft + width / 2 + "px";
      const middle = world.offsetTop + height / 2;
      mark.style.top = middle + "px";
      leave.style.top = middle + Math.max(0, fitted / 2 - 16) + "px";
    };
    new ResizeObserver(align).observe(world);
    new MutationObserver(align).observe(world, {
      attributes: true,
      attributeFilter: ["width", "height", "class"],
    });
    const visibility = () => {
      const active = toggle.getAttribute("aria-pressed") === "true";
      const hide =
        active &&
        window.cypherHostSetting?.("show_interface_in_mouselook") === false;
      const instructions =
        active &&
        window.cypherHostSetting?.("show_mouselook_instructions") === true;
      const locked = document.pointerLockElement === world;
      document.body.classList.toggle("mouselookClean", hide);
      mark.hidden = !active || !show.checked;
      // Touch and browsers that denied pointer lock must still have a way
      // back when the normal toolbar is hidden and instructions are off.
      leave.hidden = !instructions && (!hide || locked);
      if (!leave.hidden) {
        leave.classList.toggle("iconOnly", !instructions);
        leave.classList.toggle("locked", locked);
        if (instructions) {
          const key =
            window.cypherBindingLabel("reset").split(" / ")[0] || "Esc";
          leave.textContent = "Press " + key + " to return to world view";
        } else {
          leave.replaceChildren(
            toggle.querySelector("svg")?.cloneNode(true) || "Esc",
          );
        }
      }
      align();
    };
    document.addEventListener("pointerlockchange", visibility);
    document.addEventListener("cypher-host-settings", visibility);
    new MutationObserver(visibility).observe(toggle, {
      attributes: true,
      attributeFilter: ["aria-pressed"],
    });
    const svg = (tag, attrs) => {
      const item = document.createElementNS("http://www.w3.org/2000/svg", tag);
      for (const [name, v] of Object.entries(attrs)) item.setAttribute(name, v);
      return item;
    };
    let previous = "",
      imageUrl = "",
      imageData;
    return () => {
      const type = shape.value,
        lines = type === "cross" || type === "circle",
        off = !show.checked;
      shape.disabled = off;
      size.disabled = off || type === "dot";
      diameter.disabled = off || !(type === "dot" || (lines && center.checked));
      width.disabled = center.disabled = off || !lines;
      gap.disabled = off || type !== "cross";
      color.disabled = opacity.disabled = off;
      outline.disabled = off || type === "image";
      pick.disabled = off || type !== "image";
      visibility();
      if (image.value !== imageData) {
        imageData = image.value;
        if (imageUrl) URL.revokeObjectURL(imageUrl);
        imageUrl = "";
        if (imageData.startsWith("iVBORw0KGgo") && imageData.length < 120000) {
          try {
            const bytes = Uint8Array.from(atob(imageData), (c) =>
              c.charCodeAt(0),
            );
            imageUrl = URL.createObjectURL(
              new Blob([bytes], { type: "image/png" }),
            );
          } catch {
            /* Corrupt saved image falls back to the native dot. */
          }
        }
      }
      const key = [
        type,
        size.value,
        diameter.value,
        width.value,
        gap.value,
        center.checked,
        color.value,
        opacity.value,
        outline.checked,
        imageUrl,
        devicePixelRatio,
      ].join("|");
      if (key === previous) return;
      previous = key;
      const extent = size.valueAsNumber,
        dot = diameter.valueAsNumber,
        line = width.valueAsNumber;
      const side = 16 + Math.max(extent, 48);
      const root = svg("svg", {
        width: side,
        height: side,
        viewBox: [-side / 2, -side / 2, side, side].join(" "),
        opacity: opacity.valueAsNumber / 100,
        fill: color.value,
      });
      // Exclude crosshairs from the shell's 16px toolbar icon rule.
      root.style.width = side + "px";
      root.style.height = "auto";
      const snap = (v) => Math.round(v * devicePixelRatio) / devicePixelRatio;
      const rect = (x, y, w, h, attrs = {}) =>
        root.append(svg("rect", { x, y, width: w, height: h, ...attrs }));
      if (type === "image" && imageUrl) {
        root.append(
          svg("image", {
            x: -extent / 2,
            y: -extent / 2,
            width: extent,
            height: extent,
            href: imageUrl,
          }),
        );
      } else {
        // Draw all dark outlines before the fills to avoid seams where
        // arms or adjacent Legacy pixels meet.
        for (const edge of outline.checked ? [1, 0] : [0]) {
          const ink = edge ? "black" : color.value;
          if (type === "cross") {
            const half = snap(line / 2) + edge,
              inner = snap(gap.valueAsNumber / 2),
              outer = snap(extent / 2);
            if (outer > inner)
              for (const start of [inner - edge, -outer - edge]) {
                rect(start, -half, outer - inner + 2 * edge, 2 * half, {
                  fill: ink,
                });
                rect(-half, start, 2 * half, outer - inner + 2 * edge, {
                  fill: ink,
                });
              }
          } else if (type === "circle") {
            root.append(
              svg("circle", {
                r: Math.max(extent - line, line) / 2,
                fill: "none",
                stroke: ink,
                "stroke-width": line + 2 * edge,
              }),
            );
          } else if (type === "legacy") {
            const cell = Math.max(1 / devicePixelRatio, snap(extent / 8));
            const pixels = [
              ".oo..oo.",
              "o##..##o",
              "o#....#o",
              "........",
              "........",
              "o#....#o",
              "o##..##o",
              ".oo..oo.",
            ];
            for (const [y, row] of pixels.entries())
              for (const [x, pixel] of [...row].entries()) {
                if (pixel === "." || (!edge && pixel === "o")) continue;
                const pad = pixel === "#" ? edge : 0;
                rect(
                  (x - 4) * cell - pad,
                  (y - 4) * cell - pad,
                  cell + 2 * pad,
                  cell + 2 * pad,
                  { fill: ink },
                );
              }
          }
          if (type === "dot" || type === "image" || (lines && center.checked))
            root.append(svg("circle", { r: dot / 2 + edge, fill: ink }));
        }
      }
      mark.replaceChildren(root);
      swatch.replaceChildren(root.cloneNode(true), root.cloneNode(true));
    };
  }
  // Native ui/surface_opacity.rs gives the console and the mini-map
  // independent background alpha, even when the map window has focus.
  const surfaces = $("prefsIsland").closest("[data-settings]");
  const consoleOpacity = localOption(
    surfaces,
    "prefsConsoleOpacity",
    "Nearby chat lines",
    [0, 100, 1, "%"],
    75,
    "The nearby chat lines shown over the world above the chat bar.",
  );
  const miniOpacity = localOption(
    surfaces,
    "prefsMinimapOpacity",
    "Mini-map background",
    [0, 100, 1, "%"],
    66,
    "Behind the map tiles. The tiles themselves stay solid.",
  );
  $("prefsIsland")
    .closest(".prefRow")
    .after(consoleOpacity.closest(".prefRow"), miniOpacity.closest(".prefRow"));
  const resetPositions = $("prefsLayoutReset").closest(".prefRow");
  const snapWindows = localOption(
    resetPositions.closest("[data-settings]"),
    "prefsSnapWindows",
    "Snap windows",
    null,
    true,
    "Hold Alt while moving a window to snap it to another window, a bar or a screen edge. Attached windows move together. Hold Alt to detach a window or disable snapping while resizing.",
  );
  resetPositions.before(snapWindows.closest(".prefRow"));
  const syncCrosshair = crosshairPreferences();
  const syncPointer = cypherPointerPreferences(localOption);
  if (CSS.supports("selector(::-webkit-scrollbar)"))
    $("prefsScroll").add(new Option("Extra wide", "extra"));

  // Keep this browser's existing override (including Sit). With no override
  // Ground reads the connected profile at the time of the click.
  const groundDouble = $("prefsGroundDoubleClick");
  if (groundDouble) {
    groundDouble.prepend(new Option("Use viewer setting", "host", true, true));
    groundDouble.value = "host";
    groundDouble.onchange = () => renderNative();
  }
  // ui/options/pages/build.rs::editing. The browser owns draft transforms.
  // Register these with the local settings before joining the hosted ruler.
  const buildRuler = node("div", "");
  const rotationStep = localOption(
    buildRuler,
    "prefsBuildRotationStep",
    "Angle (degrees)",
    { type: "number", min: 0.01, max: 359.99, step: 0.01 },
    1,
    "Rotation step for Snap to angle on this device.",
  );
  const decimalPrecision = localOption(
    buildRuler,
    "prefsBuildDecimalPrecision",
    "Decimal precision",
    [0, 7, 1],
    5,
    "Decimals shown for position, size and rotation in the Object tab on this device.",
  );
  $("prefBody").append(buildRuler);
  let buildSettings;
  window.cypherBuildSetting = (key) => buildSettings?.[key];
  function syncBuildSettings() {
    if (!rotationStep.validity.valid)
      rotationStep.value = String(
        buildSettings?.rotation_step ?? rotationStep.defaultValue,
      );
    const rotation_step = rotationStep.valueAsNumber;
    const decimal_precision = decimalPrecision.valueAsNumber;
    rotationStep.value = String(rotation_step);
    if (
      rotation_step === buildSettings?.rotation_step &&
      decimal_precision === buildSettings?.decimal_precision
    )
      return;
    buildSettings = { rotation_step, decimal_precision };
    document.dispatchEvent(new Event("cypher-build-settings"));
  }
  rotationStep.onkeydown = (e) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      rotationStep.value = String(buildSettings.rotation_step);
      rotationStep.select();
    } else if (e.key === "Enter") {
      e.preventDefault();
      rotationStep.blur();
    }
  };
  const controls = [
    ...prefs.querySelectorAll(
      ".prefRow :is(input[id],select[id]),.prefKeyPair button",
    ),
  ].filter((el) => el.id !== "prefsPreset" && el.id !== "nativeProfile");
  // The Inventory floater owns its profile-local settings. Don't duplicate
  // these in cypher-preferences-v1 or apply one avatar's view to another.
  const inventoryControls = controls.filter((el) => el.dataset.inventory);
  for (const el of inventoryControls) existing.add(el.id);
  const defaults = new Map();
  const read = (el) => (el.type === "checkbox" ? el.checked : el.value);
  function set(el, value) {
    if (el.type === "checkbox") {
      if (typeof value === "boolean") el.checked = value;
    } else if (typeof value === "string") {
      if (
        el.matches("select") &&
        !Array.from(el.options).some((o) => o.value === value)
      )
        return;
      if (
        el.dataset.action &&
        (el.disabled || !validKey(el.dataset.action, value))
      )
        return;
      el.value = value;
    }
  }
  for (const el of controls) {
    const def =
      el.type === "checkbox"
        ? el.defaultChecked
        : el.matches("select")
          ? (el.dataset.default ?? el.options[0].value)
          : (el.dataset.default ?? el.defaultValue);
    defaults.set(
      el,
      el.id === "motion"
        ? matchMedia("(prefers-reduced-motion: reduce)").matches
        : def,
    );
    if (!existing.has(el.id)) set(el, values[el.id]);
  }
  syncBuildSettings();
  const distance = $("prefsCameraDistance");
  if ($("renderMode").value === "preview") {
    defaults.set(distance, "16");
    if (values[distance.id] === undefined) distance.value = "16";
  }
  updateBindings();
  const fonts = {
    default: "",
    system: "system-ui, sans-serif",
    arial: "Arial, sans-serif",
    verdana: "Verdana, sans-serif",
  };
  const clock = $("worldClock");
  clock.setAttribute("role", "button");
  clock.tabIndex = 0;
  clock.onclick = () => {
    const zone = $("prefsZone");
    zone.value = zone.value === "local" ? "slt" : "local";
    zone.dispatchEvent(new Event("change", { bubbles: true }));
  };
  clock.onkeydown = (e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      clock.click();
    }
  };
  let formatKey = "",
    clockTimer;
  function updateClock() {
    const local = $("prefsZone").value === "local";
    const hours = $("prefsHours").value;
    const seconds = $("prefsSeconds").checked;
    const key = [local, hours, seconds].join("/");
    if (key === formatKey) return;
    formatKey = key;
    const formatter = new Intl.DateTimeFormat(undefined, {
      timeZone: local ? undefined : "America/Los_Angeles",
      hour: "numeric",
      minute: "2-digit",
      second: seconds ? "2-digit" : undefined,
      hour12: hours === "auto" ? undefined : hours === "12",
    });
    window.cypherClock = (date = new Date()) =>
      formatter.format(date) + (local ? "" : " SLT");
    clock.title = local
      ? "Local time · Switch to SLT"
      : "Second Life Time · Switch to local time";
    clock.textContent = window.cypherClock();
    clearInterval(clockTimer);
    if (seconds)
      clockTimer = setInterval(() => {
        if (!document.hidden && clock.clientWidth)
          clock.textContent = window.cypherClock();
      }, 1000);
  }
  // Native Appearance keeps text and highlights readable at 4.5:1 and
  // controls at 3:1. Work on the interface palette, never the world canvas.
  const customColors = [
    "prefsAccent",
    "prefsSurface",
    "prefsText",
    "prefsHighlight",
  ];
  const channels = (hex) =>
    hex.match(/[\da-f]{2}/gi).map((c) => parseInt(c, 16));
  const color = (rgb) =>
    "#" + rgb.map((c) => Math.round(c).toString(16).padStart(2, "0")).join("");
  function luminance(hex) {
    const linear = channels(hex).map((n) =>
      n <= 10 ? n / 3294.6 : ((n / 255 + 0.055) / 1.055) ** 2.4,
    );
    return linear[0] * 0.2126 + linear[1] * 0.7152 + linear[2] * 0.0722;
  }
  function mix(a, b, t) {
    const end = channels(b);
    return color(channels(a).map((n, i) => n * (1 - t) + end[i] * t));
  }
  function legible(hex, surface, target = 4.5) {
    const bg = luminance(surface) + 0.05;
    const against = bg > 0.229 ? "#000000" : "#ffffff";
    const ratio = luminance(hex) + 0.05;
    if (Math.max(bg / ratio, ratio / bg) >= target) return hex;
    let lo = 0,
      hi = 1;
    for (let step = 0; step < 9; step++) {
      const v = luminance(mix(hex, against, (lo + hi) / 2)) + 0.05;
      if (Math.max(v / bg, bg / v) < target) lo = (lo + hi) / 2;
      else hi = (lo + hi) / 2;
    }
    return mix(hex, against, hi);
  }
  function palette(contrast, prop) {
    const [action, surface, text, highlight] = customColors.map(
      (id) => $(id).value,
    );
    const fg = legible(text, surface);
    const accent = legible(action, surface, 3);
    const green = legible(highlight, surface);
    const tinted =
      surface !== $("prefsSurface").defaultValue ||
      text !== $("prefsText").defaultValue;
    const base = {
      panel: surface,
      text: fg,
      accent,
      green,
      ink: legible("#08140d", accent),
      raised: tinted ? mix(surface, fg, 0.14) : "#30423a",
      field: tinted ? mix(surface, "#000000", 0.31) : "#111a14",
      bar: tinted ? mix(surface, "#000000", 0.21) : "#161f19",
      edge: tinted ? mix(surface, fg, 0.34) : "#3c5348",
      soft: tinted ? legible(mix(fg, surface, 0.27), surface) : "#a2b9ab",
      muted: tinted ? mix(fg, surface, 0.43) : "#657e8b",
      bad: legible("#f87171", surface),
      success: accent,
    };
    const vision = $("prefsVision").value;
    const strength = $("prefsVisionStrength").valueAsNumber / 100;
    $("prefsVisionStrength").disabled = vision === "off";
    // UI status pairings follow the semantic changes in colorblind.rs.
    if (vision === "protan" || vision === "deutan")
      base.success = mix(base.success, legible("#0072b2", surface), strength);
    if (vision === "tritan")
      base.green = mix(green, legible("#56b4e9", surface), strength);
    if (vision === "mono")
      for (const [key, c] of Object.entries(base)) {
        const channel = Math.min(
          255,
          Math.max(0, (1.055 * luminance(c) ** (1 / 2.4) - 0.055) * 255),
        );
        const mono =
          key === "success"
            ? "#cfcfcf"
            : key === "bad"
              ? "#939393"
              : color([channel, channel, channel]);
        base[key] = mix(c, mono, strength);
      }
    for (const [key, value] of Object.entries(base))
      prop(key, contrast && key !== "success" ? "" : value);
    documentRoot.classList.toggle("colorVision", vision !== "off");
    for (const id of customColors) $(id).disabled = contrast;
    $("prefColorsAdjusted").textContent = contrast
      ? "High contrast is using its own colors."
      : fg !== text || accent !== action || highlight !== green
        ? "Some colors were adjusted to keep text and controls readable."
        : "";
  }
  $("prefsResetColors").onclick = () => {
    dismissUndo();
    apply(customColors.map((id) => [$(id), $(id).defaultValue]));
  };

  // Match world/anti_spam.rs for the two resident queues delivered by the
  // browser. The worker owns chat history. Counters and blocks are local
  // to this tab and worker instance, never saved with the preferences.
  const entries = new Map();
  const resetButton = $("prefsSpamReset");
  let limits,
    socialSettings,
    nextNotice = 0,
    sweepAfter = 0;
  const resetBlocks = () => {
    entries.clear();
    nextNotice = sweepAfter = 0;
    resetButton.disabled = true;
    $("prefsSpamBlocks").replaceChildren();
  };
  resetButton.onclick = resetBlocks;
  function block(key, entry) {
    entry.blocked = true;
    const row = document.createElement("div"),
      name = document.createElement("span"),
      category = document.createElement("small"),
      button = document.createElement("button");
    name.textContent = entry.name;
    name.dir = "auto";
    category.textContent = limits.global
      ? "All categories"
      : entry.queue === "im"
        ? "Instant messages"
        : "Nearby chat";
    name.append(category);
    button.type = "button";
    button.textContent = "Unblock";
    button.onclick = () => {
      entries.delete(key);
      resetButton.disabled = !entries.size;
      row.remove();
    };
    row.append(name, button);
    $("prefsSpamBlocks").append(row);
    // One notice per burst. The session list still names every sender.
    const now = performance.now();
    if (now >= nextNotice) {
      nextNotice = now + Math.max(10, limits.period * 2) * 1000;
      notice(
        "Anti-spam blocked messages. Manage session blocks in Preferences › Protections.",
      );
    }
    return false;
  }
  function allow(queue, id, name, text, time) {
    if (!limits?.enabled || !id || !/[1-9a-f]/i.test(id)) return true;
    const source = id.toLowerCase();
    if (limits.global) queue = "im";
    // Native newline floods block the IM queue, which nearby checks too.
    if (entries.get("im/" + source)?.blocked) return false;
    const flood =
      text.split("\n", limits.newlines + 2).length > limits.newlines + 1;
    if (flood) queue = "im";
    const key = queue + "/" + source;
    let entry = entries.get(key);
    if (entry?.blocked) return false;
    const now = Date.now() / 1000;
    const stamp = time > 0 && time <= now ? time : now;
    if (!entry) {
      // Bound storage. Retain blocks and evict only expired counters.
      if (entries.size >= 8192) {
        if (now < sweepAfter) return false;
        sweepAfter = now + limits.period;
        for (const [k, e] of entries) {
          if (!e.blocked && now - e.started > limits.period) entries.delete(k);
        }
        if (entries.size >= 8192) return false;
      }
      entry = { name: name || source, queue, count: 0, started: stamp };
      entries.set(key, entry);
      resetButton.disabled = false;
    }
    if (stamp - entry.started > limits.period) {
      entry.started = stamp;
      entry.count = 0;
    }
    return (!flood && ++entry.count <= limits.amount) || block(key, entry);
  }
  window.cypherChatGuard = { allow, reset: resetBlocks };
  function applySocialSettings() {
    const next = {
      enabled: $("prefsAntiSpam").checked,
      global: $("prefsSpamGlobal").checked,
      amount: Number($("prefsSpamAmount").value),
      period: Number($("prefsSpamPeriod").value),
      newlines: Number($("prefsSpamNewlines").value),
    };
    if (JSON.stringify(limits) !== JSON.stringify(next)) {
      limits = next;
      resetBlocks();
    }
    for (const id of ["Global", "Amount", "Period", "Newlines"])
      $("prefsSpam" + id).disabled = !next.enabled;
    // Each name control can fall back to a device setting for older workers.
    if (!$("prefsUsernames").dataset.native)
      $("prefsUsernames").disabled = !$("prefsDisplayNames").checked;
    if (!$("prefsLegacyNames").dataset.native)
      $("prefsLegacyNames").disabled =
        !$("prefsDisplayNames").checked || !$("prefsUsernames").checked;
    const choices = [
      "DisplayNames",
      "Usernames",
      "LegacyNames",
      "TrimResident",
      "ShowYou",
      "ChatLatest",
      "UnreadTitle",
    ]
      .map((id) => $("prefs" + id).checked)
      .join();
    if (choices !== socialSettings) {
      socialSettings = choices;
      document.dispatchEvent(new Event("cypher-social-settings"));
    }
  }
  const barScale = $("prefsBars");
  const barPercent = prefs.querySelector(".barPercent");
  function commitBarScale() {
    if (!Number.isFinite(barPercent.valueAsNumber)) {
      barPercent.value = barScale.value;
      return;
    }
    barScale.value = barPercent.value;
    barPercent.value = barScale.value;
    barScale.dispatchEvent(new Event("change", { bubbles: true }));
  }
  barPercent.onchange = commitBarScale;
  barPercent.onkeydown = (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      commitBarScale();
      barPercent.select();
    }
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      barPercent.value = barScale.value;
      barScale.focus();
    }
  };
  function applyAppearance() {
    applySocialSettings();
    syncCommandFields();
    updateClock();
    documentRoot.classList.toggle(
      "compactCamera",
      $("prefsCompactCamera").checked,
    );
    documentRoot.classList.toggle("compactMove", $("prefsCompactMove").checked);
    const contrast = $("prefsContrast").checked;
    const opaque = $("prefsOpaque").checked || contrast;
    const prop = (key, value) =>
      documentRoot.style.setProperty("--" + key, value);
    const fraction = (id) => $(id).valueAsNumber / 100;
    prop("floater-opacity", opaque ? 1 : 0.97 * fraction("prefsActive"));
    prop(
      "floater-opacity-inactive",
      opaque ? 1 : 0.9 * fraction("prefsInactive"),
    );
    prop("island-opacity", opaque ? 1 : 0.95 * fraction("prefsIsland"));
    prop("console-opacity", opaque ? 1 : fraction("prefsConsoleOpacity"));
    prop("minimap-opacity", opaque ? 1 : fraction("prefsMinimapOpacity"));
    prop(
      "conversations-opacity",
      opaque ? 1 : 0.97 * fraction("prefsConversations"),
    );
    prop("menus-opacity", opaque ? 1 : 0.92 * fraction("prefsMenus"));
    prop(
      "pie-opacity",
      opaque
        ? 1
        : $("prefsPieOverride").checked
          ? fraction("prefsPie")
          : "var(--menus-opacity)",
    );
    documentRoot.classList.toggle(
      "activeChatOpacity",
      $("prefsConversationsActive").checked,
    );
    prop("floater-blur", opaque ? "0px" : "14px");
    prop("floater-scale", fraction("prefsScale"));
    prop("bar-scale", fraction("prefsBars"));
    if (document.activeElement !== barPercent)
      barPercent.value = barScale.value;
    documentRoot.classList.toggle(
      "fitPlaceBar",
      !$("prefsPlaceStretch").checked,
    );
    prop("prefs-chat-size", $("prefsChatSize").value + "px");
    palette(contrast, prop);
    document.body.style.fontFamily = fonts[$("prefsFont").value];
    documentRoot.classList.toggle("highContrast", contrast);
    syncPointer();
    documentRoot.classList.toggle(
      "extraWideScroll",
      $("prefsScroll").value === "extra",
    );
    documentRoot.classList.toggle(
      "wideScroll",
      $("prefsScroll").value === "auto",
    );
    documentRoot.classList.toggle(
      "brightScroll",
      $("prefsScrollContrast").checked,
    );
    for (const id of [
      "prefsActive",
      "prefsInactive",
      "prefsIsland",
      "prefsConsoleOpacity",
      "prefsMinimapOpacity",
      "prefsConversations",
      "prefsConversationsActive",
      "prefsMenus",
      "prefsPieOverride",
    ])
      $(id).disabled = opaque;
    $("prefsAccent").disabled = contrast;
    $("prefsPie").disabled = opaque || !$("prefsPieOverride").checked;
    $("prefsZoomSpeed").disabled = $("prefsWheelOff").checked;
    $("prefsChatArrows").disabled = !$("keys").checked;
    syncCrosshair();
    for (const output of prefs.querySelectorAll("output[data-unit]")) {
      output.textContent = $(output.htmlFor[0]).value + output.dataset.unit;
    }
  }
  applyAppearance();

  // Keep host fields in the tab and group order of ui/options/pages/graphics.rs.
  // Only keys returned by this viewer instance get enabled or sent back. Values
  // never share the browser preference store, except for explicitly saved presets.
  const levelNames = ["Potato", "Low", "Medium", "High", "Deluxe (RT)"];
  const reflectionLevels = [
    "Off",
    "Low (¼)",
    "Medium (½)",
    "High (¾)",
    "Ultra (full)",
  ];
  const nativeLayout = [
    [
      "Quality",
      "Distance and detail",
      [
        [
          "pbr_enabled",
          "PBR rendering",
          "Use material maps on objects and terrain. Turning this off keeps base color and transparency.",
        ],
        [
          "draw_distance",
          "Draw distance",
          "Objects beyond this distance are not drawn.",
          [32, 1024, 1, " m"],
        ],
        [
          "draw_distance_stepping",
          "Progressive draw distance",
          "After login or a region change, load the nearest objects first.",
        ],
        [
          "lod_factor",
          "Level of detail (LOD)",
          "Detail of Second Life objects and meshes.",
          [0.5, 4, 0.125],
        ],
        [
          "smooth_lod",
          "Smooth detail changes",
          "Blend detail levels when an object changes distance.",
        ],
        [
          "object_fade",
          "Fade objects in and out",
          "Soften the transition when objects cross your draw distance.",
        ],
        [
          "tree_lod_factor",
          "Trees",
          "Detail of Linden trees at a distance. Zero hides trees and grass.",
          [0, 1, 0.125],
        ],
        [
          "max_particles",
          "Particles",
          "Zero disables particles.",
          [0, 8192, 256],
        ],
        [
          "attached_particles",
          "Particles from worn objects",
          "Draw particles from the objects avatars wear.",
        ],
        [
          "occlusion_culling",
          "Occlusion",
          "Skip objects hidden behind walls, floors and other objects.",
        ],
      ],
    ],
    [
      "Quality",
      "Textures",
      [
        [
          "texture_budget_auto",
          "Auto texture memory",
          "Based on detected video memory.",
        ],
        [
          "texture_budget_mb",
          "Texture memory",
          "Video memory the textures may use on the host.",
          [256, 32768, 1, " MB"],
        ],
        [
          "anisotropy",
          "Anisotropic filtering",
          "Sharpen textures viewed at an angle.",
          { 1: "Disabled", 2: "2×", 4: "4×", 8: "8×", 16: "16×" },
        ],
        [
          "max_texture_resolution",
          "Maximum texture resolution",
          "Limit the size of world textures to save video memory.",
          { 512: "512 px", 1024: "1024 px", 2048: "2048 px" },
        ],
        [
          "adaptive_texture_loading",
          "Adaptive texture loading",
          "Start with smaller textures while moving or entering a busy scene.",
          { 0: "Automatic", 1: "Always", 2: "Disabled" },
        ],
        [
          "prioritize_world_textures",
          "Scenery textures first",
          "Load scenery before similarly sized textures on other avatars and their outfits.",
        ],
      ],
    ],
    [
      "Quality",
      "Mesh optimizations",
      [
        [
          "lod_repair",
          "Repair poor levels of detail",
          "Replace missing or badly simplified levels of detail on the host.",
        ],
        [
          "lod_lighten",
          "Lighten dense meshes seen from a distance",
          "Simplify dense objects as they get farther away.",
        ],
        [
          "lod_worn_original",
          "Keep what avatars wear as uploaded up close",
          "Use the original detail for nearby outfits.",
        ],
        [
          "lod_worn_distance",
          "Close-up distance for avatars",
          "",
          [0.5, 20, 0.1, " m"],
        ],
      ],
    ],
    [
      "Quality",
      "Avatars",
      [
        [
          "max_avatars",
          "Fully rendered avatars",
          "Show the nearest avatars in full detail and use periodically refreshed images for others.",
          [1, 100, 1],
        ],
        [
          "max_complexity",
          "Maximum avatar complexity",
          "Avatars above this limit appear as gray silhouettes. Move all the way right for unlimited.",
          [1, 101, 1],
        ],
        [
          "max_attachment_area",
          "Maximum worn surface area",
          "Above this limit avatars also become silhouettes. Zero means unlimited.",
          [0, 10000, 10, " m²"],
        ],
        [
          "avatar_loading_mode",
          "Other avatars while loading",
          "",
          { 0: "Progressive display", 1: "Cypher logo", 2: "Hide until ready" },
        ],
        [
          "loading_avatars",
          "Loading avatars",
          "Display while the avatar and its attachments load.",
          { 0: "Cloud + bar", 1: "Bar only", 2: "Nothing" },
        ],
        [
          "avatar_cache",
          "Avatars from the cache",
          "Show the last known outfit until the region sends an update.",
        ],
        [
          "complexity_mode",
          "Limit applied",
          "Choose whether friends always render in full detail.",
          { 0: "To everyone", 1: "Except friends", 2: "Friends only" },
        ],
        [
          "avatar_physics",
          "Avatar physics",
          "Animate avatars wearing a physics layer.",
        ],
        [
          "avatar_physics_detail",
          "Avatar physics level of detail",
          "Higher values simulate motion for more avatars.",
          [0, 1, 0.05],
        ],
      ],
    ],
    [
      "Light",
      "Local lights",
      [
        [
          "local_light_count",
          "Maximum nearby lights",
          "Draw the nearest lights first. Zero disables local lights.",
          [0, 64, 1],
        ],
        [
          "others_attached_lights",
          "Lights worn by other avatars (face lights)",
          "Your own attached lights remain visible.",
        ],
      ],
    ],
    [
      "Light",
      "Shadows",
      [
        [
          "shadow_quality",
          "Shadow quality",
          "Cascaded shadow resolution and distance.",
          { 0: "Off", 1: "Low", 2: "Medium", 3: "High", 4: "Ultra" },
        ],
        [
          "projector_shadows",
          "Projector shadows",
          "Enable shadows from projector lights.",
        ],
        [
          "projector_shadow_limit",
          "Projectors with shadows",
          "Maximum number of projector lights casting shadows.",
          [1, 16, 1],
        ],
        [
          "contact_shadows",
          "Contact shadows",
          "Sharpen sun shadows where objects touch.",
        ],
        [
          "soft_shadows",
          "Soft shadows",
          "Soften sun shadows farther away from the objects that cast them.",
        ],
        [
          "shadow_softness",
          "Shadow softness",
          "Larger light sources cast softer shadows.",
          [0, 2, 0.05],
        ],
        [
          "shadow_intensity",
          "Shadow intensity",
          "Reduce to lighten the sun’s shadows.",
          [0, 1, 0.05],
        ],
      ],
    ],
    [
      "Light",
      "Ambient occlusion",
      [
        [
          "ssao",
          "Ambient occlusion",
          "Darken corners and contact areas.",
          { 0: "Disabled", 1: "Low", 2: "High" },
        ],
        ["ao_method", "Occlusion method", "", { 0: "Legacy", 1: "GTAO" }],
        [
          "gtao_quality",
          "GTAO quality",
          "",
          { 0: "Low", 1: "Medium", 2: "High", 3: "Ultra" },
        ],
        [
          "screen_indirect_light",
          "Indirect light (GTAO)",
          "Bounce light from neighboring surfaces visible on screen.",
        ],
        [
          "screen_indirect_intensity",
          "Indirect light intensity",
          "",
          [0, 4, 0.1],
        ],
      ],
    ],
    [
      "Light",
      "Exposure and glow",
      [
        ["exposure", "Exposure", "Requires HDR and Emissive.", [0.25, 4, 0.01]],
        ["glow", "Glow", "Glow around glowing faces."],
        [
          "bloom",
          "Bloom",
          "Add a soft halo around the brightest parts of the scene.",
        ],
        [
          "bloom_strength",
          "Bloom strength",
          "How much light spreads into the halo.",
          [0.05, 1, 0.05],
        ],
      ],
    ],
    [
      "Sky and environment",
      "Environment",
      [
        [
          "env_persist",
          "Keep environment",
          "Restore the selected sky, water and day cycle at the next login.",
        ],
        [
          "env_manual_transition",
          "Environment fade",
          "Duration when you switch environments manually.",
          [0, 60, 0.5, " s"],
        ],
        [
          "night_sky",
          "Night sky",
          "Draw the real stars and Milky Way or the legacy random star field.",
          { Real: "Real sky", Legacy: "Legacy" },
        ],
        [
          "night_sky_hour",
          "Star hour",
          "Choose what sets the position of the stars.",
          { RegionSun: "Region’s sun", RealTime: "Real time" },
        ],
        ["night_sky_gain", "Star brightness", "", [0.5, 4, 0.05, "×"]],
        ["night_sky_milky_way", "Milky Way brightness", "", [0, 2, 0.05, "×"]],
        [
          "colored_sky_ambient",
          "Colored sky ambient",
          "Tint interiors with the sky’s ambient color at full strength.",
        ],
        [
          "sun_rays",
          "Sun and moon rays",
          "Show light streaks through trees, buildings and clouds.",
        ],
        [
          "sun_rays_strength",
          "Strength",
          "Adjust how bright the rays are.",
          [0.05, 1, 0.01],
        ],
      ],
    ],
    [
      "Sky and environment",
      "Terrain",
      [
        [
          "planet_curvature",
          "Planet curvature",
          "Curve the horizon as viewed from high above the land.",
        ],
        [
          "planet_radius_km",
          "Planet radius",
          "Smaller values make the curve more noticeable.",
          [1000, 100000, 1, " km"],
        ],
        [
          "far_terrain",
          "Far terrain",
          "Draw terrain from visited regions beyond your draw distance.",
        ],
        ["far_terrain_km", "Far terrain distance", "", [0.25, 16, 0.25, " km"]],
        [
          "far_objects",
          "Objects on the far terrain",
          "Draw saved large objects from visited regions. They may be out of date and cannot be clicked.",
        ],
      ],
    ],
    [
      "Reflections and water",
      "Reflections",
      [
        [
          "water_reflections",
          "Water reflections",
          "Planar scene reflection. High and Ultra are costly.",
          { ...reflectionLevels },
        ],
        [
          "mirrors",
          "Mirrors",
          "Resolution for Second Life mirror probes.",
          { ...reflectionLevels },
        ],
        [
          "ssr",
          "Screen-space reflections (SSR)",
          "Reflect visible objects on shiny surfaces.",
        ],
        [
          "normal_precision",
          "Reflection precision",
          "",
          { 0: "Automatic", 1: "Standard", 2: "High" },
        ],
        [
          "reflection_probes",
          "Reflection probes",
          "What shiny surfaces reflect.",
          {
            0: "Sky only",
            1: "Manual",
            2: "Manual + terrain",
            3: "Entire scene",
          },
        ],
        [
          "probe_count",
          "Probe count",
          "Maximum active probes. More probes use more video memory.",
          [8, 256, 8],
        ],
        [
          "probe_range",
          "Probe range",
          "Distance from your camera.",
          [32, 1024, 16, " m"],
        ],
        ["probe_refresh", "Probe refresh rate", "", [5, 60, 1, " /s"]],
      ],
    ],
    [
      "Reflections and water",
      "Water",
      [
        [
          "water_enabled",
          "Enhanced water effects",
          "Enable wave motion, foam and underwater effects.",
        ],
        [
          "water_quality",
          "Effects quality",
          "Adjust simulation detail, interaction distance and droplet count.",
          { 0: "Low", 1: "Medium", 2: "High", 3: "Ultra" },
        ],
        ["water_waves", "Geometric waves"],
        ["water_absorption", "Depth color and underwater haze"],
        ["water_fresnel", "Reflections with viewing angle"],
        ["water_shore_foam", "Shoreline foam"],
        ["water_wet_ground", "Wet ground along the shore"],
        ["water_contact_foam", "Foam around objects"],
        ["water_crest_foam", "Foam on wave crests"],
        ["water_interactions", "Object and avatar ripples / wakes"],
        ["water_caustics", "Underwater caustics"],
        ["water_splashes", "Splashes and spray"],
        ["water_bubbles", "Underwater bubbles"],
        [
          "water_wet_avatars",
          "Wet avatars",
          "Avatars stay darker and shinier after leaving the water, then dry.",
        ],
      ],
    ],
    [
      "Image",
      "Anti-aliasing",
      [
        [
          "antialiasing",
          "Anti-aliasing",
          "Soften jagged edges. MSAA uses more GPU time.",
          {
            0: "None",
            1: "FXAA",
            2: "MSAA 2×",
            3: "MSAA 4×",
            4: "MSAA 8×",
            5: "TAA",
            6: "SMAA",
            7: "FSR 3.1",
          },
        ],
        [
          "specular_aa",
          "Specular anti-aliasing",
          "Reduce shimmer on fine highlights as the camera moves.",
        ],
      ],
    ],
    [
      "Image",
      "FSR 3.1",
      [
        [
          "fsr_quality",
          "FSR mode",
          "Use FSR anti-aliasing above to set the resolution used to draw the world.",
          {
            0: "Native AA (100%)",
            1: "Quality (67%)",
            2: "Balanced (59%)",
            3: "Performance (50%)",
            4: "Ultra performance (33%)",
          },
        ],
        [
          "fsr_sharpness",
          "FSR sharpening",
          "Zero disables sharpening.",
          [0, 100, 1, "%"],
        ],
      ],
    ],
    [
      "Image",
      "Color and sharpness",
      [
        [
          "blend_order",
          "Order of transparent surfaces",
          "Improve overlapping transparent hair, clothing and glass.",
          {
            0: "Standard",
            1: "Exact · Fast",
            2: "Exact · Balanced",
            3: "Exact · High",
            4: "Exact · Full",
            5: "Stochastic",
          },
        ],
        [
          "hdr_emissive",
          "HDR and Emissive",
          "Use HDR lighting, exposure, tone mapping and emissive PBR materials.",
        ],
        [
          "tonemapper",
          "Tone mapping",
          "Requires a tone-mapped sky and HDR lighting.",
          { 0: "Khronos PBR Neutral", 1: "ACES" },
        ],
        [
          "tonemap_mix",
          "Tone mapping mix",
          "Blend linear and tone-mapped colors.",
          [0, 1, 0.1],
        ],
        [
          "sharpen",
          "Sharpness",
          "Enhance fine details with AMD CAS. Zero disables sharpening.",
          [0, 1, 0.05],
        ],
      ],
    ],
    [
      "Image",
      "World filters",
      [
        [
          "world_look_on",
          "Filters on the world",
          "Apply the selected filters and LUTs to the 3D view.",
        ],
      ],
    ],
    [
      "Image",
      "Depth of field",
      [
        [
          "dof_enabled",
          "Depth of field",
          "Blur objects nearer or farther than the focus distance.",
        ],
        ["dof_in_edit", "Also while editing"],
        [
          "dof_focus",
          "Focus",
          "Where the lens focuses.",
          {
            Camera: "Camera",
            Pointer: "Cursor",
            Click: "Click",
            Locked: "Locked",
          },
        ],
        [
          "dof_show_focus_point",
          "Show focus point",
          "A small crosshair on the point the lens focuses on. Yellow when free, red when locked.",
        ],
        [
          "dof_f_number",
          "Aperture",
          "Lower f-numbers give a shallower depth of field.",
          [1, 64, 0.1],
        ],
        ["dof_focal_length", "Focal length", "", [1, 1000, 1, " mm"]],
        ["dof_reference_fov", "Reference field of view", "", [10, 200, 1, "°"]],
        ["dof_max_coc", "Largest blur", "", [1, 64, 1, " px"]],
        [
          "dof_transition",
          "Focus transition",
          "Time to refocus.",
          [0.1, 10, 0.01, " s"],
        ],
        ["dof_quality", "Quality", "", [0.25, 1, 0.01]],
      ],
    ],
    [
      "Image",
      "Motion blur",
      [
        ["motion_blur_enabled", "Motion blur", "Blur movement between frames."],
        ["motion_blur_strength", "Strength", "", [0, 1, 0.01]],
      ],
    ],
    [
      "Smoothness",
      "Frames per second",
      [
        [
          "render_scale_auto",
          "Match the display",
          "Choose the 3D resolution from the host display scale.",
        ],
        [
          "render_scale_percent",
          "3D render scale",
          "Draw the world at a lower resolution and upscale it. The interface and HUDs stay sharp. FSR uses its own scale.",
          [50, 100, 1, "%"],
        ],
        [
          "fps_cap",
          "Limit frame rate",
          "Limit the viewer on the host. Set the stream rate in Rendering.",
        ],
        [
          "fps_limit",
          "Limit",
          "Maximum viewer frames per second.",
          [10, 360, 1, " FPS"],
        ],
      ],
    ],
  ];
  nativeLayout.push(
    [
      "Parcels",
      "Parcel filtering",
      [
        [
          "parcel_visibility_mode",
          "Hide content outside the current parcel",
          "Keep the terrain, your avatar and your HUDs. Listed modes use the viewer’s existing parcel list.",
          {
            Off: "Disabled",
            Always: "Everywhere",
            Listed: "Only on listed parcels",
            ExceptListed: "Everywhere except listed parcels",
          },
        ],
        [
          "parcel_visibility_same_owner",
          "Include neighboring parcels with the same owner",
        ],
        [
          "parcel_visibility_same_group",
          "Include neighboring parcels with the same group",
        ],
      ],
    ],
    [
      "Ray tracing",
      "Ray tracing",
      [
        [
          "rt_enabled",
          "Ray-traced sun shadows",
          "Use ray tracing in place of shadow maps.",
        ],
        [
          "rt_quality",
          "Ray tracing quality",
          "Sets sample quality and how many lights cast shadows.",
          { 0: "Low", 1: "Medium", 2: "High" },
        ],
        ["rt_sun_softness", "Sun shadow softness", "", [0, 4, 0.05, "×"]],
        ["rt_lights", "Local light shadows"],
        [
          "rt_lamp_softness",
          "Local light shadow softness",
          "",
          [0, 4, 0.05, "×"],
        ],
        ["rt_shadow_lamps", "Lights that cast shadows", "", [1, 64, 1]],
        [
          "rt_indirect",
          "Ray-traced indirect light",
          "Experimental. Trace light that bounces off surfaces.",
        ],
        [
          "rt_gi_probes",
          "Global illumination probes",
          "Experimental. Requires ray-traced indirect light.",
        ],
        [
          "rt_reflections",
          "Ray-traced reflections",
          "Experimental. Requires screen-space reflections.",
        ],
      ],
    ],
    [
      "World and interface",
      "In the world",
      [
        [
          "classic_name_tags",
          "Avatar name tags",
          "Plates show an image, status and badges. Classic name tags show text.",
          { false: "Plates", true: "Classic" },
        ],
        [
          "lookat_style",
          "Look-at targets",
          "Choose the marker used when Show look-at targets is on in Avatars.",
          { Aurora: "Halo", Legacy: "Crosshair (Legacy)" },
        ],
        [
          "beams_style",
          "Selection beams",
          "A glowing thread and name, or a stream of particles. Show or hide beams in Build › Editing.",
          { Aurora: "Thread", Legacy: "Particles (Legacy)" },
        ],
        [
          "classic_rez_effect",
          "Rez effect",
          "How objects and avatars appear while loading.",
          { false: "Effect", true: "Gray (Legacy)" },
        ],
        [
          "classic_hover_tips",
          "Hover tips",
          "Choose the Cypher form in Layout › Hover tips. Legacy shows plain text.",
          { false: "Cypher", true: "Text (Legacy)" },
        ],
        [
          "colored_sky_ambient",
          "Colored sky ambient",
          "Use the sky’s ambient color at full strength indoors. Experimental.",
          { true: "Cypher", false: "Classic" },
        ],
        [
          "volumetric_clouds",
          "Clouds",
          "Volumetric clouds are experimental and require a recent graphics card.",
          { true: "Volumetric", false: "Flat layer" },
        ],
      ],
      "aurora",
    ],
    [
      "Behavior",
      "Gaze",
      [
        [
          "lookat_aim",
          "Where your gaze goes",
          "Point under the cursor can reveal what you are looking at to others. See the target controls in Privacy.",
          { Point: "Point under the cursor", Direction: "Direction (Legacy)" },
        ],
      ],
      "aurora",
    ],
    [
      "Behavior",
      "Movement",
      [
        [
          "predict_own_motion",
          "Your avatar’s movement",
          "Instant is experimental. It predicts your motion before the server replies. Obstacles or lag may pull you back.",
          { true: "Instant", false: "Server (Legacy)" },
        ],
      ],
      "aurora",
    ],
    [
      "Behavior",
      "Animations",
      [
        [
          "synchronize_animations",
          "Animation timing",
          "Synchronized playback follows the clock from the first received signal, including after late loading or editing. Experimental.",
          { true: "Synchronized clock", false: "Legacy" },
        ],
      ],
      "aurora",
    ],
    [
      "Nearby chat",
      "Messages",
      [
        [
          "chat_mention_autocomplete",
          "Name completion",
          "Type @ to list residents in a conversation.",
        ],
        ["chat_beyond_range", "Brightness beyond chat range", "", [0, 1, 0.01]],
        [
          "compact_automated_chat",
          "Compact messages that do not come from a person",
        ],
      ],
      "chat",
    ],
    [
      "Nearby chat",
      "Bubbles",
      [
        [
          "chat_bubbles",
          "Chat in bubbles above avatars",
          "Show what residents say nearby above their heads, under their names, for 24 seconds.",
        ],
        [
          "chat_bubbles_hide_console",
          "Not above the chat bar",
          "Keep residents’ lines in Nearby chat and hide them above the chat bar while viewing the world. Object messages still appear.",
        ],
        [
          "typing_bubbles",
          "Typing in bubbles",
          "Show three dots while a resident types.",
        ],
        [
          "object_chat_bubbles",
          "Chat in bubbles above objects",
          "Show what objects say nearby above them for 24 seconds.",
        ],
      ],
      "chat",
    ],
    [
      "Skin",
      "Opacity",
      [
        [
          "chat_bubble_opacity",
          "Name tag and bubble opacity",
          "",
          [0, 1, 0.01],
        ],
      ],
      "appearance",
    ],
    [
      "Instant messages",
      "Conversations",
      [
        [
          "flash_unread_conversations",
          "Flash unread conversations",
          "Flash a conversation’s entry when a new message arrives while you read another conversation.",
        ],
        [
          "conversation_unread_mark",
          "Unread conversations in the list",
          "How to mark an unread conversation.",
          { Tick: "Tick", Pulse: "Pulse", Glow: "Glow" },
        ],
      ],
      "chat",
    ],
    [
      "Instant messages",
      "Notifications",
      [
        [
          "toast_im",
          "IMs",
          "Show a toast when a message arrives in a conversation that is not in sight.",
        ],
        [
          "toast_group_im",
          "Group chat messages",
          "Show a toast for an incoming group message when its conversation is not in sight.",
        ],
        ["im_toast_seconds", "Message toast duration", "", [3, 60, 1, " s"]],
      ],
      "chat",
    ],
    [
      "",
      "Network",
      [
        [
          "bandwidth_kbps",
          "Maximum bandwidth",
          "Limit traffic between the simulator and viewer. The viewport stream uses its own connection.",
          [50, 4000, 1, " kbps"],
        ],
        [
          "download_connections",
          "Download connections",
          "How many textures, meshes and other files to download at once. Automatic follows the connection. Limited helps if the network drops while a region loads.",
          {
            Automatic: "Automatic",
            Adaptive: "Follow the connection (fastest)",
            Limited: "Limited (24 at once)",
            Custom: "Custom",
          },
        ],
        [
          "downloads_at_once",
          "Downloads at once",
          "Lower this on a slow connection. Downloads already in progress finish first.",
          [2, 192, 1],
        ],
        [
          "no_neighbour_regions",
          "Only the region I am in",
          "Skip neighboring regions to reduce load. Region crossings may need a teleport. Takes full effect after the next teleport.",
        ],
      ],
      "network",
    ],
    [
      "",
      "Motion",
      [
        [
          "reduce_motion",
          "Reduce animations in the world",
          "Stop the bounce of hovered name plates and other viewer effects on the host.",
        ],
      ],
      "accessibility",
    ],
    [
      "",
      "Name plates",
      [
        [
          "plates_jiggle",
          "Jiggly name plates",
          "A name plate wobbles when the pointer moves over it and springs back as it grows.",
        ],
        [
          "plates_click_combo",
          "Click combo counter",
          "Five clicks on a plate in five seconds start a combo. Counts for each resident stay on the host. Your chosen plate click actions still apply.",
        ],
      ],
      "fun",
    ],
    [
      "Bars and windows",
      "Balance",
      [
        [
          "show_balance",
          "Show balance",
          "Show your L$ balance on the top bar.",
        ],
      ],
      "layout",
    ],
    [
      "Hover tips",
      "Hover tips",
      [
        [
          "hover_tips_enabled",
          "Show hover tips",
          "Show the name, owner and sale information of what is under the cursor after a short rest.",
        ],
        [
          "hover_tips_avatars",
          "On avatars even when off",
          "Show avatar tips while tips for objects and land are off.",
        ],
        [
          "hover_tips_form",
          "Form",
          "A bubble or detailed card appears by the pointer. The readout stays at bottom left. Right-click the subject for actions.",
          { Bubble: "Bubble", Card: "Card", Readout: "Readout" },
        ],
        [
          "hover_tips_all_objects",
          "On objects",
          "Interactive includes objects with touch, pay, buy, copy or media.",
          { false: "Interactive", true: "All" },
        ],
        [
          "hover_tips_land",
          "On land",
          "Show the parcel name, owner, restrictions and any sale price.",
        ],
        ["hover_tips_group_titles", "Group titles on avatars"],
        ["hover_tips_delay", "Delay before showing", "", [0, 6, 0.05, " s"]],
      ],
      "layout",
    ],
    [
      "Hover tips",
      "Floating text",
      [
        [
          "floating_text_fade_distance",
          "Fade distance",
          "Distance where floating text starts to fade.",
          [0, 64, 0.25, " m"],
        ],
        [
          "floating_text_fade_range",
          "Fade range",
          "Distance until the text disappears.",
          [0.25, 32, 0.25, " m"],
        ],
        [
          "floating_text_hover_highlight",
          "Highlight on hover",
          "Highlight the text of the object under the pointer.",
        ],
        [
          "floating_text_background",
          "Background",
          "Enable highlighting to show a background only on hover.",
          { Off: "Off", Hovered: "Hovered object", All: "All objects" },
        ],
        [
          "floating_text_background_opacity",
          "Background opacity",
          "",
          [0, 1, 0.01],
        ],
      ],
      "layout",
    ],
    [
      "",
      "Calls and messages",
      [
        [
          "friends_only",
          "Only friends and groups can call or IM me",
          "Other residents won’t receive a notice about this choice.",
        ],
        [
          "object_im_filter_on",
          "Block object messages from elsewhere",
          "Includes distant shops, rentals and group servers. Your own objects always get through.",
        ],
        [
          "object_im_filter_scope",
          "Accept objects in",
          "Choose how close an object must be for its messages to reach you.",
          { Region: "This region", Parcel: "This parcel" },
        ],
        [
          "object_im_filter_allow_friends",
          "Always accept my friends’ objects",
          "Allow messages from friends’ objects anywhere.",
        ],
      ],
      "privacy",
    ],
    [
      "",
      "My look-at target",
      [
        [
          "lookat_private",
          "Do not send my target to others",
          "Others see you looking straight ahead.",
        ],
        [
          "lookat_private_local",
          "Send no target at all, not even to me",
          "Your avatar looks straight ahead in your own view. Enable both options to send no look-at target.",
        ],
        [
          "lookat_private_point_at",
          "Do not send my selection target hints",
          "Keep your avatar’s editing arm lowered and hide the editing beam.",
        ],
        [
          "lookat_private_edit_beam",
          "Hide editing beam",
          "Hide your editing beam while editing or grabbing objects.",
        ],
        [
          "lookat_limit_distance",
          "Limit distance from head",
          "Limit how far away the target you share can be.",
        ],
        ["lookat_max_distance", "Distance", "", [1, 32, 1, " m"]],
      ],
      "privacy",
    ],
    [
      "",
      "Scripts and content",
      [
        [
          "language_is_public",
          "Language visible to scripts",
          "Let scripts see your language through llGetAgentLanguage.",
        ],
      ],
      "privacy",
    ],
    [
      "Viewpoint",
      "Viewpoint",
      [
        [
          "camera_preset",
          "Preset",
          "Use the host viewer’s saved view.",
          {
            Rear: "Rear view",
            Front: "Front view",
            Side: "Side view",
            Shoulder: "Shoulder view",
            Custom: "Custom",
          },
        ],
        [
          "camera_offset",
          "Camera position",
          "Meters from your avatar. X forward, Y left, Z up.",
          "xyz",
        ],
        [
          "camera_focus_offset",
          "Focus point",
          "Point to look at relative to your avatar.",
          "xyz",
        ],
        [
          "camera_fov",
          "Viewing angle",
          "Vertical field of view in degrees.",
          [10, 170, 1, "°"],
        ],
      ],
      "camera",
    ],
    [
      "Viewpoint",
      "Camera movement",
      [
        [
          "camera_offset_scale",
          "Distance",
          "Distance behind your avatar.",
          [0.5, 3, 0.05, "×"],
        ],
        [
          "camera_zoom_time",
          "Transition duration",
          "Time to move between camera views.",
          [0, 4, 0.1, " s"],
        ],
        [
          "camera_dynamic_strength",
          "Flying camera lag",
          "The airborne camera lags behind according to speed.",
          [0, 30, 0.1],
        ],
        [
          "camera_smoothing",
          "Smoothing",
          "Higher values make the camera follow your avatar more slowly. Zero disables smoothing.",
          [0, 300, 0.1],
        ],
      ],
      "camera",
    ],
  );
  // Same order and bounds as ui/options/pages/{camera,controls,avatars}. An
  // older viewer omits unsupported fields; hide only those rows on the web.
  const joints = { "": "Disabled" };
  for (const name of [
    "Head",
    "Neck",
    "Chest",
    "Torso",
    "Pelvis",
    "Collar",
    "Shoulder",
    "Elbow",
    "Wrist",
    "Hip",
    "Knee",
    "Ankle",
    "Foot",
    "Toe",
  ]) {
    if (["Head", "Neck", "Chest", "Torso", "Pelvis"].includes(name))
      joints[name] = name;
    else
      for (const side of ["Left", "Right"])
        joints[side + name] = side + " " + name.toLowerCase();
  }
  const plateActions = {
    Nothing: "Nothing",
    Profile: "View profile",
    InstantMessage: "Send IM",
    OfferTeleport: "Offer teleport",
    Menu: "Open the avatar menu",
  };
  nativeLayout.push(
    [
      "Behavior",
      "Behavior",
      [
        [
          "reset_on_movement",
          "Return when moving",
          "Moving after focusing on something returns the camera behind your avatar.",
        ],
        [
          "reset_on_teleport",
          "Return after a teleport in the region",
          "Return the camera behind your avatar after a local teleport.",
        ],
        [
          "reset_view_turns_avatar",
          "Esc turns avatar",
          "Keep the camera direction and turn your avatar to face it.",
        ],
        [
          "click_avatar_keeps_camera",
          "Click my avatar: keep camera",
          "Clicking your avatar leaves the camera where it is.",
        ],
        [
          "frame_while_posing",
          "Frame the avatar while posing",
          "Opening the poser frames your avatar. Selecting a joint brings it closer.",
        ],
        [
          "still_while_posing",
          "Keep the camera still while posing",
          "Pause camera follow and automatic resets while posing.",
        ],
        [
          "track_focus_object",
          "Follow the targeted object",
          "Follow the object under the camera’s focus as it moves.",
        ],
        [
          "hover_affects_camera",
          "Follow hover height",
          "Move the camera with your avatar’s hover height.",
        ],
        [
          "third_person_follow_joint",
          "Follow body part",
          "Move the camera and focus with an animated body part in third person.",
          joints,
        ],
        [
          "third_person_follow_intensity",
          "Follow intensity",
          "At 100% the camera follows the full movement.",
          [0, 500, 1, "%"],
        ],
      ],
      "camera",
    ],
    [
      "Behavior",
      "Limits",
      [
        [
          "camera_disable_constraints",
          "Unrestricted camera",
          "The camera can go below ground and closer to objects, and zoom out farther.",
        ],
        [
          "camera_ignore_sim_constraints",
          "Disable camera collisions",
          "Keep the camera from moving in front of walls and objects when the region reports a collision.",
        ],
      ],
      "camera",
    ],
    [
      "Mouselook",
      "Mouselook",
      [
        [
          "enable_mouselook",
          "Enable mouselook",
          "Allow first-person camera control.",
        ],
        [
          "show_avatar_in_mouselook",
          "Show my avatar in mouselook",
          "Show your body and attachments below the neck.",
        ],
        [
          "mouselook_follow_eyes",
          "Attach the camera between the eyes",
          "Follow the animated position between your avatar’s eyes.",
        ],
        [
          "mouselook_alt_right_menu",
          "Context menu with Alt + right click",
          "Use Alt and the right mouse button to open the menu in mouselook.",
        ],
        [
          "wheel_exits_mouselook",
          "Scroll toward yourself to leave mouselook",
          "Return to the third-person camera.",
        ],
        [
          "show_mouselook_instructions",
          "Show how to leave",
          "Show the key for returning to world view at the bottom of the screen.",
        ],
        [
          "show_interface_in_mouselook",
          "Show the interface in mouselook",
          "Keep the bars and open windows visible in mouselook. Otherwise the chat bar returns when you type.",
        ],
        [
          "mouselook_combat",
          "Combat aids",
          "Show the name and distance of the avatar under the crosshair.",
        ],
        [
          "mouselook_iff",
          "Target markers",
          "An arrow at the edge of the screen toward each avatar out of view.",
        ],
        ["mouselook_iff_range", "Marker range", "", [0, 500, 1, " m"]],
      ],
      "camera",
    ],
    [
      "",
      "Mouse",
      [
        [
          "world_mouse_walk",
          "Walk with both mouse buttons in the world",
          "Hold both buttons to walk forward.",
        ],
        [
          "mmo_mouse_buttons",
          "MMO-style mouse buttons",
          "Drag with the right button to steer. The left and right keys step sideways while steering.",
        ],
        [
          "double_click",
          "Double-click on the ground",
          "The viewer action for a double-click on land. Select a local action above to override it on this device.",
          {
            Nothing: "No action",
            Walk: "Walk there",
            Run: "Run there",
            Teleport: "Teleport there",
          },
        ],
        [
          "block_click_sit",
          "Block click-to-sit",
          "A left click no longer seats you. You can still use Sit Here in the right-click menu.",
        ],
      ],
      "controls",
    ],
    [
      "",
      "Left click on rigged objects",
      [
        [
          "rigged_click_animesh",
          "Animesh",
          "Act on Animesh with a touch script or click action. When off, clicks pass through to objects behind it.",
        ],
        [
          "rigged_click_own",
          "Rigged attachments you wear",
          "Act on a clickable mesh body, clothes or hair. When off, clicks reach the next clickable layer or steer your avatar.",
        ],
        [
          "rigged_click_others",
          "Rigged attachments of other avatars",
          "Act on clickable attachments. When off, clicks reach a clickable layer underneath or stop at the avatar. The right-click menu still works.",
        ],
      ],
      "controls",
    ],
    [
      "",
      "Keyboard",
      [
        [
          "arrows_strafe",
          "Arrows: strafe",
          "Left and right step sideways. Shift reverses this choice.",
        ],
        [
          "walk_backwards_without_turning",
          "Walk backward without turning around",
          "Avatars step backward on your screen. Animation overrides can still turn them.",
        ],
        [
          "automatic_fly",
          "Fly by holding Up",
          "Hold Jump / Up to take off. When off, ground jumps repeat while held.",
        ],
        [
          "automatic_land",
          "Land by holding Down",
          "Hold Crouch / Down to land on contact with the ground or a platform.",
        ],
        [
          "crouch_toggle",
          "Crouch as a toggle",
          "Press Down again, jump or fly to stop crouching. While flying, Down still descends.",
        ],
        [
          "quickjump",
          "Jump and land without the animation delay",
          "Skip the delay from the pre-jump and landing animations.",
        ],
        [
          "fly_after_teleport",
          "Fly after a teleport",
          "Start flying on arrival unless the region blocks flying.",
        ],
        [
          "show_back_slurl",
          "Say where a teleport came from",
          "After teleporting to another region, show the place you left in nearby chat.",
        ],
      ],
      "controls",
    ],
    [
      "Name tags",
      "Avatar name tags",
      [
        [
          "show_name_tags",
          "Show name tags",
          "Show avatar name tags in world view.",
        ],
        [
          "show_own_name_tag",
          "Show my name tag",
          "Hidden when both friends’ and other residents’ tags are off.",
        ],
        ["show_friend_name_tags", "Show friends’ name tags", ""],
        ["show_other_name_tags", "Show other residents’ name tags", ""],
        [
          "temporary_name_tags",
          "Show name tags briefly",
          "The timer restarts when an avatar returns to view.",
        ],
        [
          "name_tag_show_seconds",
          "Display duration",
          "Time before the tag fades.",
          [1, 60, 1, " s"],
        ],
        [
          "name_tag_distance",
          "Name distance",
          "Set to zero to hide avatar names.",
          [0, 128, 1, " m"],
        ],
        [
          "contact_markers",
          "Contact set markers",
          "Show markers for contact sets configured to use them.",
        ],
        [
          "contact_marker_anchor",
          "Marker position",
          "Nearby, markers join the name plate either way.",
          { AboveName: "Above the name plate", Body: "Chest" },
        ],
        [
          "tag_complexity",
          "Complexity in name tags",
          "Show complexity below the name, from green to red.",
        ],
        [
          "tag_complexity_too_complex_only",
          "… silhouettes only",
          "Show only for avatars above your complexity limit.",
        ],
        ["tag_complexity_own", "… mine too", "Show your own complexity."],
        [
          "tag_distance",
          "Distance in name tags",
          "Show how far away each avatar is.",
        ],
        [
          "tag_distance_colors",
          "Names colored by distance",
          "Color names by chat and shout range unless a relationship or contact set sets the color.",
        ],
        [
          "classic_name_tags",
          "Classic name tags",
          "Use lines of text on a flat background.",
        ],
      ],
      "avatars",
    ],
    [
      "Name tags",
      "Avatar plates",
      [
        [
          "plates_hover_expand",
          "Expand a plate on hover",
          "The plate under the mouse becomes full while the mouse is on it.",
        ],
        [
          "plates_friends_only_full",
          "Full plates for friends only",
          "Others stay compact. Your own plate stays full.",
        ],
        [
          "plates_friend_tint",
          "Color friends’ plate backgrounds",
          "Use a light shade of the friends’ color.",
        ],
        [
          "plate_click",
          "Click on a plate",
          "A left click on another resident’s plate. Nothing passes the click through to the world.",
          plateActions,
        ],
        [
          "plate_shift_click",
          "Shift+left click on a plate",
          "Choose a separate action when holding Shift.",
          plateActions,
        ],
        [
          "plate_ctrl_click",
          "Ctrl+left click on a plate",
          "Choose a separate action when holding Ctrl.",
          plateActions,
        ],
      ],
      "avatars",
    ],
    [
      "Name tags",
      "Name tag color",
      [
        [
          "relation_names",
          "Color the names by relation",
          "Applies to name plates and classic name tags.",
        ],
        ["tag_me", "My name", "", "rgba"],
        ["tag_friend", "Friends", "", "rgba"],
        ["tag_muted", "Blocked", "", "rgba"],
        ["tag_linden", "Linden Lab", "", "rgba"],
        ["tag_match", "Matches", "Classic name tags only.", "rgba"],
        ["tag_mismatch", "Non-matches", "Classic name tags only.", "rgba"],
      ],
      "avatars",
    ],
    [
      "Names",
      "Group titles",
      [
        [
          "display_name_notices",
          "Announce name changes",
          "In chat when a resident changes their display name.",
        ],
        [
          "group_titles",
          "Group titles",
          "Choose which group titles appear in name tags. All except mine also hides your title from other residents.",
          {
            None: "None",
            Mine: "Only mine",
            AllExceptMine: "All except mine",
            All: "All",
          },
        ],
      ],
      "avatars",
    ],
    [
      "Names",
      "Typing",
      [
        [
          "typing_in_name_tags",
          "Typing indicator in name tags",
          "Show when a resident is typing.",
        ],
      ],
      "avatars",
    ],
    [
      "Look-at targets",
      "Look-at targets",
      [
        [
          "lookat_show_targets",
          "Show look-at targets",
          "Show a crosshair where each avatar looks.",
        ],
        [
          "lookat_show_names",
          "Names on the targets",
          "Name format shown over each look-at target.",
          {
            0: "None",
            1: "Complete name",
            2: "Display name",
            3: "Legacy name",
            4: "Username",
          },
        ],
        [
          "lookat_hide_own",
          "Hide my own target",
          "Hide the crosshair that shows where I am looking.",
        ],
        [
          "lookat_lines",
          "Lines to the targets",
          "A line from each avatar to the crosshair of where it looks.",
        ],
      ],
      "avatars",
    ],
    [
      "Look-at targets",
      "Head follows the mouse",
      [
        [
          "lookat_head_pitch",
          "Vertical range",
          "How far your avatar looks up and down across the window. Set to zero to disable.",
          [0, 120, 1, "°"],
        ],
        [
          "lookat_head_yaw",
          "Horizontal range",
          "How far your avatar looks left and right across the window. Set to zero to disable.",
          [0, 120, 1, "°"],
        ],
        [
          "lookat_static_eyes",
          "Disable random eye movements",
          "Play an animation that holds your avatar’s eyes still. Other residents can see it too.",
        ],
      ],
      "avatars",
    ],
    [
      "Animations",
      "Feet",
      [
        [
          "ground_avatar_feet",
          "Use Cypher foot placement",
          "Adjust your feet to the ground under each foot.",
        ],
        [
          "ground_feet_while_moving",
          "Also while moving",
          "Extend foot correction to walking, running and crouch-walking.",
        ],
        [
          "ground_feet_max_height",
          "Maximum foot adjustment",
          "Maximum vertical movement of each foot.",
          [0, 1, 0.01, " m"],
        ],
        [
          "ground_feet_max_avatars",
          "Maximum other avatars",
          "Apply leg correction to the nearest avatars in view. Zero limits it to your avatar.",
          [0, 100, 1, ""],
        ],
      ],
      "avatars",
    ],
    [
      "Animations",
      "Ground sit",
      [
        [
          "ground_sit_height",
          "Dynamic ground sit",
          "Rest custom ground sits on the ground.",
        ],
        [
          "ground_sit_experimental_limbs",
          "Fit hands, knees and back (experimental)",
          "",
        ],
        [
          "ground_sit_max_height",
          "Maximum adjustment",
          "Maximum correction up or down for dynamic and automatic ground sit height.",
          [0, 0.5, 0.01, " m"],
        ],
      ],
      "avatars",
    ],
    [
      "Animations",
      "Appearance editing",
      [
        [
          "bento_idle",
          "Fix Bento idle animation",
          "Play a low-priority animation to relax stuck hands, mouth, wings and tail. Other residents see it too.",
        ],
      ],
      "avatars",
    ],
  );
  nativeLayout.push([
    "Performance",
    "Target frame rate",
    [
      [
        "autotune_target_fps",
        "Target",
        "Draw fewer avatars in full and reduce draw distance to reach this frame rate on the host.",
        [1, 300, 1, " FPS"],
      ],
      [
        "autotune_continuous",
        "Continuous",
        "Keep tuning until you stop it, even with this window closed.",
      ],
      ["autotune_keep_continuous", "Start again at the next login"],
      [
        "autotune_strategy",
        "What it may change",
        "",
        {
          AvatarsOnly: "Avatars only",
          AvatarsAndScene: "Avatars and scene (draw distance)",
        },
      ],
      ["autotune_by_distance", "Draw only nearby avatars in full"],
      [
        "autotune_impostor_distance",
        "Farthest avatar in full",
        "While tuning, avatars farther away appear as impostors.",
        [16, 256, 1, " m"],
      ],
      [
        "autotune_min_draw_distance",
        "Lowest draw distance",
        "Tuning keeps draw distance between this and your own value.",
        [32, 256, 1, " m"],
      ],
    ],
    "system",
  ]);
  nativeLayout.push(
    [
      "New objects",
      "New objects",
      [
        [
          "build_new_prim_size",
          "Size",
          "Width, depth and height in meters (0.01 to 10). Used the next time you choose a building site.",
          "xyz",
        ],
      ],
      "build",
    ],
    [
      "Editing",
      "Selection",
      [
        ["build_select_owned_only", "Select only my objects"],
        ["build_select_movable_only", "Select only movable"],
        [
          "beams_show",
          "Show selection beams",
          "Show beams when editing, grabbing or giving. Use Privacy › Hide editing beam to stop sending your editing beam.",
        ],
      ],
      "build",
    ],
    [
      "Editing",
      "Ruler settings",
      [
        [
          "build_grid_resolution",
          "Unit (meters)",
          "Default spacing for Snap to grid on the next selection (0.01 to 5).",
          "grid",
        ],
      ],
      "build",
    ],
  );
  const hostControls = new Map();
  // The Cypher style page shares two settings with Avatars and Graphics.
  // Represent each once in presets, undo and the Modified settings list.
  const styleChoices = new Map();
  const hostGroups = [];
  let graphicsSession = "",
    nativeState,
    pending = false,
    nativeUndo,
    graphicsGeneration = 0;
  for (const [tab, label, fields, owner = "graphics"] of nativeLayout) {
    const group = node("section", "");
    group.dataset.settings = owner;
    group.dataset.subpage = tab;
    group.append(node("h3", label));
    for (const [key, caption, help, kind] of fields) {
      const grouped = kind === "xyz" || kind === "rgba";
      const row = node(grouped ? "div" : "label", "");
      row.className = "prefRow";
      const name = node("span", caption);
      if (help) name.append(node("small", help));
      row.append(name);
      const el = node(
        grouped
          ? "fieldset"
          : kind && kind !== "grid" && !Array.isArray(kind)
            ? "select"
            : "input",
        "",
      );
      const mirror =
        owner === "aurora" &&
        (key === "classic_name_tags" || key === "colored_sky_ambient");
      if (mirror) row.classList.add("styleMirror");
      el.id = (mirror ? "style-" : "native-") + key;
      el.dataset.native = key;
      if (kind === "rgba") {
        el.className = "prefRgba";
        el.setAttribute("aria-label", caption);
        const rgb = node("input", "");
        rgb.type = "color";
        rgb.setAttribute("aria-label", caption + " color");
        const alpha = node("input", "");
        Object.assign(alpha, { type: "range", min: 0, max: 255, step: 1 });
        alpha.setAttribute("aria-label", caption + " opacity");
        const output = node("output", "");
        alpha.oninput = () => {
          output.textContent =
            Math.round((alpha.valueAsNumber * 100) / 255) + "%";
          alpha.setAttribute("aria-valuetext", output.textContent);
        };
        el.append(rgb, alpha, output);
        row.append(el);
      } else if (kind === "xyz") {
        el.className = "prefAxes";
        el.setAttribute("aria-label", caption);
        for (const axis of "XYZ") {
          const field = node("label", axis);
          const value = node("input", "");
          Object.assign(value, {
            type: "number",
            min: key === "build_new_prim_size" ? 0.01 : -1e7,
            max: key === "build_new_prim_size" ? 10 : 1e7,
            step: 0.01,
          });
          value.setAttribute("aria-label", caption + " " + axis);
          field.append(value);
          el.append(field);
        }
        row.append(el);
      } else if (kind === "grid") {
        Object.assign(el, {
          type: "number",
          min: 0.01,
          max: 5,
          step: 0.001,
          required: true,
        });
        row.append(el);
      } else if (Array.isArray(kind)) {
        const [min, max, step, unit = ""] = kind;
        Object.assign(el, { type: "range", min, max, step });
        const wrap = node("span", "");
        wrap.className = "prefRange";
        const out = node("output", "");
        out.htmlFor.add(el.id);
        el.oninput = () => {
          out.textContent =
            key === "max_complexity"
              ? complexity(el.valueAsNumber).toLocaleString()
              : el.value + unit;
          if (key === "max_complexity" && el.valueAsNumber === 101)
            out.textContent = "Unlimited";
          el.setAttribute("aria-valuetext", out.textContent);
        };
        wrap.append(el, out);
        row.append(wrap);
      } else {
        if (kind)
          for (const [value, text] of Object.entries(kind))
            el.add(new Option(text, value));
        else {
          el.type = "checkbox";
          el.setAttribute("role", "switch");
        }
        row.append(el);
      }
      if (key === "camera_preset")
        el.querySelector('option[value="Custom"]').disabled = true;
      (mirror ? styleChoices : hostControls).set(key, el);
      el.onchange = (event) => {
        if (kind === "rgba") {
          const [rgb, alpha] = el.elements;
          if (!/^#[0-9a-f]{6}$/i.test(rgb.value)) return renderNative();
          const rgba = [1, 3, 5].map((i) =>
            parseInt(rgb.value.slice(i, i + 2), 16),
          );
          rgba.push(alpha.valueAsNumber);
          changeGraphics({ changes: { [key]: rgba } });
          return;
        }
        if (kind === "xyz") {
          const axis = Array.from(el.elements).indexOf(event.target);
          const v = event.target.valueAsNumber;
          if (
            axis < 0 ||
            !Number.isFinite(v) ||
            Math.abs(v) > 1e7 ||
            (key === "build_new_prim_size" && !event.target.validity.valid)
          )
            return renderNative();
          // Keep untouched axes at the viewer's full precision.
          const xyz = [...nativeState.values[key]];
          xyz[axis] = v;
          changeGraphics({ changes: { [key]: xyz } });
          return;
        }
        if (kind === "grid" && !el.validity.valid) return renderNative();
        const value =
          key === "third_person_follow_joint"
            ? el.value || null
            : el.tagName === "SELECT" &&
                typeof nativeState.values[key] === "boolean"
              ? el.value === "true"
              : el.tagName === "SELECT" &&
                  typeof nativeState.values[key] === "string"
                ? el.value
                : key === "camera_fov"
                  ? (el.valueAsNumber * Math.PI) / 180
                  : el.type === "checkbox"
                    ? el.checked
                    : key === "max_complexity"
                      ? complexity(el.valueAsNumber)
                      : Number(el.value);
        changeGraphics({ changes: { [key]: value } });
      };
      group.append(row);
    }
    group.hidden = true;
    hostGroups.push(group);
  }
  $("nativeLevelGroup").after(
    ...hostGroups.filter((g) => g.dataset.settings === "graphics"),
  );
  const optionalPages = ["build", "fun"].map((key) => {
    const groups = hostGroups.filter((g) => g.dataset.settings === key);
    $("prefBody").append(...groups);
    return [pages.find((b) => b.dataset.prefPage === key), groups];
  });
  $("native-build_grid_resolution")
    .closest(".prefRow")
    .after(...buildRuler.children);
  buildRuler.remove();
  const plateNote = node("p", "");
  $("native-plates_jiggle").closest(".prefRow").before(plateNote);
  $("prefCameraStart").replaceWith(
    ...hostGroups.filter((g) => g.dataset.settings === "camera"),
  );
  // Native Behavior ends with mouse wheel zoom followed by Limits.
  $("native-camera_disable_constraints")
    .closest("[data-settings]")
    .before($("prefsWheelOff").closest("[data-settings]"));
  // Use the viewer's Performance monitor and tuner. Browser delivery rate
  // includes encoding and transport, so it cannot estimate renderer FPS.
  const tunePanel = hostControls
    .get("autotune_target_fps")
    .closest("[data-settings]");
  tunePanel.id = "tunePanel";
  $("hostSettings").closest("[data-settings]").dataset.subpage = "Installation";
  const activity = $("diagnostics").closest("[data-settings]");
  activity.dataset.subpage = "Performance";
  activity.before(tunePanel);
  const syncTuning = (() => {
    const header = node("div", ""),
      status = node("span", ""),
      metrics = node("dl", ""),
      note = node("small", "");
    header.className = "prefRow tuneHeader";
    header.dataset.terms = "Autotune performance target frame rate";
    status.setAttribute("role", "status");
    status.id = "tuneStatus";
    const buttons = node("div", "");
    const start = node("button", "Start"),
      stop = node("button", "Stop"),
      keep = node("button", "Keep these settings");
    start.className = "primary";
    for (const [button, key] of [
      [start, "start"],
      [stop, "stop"],
      [keep, "keep"],
    ]) {
      button.type = "button";
      button.dataset.tune = key;
      button.onclick = () => request(key);
      buttons.append(button);
    }
    header.append(status, buttons);
    const readouts = ["Frame rate", "Draw distance", "Avatars in full"].map(
      (label) => {
        const live = node("dd", ""),
          reference = node("dd", "");
        metrics.append(node("dt", label), live, reference);
        return [live, reference];
      },
    );
    metrics.className = "tuneMetrics";
    note.className = "tuneNote";
    tunePanel.querySelector("h3").after(header, metrics, note);
    const captions = {
      off: "Off",
      waiting: "Measuring…",
      lowering: "Lowering…",
      on_target: "On target",
      cannot_reach: "Cannot reach",
      finished: "Done",
    };
    let visible = false,
      session = "",
      snapshot,
      timer,
      requestID = 0,
      busy = false,
      error = "";
    function render() {
      const state = snapshot?.status;
      const running = !!state && state !== "off" && state !== "finished";
      status.textContent = error || captions[state] || "Reading…";
      status.classList.toggle("danger", !!error || state === "cannot_reach");
      start.hidden = running;
      stop.hidden = !state || state === "off";
      keep.hidden = state !== "finished";
      stop.textContent = running ? "Stop" : "Give back my settings";
      start.disabled = pending || busy || !snapshot?.watching;
      stop.disabled = pending || busy;
      keep.disabled = pending || busy || !snapshot?.can_keep;
      keep.title = snapshot?.can_keep
        ? "Save the adjusted settings."
        : "Close photo quality first.";
      metrics.hidden = !snapshot;
      if (!snapshot) {
        note.textContent = "";
        return;
      }
      const format = (n, unit = "") =>
        Number.isFinite(n) ? Math.round(n) + unit : "–";
      const s = snapshot;
      const lines = [
        [format(s.fps, " FPS"), "target " + format(s.target, " FPS")],
        [
          format(s.draw_distance, " m"),
          "yours: " + format(s.user_draw_distance, " m"),
        ],
        [format(s.max_avatars), "yours: " + format(s.user_max_avatars)],
      ];
      lines.forEach((pair, i) =>
        pair.forEach((value, j) => (readouts[i][j].textContent = value)),
      );
      note.textContent = [
        !s.watching &&
          (running
            ? "Tuning pauses while the viewport is closed."
            : "Enable the viewport to measure frame rate."),
        s.target < nativeState?.values.autotune_target_fps &&
          "Your frame rate limit holds the target at " +
            format(s.target, " FPS") +
            ".",
        state === "finished"
          ? "These settings stay for this session. Keep them to save them."
          : "Stop restores your settings. Your avatar stays in full.",
      ]
        .filter(Boolean)
        .join(" ");
    }
    function available() {
      return (
        visible &&
        !document.hidden &&
        !prefs.hidden &&
        !tunePanel.hidden &&
        session &&
        session === hostKey()
      );
    }
    async function request(value = "state") {
      if (!available() || busy || (value !== "state" && pending)) return;
      clearTimeout(timer);
      const key = session,
        id = ++requestID;
      busy = value !== "state";
      if (value !== "state") render();
      try {
        const data = await command("graphics", { action: "autotune", value });
        if (id !== requestID || key !== session || key !== hostKey()) return;
        if (!Object.hasOwn(captions, data?.status))
          throw Error("Autotune unavailable");
        snapshot = data;
        error = "";
        if (value === "keep" || value === "stop") {
          document.dispatchEvent(new Event("cypher-native-settings-changed"));
        }
      } catch (e) {
        if (id === requestID && key === session) error = e.message;
      } finally {
        if (id === requestID) {
          busy = false;
          render();
          if (available())
            timer = setTimeout(() => request(), error ? 3000 : 1000);
        }
      }
    }
    function sync() {
      const key = nativeState?.values.autotune_target_fps
        ? graphicsSession
        : "";
      if (session !== key) {
        session = key;
        snapshot = null;
        error = "";
      }
      clearTimeout(timer);
      header.hidden = !session;
      const continuous = nativeState?.values.autotune_continuous;
      const row = $("native-autotune_keep_continuous").closest(".prefRow");
      row.hidden =
        !continuous ||
        typeof nativeState?.values.autotune_keep_continuous !== "boolean";
      render();
      if (available() && !pending && !busy) request();
    }
    new IntersectionObserver(
      ([entry]) => {
        visible = entry.isIntersecting;
        sync();
      },
      { root: $("prefBody") },
    ).observe(tunePanel);
    document.addEventListener("visibilitychange", sync);
    return sync;
  })();
  const avatarNames = $("prefsDisplayNames").closest("[data-settings]");
  avatarNames.dataset.subpage = "Names";
  const avatarGroups = hostGroups.filter(
    (g) => g.dataset.settings === "avatars",
  );
  avatarNames.before(
    ...avatarGroups.filter((g) => g.dataset.subpage === "Name tags"),
  );
  avatarNames.after(
    ...avatarGroups.filter((g) => g.dataset.subpage !== "Name tags"),
  );
  for (const group of hostGroups.filter(
    (g) => g.dataset.settings === "controls",
  )) {
    if (group.querySelector("[data-native=rigged_click_animesh]")) {
      $("keys").closest("[data-settings]").before(group);
      continue;
    }
    // Keep Block click-to-sit below both actions on the ground, as on desktop.
    const sit = group.querySelector("[data-native=block_click_sit]");
    if (sit)
      $("groundActions").after(
        group.querySelector("[data-native=double_click]").closest(".prefRow"),
        sit.closest(".prefRow"),
      );
    const anchor = group.querySelector("[data-native=arrows_strafe]")
      ? $("keys")
      : $("prefsInvertY");
    anchor.closest(".prefRow").after(...group.querySelectorAll(".prefRow"));
  }
  for (const group of hostGroups) {
    if (group.dataset.settings === "chat") {
      const rows = prefs.querySelectorAll(
        '[data-settings="chat"][data-subpage="' + group.dataset.subpage + '"]',
      );
      rows[rows.length - 1].after(group);
    }
    if (group.dataset.settings === "accessibility")
      $("motion")
        .closest(".prefRow")
        .after(...group.querySelectorAll(".prefRow"));
    if (group.dataset.settings === "network")
      prefs.querySelector('[data-settings="network"]').before(group);
    if (group.dataset.settings === "appearance") {
      $("prefsActive")
        .closest("[data-settings]")
        .append(...group.querySelectorAll(".prefRow"));
    }
    if (group.dataset.settings === "layout") {
      if (group.dataset.subpage === "Bars and windows")
        $("prefsZone")
          .closest(".prefRow")
          .before(...group.querySelectorAll(".prefRow"));
      else
        prefs
          .querySelector('[data-settings="layout"][data-subpage="Startup"]')
          .before(group);
    }
  }
  const customize = node("div", "");
  customize.className = "prefRow";
  const customizeText = node("span", "Toolbars");
  customizeText.append(
    node(
      "small",
      "Move buttons between the four screen edges and change their appearance.",
    ),
  );
  const customizeButton = node("button", "Customize interface");
  customizeButton.id = "prefsCustomize";
  customizeButton.type = "button";
  customizeButton.onclick = () => window.cypherOpenTool("toolbar");
  customize.append(customizeText, customizeButton);
  $("prefsBars").closest(".prefRow").after(customize);
  const cypherGroups = [...prefs.querySelectorAll('[data-settings="aurora"]')];
  for (const group of cypherGroups) group.dataset.subpage = "Windows";
  cypherGroups
    .at(-1)
    .after(...hostGroups.filter((g) => g.dataset.settings === "aurora"));
  const privacyGroups = hostGroups.filter(
    (g) => g.dataset.settings === "privacy",
  );
  $("prefPrivacyStart").replaceWith(...privacyGroups);
  // Use the same viewer operation as World › Environment. A shared
  // region sky is a session choice, outside named graphics presets.
  const timeRow = node("label", ""),
    timeChoice = node("select", "");
  timeChoice.id = "prefsTimeOfDay";
  timeRow.className = "prefRow";
  timeRow.hidden = true;
  const timeText = node("span", "Time of day");
  timeText.append(
    node("small", "Shared environments use the region or parcel day cycle."),
  );
  timeRow.append(timeText, timeChoice);
  for (const [value, label] of [
    [0, "Shared environments (region)"],
    [1, "Sunrise"],
    [2, "Midday"],
    [5, "Midday (Legacy)"],
    [3, "Sunset"],
    [4, "Midnight"],
  ])
    timeChoice.add(new Option(label, String(value)));
  hostControls.get("env_manual_transition").closest(".prefRow").before(timeRow);
  function syncTime() {
    const value = viewerActions.environment;
    timeRow.hidden = !Number.isInteger(value) || value < 0 || value > 5;
    if (!timeRow.hidden) timeChoice.value = String(value);
  }
  syncTime();
  timeChoice.onchange = async () => {
    timeChoice.disabled = true;
    try {
      await viewerActions.setEnvironment(Number(timeChoice.value));
    } finally {
      timeChoice.disabled = false;
      syncTime();
    }
  };
  document.addEventListener("cypher-viewer", ({ detail }) => {
    syncTime();
    if (!nativeState || pending || graphicsSession !== hostKey()) return;
    let changed = false;
    for (const key of ["show_balance", "quickjump"]) {
      if (
        typeof nativeState.values[key] === "boolean" &&
        typeof detail[key] === "boolean" &&
        nativeState.values[key] !== detail[key]
      ) {
        nativeState.values[key] = detail[key];
        changed = true;
      }
    }
    if (changed) {
      renderNative();
      updateCounts();
    }
  });
  // ui/quick_prefs.rs uses exactly the fields of Preferences. The two
  // floaters can coexist, so refresh them from a single acknowledged reply.
  const quickPrefs = $("quickPreferences");
  const quickStatus = node("p", "");
  quickStatus.setAttribute("role", "status");
  const quickSliders = new Map();
  function quickRow(caption, control, tip = "") {
    const row = node("label", "");
    row.title = tip;
    row.append(node("span", caption), control);
    quickPrefs.append(row);
    return row;
  }
  function quickSlider(key, label) {
    const source = hostControls.get(key);
    const range = node("input", "");
    range.type = "range";
    range.min = source.min;
    range.max = source.max;
    range.step = source.step;
    range.id = "quick-" + key;
    const value = node("output", "");
    value.htmlFor.add(range.id);
    const row = quickRow(
      label,
      range,
      source.closest(".prefRow").querySelector("small")?.textContent,
    );
    row.append(value);
    range.oninput = () => {
      const suffix =
        key === "draw_distance"
          ? " m"
          : key === "bandwidth_kbps"
            ? " kbps"
            : "";
      const limit =
        key === "max_complexity" ? complexity(range.valueAsNumber) : undefined;
      value.textContent =
        limit === undefined
          ? range.value + suffix
          : limit
            ? limit.toLocaleString()
            : "Unlimited";
    };
    range.onchange = () => {
      const n = range.valueAsNumber;
      changeGraphics({
        changes: { [key]: key === "max_complexity" ? complexity(n) : n },
      });
    };
    quickSliders.set(key, { row, range, value, source });
  }
  quickSlider("draw_distance", "Draw distance");
  quickSlider("max_particles", "Particles");
  quickSlider("avatar_physics_detail", "Avatar physics level of detail");
  quickSlider("lod_factor", "Level of detail (LOD)");
  quickSlider("max_avatars", "Fully rendered avatars");
  const tagMode = node("select", "");
  tagMode.id = "quickNameTags";
  for (const label of ["Off", "On", "Briefly"])
    tagMode.add(new Option(label, label));
  const tagRow = quickRow("Name tags", tagMode);
  tagMode.onchange = () => {
    const shown = tagMode.value !== "Off";
    changeGraphics({
      changes: {
        show_friend_name_tags: shown,
        show_other_name_tags: shown,
        ...(shown ? { temporary_name_tags: tagMode.value === "Briefly" } : {}),
      },
    });
  };
  const targets = node("input", "");
  targets.id = "quickTargets";
  targets.type = "checkbox";
  targets.setAttribute("role", "switch");
  const targetsRow = quickRow("Show look-at targets", targets);
  targets.onchange = () =>
    changeGraphics({ changes: { lookat_show_targets: targets.checked } });
  const height = node("input", "");
  Object.assign(height, {
    type: "range",
    id: "quickHeight",
    min: -3,
    max: 3,
    step: 0.01,
  });
  const heightValue = node("output", "");
  heightValue.htmlFor.add(height.id);
  const heightRow = quickRow(
    "Hover height",
    height,
    "Applying a manual height turns off automatic adjustment.",
  );
  const heightApply = node("button", "Apply");
  heightApply.type = "button";
  heightApply.id = "quickHeightApply";
  heightApply.title = heightRow.title;
  heightRow.append(heightValue);
  const heightAction = node("div", "");
  heightAction.className = "quickHeightAction";
  heightAction.append(
    node("small", "Manual height turns off automatic adjustment."),
    heightApply,
  );
  quickPrefs.append(heightAction);
  let heightDraft;
  height.oninput = () => {
    heightDraft = height.valueAsNumber;
    heightValue.textContent = heightDraft.toFixed(2) + " m";
    heightApply.disabled =
      heightDraft === Number(nativeState?.hover_height?.toFixed(2));
  };
  heightApply.onclick = () => {
    if (height.disabled || !Number.isFinite(heightDraft)) return;
    const value = heightDraft;
    heightDraft = undefined;
    changeGraphics({ action: "hover", value });
  };
  quickSlider("bandwidth_kbps", "Maximum bandwidth");
  quickSlider("max_complexity", "Maximum avatar complexity");
  const quickTime = timeChoice.cloneNode(true);
  quickTime.id = "quickTime";
  const quickTimeRow = quickRow("Time of day", quickTime);
  const quickLinks = node("div", "");
  quickLinks.className = "quickLinks";
  for (const [target, title] of [
    ["environment", "Environment"],
    ["lighting", "Personal lighting"],
    ["weather", "Cypher Weather"],
  ]) {
    const button = node("button", title);
    button.type = "button";
    button.onclick = () => window.cypherOpenTool(target);
    quickLinks.append(button);
  }
  quickPrefs.append(quickLinks, quickStatus);
  function syncQuickTime() {
    quickTimeRow.hidden = timeRow.hidden;
    quickTime.value = timeChoice.value;
  }
  quickTime.onchange = async () => {
    quickTime.disabled = true;
    try {
      await viewerActions.setEnvironment(Number(quickTime.value));
    } finally {
      quickTime.disabled = false;
      syncTime();
      syncQuickTime();
    }
  };
  document.addEventListener("cypher-viewer", syncQuickTime);
  syncQuickTime();
  function syncQuick() {
    const v = nativeState?.values || {};
    for (const { row, range, value, source } of quickSliders.values()) {
      row.hidden = source.closest(".prefRow").hidden;
      range.disabled = source.disabled;
      range.value = source.value;
      value.textContent = source.nextElementSibling.textContent;
    }
    tagRow.hidden = ![
      v.show_friend_name_tags,
      v.show_other_name_tags,
      v.temporary_name_tags,
    ].every((x) => typeof x === "boolean");
    tagMode.value = !(v.show_friend_name_tags || v.show_other_name_tags)
      ? "Off"
      : v.temporary_name_tags
        ? "Briefly"
        : "On";
    tagMode.disabled = pending;
    targetsRow.hidden = typeof v.lookat_show_targets !== "boolean";
    targets.disabled = pending;
    targets.checked = !!v.lookat_show_targets;
    const actual = nativeState?.hover_height;
    if (!Number.isFinite(actual)) heightDraft = undefined;
    heightRow.hidden = heightAction.hidden = !Number.isFinite(actual);
    height.disabled = heightRow.hidden || pending;
    if (!heightRow.hidden) {
      height.value = heightDraft ?? actual;
      heightValue.textContent = height.valueAsNumber.toFixed(2) + " m";
      heightApply.disabled =
        pending || height.valueAsNumber === Number(actual.toFixed(2));
    }
    const status = $("nativeGraphicsStatus");
    quickStatus.textContent = status.classList.contains("danger")
      ? status.textContent
      : !nativeState
        ? pending
          ? "Loading viewer settings…"
          : "Connect to a native viewer for quick preferences."
        : "";
    quickStatus.hidden = !quickStatus.textContent;
  }
  // ui/world_look.rs and ui/looks_editor.rs: the live 3D view has its
  // own ordered stack. Changes go through the same acknowledged viewer
  // settings as Graphics, never a CSS filter over the UI or a frame copy.
  const syncWorldFilters = (() => {
    const frame = $("window-worldlook"),
      root = $("worldLook");
    if (!frame || !root) return () => {};
    const launch = node("div", "");
    launch.className = "prefRow";
    const choose = node("button", "Choose…");
    choose.type = "button";
    choose.onclick = () => window.cypherOpenTool("worldlook");
    launch.append(node("span", "Chosen filters"), choose);
    hostControls.get("world_look_on").closest(".prefRow").after(launch);
    const message = node("p", "");
    message.setAttribute("role", "status");
    const body = node("fieldset", "");
    body.innerHTML = `<label class="lookSwitch"><input type="checkbox" id="worldEnabled" role="switch">Show the filters on the world</label>
      <p>Filters apply to the 3D world beneath the interface.</p>
      <div class="lookTools"><strong>Filters</strong><span id="worldCount"></span>
        <button id="worldReplace" aria-pressed="false" title="Replace the selected layer when choosing a filter">Replace</button>
        <button id="worldClear">No filter</button></div>
      <div id="worldLayers"></div>
      <div id="worldKnobs"></div>
      <input id="worldFind" type="search" aria-label="Search the filters" placeholder="Search the filters">
      <div id="worldTabs"></div>
      <div id="worldChoices"></div>`;
    const retry = node("button", "Retry");
    root.append(message, retry, body);
    const list = $("worldLayers"),
      controls = $("worldKnobs"),
      tabs = $("worldTabs"),
      results = $("worldChoices"),
      search = $("worldFind");
    const entries = new Map();
    let owner,
      catalog,
      reading = false,
      error = "",
      selected = 0,
      tab = 0,
      replacing = false,
      dragging;
    function button(label, action, icon) {
      const item = node("button", icon ? "" : label);
      item.type = "button";
      if (icon) {
        item.title = label;
        item.setAttribute("aria-label", label);
        item.append($("floater-" + icon).content.cloneNode(true));
      }
      item.onclick = action;
      return item;
    }
    async function read() {
      if (reading || !owner) return;
      const key = owner;
      reading = true;
      error = "";
      sync();
      try {
        const response = await command("graphics", { action: "world_looks" });
        if (key !== owner) return;
        if (!response?.tabs?.length || !(response.max > 0))
          throw Error("Filter catalog unavailable.");
        entries.clear();
        for (const family of response.tabs)
          for (const group of family.groups)
            for (const item of group.entries) entries.set(item.id, item);
        catalog = response;
      } catch (e) {
        if (key === owner) error = e.message;
      } finally {
        if (key === owner) {
          reading = false;
          sync();
        }
      }
    }
    const state = () => nativeState?.world_look;
    function update(changes) {
      if (pending || owner !== hostKey() || !state()) return;
      return changeGraphics({ changes });
    }
    function stack(layers, index) {
      selected = index;
      return update({ world_look_stack: layers });
    }
    function adjust(index, patch) {
      const layers = state().layers.slice();
      layers[index] = { ...layers[index], ...patch };
      stack(layers, index);
    }
    function move(from, to) {
      const layers = state().layers.slice();
      if (from === to || !layers[from] || !layers[to]) return;
      layers.splice(to, 0, layers.splice(from, 1)[0]);
      stack(layers, to);
    }
    function add(id) {
      const layers = state().layers.slice();
      if (replacing && layers[selected]) {
        adjust(selected, { id, on: true });
      } else if (layers.length < catalog.max) {
        layers.push({ id, on: true, strength: 100 });
        stack(layers, layers.length - 1);
      }
    }
    function drawChoices() {
      if (!catalog || !state()) return;
      const query = search.value.trim().toLocaleLowerCase();
      const scroll = results.scrollTop;
      const stars = new Set(state().favorites);
      const full = state().layers.length >= catalog.max && !replacing;
      tabs.replaceChildren();
      [...catalog.tabs.map((t) => t.name), "Favorites"].forEach((title, i) => {
        const b = button(title, () => {
          tab = i;
          search.value = "";
          results.scrollTop = 0;
          drawChoices();
        });
        b.setAttribute("aria-pressed", String(!query && i === tab));
        tabs.append(b);
      });
      const nodes = [];
      for (const [i, family] of catalog.tabs.entries()) {
        if (!query && tab < catalog.tabs.length && i !== tab) continue;
        for (const group of family.groups) {
          const items = group.entries.filter((item) =>
            query
              ? [item.name, item.tip, group.name].some((text) =>
                  text?.toLocaleLowerCase().includes(query),
                )
              : tab !== catalog.tabs.length || stars.has(item.id),
          );
          if (!items.length) continue;
          if (group.name || query || tab === catalog.tabs.length)
            nodes.push(node("strong", group.name || family.name));
          items.sort(
            (a, b) => Number(stars.has(b.id)) - Number(stars.has(a.id)),
          );
          for (const item of items) {
            const row = node("div", "");
            const pick = button(item.name, () => add(item.id));
            pick.dataset.look = item.id;
            pick.title = item.tip || item.name;
            pick.disabled = full;
            const star = stars.has(item.id);
            const fav = button(star ? "★" : "☆", () =>
              update({ world_look_favorite: { id: item.id, star: !star } }),
            );
            fav.title =
              (star ? "Remove from favorites" : "Add to favorites") +
              " · " +
              item.name;
            fav.setAttribute("aria-label", fav.title);
            fav.setAttribute("aria-pressed", String(star));
            row.append(pick, fav);
            nodes.push(row);
          }
        }
      }
      results.replaceChildren(
        ...(nodes.length
          ? nodes
          : [
              node(
                "p",
                query ? "No filter has that name." : "No favorite yet.",
              ),
            ]),
      );
      results.scrollTop = scroll;
    }
    function slider(label, value, min, max, step, suffix, apply) {
      const row = node("label", "");
      const range = node("input", "");
      range.type = "range";
      range.min = min;
      range.max = max;
      range.step = step;
      range.value = value;
      range.setAttribute("aria-label", label);
      const out = node("output", "");
      range.oninput = () => {
        out.textContent = range.value + suffix;
      };
      range.oninput();
      range.onchange = () => apply(range.valueAsNumber);
      row.append(node("span", label), range, out);
      controls.append(row);
    }
    function knobs(layer) {
      controls.replaceChildren();
      if (!layer) return;
      const id = layer.id,
        item = entries.get(id);
      slider("Strength", layer.strength, 0, 100, 1, " %", (strength) =>
        adjust(selected, { strength }),
      );
      if (!item?.controls?.length) return;
      const values = state().settings[id];
      const current =
        values?.length === item.defaults.length ? values : item.defaults;
      let offset = 0;
      item.controls.forEach(({ kind, label, min, max }, index) => {
        const patch = (values) =>
          update({ world_look_setting: { id, index, values } });
        const n = current[offset];
        if (kind === "color") {
          const row = node("label", "");
          const color = node("input", "");
          color.type = "color";
          color.value =
            "#" +
            current
              .slice(offset, offset + 3)
              .map((v) =>
                Math.round(255 * Math.min(1, Math.max(0, v)))
                  .toString(16)
                  .padStart(2, "0"),
              )
              .join("");
          color.onchange = () =>
            patch(
              [1, 3, 5].map(
                (i) => parseInt(color.value.slice(i, i + 2), 16) / 255,
              ),
            );
          row.append(node("span", label), color);
          controls.append(row);
          offset += 3;
          return;
        }
        if (kind === "percent")
          slider(label, (100 * (n - min)) / (max - min), 0, 100, 1, " %", (v) =>
            patch([
              Math.min(max, Math.max(min, min + ((max - min) * v) / 100)),
            ]),
          );
        else
          slider(
            label,
            n,
            min,
            max,
            kind === "ratio" ? 0.01 : 1,
            { ratio: ":1", hue: "°", meters: " m" }[kind] || "",
            (v) => patch([v]),
          );
        offset++;
      });
      controls.append(
        button("Reset filter settings", () =>
          update({ world_look_setting: { id, index: null } }),
        ),
      );
    }
    function draw() {
      const layers = state().layers;
      selected = Math.min(
        Math.max(0, selected),
        Math.max(0, layers.length - 1),
      );
      if (!layers.length) replacing = false;
      $("worldEnabled").checked = !!nativeState.values.world_look_on;
      $("worldReplace").disabled = $("worldClear").disabled = !layers.length;
      $("worldReplace").setAttribute("aria-pressed", String(replacing));
      $("worldCount").textContent = layers.length + " of " + catalog.max;
      const rows = layers.map((layer, i) => {
        const row = node("div", "");
        const title = entries.get(layer.id)?.name || "Filter";
        const visible = button(
          (layer.on ? "Hide " : "Show ") + title,
          () => adjust(i, { on: !layer.on }),
          layer.on ? "eye-filled" : "eye-off",
        );
        const select = button(title, () => {
          selected = i;
          draw();
        });
        select.title = title;
        select.setAttribute("aria-pressed", String(selected === i));
        const up = button("↑", () => move(i, i - 1));
        up.disabled = i === 0;
        up.title = "Move up";
        const down = button("↓", () => move(i, i + 1));
        down.disabled = i === layers.length - 1;
        down.title = "Move down";
        row.append(
          visible,
          select,
          node("span", layer.strength + "%"),
          up,
          down,
          button(
            "Remove " + title,
            () =>
              stack(
                layers.filter((_, j) => i !== j),
                i,
              ),
            "x",
          ),
        );
        row.draggable = true;
        row.ondragstart = (e) => {
          dragging = i;
          e.dataTransfer.effectAllowed = "move";
          e.dataTransfer.setData("text/plain", title);
        };
        row.ondragend = () => {
          dragging = undefined;
        };
        row.ondragover = (e) => {
          if (dragging !== undefined) e.preventDefault();
        };
        row.ondrop = (e) => {
          if (dragging === undefined) return;
          e.preventDefault();
          move(dragging, i);
          dragging = undefined;
        };
        return row;
      });
      list.replaceChildren(...rows);
      list.hidden = !layers.length;
      knobs(layers[selected]);
      drawChoices();
    }
    function sync() {
      const supported = typeof nativeState?.values.world_look_on === "boolean";
      launch.hidden = !supported;
      choose.disabled = pending;
      if (owner !== graphicsSession) {
        owner = graphicsSession;
        reading = replacing = false;
        catalog = dragging = undefined;
        entries.clear();
        selected = tab = 0;
        error = search.value = "";
        list.replaceChildren();
        controls.replaceChildren();
        results.replaceChildren();
      }
      if (frame.hidden) return;
      const available = supported && !!state();
      if (available && !catalog && !reading && !error) {
        read();
        return;
      }
      const status = $("nativeGraphicsStatus");
      message.textContent =
        error ||
        (status.classList.contains("danger")
          ? status.textContent
          : pending || reading
            ? "Loading viewer settings…"
            : !supported
              ? "Connect to a native viewer to use world filters."
              : !available
                ? "This stack contains a local filter. Edit it in the desktop viewer."
                : "");
      message.hidden = !message.textContent;
      retry.hidden = !error;
      body.hidden = !available || !catalog;
      body.disabled = pending;
      if (!body.hidden && !pending) draw();
    }
    retry.onclick = read;
    $("worldEnabled").onchange = (e) =>
      update({ world_look_on: e.target.checked });
    $("worldReplace").onclick = () => {
      replacing = !replacing;
      draw();
    };
    $("worldClear").onclick = () => stack([], 0);
    search.oninput = () => {
      results.scrollTop = 0;
      drawChoices();
    };
    new MutationObserver(() => {
      if (!frame.hidden) loadGraphics(true, true);
    }).observe(frame, { attributes: true, attributeFilter: ["hidden"] });
    return sync;
  })();
  const quickFrame = $("window-quickprefs");
  if (quickFrame)
    new MutationObserver(() => {
      heightDraft = undefined;
      if (!quickFrame.hidden) loadGraphics(true);
    }).observe(quickFrame, { attributes: true, attributeFilter: ["hidden"] });
  // The same slider edits the current viewer. Preserve the browser's own
  // setting across remote logins. Attaching must never write to the host.
  const uiScale = $("prefsScale");
  const mirroredToggles = new Map([
    ["camera_disable_wheel_zoom", $("prefsWheelOff")],
    ["use_display_names", $("prefsDisplayNames")],
    ["show_usernames", $("prefsUsernames")],
    ["legacy_username_format", $("prefsLegacyNames")],
    ["trim_resident", $("prefsTrimResident")],
  ]);
  for (const [key, el] of mirroredToggles) hostControls.set(key, el);
  hostControls.set("ui_scale", uiScale);
  function syncViewerToggle(key, el, modified, locked) {
    const value =
      key === "camera_disable_wheel_zoom" && graphics.mode !== "native"
        ? undefined
        : window.cypherHostSetting(key);
    const hosted = typeof value === "boolean";
    if (hosted) {
      el.dataset.native = key;
      el.checked = value;
      el.disabled = pending || !nativeState || locked;
      el.closest(".prefRow").classList.toggle("modifiedSetting", modified);
    } else {
      if (el.dataset.native) {
        delete el.dataset.native;
        set(el, values[el.id] ?? defaults.get(el));
      }
      el.disabled = false;
    }
    if (key === "use_display_names")
      el.closest(".prefRow").querySelector("small").textContent = hosted
        ? "Names chosen by residents, otherwise account names."
        : "Show chosen names in People when the hosted viewer has resolved them.";
  }
  function syncViewerScale(modified) {
    const scale =
      graphics.mode === "native"
        ? window.cypherHostSetting("ui_scale")
        : undefined;
    if (Number.isFinite(scale) && scale >= 0.75 && scale <= 2) {
      uiScale.dataset.native = "ui_scale";
      uiScale.value = String(Math.round(scale * 100));
      uiScale.disabled = pending || !nativeState;
      uiScale.closest(".prefRow").classList.toggle("modifiedSetting", modified);
      $("prefsScaleHint").textContent =
        "Resize floating windows and the hosted viewer’s world labels and name tags.";
    } else {
      if (uiScale.dataset.native) {
        delete uiScale.dataset.native;
        set(uiScale, values.prefsScale ?? defaults.get(uiScale));
      }
      uiScale.disabled = pending && graphics.mode === "native";
      $("prefsScaleHint").textContent =
        "Scale the content inside floating windows on this device.";
    }
    applyAppearance();
  }
  function writableSetting(key) {
    return (
      !(key.startsWith("rt_") && !nativeState?.can_deluxe) &&
      !(key === "render_scale_percent" && nativeState?.values.render_scale_auto)
    );
  }
  const nativeGraphicsKeys = [...hostControls.keys()].filter(
    (key) =>
      !key.startsWith("parcel_visibility_") &&
      !key.startsWith("texture_budget_") &&
      hostControls.get(key).closest("[data-settings]").dataset.settings ===
        "graphics",
  );
  const groups = [...prefs.querySelectorAll("[data-settings]")];
  // scene/complexity.rs maps positions 1–100 logarithmically. 101 is unlimited.
  function complexity(pos) {
    return pos === 101
      ? 0
      : Math.round(20000 * Math.pow(350000 / 20000, (pos - 1) / 99));
  }
  function hostKey() {
    if (
      !sessionStorage.cypher ||
      !current?.status.desktop ||
      !current.status.instance ||
      !online(current)
    )
      return "";
    return JSON.stringify([current.name, current.status.instance]);
  }
  function hostChanges(owner) {
    if (!nativeState) return [];
    return [...hostControls.keys()].filter(
      (key) =>
        (!owner ||
          (owner === "aurora" && styleChoices.has(key)) ||
          hostControls.get(key).closest("[data-settings]").dataset.settings ===
            owner) &&
        writableSetting(key) &&
        (!["ui_scale", "camera_disable_wheel_zoom"].includes(key) ||
          graphics.mode === "native") &&
        Object.hasOwn(nativeState.values, key) &&
        Object.hasOwn(nativeState.defaults, key) &&
        JSON.stringify(nativeState.values[key]) !==
          JSON.stringify(nativeState.defaults[key]),
    );
  }
  const nativeProfiles = new Map();
  if (Array.isArray(values.nativeProfiles))
    for (const entry of values.nativeProfiles) {
      if (
        Array.isArray(entry) &&
        typeof entry[0] === "string" &&
        entry[1] &&
        typeof entry[1] === "object"
      )
        nativeProfiles.set(entry[0], entry[1]);
    }
  // The desktop's graphics and camera dialogs use a focused, single-line
  // field. Keep IME composition and Escape native to the browser's form.
  window.cypherEditPreset = function ({
    kind,
    initial,
    remove = false,
    limit = 64,
    exists,
    commit,
    closed,
  }) {
    const camera = kind === "camera position";
    const id = camera ? "camPreset" : "prefPreset";
    const dialog = node("dialog", "");
    dialog.id = id + "Dialog";
    dialog.className = "cypherPresetDialog";
    const title = node("h2", "Save " + kind);
    title.id = id + "Title";
    dialog.setAttribute("aria-labelledby", title.id);
    const form = node("form", "");
    const field = node("input", "");
    field.placeholder = camera ? "Name of this camera position" : "Preset name";
    field.setAttribute("aria-label", field.placeholder);
    field.autocomplete = "off";
    field.value = initial;
    const label = node("p", "");
    label.dir = "auto";
    label.id = id + "Label";
    label.hidden = true;
    const cancel = node("button", "Cancel");
    cancel.type = "button";
    cancel.onclick = () => dialog.close();
    const apply = node("button", "Save");
    apply.className = "primary";
    apply.type = "submit";
    form.append(field, label, cancel, apply);
    dialog.append(title, form);
    document.body.append(dialog);
    function confirmChange() {
      const action = remove ? "Delete" : "Replace";
      title.textContent = action + (camera ? " " : " this ") + kind + "?";
      label.textContent = remove ? initial : field.value.trim();
      label.hidden = false;
      field.hidden = true;
      dialog.setAttribute("aria-describedby", label.id);
      apply.textContent = action;
      apply.className = "danger";
      cancel.focus();
    }
    // Match graphics_presets/saved.rs::valid_name, counting characters as
    // Unicode scalar values so supplementary letters count once.
    function validate() {
      const name = field.value.trim();
      apply.disabled =
        !name ||
        (!camera && ([...name].length > limit || /\p{Cc}/u.test(name)));
      if (!camera)
        field.setCustomValidity(
          apply.disabled && name
            ? "Use up to " + limit + " characters without control characters."
            : "",
        );
    }
    field.oninput = validate;
    form.onsubmit = (e) => {
      e.preventDefault();
      const name = remove ? initial : field.value.trim();
      if (!name || apply.disabled) return field.focus();
      if (!field.hidden && exists(name)) return confirmChange();
      commit(name, remove ? "delete" : field.hidden ? "replace" : "save");
      dialog.close();
    };
    dialog.onclose = () => {
      dialog.remove();
      closed?.();
    };
    if (remove) confirmChange();
    else validate();
    dialog.showModal();
    if (!remove) field.select();
  };

  const savedProfile = $("nativeProfile");
  const updateProfile = node("button", "Save");
  updateProfile.id = "nativeUpdate";
  updateProfile.type = "button";
  $("nativeSave").before(updateProfile);
  const hasProfiles = () => Array.isArray(nativeState?.profiles?.items);
  const profileItems = () => (hasProfiles() ? nativeState.profiles.items : []);
  const profileCommand = (action, name, allowTracing = false) =>
    changeGraphics({
      action: "profile",
      value: { action, name, ...(allowTracing ? { allow_tracing: true } : {}) },
    });
  function refreshSaved() {
    savedProfile.options.length = 1;
    let selected = "";
    const hosted = hasProfiles();
    const library = nativeState?.profiles;
    $("nativeProfiles").querySelector("small").textContent = hosted
      ? "Save image quality on the host. Frame limits, hardware and environment stay unchanged."
      : "Store these settings in this browser.";
    for (const { name, rt } of profileItems()) {
      const active = library.selected === name;
      const option = new Option(
        active && library.modified ? name + " (modified)" : name,
        "host:" + name,
      );
      option.disabled = rt && !nativeState.can_deluxe;
      savedProfile.add(option);
      if (active) selected = option.value;
    }
    // Keep browser presets available for loading and re-saving on a new
    // host. The store prefix keeps identical names unambiguous.
    for (const [name, profile] of nativeProfiles) {
      const option = new Option(
        hosted ? "Browser · " + name : name,
        hosted ? "local:" + name : name,
      );
      option.disabled =
        (profile.preset === 4 || profile.rt_enabled === true) &&
        !nativeState?.can_deluxe;
      savedProfile.add(option);
      if (
        !selected &&
        nativeState &&
        (profile.preset == null || nativeState.preset === profile.preset) &&
        nativeGraphicsKeys.every(
          (k) =>
            !writableSetting(k) ||
            !Object.hasOwn(profile, k) ||
            nativeState.values[k] === profile[k],
        )
      )
        selected = option.value;
    }
    savedProfile.value = selected;
    updateProfile.hidden = !hosted;
    updateProfile.disabled = pending || !selected.startsWith("host:");
    $("nativeDelete").disabled = pending || !selected;
  }
  function currentNativeValues() {
    return Object.fromEntries(
      nativeGraphicsKeys
        .filter(
          (k) =>
            Object.hasOwn(nativeState.values, k) &&
            (!k.startsWith("rt_") || nativeState.can_deluxe),
        )
        .map((k) => [k, nativeState.values[k]]),
    );
  }
  updateProfile.onclick = () => {
    if (!pending && hasProfiles() && nativeState.profiles.selected)
      profileCommand("replace", nativeState.profiles.selected);
  };
  function editGraphics(remove) {
    if (!nativeState || pending || (remove && !savedProfile.value)) return;
    const generation = graphicsGeneration;
    const library = hasProfiles();
    const selected = savedProfile.value;
    const hosted = library && (!remove || selected.startsWith("host:"));
    const initial = library
      ? selected.slice(selected.indexOf(":") + 1)
      : selected;
    window.cypherEditPreset({
      kind: "graphics preset",
      initial,
      remove,
      exists: (name) =>
        hosted
          ? profileItems().some((item) => item.name === name)
          : nativeProfiles.has(name),
      commit: (name, action) => {
        if (generation !== graphicsGeneration || pending || !nativeState)
          return;
        if (hosted) return profileCommand(action, name);
        if (remove) nativeProfiles.delete(name);
        else
          nativeProfiles.set(name, {
            ...currentNativeValues(),
            preset: nativeState.preset,
          });
        values.nativeProfiles = [...nativeProfiles];
        save();
        refreshSaved();
      },
    });
  }
  $("nativeSave").onclick = () => editGraphics(false);
  $("nativeDelete").onclick = () => editGraphics(true);
  // A modal dialog leaves the renderer and profile polling running. Never
  // apply a decision to another avatar or a refreshed settings snapshot.
  function confirmPreference(title, message, action) {
    if ($("prefConfirm")) return Promise.resolve(false);
    const key = hostKey(),
      snapshot = nativeState,
      category = page,
      profile = inventoryProfile;
    return new Promise((resolve) => {
      const dialog = node("dialog", "");
      dialog.id = "prefConfirm";
      dialog.className = "cypherPresetDialog";
      dialog.setAttribute("role", "alertdialog");
      const heading = node("h2", title);
      heading.id = "prefConfirmTitle";
      const text = node("p", message);
      text.id = "prefConfirmText";
      dialog.setAttribute("aria-labelledby", heading.id);
      dialog.setAttribute("aria-describedby", text.id);
      const form = node("form", ""),
        cancel = node("button", "Cancel"),
        apply = node("button", action);
      cancel.type = apply.type = "button";
      cancel.autofocus = true;
      cancel.onclick = () => dialog.close();
      apply.className = "primary";
      apply.onclick = () => dialog.close("accept");
      form.append(text, cancel, apply);
      dialog.append(heading, form);
      dialog.onclose = () => {
        dialog.remove();
        resolve(
          dialog.returnValue === "accept" &&
            key === hostKey() &&
            nativeState === snapshot &&
            page === category &&
            inventoryProfile === profile &&
            !prefs.hidden,
        );
      };
      (document.fullscreenElement || document.body).append(dialog);
      dialog.showModal();
      cancel.focus({ preventScroll: true });
    });
  }
  function allowLevel(index) {
    return (
      index !== 4 ||
      (nativeState?.can_deluxe &&
        confirmPreference(
          "Enable Deluxe?",
          "Deluxe enables ray tracing. This can substantially reduce performance and use more video memory.",
          "Enable",
        ))
    );
  }
  savedProfile.onchange = async () => {
    const choice = savedProfile.value;
    if (hasProfiles() && choice.startsWith("host:")) {
      const item = profileItems().find((p) => p.name === choice.slice(5));
      if (!item || pending || (item.rt && !(await allowLevel(4))))
        return refreshSaved();
      await profileCommand("load", item.name, item.rt);
      return;
    }
    const profile = nativeProfiles.get(
      hasProfiles() ? choice.slice(6) : choice,
    );
    if (!profile || !nativeState || pending) {
      refreshSaved();
      return;
    }
    // Older browser presets and custom levels have no built-in index.
    const level = profile.preset;
    if (
      Number.isInteger(level) &&
      levelNames[level] &&
      level !== nativeState.preset
    ) {
      if (!(await allowLevel(level))) return refreshSaved();
      const generation = graphicsGeneration;
      if (
        !(await changeGraphics({ preset: level })) ||
        generation !== graphicsGeneration ||
        graphicsSession !== hostKey()
      )
        return;
    }
    // A level intentionally leaves settings like glow and frame rate alone.
    const changes = {};
    for (const [key, value] of Object.entries(currentNativeValues())) {
      if (value !== profile[key] && typeof profile[key] === typeof value)
        changes[key] = profile[key];
    }
    if (Object.keys(changes).length) changeGraphics({ changes });
    else refreshSaved();
  };
  for (const [index, title] of levelNames.entries()) {
    const button = node("button", title);
    button.type = "button";
    button.dataset.nativeLevel = index;
    button.onclick = async () => {
      if (await allowLevel(index)) changeGraphics({ preset: index });
    };
    $("nativeLevels").append(button);
  }
  function hostStatus(message, error = false) {
    const output = $("nativeGraphicsStatus");
    output.hidden = !message;
    output.classList.toggle("danger", error);
    output.textContent = message;
  }
  function renderNative() {
    const view = nativeState;
    const v = view?.values || {};
    const locked = (key) => {
      if (key.startsWith("rt_")) {
        if (!view?.can_deluxe || !v.shadow_quality) return true;
        if (key === "rt_enabled") return false;
        if (!v.rt_enabled) return true;
        if (key === "rt_shadow_lamps" || key === "rt_lamp_softness")
          return !v.rt_lights;
        if (key === "rt_gi_probes") return !v.rt_indirect;
        if (key === "rt_reflections") return !v.ssr;
      }
      if (
        key.startsWith("water_") &&
        key !== "water_reflections" &&
        key !== "water_enabled"
      )
        return !v.water_enabled;
      if (key.startsWith("dof_") && key !== "dof_enabled")
        return !v.dof_enabled;
      switch (key) {
        case "fsr_quality":
        case "fsr_sharpness":
          return v.antialiasing !== 7;
        case "render_scale_auto":
          return v.antialiasing === 7;
        case "render_scale_percent":
          return v.antialiasing === 7 || v.render_scale_auto;
        case "texture_budget_mb":
          return !!v.texture_budget_auto;
        case "typing_bubbles":
        case "chat_bubbles_hide_console":
          return !v.chat_bubbles;
        case "im_toast_seconds":
          return !v.toast_im && !v.toast_group_im;
        case "object_im_filter_scope":
        case "object_im_filter_allow_friends":
          return !v.object_im_filter_on;
        case "hover_tips_avatars":
          return !!v.hover_tips_enabled;
        case "hover_tips_land":
        case "hover_tips_all_objects":
          return !v.hover_tips_enabled;
        case "hover_tips_form":
          return (
            v.classic_hover_tips ||
            !(v.hover_tips_enabled || v.hover_tips_avatars)
          );
        case "hover_tips_group_titles":
        case "hover_tips_delay":
          return !(v.hover_tips_enabled || v.hover_tips_avatars);
        case "floating_text_background_opacity":
          return v.floating_text_background === "Off";
        case "lod_worn_original":
          return !v.lod_lighten;
        case "lod_worn_distance":
          return !v.lod_lighten || !v.lod_worn_original;
        case "avatar_physics_detail":
          return !v.avatar_physics;
        case "max_attachment_area":
          return v.max_complexity === 0;
        case "projector_shadow_limit":
          return !v.shadow_quality || !v.projector_shadows;
        case "ao_method":
          return !v.ssao;
        case "gtao_quality":
        case "screen_indirect_light":
          return !v.ssao || v.ao_method !== 1;
        case "screen_indirect_intensity":
          return !v.ssao || v.ao_method !== 1 || !v.screen_indirect_light;
        case "night_sky_hour":
        case "night_sky_gain":
        case "night_sky_milky_way":
          return v.night_sky !== "Real";
        case "planet_radius_km":
          return !v.planet_curvature;
        case "far_terrain_km":
        case "far_objects":
          return !v.far_terrain;
        case "normal_precision":
          return !v.ssr;
        case "motion_blur_strength":
          return !v.motion_blur_enabled;
        case "projector_shadows":
        case "contact_shadows":
        case "soft_shadows":
        case "shadow_intensity":
          return v.shadow_quality === 0;
        case "shadow_softness":
          return !v.shadow_quality || !v.soft_shadows;
        case "bloom_strength":
          return !v.bloom;
        case "sun_rays_strength":
          return !v.sun_rays;
        case "sharpen":
          return v.hdr_emissive === false || v.antialiasing === 7;
        case "exposure":
        case "tonemapper":
        case "tonemap_mix":
          return v.hdr_emissive === false;
        case "downloads_at_once":
          return v.download_connections !== "Custom";
        case "autotune_impostor_distance":
          return !v.autotune_by_distance;
        case "autotune_min_draw_distance":
          return v.autotune_strategy !== "AvatarsAndScene";
        case "fps_limit":
          return !v.fps_cap;
        case "third_person_follow_intensity":
          return !v.third_person_follow_joint;
        case "mouselook_iff_range":
          return !v.enable_mouselook || !v.mouselook_combat || !v.mouselook_iff;
        case "mouselook_iff":
          return !v.enable_mouselook || !v.mouselook_combat;
        case "mouselook_combat":
        case "show_avatar_in_mouselook":
        case "mouselook_follow_eyes":
        case "mouselook_alt_right_menu":
        case "wheel_exits_mouselook":
        case "show_interface_in_mouselook":
        case "show_mouselook_instructions":
          return v.enable_mouselook === false;
        case "name_tag_show_seconds":
          return !v.temporary_name_tags;
        case "tag_complexity_too_complex_only":
        case "tag_complexity_own":
          return !v.tag_complexity;
        case "display_name_notices":
        case "show_usernames":
        case "legacy_username_format":
          return v.use_display_names === false;
        case "tag_match":
        case "tag_mismatch":
          return !v.classic_name_tags;
        case "tag_friend":
          return (
            !v.relation_names && !(v.plates_friend_tint && !v.classic_name_tags)
          );
        case "tag_me":
        case "tag_muted":
        case "tag_linden":
          return !v.relation_names;
        case "contact_marker_anchor":
          return !v.contact_markers;
        case "plates_hover_expand":
        case "plates_friends_only_full":
        case "plates_friend_tint":
        case "plate_click":
        case "plate_shift_click":
        case "plate_ctrl_click":
          return !!v.classic_name_tags;
        case "ground_feet_while_moving":
        case "ground_feet_max_height":
          return !v.ground_avatar_feet;
        case "ground_sit_experimental_limbs":
          return !v.ground_sit_height;
        case "lookat_show_names":
        case "lookat_hide_own":
        case "lookat_lines":
          return !v.lookat_show_targets;
        case "lookat_max_distance":
          return !v.lookat_limit_distance;
        default:
          return false;
      }
    };
    const changed = new Set(hostChanges());
    for (const [key, el] of hostControls) {
      if (mirroredToggles.has(key)) {
        syncViewerToggle(key, el, changed.has(key), locked(key));
        continue;
      }
      if (key === "ui_scale") {
        syncViewerScale(changed.has(key));
        continue;
      }
      const row = el.closest(".prefRow");
      const value =
        key === "third_person_follow_joint" && v[key] === null ? "" : v[key];
      if (el.classList.contains("prefRgba")) {
        row.hidden = !(
          Array.isArray(value) &&
          value.length === 4 &&
          value.every((c) => Number.isInteger(c) && c >= 0 && c <= 255)
        );
        el.disabled = row.hidden || pending || locked(key);
        row.classList.toggle("modifiedSetting", changed.has(key));
        if (!row.hidden) {
          const [rgb, alpha] = el.elements;
          rgb.value =
            "#" +
            value
              .slice(0, 3)
              .map((c) => c.toString(16).padStart(2, "0"))
              .join("");
          alpha.value = value[3];
          alpha.oninput();
        }
        continue;
      }
      if (el.tagName === "FIELDSET") {
        row.hidden = !(
          Array.isArray(value) &&
          value.length === 3 &&
          value.every(Number.isFinite)
        );
        el.disabled = row.hidden || pending;
        row.classList.toggle("modifiedSetting", changed.has(key));
        if (!row.hidden)
          for (const [i, field] of Array.from(el.elements).entries())
            field.value = String(Number(value[i].toFixed(2)));
        continue;
      }
      row.hidden =
        el.tagName === "SELECT"
          ? !Array.from(el.options).some((o) => o.value === String(value))
          : el.type === "checkbox"
            ? typeof value !== "boolean"
            : !Number.isFinite(value);
      el.disabled = row.hidden || pending || locked(key);
      if (key === "double_click") {
        const supported = !row.hidden;
        row.hidden = !supported || groundDouble?.value !== "host";
        if (groundDouble)
          groundDouble.options[0].text = supported
            ? "Use viewer setting"
            : "Default (Nothing)";
      }
      if (key === "rt_enabled")
        row.querySelector("small").textContent = !view?.can_deluxe
          ? "This graphics card or driver has no ray tracing."
          : !v.shadow_quality
            ? "Enable shadows under Light first."
            : "Use ray tracing in place of shadow maps.";
      if (key === "download_connections") {
        el.querySelector('option[value="Adaptive"]').disabled =
          !!view?.download_limited;
        const help = row.querySelector("small");
        help.dataset.help ??= help.textContent;
        help.textContent =
          help.dataset.help +
          (view?.download_limited
            ? " This host limits simultaneous downloads to 24."
            : "");
      }
      if (key === "downloads_at_once") {
        el.max = Number.isInteger(view?.download_max)
          ? Math.min(192, view.download_max)
          : 192;
        row.hidden ||= v.download_connections !== "Custom";
      }
      if (key === "floating_text_background")
        el.querySelector('option[value="Hovered"]').disabled =
          !v.floating_text_hover_highlight;
      row.classList.toggle("modifiedSetting", changed.has(key));
      if (row.hidden) continue;
      if (el.type === "checkbox") el.checked = value;
      else {
        if (key === "camera_fov")
          el.value = Math.round((value * 180) / Math.PI);
        else if (key === "max_complexity")
          el.value =
            value === 0
              ? 101
              : 1 +
                Math.round(
                  (99 * Math.log(value / 20000)) / Math.log(350000 / 20000),
                );
        else if (
          key === "texture_budget_mb" &&
          v.texture_budget_auto &&
          Number.isFinite(view.texture_budget_auto_mb)
        )
          el.value = view.texture_budget_auto_mb;
        else el.value = value;
        el.oninput?.();
        if (key === "texture_budget_mb" && v.texture_budget_auto) {
          el.hidden = true;
          el.nextElementSibling.textContent = Number.isFinite(
            view.texture_budget_auto_mb,
          )
            ? view.texture_budget_auto_mb.toLocaleString() + " MB"
            : "Auto";
        } else if (key === "texture_budget_mb") el.hidden = false;
        if (key === "max_complexity")
          el.nextElementSibling.textContent = value
            ? value.toLocaleString()
            : "Unlimited";
      }
    }
    for (const [key, el] of styleChoices) {
      const row = el.closest(".prefRow");
      row.hidden = typeof v[key] !== "boolean";
      el.disabled = row.hidden || pending || locked(key);
      if (!row.hidden) el.value = String(v[key]);
      row.classList.toggle("modifiedSetting", changed.has(key));
    }
    syncQuick();
    syncWorldFilters();
    syncTuning();
    for (const group of hostGroups)
      group.toggleAttribute(
        "data-unavailable",
        !group.querySelector(".prefRow:not([hidden])"),
      );
    for (const [button, sections] of optionalPages) {
      button.disabled = !sections.some(
        (group) => !group.hasAttribute("data-unavailable"),
      );
      button.title = button.disabled
        ? "Connect a supported desktop viewer to adjust these settings."
        : "";
    }
    plateNote.textContent = [
      v.classic_name_tags &&
        "These options apply to name plates. Classic name tags stay unchanged.",
      v.reduce_motion &&
        "Reduce animations is on. Plates stay still and the counter appears without effects.",
    ]
      .filter(Boolean)
      .join(" ");
    plateNote.hidden = !plateNote.textContent;
    $("prefPrivacyMissing").toggleAttribute(
      "data-unavailable",
      privacyGroups.some((g) => !g.hasAttribute("data-unavailable")),
    );
    $("nativeLevelRow").hidden = $("nativeProfiles").hidden = !view;
    $("nativeConnection").hidden = !!view;
    $("nativeRetry").hidden = !graphicsSession || pending;
    $("nativeGraphicsInfo").textContent = view
      ? [
          view.gpu,
          view.dedicated_mb > 0 ? view.dedicated_mb + " MiB" : "",
          current.status.avatar,
        ]
          .filter(Boolean)
          .join(" · ")
      : pending
        ? "Reading the viewer’s graphics settings…"
        : graphicsSession
          ? "The host did not return the viewer’s graphics settings."
          : "Connect an avatar to the desktop viewer on the host to adjust its graphics. Rendering controls how the viewport reaches this device.";
    if (!view) return;
    for (const button of $("nativeLevels").children) {
      const level = Number(button.dataset.nativeLevel);
      const blocked = level === 4 && !view.can_deluxe;
      button.disabled = pending || blocked;
      button.title = blocked ? "Ray tracing is unavailable on this host." : "";
      button.setAttribute("aria-pressed", String(view.preset === level));
    }
    const recommendation = levelNames[view.recommended];
    $("nativeRecommendation").textContent = [
      levelNames[view.preset] ? "" : "Custom",
      recommendation ? "Recommended · " + recommendation : "",
    ]
      .filter(Boolean)
      .join(" · ");
    savedProfile.disabled = $("nativeSave").disabled = pending;
    refreshSaved();
  }
  // Input handlers need the last acknowledged settings even while Preferences
  // refreshes the same profile. Never reuse them for another login.
  let confirmedValues;
  window.cypherHostSetting = (key) =>
    graphicsSession === hostKey() ? confirmedValues?.[key] : undefined;
  function publishHostSettings(values) {
    confirmedValues = values;
    document.dispatchEvent(new Event("cypher-host-settings"));
  }
  // The World menu can change viewer settings while either preferences
  // window is open. Coalesce those reads behind an in-flight edit and
  // keep the visible page in place while its values refresh.
  let refreshQueued = false;
  document.addEventListener("cypher-native-settings-changed", () => {
    if (pending) refreshQueued = true;
    else loadGraphics(true, true);
  });
  function refreshAfterEdit() {
    if (!refreshQueued) return;
    refreshQueued = false;
    loadGraphics(true, true);
  }
  async function loadGraphics(force = false, keepPage = false) {
    const key = hostKey();
    if (!force && key === graphicsSession) return;
    if (pending && key === graphicsSession) return;
    const generation = ++graphicsGeneration;
    if (graphicsSession !== key) {
      publishHostSettings(undefined);
      keepPage = false;
      refreshQueued = false;
    }
    graphicsSession = key;
    if (!keepPage) nativeState = null;
    pending = !!key;
    dismissUndo();
    hostStatus("");
    renderNative();
    redraw();
    if (!key) return;
    try {
      const response = await command("graphics");
      if (generation !== graphicsGeneration || key !== hostKey()) return;
      acceptGraphics(response);
    } catch (error) {
      if (generation === graphicsGeneration) hostStatus(error.message, true);
    } finally {
      if (generation === graphicsGeneration) {
        pending = false;
        renderNative();
        redraw();
        refreshAfterEdit();
      }
    }
  }
  function acceptGraphics(response) {
    if (
      !response?.values ||
      ![...hostControls.keys()].some((k) => Object.hasOwn(response.values, k))
    )
      throw Error("No compatible graphics settings returned.");
    nativeState = { ...response, defaults: response.defaults || {} };
    publishHostSettings(nativeState.values);
  }
  async function changeGraphics(payload, allowUndo = false, localRows = []) {
    if (pending || !nativeState || hostKey() !== graphicsSession) {
      renderNative();
      return;
    }
    if (
      payload.changes?.rt_enabled &&
      !nativeState.values.rt_enabled &&
      (!nativeState.can_deluxe ||
        !(await confirmPreference(
          "Enable ray tracing?",
          "Ray tracing uses additional video memory and may reduce frame rate.",
          "Enable",
        )))
    ) {
      renderNative();
      return;
    }
    const generation = graphicsGeneration;
    const before = allowUndo
      ? Object.fromEntries(
          Object.keys(payload.changes).map((k) => [k, nativeState.values[k]]),
        )
      : null;
    const localBefore = localRows.map(([el]) => [el, read(el)]);
    dismissUndo();
    pending = true;
    for (const el of prefs.querySelectorAll(
      "[data-native],#nativeLevelGroup :is(button,select),#prefsResetPage",
    ))
      el.disabled = true;
    for (const control of quickPrefs.querySelectorAll(
      "input,#quickNameTags,#quickHeightApply",
    ))
      control.disabled = true;
    hostStatus("Applying viewer settings…");
    syncWorldFilters();
    try {
      const response = await command("graphics", payload);
      if (generation !== graphicsGeneration || hostKey() !== graphicsSession)
        return;
      acceptGraphics(response);
      if (
        payload.changes &&
        Object.keys(payload.changes).some((key) =>
          [
            "show_balance",
            "quickjump",
            "hover_tips_enabled",
            "hover_tips_land",
            "hover_tips_all_objects",
          ].includes(key),
        )
      )
        document.dispatchEvent(new Event("cypher-viewer-refresh"));
      if (
        (payload.changes?.camera_preset ||
          payload.changes?.camera_offset ||
          payload.changes?.camera_focus_offset) &&
        graphics.mode === "native"
      )
        monitor.camera?.("preset", response.values.camera_preset);
      hostStatus("");
      if (localRows.length) apply(localRows);
      if (allowUndo) {
        nativeUndo = before;
        undo = localBefore;
        $("prefUndo").hidden = false;
        $("prefHint").textContent = "Viewer settings reset";
        undoTimer = setTimeout(dismissUndo, 8000);
      }
      return true;
    } catch (error) {
      if (generation === graphicsGeneration) hostStatus(error.message, true);
    } finally {
      if (generation === graphicsGeneration) {
        pending = false;
        renderNative();
        updateCounts();
        if (page === "modified" || query.value) redraw();
        refreshAfterEdit();
      }
    }
  }
  window.cypherCameraPreset = async (preset) => {
    if (graphics.mode === "preview" || !hostKey()) {
      monitor.camera?.("preset", preset);
      return;
    }
    const key = hostKey();
    if (key !== graphicsSession || !nativeState) await loadGraphics(true);
    if (key !== hostKey()) return;
    if (!nativeState?.values?.camera_preset)
      throw Error("Camera presets are unavailable for this viewer.");
    if (!(await changeGraphics({ changes: { camera_preset: preset } })))
      throw Error(
        $("nativeGraphicsStatus").textContent || "The camera is busy.",
      );
  };
  $("nativeRetry").onclick = () => loadGraphics(true);
  document.addEventListener("cypher-profile", () => {
    loadGraphics();
    if (inventoryProfile !== selected) readInventorySettings();
  });

  // ui/options/pages/inventory.rs shares sorting with the explorer. Only
  // web-supported fields are offered, and selecting an order sets both
  // the active column and direction together, as in the viewer.
  let inventoryProfile;
  function readInventorySettings() {
    document.dispatchEvent(
      new CustomEvent("cypher-inventory-read", {
        detail: { profile: selected },
      }),
    );
  }
  function changeInventory(elements) {
    const patch = {};
    for (const el of elements) {
      const key = el.dataset.inventory;
      if (!key) continue;
      if (key === "sort") {
        const [order, direction] = el.value.split(":");
        patch.order = order;
        patch.reverse = direction === "desc";
      } else patch[key] = key === "tile" ? Number(el.value) : read(el);
    }
    if (Object.keys(patch).length)
      document.dispatchEvent(
        new CustomEvent("cypher-inventory-apply", {
          detail: { profile: selected, ...patch },
        }),
      );
  }
  document.addEventListener("cypher-inventory-state", ({ detail }) => {
    if (!detail || detail.profile !== selected) return;
    if (inventoryProfile !== detail.profile) {
      if (undo?.some(([el]) => el.dataset.inventory)) dismissUndo();
      inventoryProfile = detail.profile;
    }
    for (const el of inventoryControls) {
      const key = el.dataset.inventory;
      const value =
        key === "sort"
          ? detail.order + (detail.reverse ? ":desc" : "")
          : key === "tile"
            ? String(detail.tile)
            : detail[key];
      set(el, value);
    }
    const view = $("prefsInvView").value;
    $("prefsInvGroup").disabled = view !== "list";
    $("prefsInvTile").disabled = !["gallery", "combination"].includes(view);
    updateCounts();
    if (!prefs.hidden && (page === "modified" || query.value)) redraw();
  });

  let page = "graphics";
  const tabs = new Map();
  const changed = (el) => !el.dataset.native && read(el) !== defaults.get(el);
  const sectionOf = (el) => el.closest("[data-settings]").dataset.settings;
  function updateCounts() {
    const changes = controls.filter(changed);
    const nativeCount = hostChanges().length;
    for (const button of pages) {
      const key = button.dataset.prefPage;
      const count =
        key === "modified"
          ? changes.length + nativeCount
          : changes.filter((el) => sectionOf(el) === key).length +
            hostChanges(key).length;
      const badge = button.querySelector("b");
      badge.hidden = !count;
      badge.textContent = String(count);
    }
    for (const el of controls) {
      const row = el.closest(".prefRow");
      if (el.dataset.slot === "2" || el.dataset.native) continue;
      row.classList.toggle(
        "modifiedSetting",
        changed(el) ||
          (el.dataset.slot === "1" && changed(el.nextElementSibling)),
      );
    }
    $("prefsResetAll").disabled = !changes.length;
    $("prefsResetPage").disabled =
      pending ||
      (!hostChanges(page).length &&
        !changes.some((el) => sectionOf(el) === page));
  }
  function navigate(key, tab) {
    cancelBinding();
    query.value = "";
    page = key;
    if (tab) tabs.set(page, tab);
    redraw();
    const active = $("prefPages").querySelector('[aria-current="page"]');
    active?.scrollIntoView({ block: "nearest", inline: "nearest" });
    $("windowBody-prefs").scrollTop = 0;
  }
  function redraw() {
    const terms = query.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const searching = terms.length > 0;
    const different = page === "modified" && !searching;
    activity.toggleAttribute("data-unavailable", $("diagnostics").hidden);
    const subpages = [
      ...new Set(
        groups
          .filter(
            (g) =>
              g.dataset.settings === page &&
              !g.hasAttribute("data-unavailable"),
          )
          .map((g) => g.dataset.subpage)
          .filter(Boolean),
      ),
    ];
    const selected = subpages.includes(tabs.get(page))
      ? tabs.get(page)
      : subpages[0];
    $("prefTitle").textContent = searching ? "Search results" : title(page);
    $("prefAbout").textContent = searching ? "" : about[page];
    const refocus = $("prefTabs").contains(document.activeElement);
    $("prefTabs").replaceChildren();
    if (!searching && subpages.length)
      for (const tab of subpages) {
        const b = node("button", tab);
        b.type = "button";
        b.setAttribute("aria-pressed", String(tab === selected));
        b.tabIndex = tab === selected ? 0 : -1;
        b.onclick = () => navigate(page, tab);
        $("prefTabs").append(b);
      }
    const found = new Set();
    for (const g of groups) {
      const { settings: key, subpage } = g.dataset;
      if (g.hasAttribute("data-unavailable")) {
        g.hidden = true;
        continue;
      }
      const h = g.querySelector("h3");
      h.dataset.label ??= h.textContent;
      const prefix = [title(key), subpage, h.dataset.label]
        .filter(Boolean)
        .join(" · ");
      h.textContent = searching || different ? prefix : h.dataset.label;
      const rows = [...g.querySelectorAll(".prefRow")];
      for (const row of rows) {
        const words = (
          prefix +
          " " +
          row.textContent +
          " " +
          (row.dataset.terms || "")
        ).toLowerCase();
        row.classList.toggle(
          "prefFiltered",
          different
            ? row.classList.contains("styleMirror") ||
                !row.classList.contains("modifiedSetting")
            : !terms.every((term) => words.includes(term)),
        );
      }
      const matches = rows.some(
        (r) =>
          !r.hidden &&
          !r.classList.contains("prefFiltered") &&
          !r.closest("form[hidden]"),
      );
      g.hidden = searching
        ? !matches &&
          (rows.length > 0 ||
            !terms.every((t) =>
              (prefix + " " + g.textContent).toLowerCase().includes(t),
            ))
        : different
          ? !matches
          : key !== page || (!!subpage && subpage !== selected);
      if (!g.hidden) found.add(key);
    }
    for (const b of pages) {
      const key = b.dataset.prefPage;
      b.hidden = searching && !found.has(key);
      b.tabIndex = searching || key === page ? 0 : -1;
      if (key === page && !searching) b.setAttribute("aria-current", "page");
      else b.removeAttribute("aria-current");
    }
    for (const heading of $("prefPages").querySelectorAll("h3"))
      heading.hidden = searching;
    $("prefEmpty").hidden = found.size !== 0;
    $("prefEmpty").textContent = searching
      ? "No matching settings."
      : "No modified settings.";
    $("prefsResetPage").hidden =
      searching ||
      different ||
      (!controls.some((el) => sectionOf(el) === page) &&
        !hostGroups.some(
          (g) =>
            g.dataset.settings === page && !g.hasAttribute("data-unavailable"),
        ));
    $("prefsResetPage").title = $("prefsResetPage").querySelector(
      "span",
    ).textContent = "Reset " + title(page) + "…";
    $("prefBody").scrollTop = 0;
    const selectedTab = $("prefTabs").querySelector("[aria-pressed=true]");
    if (refocus) selectedTab?.focus({ preventScroll: true });
    if (selectedTab) revealInStrip(selectedTab);
    updateCounts();
  }
  function revealInStrip(button) {
    const strip = button.parentElement;
    if (strip.scrollWidth <= strip.clientWidth) return;
    // Reserve room for the resize handles and the keyboard focus ring.
    const gap = Math.min(
      8,
      Math.max(0, (strip.clientWidth - button.offsetWidth) / 2),
    );
    const left = button.offsetLeft - gap;
    const right = button.offsetLeft + button.offsetWidth + gap;
    if (button.offsetWidth >= strip.clientWidth || left < strip.scrollLeft)
      strip.scrollLeft = left;
    else if (right > strip.scrollLeft + strip.clientWidth)
      strip.scrollLeft = right - strip.clientWidth;
  }
  // Keep a single Tab stop per navigation group. Replacing the tab buttons
  // during a settings refresh must not send the next key back to the world.
  const navigationSize = new ResizeObserver((entries) => {
    for (const { target } of entries) {
      const selected = target.querySelector(
        "[aria-current=page],[aria-pressed=true]",
      );
      if (selected) revealInStrip(selected);
    }
  });
  for (const strip of [$("prefPages"), $("prefTabs")]) {
    navigationSize.observe(strip);
    strip.onkeydown = (e) => {
      if (
        e.altKey ||
        e.ctrlKey ||
        e.metaKey ||
        e.shiftKey ||
        e.defaultPrevented
      )
        return;
      const items = [
        ...strip.querySelectorAll("button:not([hidden],:disabled)"),
      ];
      const i = items.indexOf(e.target);
      if (i < 0) return;
      const to = {
        ArrowDown: i + 1,
        ArrowRight: i + 1,
        ArrowLeft: i - 1,
        ArrowUp: i - 1,
        Home: 0,
        End: items.length - 1,
      }[e.key];
      if (!Number.isInteger(to)) return;
      e.preventDefault();
      e.stopPropagation();
      const next = items[(to + items.length) % items.length];
      next.focus({ preventScroll: true });
      next.click();
    };
    strip.addEventListener(
      "wheel",
      (e) => {
        if (
          e.ctrlKey ||
          e.shiftKey ||
          e.deltaX ||
          strip.scrollWidth <= strip.clientWidth
        )
          return;
        const before = strip.scrollLeft;
        strip.scrollLeft +=
          e.deltaY *
          (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? strip.clientWidth : 1);
        if (strip.scrollLeft !== before) e.preventDefault();
      },
      { passive: false },
    );
  }
  for (const b of pages) b.onclick = () => navigate(b.dataset.prefPage);
  for (const b of prefs.querySelectorAll("[data-pref-jump]"))
    b.onclick = () =>
      navigate(
        b.dataset.prefJump,
        b.dataset.prefTab ??
          (b.dataset.prefJump === "system" ? "Installation" : undefined),
      );
  query.oninput = redraw;
  query.onkeydown = (e) => {
    if (e.isComposing) return;
    if (e.key === "ArrowDown" || e.key === "Enter") {
      const active =
        $("prefPages").querySelector("[aria-current=page]") ||
        $("prefPages").querySelector("button:not([hidden],:disabled)");
      if (active) {
        e.preventDefault();
        active.focus();
        if (e.key === "Enter") active.click();
      }
      return;
    }
    if (e.key !== "Escape") return;
    e.preventDefault();
    if (query.value) {
      query.value = "";
      redraw();
    } else $("donePrefs").click();
  };
  document.addEventListener("cypher-preferences", (e) => {
    cancelBinding();
    if (!e.detail.open) {
      $("prefConfirm")?.close();
      return;
    }
    readInventorySettings();
    loadGraphics(true);
    customize.hidden = !document.body.classList.contains("worldActive");
    if (e.detail.page === "layout") navigate("layout", "Bars and windows");
    else if (e.detail.page === "graphics") navigate("graphics", "Quality");
    else if (e.detail.page === "camera") navigate("camera", "Viewpoint");
    else if (e.detail.page === "inventory") navigate("inventory");
    else if (e.detail.page === "performance") {
      navigate("system", "Performance");
      if (!hostKey()) $("diagnostics").open = true;
    } else navigate(page);
    // Do not automatically open a phone’s software keyboard over the settings.
    if (!matchMedia("(pointer: coarse)").matches)
      query.focus({ preventScroll: true });
  });
  for (const id of ["prefsResetWindows", "prefsLayoutReset"])
    $(id).onclick = async () => {
      if (
        await confirmPreference(
          "Reset windows",
          "Restore the default position and size of every window?",
          "Reset",
        )
      )
        document.dispatchEvent(new Event("cypher-reset-windows"));
    };
  $("prefsResetCamera").onclick = () => {
    const preset = window.cypherHostSetting("camera_preset");
    if (
      graphics.mode === "native" &&
      preset &&
      window.cypherHostSetting("camera_offset")
    ) {
      changeGraphics({
        changes: { camera_preset: preset === "Custom" ? "Rear" : preset },
      });
      return;
    }
    document.dispatchEvent(new Event("cypher-reset-camera"));
  };

  const preset = $("prefsPreset");
  const graphicsControls = controls.filter(
    (el) => sectionOf(el) === "rendering",
  );
  const presets = new Map();
  if (Array.isArray(values.presets))
    for (const item of values.presets) {
      if (
        Array.isArray(item) &&
        typeof item[0] === "string" &&
        item[1] &&
        typeof item[1] === "object"
      )
        presets.set(...item.slice(0, 2));
    }
  function updatePreset() {
    preset.value = "";
    for (const [name, group] of presets)
      if (graphicsControls.every((el) => group[el.id] === read(el))) {
        preset.value = name;
        break;
      }
    $("prefsDelete").disabled = !preset.value;
  }
  function listPresets() {
    preset.options.length = 1;
    for (const name of presets.keys()) preset.add(new Option(name, name));
    updatePreset();
  }
  listPresets();
  function editRendering(remove) {
    if (remove && !preset.value) return;
    window.cypherEditPreset({
      kind: "rendering preset",
      initial: preset.value,
      remove,
      exists: (name) => presets.has(name),
      commit: (name) => {
        if (remove) presets.delete(name);
        else
          presets.set(
            name,
            Object.fromEntries(graphicsControls.map((el) => [el.id, read(el)])),
          );
        values.presets = [...presets];
        save();
        listPresets();
        if (!remove) preset.value = name;
      },
    });
  }
  $("prefsSave").onclick = () => editRendering(false);
  $("prefsDelete").onclick = () => editRendering(true);
  preset.onchange = () => {
    const group = presets.get(preset.value);
    if (!group) {
      updatePreset();
      return;
    }
    dismissUndo();
    apply(graphicsControls.map((el) => [el, group[el.id]]));
  };

  function dismissUndo() {
    clearTimeout(undoTimer);
    $("prefUndo").hidden = true;
    $("prefHint").textContent = "Changes apply immediately";
    undo = null;
    undoQuality = null;
    nativeUndo = null;
  }
  function apply(entries) {
    for (const [el, value] of entries) {
      if (value === read(el)) continue;
      set(el, value);
      // Existing graphics / motion listeners already own their persistence.
      el.onchange?.();
    }
    changeInventory(entries.map(([el]) => el));
    updateBindings();
    persist();
    redraw();
  }
  function persist() {
    syncBuildSettings();
    for (const el of controls)
      if (!el.dataset.native && !existing.has(el.id)) {
        if (changed(el)) values[el.id] = read(el);
        else delete values[el.id];
      }
    save();
    applyAppearance();
    updatePreset();
    updateCounts();
    document.dispatchEvent(new Event("cypher-input-settings"));
  }
  prefs.addEventListener("input", (e) => {
    if (defaults.has(e.target)) applyAppearance();
  });
  prefs.addEventListener("change", (e) => {
    if (!defaults.has(e.target)) return;
    if (e.target.dataset.native) {
      const value =
        e.target === uiScale ? uiScale.valueAsNumber / 100 : e.target.checked;
      changeGraphics({ changes: { [e.target.dataset.native]: value } });
      return;
    }
    dismissUndo();
    if (e.target.dataset.action) updateBindings();
    if (e.target.dataset.inventory) changeInventory([e.target]);
    persist();
    if (page === "modified" || query.value) redraw();
  });
  async function reset(all) {
    const candidates = controls.filter(
      (el) => changed(el) && (all || sectionOf(el) === page),
    );
    if (
      !candidates.length ||
      !(await confirmPreference(
        all ? "Reset everything" : "Reset " + title(page),
        all
          ? "Reset all browser preferences? Saved presets and host settings are kept."
          : "Reset " + title(page) + " to its defaults?",
        "Reset",
      ))
    )
      return;
    dismissUndo();
    undo = candidates.map((el) => [el, read(el)]);
    // Changing the renderer also switches which quality the selector edits.
    // Restore both choices before the ordinary fields during Undo.
    if (all || page === "rendering") undoQuality = graphics.resetQuality();
    apply(candidates.map((el) => [el, defaults.get(el)]));
    $("prefUndo").hidden = false;
    $("prefHint").textContent = "Settings reset";
    undoTimer = setTimeout(dismissUndo, 8000);
  }
  $("prefUndo").onclick = () => {
    if (nativeUndo) changeGraphics({ changes: nativeUndo }, false, undo || []);
    else if (undo) {
      undoQuality?.();
      apply(undo);
    }
    dismissUndo();
  };
  $("prefsResetAll").onclick = () => reset(true);
  $("prefsResetPage").onclick = async () => {
    if (!hostChanges(page).length) {
      reset(false);
      return;
    }
    if (
      !nativeState ||
      pending ||
      !(await confirmPreference(
        "Reset " + title(page),
        "Restore the default " +
          title(page) +
          " settings on this host viewer and in this browser?",
        "Reset",
      ))
    )
      return;
    const changes = Object.fromEntries(
      hostChanges(page).map((key) => [key, nativeState.defaults[key]]),
    );
    const localRows = controls
      .filter((el) => sectionOf(el) === page && changed(el))
      .map((el) => [el, defaults.get(el)]);
    changeGraphics({ changes }, true, localRows);
  };
  // The remote shell can return to the account screen without reloading.
  // Apply startup choices once on entering the world, never on state polls.
  let attached = false;
  function startup() {
    const active = document.body.classList.contains("worldActive");
    if (attached === active) return;
    attached = active;
    if (!active) return;
    if ($("prefsStartupMap").checked && $("window-minimap"))
      openTool("minimap");
    if ($("prefsStartupChat").checked) openTool("messages");
    if ($("prefsStartupPerformance").checked && !preferences)
      showPreferences(true, "performance");
  }
  new MutationObserver(startup).observe(document.body, {
    attributes: true,
    attributeFilter: ["class"],
  });
  startup();
  renderNative();
  if (current?.status) loadGraphics();
  readInventorySettings();
  rain($("prefsRain"));
  redraw();
})();
