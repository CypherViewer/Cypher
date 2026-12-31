"use strict";

// ui/toolbar/editor.rs. Reparent the actual controls between all four bars
// so keyboard bindings, disabled states and click handlers survive
// reordering. A menu tile invokes its source, never a stored command string.
(() => {
  const byId = (id) => document.getElementById(id);
  const dock = byId("tabs"),
    editor = byId("toolbarButtons");
  if (!dock || !editor) return;
  const menu = byId("nativeCommands"),
    session = byId("sessionTools");
  const edges = ["bottom", "left", "right", "top"];
  const docks = { bottom: dock };
  const vertical = (edge) => edge === "left" || edge === "right";
  const barName = (edge) =>
    edge[0].toUpperCase() +
    edge.slice(1) +
    (edge === "bottom" ? " dock" : " toolbar");
  for (const edge of edges) {
    const bar = (docks[edge] ??= document.createElement("nav"));
    bar.dataset.toolDock = edge;
    if (bar !== dock) {
      bar.id = "dock-" + edge;
      bar.className = "edgeDock";
      bar.setAttribute("aria-label", barName(edge));
      bar.hidden = true;
      byId("workspace").append(bar);
    }
  }
  const actions = new Map(),
    defaults = [];
  const groups = [
    ["Avatar and movement", "move appearance sitMenu stand sit movelock ao"],
    ["Communication", "people gestures chat messages profile groups blocked"],
    [
      "World and travel",
      "search map minimap places home area experiences favorites history region land set-home environment lighting weather worldlook",
    ],
    ["Creation and content", "folders takeStill photo director"],
    ["Interface and camera", "prefs camera mouselook toolbar quickprefs"],
    ["Advanced tools", "openPerformance account pathing scene"],
    ["Help", "about"],
  ];
  const groupOf = (id) =>
    groups.find(([_, ids]) => ids.split(" ").includes(id))?.[0] ||
    "Advanced tools";
  const keys = {
    moveToggle: "move",
    cameraToggle: "camera",
    mouselookToggle: "mouselook",
    settings: "prefs",
    openPlaces: "places",
  };
  const element = (tag, label) => {
    const node = document.createElement(tag);
    if (label) node.textContent = label;
    if (tag === "button") node.type = "button";
    return node;
  };
  const clean = (str) => str.trim().replace(/\s+/g, " ");
  const shortcut = (id) =>
    window.cypherBindingLabel?.(id)?.split(" / ")[0] || "";
  editor.innerHTML = `
    <div class="dockControls" id="dockLibrary">
      <label>Selected interface<select id="dockPreset" aria-label="Selected interface"></select></label>
      <span id="dockModified" hidden>Unsaved changes</span>
      <button id="dockReload">Revert</button>
      <button id="dockSave">Save</button>
      <button id="dockSaveAs" title="Save this layout on this device for this avatar">Save as…</button>
      <button id="dockDelete">Delete</button>
    </div>
    <div class="dockControls">
      <label><input id="dockLock" type="checkbox"> Lock the bars</label>
      <button id="dockUndo" title="Undo (Ctrl+Z)">Undo</button>
      <button id="dockRedo" title="Redo (Ctrl+Y)">Redo</button>
      <button id="dockClear">Clear all</button>
      <button id="dockReset">Reset to defaults</button>
    </div>
    <p id="dockHint">Drag buttons or menu entries to the bottom dock. Drop a button back here to remove it. Right-click any button to change its appearance.</p>
    <div class="dockControls">
      <input id="dockSearch" type="search" aria-label="Filter commands">
      <select id="dockCategory" aria-label="Category"><option value="">All categories</option></select>
      <button id="dockMain" aria-pressed="true">Main</button>
      <button id="dockAdvanced" aria-pressed="false">Advanced</button>
    </div>
    <div id="dockTiles"></div>
    <div class="dockControls">
      <select id="dockBar" aria-label="Toolbar to edit"></select>
      <label><input id="dockVisible" type="checkbox">Visible</label>
      <select id="dockMode" aria-label="Default display of buttons">
        <option value="icons">Icons</option><option value="both">Icons and text</option><option value="text">Text</option>
      </select>
      <select id="dockSize" aria-label="Button size">
        <option value="auto">Fitted</option><option value="fixed">Fixed</option><option value="fill">Fill</option>
      </select>
      <select id="dockAlign" aria-label="Alignment">
        <option value="start">Start</option><option value="center">Center</option><option value="end">End</option>
      </select>
    </div>
    <div class="dockControls" id="dockEdit">
      <select id="dockButton" aria-label="Edit button"></select>
      <select id="dockDisplay" aria-label="Button display">
        <option value="">Bar default</option><option value="icons">Icon only</option><option value="both">Icon and label</option><option value="text">Label only</option>
      </select>
      <select id="dockMoveTo" aria-label="Move button to toolbar"></select>
      <button id="dockPrev">Move left</button><button id="dockNext">Move right</button>
      <button id="dockRemove">Remove button</button>
    </div>
    <div class="dockControls" id="dockAppearance">
      <label>Change icon <select id="dockIcon" aria-label="Button icon"><option value="">Default icon</option></select></label>
      <button id="dockRestoreButton">Reset button</button>
      <button id="dockLayout">Bar scale…</button>
    </div>
    <span id="dockStatus" role="status"></span>`;
  const tiles = byId("dockTiles"),
    filter = byId("dockSearch"),
    category = byId("dockCategory"),
    picker = byId("dockButton"),
    display = byId("dockDisplay");
  for (const [name] of groups) category.add(new Option(name, name));
  const barChoice = byId("dockBar"),
    moveTo = byId("dockMoveTo"),
    iconChoice = byId("dockIcon");
  for (const edge of edges) {
    barChoice.add(new Option(barName(edge), edge));
    moveTo.add(new Option("Move to " + barName(edge).toLowerCase(), edge));
  }
  const icons = new Map();
  for (const template of document.querySelectorAll(
    'template[id^="floater-"]',
  )) {
    const svg = template.content.querySelector("svg");
    if (!svg) continue;
    const key = template.id.slice(8);
    icons.set(key, svg);
    iconChoice.add(new Option(key.replaceAll("-", " "), key));
  }
  const controls = {
    mode: byId("dockMode"),
    size: byId("dockSize"),
    align: byId("dockAlign"),
  };
  const emptyBar = (edge) => ({
    order: edge === "bottom" ? [...defaults] : [],
    mode: "icons",
    size: "fixed",
    align: edge === "top" ? "start" : "center",
    visible: true,
  });
  const blank = () => ({
    ...emptyBar("bottom"),
    extra: Object.fromEntries(
      edges.slice(1).map((edge) => [edge, emptyBar(edge)]),
    ),
    individual: {},
    icons: {},
    source: "",
    locked: false,
  });
  const bar = (edge = barChoice.value, state = layout) =>
    edge === "bottom" ? state : state.extra[edge];
  const edgeOf = (id, state = layout) =>
    edges.find((edge) => bar(edge, state).order.includes(id));

  let layout = blank(),
    advanced = false,
    profile,
    dragging;
  const undo = [],
    redo = [];
  const label = (id) => actions.get(id)?.label || id;
  const storageKey = () => "cypher.toolbar.v1." + profile;
  const editorOpen = () => !!editor.getClientRects().length;
  const locked = () => layout.locked && !editorOpen();

  function register() {
    for (const b of dock.querySelectorAll(
      ":scope > button:not([data-pinned])",
    )) {
      const name = b.getAttribute("aria-label") || b.title || b.textContent;
      const id =
        b.dataset.tab ||
        keys[b.id] ||
        b.id ||
        clean(name).split(" ")[0].toLowerCase();
      if (!id) continue;
      if (!defaults.includes(id)) {
        defaults.push(id);
        layout.order.push(id);
      }
      if (actions.get(id)?.button === b) continue;
      const old = actions.get(id);
      if (old?.button.dataset.pinned) old.button.remove();
      actions.set(id, {
        button: b,
        label: clean(name).split(" (")[0],
        unavailable: b.disabled && !b.id && !b.dataset.tab,
        source: old?.source,
      });
      b.dataset.dockAction = id;
    }
    const sources = [
      ...menu.querySelectorAll("button[data-open]"),
      ...session.querySelectorAll("button[data-tab]"),
    ];
    for (const source of sources) {
      const id = source.dataset.open || source.dataset.tab;
      if (!id) continue;
      source.dataset.dockAction = id;
      if (!actions.has(id)) {
        const b = element("button");
        b.dataset.pinned = id;
        b.dataset.dockAction = id;
        const name =
          source.getAttribute("aria-label") ||
          source.title ||
          clean(source.textContent);
        b.title = name;
        b.setAttribute("aria-label", name);
        const icon =
          source.querySelector("svg") ||
          byId("window-" + id)?.querySelector(".floaterTitle svg");
        if (icon) b.append(icon.cloneNode(true));
        b.onclick = () => actions.get(id).source.click();
        actions.set(id, { button: b, label: name });
      }
      actions.get(id).source = source;
    }
  }

  // Fall back to the shipping layout on bad storage. A newly introduced
  // button appears once even on profiles with an older customized toolbar.
  function restore() {
    layout = blank();
    undo.length = redo.length = 0;
    let saved;
    try {
      saved = JSON.parse(localStorage.getItem(storageKey()));
    } catch {}
    layouts.clear();
    if (Array.isArray(saved?.layouts)) {
      for (const item of saved.layouts) {
        if (!Array.isArray(item) || item.length !== 2) continue;
        const [name, config] = item;
        if (
          typeof name !== "string" ||
          !name.trim() ||
          [...name].length > 63 ||
          /\p{Cc}/u.test(name) ||
          !Array.isArray(config?.order)
        )
          continue;
        layouts.set(name, normalized(config));
      }
    }
    if (!Array.isArray(saved?.order) || !Array.isArray(saved.known)) return;
    layout = normalized(saved);
    if (typeof saved.source === "string" && sourceLayout(saved.source))
      layout.source = saved.source;
    layout.locked = saved.locked === true;
    if (!layout.source)
      for (const id of defaults)
        if (!saved.known.includes(id) && !edgeOf(id)) layout.order.push(id);
  }
  function normalized(saved) {
    const result = blank();
    const seen = new Set();
    for (const edge of edges) {
      const source = edge === "bottom" ? saved : saved.extra?.[edge];
      const target = bar(edge, result);
      target.order = [];
      if (!Array.isArray(source?.order)) continue;
      for (const id of source.order) {
        if (!actions.has(id) || seen.has(id)) continue;
        seen.add(id);
        target.order.push(id);
      }
      target.visible = source.visible !== false;
      for (const [name, select] of Object.entries(controls))
        if ([...select.options].some((o) => o.value === source[name]))
          target[name] = source[name];
    }
    for (const id of seen) {
      if (["icons", "both", "text"].includes(saved.individual?.[id]))
        result.individual[id] = saved.individual[id];
      if (id !== "speak" && icons.has(saved.icons?.[id]))
        result.icons[id] = saved.icons[id];
    }
    return result;
  }
  // The bundled layouts in aurora-viewer/assets/toolbar name every bar.
  // Project them onto the commands present here. Identity, chat, clock,
  // media and notification controls already have their own fixed islands.
  // OldSchool and Legacy have the same supported buttons and sizing.
  const builtins = new Map([
    [
      "cypher",
      [
        "Cypher",
        {
          bottom:
            "speak people gestures appearance move camera mouselook photo director folders search places map minimap sitMenu ao movelock build-edit build-create land",
          top: "prefs",
        },
      ],
    ],
    [
      "old_school",
      [
        "Cypher OldSchool / Legacy",
        {
          bottom:
            "speak move camera people appearance search map minimap photo director folders ao prefs",
          left: "build-edit build-create land places",
        },
      ],
    ],
    [
      "photographer",
      [
        "Cypher Photographer",
        {
          bottom:
            "speak people gestures appearance move camera mouselook folders search places map minimap sitMenu ao movelock build-edit build-create land",
          left: "photo director",
          top: "prefs quickprefs environment",
        },
      ],
    ],
  ]);
  const layouts = new Map();
  const preset = byId("dockPreset");
  function sourceLayout(source) {
    if (source.startsWith("user:")) return layouts.get(source.slice(5));
    const entry = builtins.get(source);
    if (!entry) return;
    const config = blank();
    for (const [edge, items] of Object.entries(entry[1])) {
      bar(edge, config).order = items
        .split(" ")
        .filter((id) => actions.has(id));
    }
    if (source === "old_school") {
      config.align = "start";
      config.size = "fill";
    }
    return config;
  }
  function showLayouts() {
    const source = layout.source;
    const original = sourceLayout(source);
    const personal = source.startsWith("user:") && !!original;
    const modified =
      !!original &&
      JSON.stringify(normalized(layout)) !== JSON.stringify(original);
    const options = [new Option("Custom interface", "")];
    options[0].disabled = true;
    for (const [id, [label]] of builtins) options.push(new Option(label, id));
    for (const name of [...layouts.keys()].sort((a, b) => a.localeCompare(b)))
      options.push(new Option(name, "user:" + name));
    preset.replaceChildren(...options);
    preset.value = original ? source : "";
    byId("dockModified").hidden = !modified;
    byId("dockReload").hidden = !modified;
    byId("dockSave").hidden = byId("dockDelete").hidden = !personal;
    byId("dockSave").disabled = !modified;
  }
  function applyLayout(source) {
    const next = sourceLayout(source);
    if (!next) return;
    barChoice.value = "bottom";
    change((s) =>
      Object.assign(s, structuredClone(next), { source, locked: s.locked }),
    );
  }
  preset.onchange = () => applyLayout(preset.value);
  byId("dockReload").onclick = () => applyLayout(layout.source);
  function editLayout(remove) {
    const current = profile;
    const initial = layout.source.startsWith("user:")
      ? layout.source.slice(5)
      : "";
    if (remove && !layouts.has(initial)) return;
    window.cypherEditPreset({
      kind: "toolbar layout",
      initial,
      remove,
      limit: 63,
      exists: (name) => layouts.has(name),
      commit: (name) => {
        if (profile !== current) return;
        if (remove) {
          layouts.delete(name);
          layout.source = "";
        } else {
          layouts.set(name, normalized(layout));
          layout.source = "user:" + name;
        }
        save();
        showLayouts();
      },
    });
  }
  byId("dockSaveAs").onclick = () => editLayout(false);
  byId("dockDelete").onclick = () => editLayout(true);
  byId("dockSave").onclick = () => {
    const name = layout.source.slice(5);
    if (!layout.source.startsWith("user:") || !layouts.has(name)) return;
    layouts.set(name, normalized(layout));
    save();
    showLayouts();
  };
  function save() {
    if (!profile) return;
    try {
      localStorage.setItem(
        storageKey(),
        JSON.stringify({ ...layout, known: defaults, layouts: [...layouts] }),
      );
      byId("dockStatus").textContent = "";
    } catch {
      byId("dockStatus").textContent =
        "Changes will last until you close this page.";
    }
  }
  function change(update, pick = picker.value) {
    if (locked()) return;
    const before = layout;
    layout = structuredClone(layout);
    update(layout);
    if (JSON.stringify(before) === JSON.stringify(layout)) return;
    undo.push(before);
    if (undo.length > 32) undo.shift();
    redo.length = 0;
    paint(pick);
    save();
  }
  function step(from, to) {
    if (!from.length) return;
    to.push(layout);
    const keepLock = layout.locked;
    layout = from.pop();
    layout.locked = keepLock;
    if (!sourceLayout(layout.source)) layout.source = "";
    paint();
    save();
  }
  function place(id, before, edge = barChoice.value) {
    if (!actions.has(id) || id === before || !edges.includes(edge)) return;
    barChoice.value = edge;
    change((state) => {
      const current = edgeOf(id, state);
      if (current)
        bar(current, state).order = bar(current, state).order.filter(
          (key) => id !== key,
        );
      const dest = bar(edge, state);
      const index = dest.order.indexOf(before);
      dest.order.splice(index < 0 ? dest.order.length : index, 0, id);
      dest.visible = true;
    }, id);
  }
  function remove(id) {
    change((state) => {
      const current = edgeOf(id, state);
      if (!current) return;
      bar(current, state).order = bar(current, state).order.filter(
        (key) => key !== id,
      );
      delete state.individual[id];
      delete state.icons[id];
    });
  }

  function selection() {
    const id = picker.value;
    const list = bar().order;
    const index = list.indexOf(id);
    const side = vertical(barChoice.value);
    byId("dockEdit").hidden = !list.length;
    iconChoice.closest("label").hidden = byId("dockRestoreButton").hidden =
      !list.length;
    display.value = layout.individual[id] || "";
    moveTo.value = barChoice.value;
    for (const option of moveTo.options) {
      option.textContent = option.selected ? "Move to…" : barName(option.value);
      option.disabled = option.selected;
    }
    iconChoice.disabled = id === "speak";
    iconChoice.value = layout.icons[id] || "";
    byId("dockRestoreButton").disabled = !display.value && !iconChoice.value;
    byId("dockPrev").textContent = side ? "Move up" : "Move left";
    byId("dockNext").textContent = side ? "Move down" : "Move right";
    byId("dockPrev").disabled = index <= 0;
    byId("dockNext").disabled = index === list.length - 1;
    for (const tile of tiles.children)
      tile.classList.toggle("editing", tile.dataset.dockAction === id);
  }
  function selectButton(id) {
    barChoice.value = edgeOf(id) || barChoice.value;
    paint(id);
    picker.focus();
  }
  function catalogue() {
    const query = clean(filter.value).toLowerCase();
    const buttons = [];
    for (const [id, { button, label, unavailable }] of actions) {
      const group = groupOf(id);
      if (unavailable && !edgeOf(id)) continue;
      if (category.value && group !== category.value) continue;
      if (
        !query &&
        !category.value &&
        advanced !== (group === "Advanced tools")
      )
        continue;
      if (!label.toLowerCase().includes(query)) continue;
      const active = edgeOf(id);
      const tile = element("button"),
        icon = button.querySelector("svg");
      tile.draggable = true;
      tile.dataset.dockAction = id;
      tile.setAttribute("aria-pressed", String(!!active));
      if (icon) tile.append(icon.cloneNode(true));
      tile.append(element("span", label));
      tile.title = [
        label,
        shortcut(id),
        active
          ? barName(active)
          : "Add to " + barName(barChoice.value).toLowerCase(),
      ]
        .filter(Boolean)
        .join(" · ");
      tile.onclick = () => {
        if (active) {
          selectButton(id);
        } else {
          place(id);
          Array.from(tiles.children)
            .find((b) => b.dataset.dockAction === id)
            ?.focus();
        }
      };
      buttons.push(tile);
    }
    tiles.replaceChildren(
      ...(buttons.length ? buttons : [element("p", "No matching commands")]),
    );
    selection();
  }
  function shortcuts() {
    for (const [id, { source }] of actions) {
      if (!source?.dataset.open) continue;
      const hint = shortcut(id);
      let badge = source.querySelector(".commandKeys");
      if (!hint) {
        badge?.remove();
        continue;
      }
      if (!badge) {
        badge = element("kbd");
        badge.className = "commandKeys";
        badge.setAttribute("aria-hidden", "true");
        source.append(badge);
      }
      if (badge.textContent !== hint) badge.textContent = hint;
    }
    catalogue();
  }

  function updateLock() {
    const lock = locked();
    const editing = editorOpen();
    for (const edge of edges) {
      const target = docks[edge],
        config = bar(edge);
      target.classList.toggle("emptyDock", !config.order.length);
      target.classList.toggle("editingDock", editing);
      target.hidden = !editing && (!config.visible || !config.order.length);
      target.title =
        editing && !config.order.length
          ? "Drop buttons on the " + barName(edge).toLowerCase()
          : "";
    }
    byId("dockHint").textContent = layout.locked
      ? "The interface is locked. It stays editable while this window is open and locks again when you close it."
      : "Drag a button or menu entry to any edge. Drop it back here to remove it. Select a toolbar to edit its buttons.";
    for (const { button, source } of actions.values()) {
      button.draggable = !lock && !!button.parentElement?.dataset.toolDock;
      if (source) source.draggable = !lock;
    }
  }
  function paint(pick = picker.value) {
    watch.disconnect();
    showLayouts();
    const selected = bar();
    for (const [key, control] of Object.entries(controls))
      control.value = selected[key];
    byId("dockVisible").checked = selected.visible;
    picker.replaceChildren(
      ...selected.order.map((id) => new Option(label(id), id)),
    );
    if (selected.order.includes(pick)) picker.value = pick;
    else if (selected.order.includes("move")) picker.value = "move";
    byId("dockLock").checked = layout.locked;
    byId("dockUndo").disabled = !undo.length;
    byId("dockRedo").disabled = !redo.length;
    for (const [id, action] of actions) {
      const { button, source } = action;
      const edge = edgeOf(id);
      if (button.dataset.pinned) {
        if (!edge) {
          button.remove();
          continue;
        }
        button.disabled = source.disabled;
      }
      if (!edge && button.parentElement !== dock) dock.append(button);
      button.classList.toggle("unpinned", !edge);
      const replacement = icons.get(layout.icons[id]);
      if (action.override !== replacement) {
        if (action.override === undefined)
          action.originalIcon = button.querySelector("svg");
        button.querySelector("svg")?.remove();
        const icon = replacement?.cloneNode(true) || action.originalIcon;
        if (icon) button.prepend(icon);
        action.override = replacement;
      }
      const mode = button.querySelector("svg,.dockGlyph")
        ? layout.individual[id] || bar(edge || "bottom").mode
        : "text";
      button.dataset.display = mode;
      if (mode !== "icons" && !button.querySelector("span"))
        button.append(element("span", label(id)));
    }
    for (const edge of edges) {
      const target = docks[edge],
        config = bar(edge);
      target.dataset.sizing = config.size;
      target.dataset.align = config.align;
      let next = null;
      for (const id of config.order.toReversed()) {
        const b = actions.get(id).button;
        if (b.parentElement !== target || b.nextElementSibling !== next)
          target.insertBefore(b, next);
        next = b;
      }
    }
    updateLock();
    filter.placeholder = "Filter commands (" + actions.size + ")";
    shortcuts();
    watch.observe(dock, { childList: true });
    for (const root of [menu, session])
      watch.observe(root, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ["disabled"],
      });
  }
  const watch = new MutationObserver(() => refresh(true));
  function refresh(force = false) {
    if (!document.body.classList.contains("worldActive")) {
      // Cypher uses this same button on the login screen.
      byId("settings").draggable = false;
      return;
    }
    const name = current?.name;
    if (!name || (!force && name === profile)) return;
    register();
    if (profile !== name) {
      profile = name;
      restore();
    }
    paint();
  }
  new MutationObserver(() => refresh()).observe(document.body, {
    attributes: true,
    attributeFilter: ["class"],
  });
  const frame = byId("window-toolbar");
  if (frame)
    new MutationObserver(updateLock).observe(frame, {
      attributes: true,
      attributeFilter: ["hidden"],
    });
  document.addEventListener("cypher-profile", () => refresh());
  document.addEventListener("cypher-bindings", shortcuts);

  for (const [name, control] of Object.entries(controls))
    control.onchange = () =>
      change((s) => (bar(barChoice.value, s)[name] = control.value));
  barChoice.onchange = () => paint();
  moveTo.onchange = () => place(picker.value, undefined, moveTo.value);
  byId("dockVisible").onchange = (e) =>
    change((s) => (bar(barChoice.value, s).visible = e.target.checked));
  byId("dockRestoreButton").onclick = () =>
    change((s) => {
      delete s.icons[picker.value];
      delete s.individual[picker.value];
    });
  iconChoice.onchange = () =>
    change((s) => (s.icons[picker.value] = iconChoice.value));
  byId("dockLayout").onclick = () => showPreferences(true, "layout");
  display.onchange = () =>
    change((s) => (s.individual[picker.value] = display.value));
  picker.onchange = selection;
  filter.oninput = category.onchange = catalogue;
  for (const id of ["dockMain", "dockAdvanced"])
    byId(id).onclick = () => {
      advanced = id === "dockAdvanced";
      byId("dockMain").setAttribute("aria-pressed", String(!advanced));
      byId("dockAdvanced").setAttribute("aria-pressed", String(advanced));
      category.value = filter.value = "";
      catalogue();
    };
  byId("dockLock").onchange = (e) => {
    layout.locked = e.target.checked;
    save();
    updateLock();
  };
  byId("dockRemove").onclick = () => remove(picker.value);
  byId("dockPrev").onclick = () =>
    place(picker.value, bar().order[picker.selectedIndex - 1]);
  byId("dockNext").onclick = () =>
    place(picker.value, bar().order[picker.selectedIndex + 2]);
  byId("dockUndo").onclick = () => step(undo, redo);
  byId("dockRedo").onclick = () => step(redo, undo);
  frame?.addEventListener("keydown", (e) => {
    if (
      !e.ctrlKey ||
      e.altKey ||
      e.shiftKey ||
      e.target.closest("input,textarea")
    )
      return;
    const action = { KeyZ: "dockUndo", KeyY: "dockRedo" }[e.code];
    if (action) {
      e.preventDefault();
      byId(action).click();
    }
  });

  function confirmChange(clear) {
    const prompt = element("dialog"),
      question = element(
        "p",
        clear
          ? "Return every button to this window and leave your toolbar empty? Undo brings back the interface you have now."
          : "Reset your buttons and toolbar to their defaults? Undo brings back the interface you have now.",
      );
    prompt.className = "glass dockPrompt";
    question.id = "dockQuestion";
    prompt.setAttribute("aria-labelledby", question.id);
    const cancel = element("button", "Cancel"),
      proceed = element("button", clear ? "Clear all" : "Reset to defaults");
    proceed.className = "primary";
    cancel.onclick = () => prompt.close();
    proceed.onclick = () => {
      change((s) => {
        if (clear) for (const edge of edges) bar(edge, s).order = [];
        else Object.assign(s, blank(), { locked: s.locked });
      });
      prompt.close();
    };
    prompt.onclose = () => prompt.remove();
    prompt.append(question, cancel, proceed);
    document.body.append(prompt);
    prompt.showModal();
  }
  byId("dockReset").onclick = () => confirmChange(false);
  byId("dockClear").onclick = () => confirmChange(true);

  function context(e) {
    const id = e.target.closest("[data-dock-action]")?.dataset.dockAction;
    if (!id && !e.target.closest("[data-tool-dock]")) return;
    e.preventDefault();
    e.stopPropagation();
    const popup = element("div");
    popup.popover = "auto";
    popup.className = "dockPopup";
    const edge = e.target.closest("[data-tool-dock]")?.dataset.toolDock;
    popup.setAttribute("role", "menu");
    popup.setAttribute("aria-label", label(id) || barName(edge));
    popup.onkeydown = (event) => {
      const buttons = [...popup.children];
      const index = buttons.indexOf(document.activeElement);
      const next = {
        ArrowUp: index - 1,
        ArrowDown: index + 1,
        Home: 0,
        End: buttons.length - 1,
      }[event.key];
      if (typeof next !== "number") return;
      event.preventDefault();
      event.stopPropagation();
      buttons[(next + buttons.length) % buttons.length].focus();
    };
    const item = (text, act) => {
      const b = element("button", text);
      b.setAttribute("role", "menuitem");
      b.onclick = () => {
        popup.hidePopover();
        act();
      };
      popup.append(b);
    };
    if (id && !locked()) {
      if (edgeOf(id)) {
        item("Edit button", () => {
          window.cypherOpenTool("toolbar");
          selectButton(id);
          display.focus();
        });
        item("Remove button", () => remove(id));
      } else item("Add to toolbar", () => place(id));
    }
    if (edge && !locked()) {
      if (id)
        for (const other of edges) {
          if (edge !== other)
            item("Move to " + barName(other).toLowerCase(), () =>
              place(id, undefined, other),
            );
        }
      item(bar(edge).visible ? "Hide toolbar" : "Show toolbar", () =>
        change((s) => (bar(edge, s).visible = !bar(edge, s).visible)),
      );
    }
    item("Customize interface", () => window.cypherOpenTool("toolbar"));
    item(layout.locked ? "Unlock the bars" : "Lock the bars", () =>
      byId("dockLock").click(),
    );
    popup.ontoggle = (ev) => {
      if (ev.newState === "closed") popup.remove();
    };
    document.body.append(popup);
    popup.showPopover();
    popup.style.left =
      Math.max(0, Math.min(innerWidth - popup.offsetWidth - 3, e.clientX)) +
      "px";
    popup.style.top =
      Math.max(0, Math.min(innerHeight - popup.offsetHeight - 3, e.clientY)) +
      "px";
    popup.firstElementChild.focus();
  }
  function endDrag() {
    dragging = null;
    for (const target of Object.values(docks))
      target.classList.remove("dockTarget");
    editor.classList.remove("dockTarget");
    clearIndicators();
  }
  function clearIndicators() {
    for (const b of document.querySelectorAll(
      "[data-tool-dock] :is(.insertBefore,.insertAfter)",
    ))
      b.classList.remove("insertBefore", "insertAfter");
  }
  for (const root of [menu, session, ...Object.values(docks), tiles]) {
    root.addEventListener("contextmenu", context);
    root.addEventListener("dragstart", (e) => {
      const b = e.target.closest("button[data-dock-action]");
      if (!b || locked()) return;
      dragging = { id: b.dataset.dockAction, from: root };
      e.dataTransfer.setData("text/plain", label(dragging.id));
      e.dataTransfer.effectAllowed = "move";
    });
    root.addEventListener("dragend", endDrag);
  }
  function insertion(e, edge) {
    const target = e.target.closest("button[data-dock-action]");
    if (!target) return {};
    const r = target.getBoundingClientRect();
    const left = vertical(edge)
      ? e.clientY < r.top + r.height / 2
      : e.clientX < r.left + r.width / 2;
    const list = bar(edge).order;
    const i = list.indexOf(target.dataset.dockAction);
    return { target, left, before: list[left ? i : i + 1] };
  }
  for (const [edge, target] of Object.entries(docks)) {
    target.ondragover = (e) => {
      if (!dragging || locked()) return;
      e.preventDefault();
      for (const other of Object.values(docks))
        other.classList.toggle("dockTarget", other === target);
      const hit = insertion(e, edge);
      clearIndicators();
      hit.target?.classList.add(hit.left ? "insertBefore" : "insertAfter");
    };
    target.ondrop = (e) => {
      if (!dragging || locked()) return;
      e.preventDefault();
      const id = dragging.id,
        { before } = insertion(e, edge);
      endDrag();
      place(id, before, edge);
    };
  }
  editor.ondragover = (e) => {
    if (!dragging?.from.dataset.toolDock || locked()) return;
    e.preventDefault();
    editor.classList.add("dockTarget");
  };
  editor.ondrop = (e) => {
    if (!dragging?.from.dataset.toolDock || locked()) return;
    e.preventDefault();
    const id = dragging.id;
    endDrag();
    remove(id);
  };
  refresh();
})();
