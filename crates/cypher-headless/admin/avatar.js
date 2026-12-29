"use strict";

// Both Appearance and Inventory use the native add-only attachment choices.
function createAttachmentChoice(points) {
  const select = document.createElement("select");
  select.setAttribute("aria-label", "Attachment point");
  select.append(new Option("Default attachment point", ""));
  for (const hud of [false, true]) {
    const group = document.createElement("optgroup");
    group.label = hud ? "Attach to HUD" : "Attach to";
    for (const point of points) {
      if (point.hud === hud) group.append(new Option(point.name, point.id));
    }
    if (group.children.length) select.append(group);
  }
  return select;
}

// Mirrors the native Gestures table, Appearance list, AO quick controls and
// MoveLock options. Never persist a catalog, a selection or an outfit token.
// Active windows may belong to the same login and update independently.
function createAvatarTools(command, notice) {
  const names = [
    "gestures",
    "appearance",
    "ao",
    "movelock",
    "animationExplorer",
    "wearableFavorites",
  ];
  const windows = new Map();
  let scope = "";
  function update(tab, selected, current) {
    const visible = tab instanceof Set ? tab : new Set([tab]);
    const next = current && selected ? selected : "";
    for (const [name, close] of windows) {
      if (next !== scope || !visible.has(name)) {
        close();
        windows.delete(name);
      }
    }
    scope = next;
    if (!scope) return;
    for (const name of names) {
      const mount = document.getElementById(name);
      if (visible.has(name) && !windows.has(name) && mount)
        windows.set(name, create(name, mount));
    }
  }

  function node(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text != null) el.textContent = text;
    return el;
  }
  function button(text, handler, className) {
    const b = node("button", className, text);
    b.type = "button";
    b.onclick = handler;
    return b;
  }
  function tick(label, on, handler, type = "checkbox") {
    const line = node("label", "avTick"),
      input = node("input");
    input.type = type;
    input.checked = on;
    input.onchange = () => handler(input);
    line.append(input, label);
    return line;
  }
  function cell(text, cls = "") {
    const el = node("span", "avCell " + cls, text);
    el.title = text || "";
    return el;
  }
  function create(name, root) {
    let alive = true,
      sequence = 0,
      writing = false,
      poll,
      pendingReads = 0;
    let view = name,
      selected = "",
      outfit = "",
      outfitName = "",
      seenTemporary = 0,
      showTemporary = false,
      category = "all",
      aoSlot = "",
      favoriteFolder = "",
      hideOwn = false,
      order = name === "gestures" ? "name" : "",
      descending = false,
      query = "",
      active = false;
    let offset = 0,
      data = null,
      fingerprint = "",
      lastOffset = -1;
    const shell = node("section", "avPane av-" + name);
    const top = node("div", "avBar"),
      find = node("div", "avBar avFind"),
      head = node("div", "avBar avHead"),
      list = node("div", "avList"),
      details = node("div", "avBar avDetails"),
      actions = node("div", "avBar avActions"),
      page = node("div", "avBar avPages"),
      line = node("div", "avMessage");
    line.setAttribute("role", "status");
    shell.append(top, find, head, list, details, actions, page, line);
    root.replaceChildren(shell);

    function status(text = "", failed = false) {
      line.classList.toggle("avError", failed);
      line.textContent = text;
    }
    function change(next) {
      find.hidden = false;
      view = next;
      category = "all";
      offset = 0;
      selected = "";
      query = "";
      pendingReads = 0;
      fingerprint = "";
      data = null;
      lastOffset = -1;
      for (const bar of [top, find, head, list, details, actions, page])
        bar.replaceChildren();
      if (name === "appearance") {
        for (const [key, title] of [
          ["appearance", "My Outfits"],
          ["worn", "Wearing"],
        ]) {
          const tab = button(title, () => change(key));
          tab.setAttribute(
            "aria-pressed",
            String(view === key || (view === "outfit" && key === "appearance")),
          );
          top.append(tab);
        }
      }
      if (
        [
          "appearance",
          "worn",
          "outfit",
          "gestures",
          "animationExplorer",
          "wearableFavorites",
        ].includes(view)
      ) {
        const search = node("input", "avSearch");
        search.type = "search";
        search.maxLength = 120;
        search.autocomplete = "off";
        search.placeholder = {
          gestures: "Filter gestures",
          wearableFavorites: "Filter wearables",
          worn: "Filter worn items",
          outfit: "Filter outfit items",
          animationExplorer: "Filter by source",
          appearance: "Filter outfits",
        }[view];
        search.setAttribute("aria-label", search.placeholder);
        search.oninput = () => {
          query = search.value;
          offset = 0;
          selected = "";
          fingerprint = "";
          sequence++;
          clearTimeout(poll);
          list.replaceChildren();
          details.replaceChildren();
          actions.replaceChildren();
          page.replaceChildren();
          poll = setTimeout(() => read(), 225);
        };
        search.onkeydown = (e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            read();
          }
        };
        find.append(search);
        if (view === "worn" || view === "outfit") {
          const filter = node("select");
          filter.setAttribute("aria-label", "Item type");
          for (const [key, label] of Object.entries(wardrobeKinds))
            filter.add(new Option(label, key));
          filter.onchange = () => {
            category = filter.value;
            refilter();
          };
          find.append(filter);
        }
        if (view === "animationExplorer")
          find.append(
            tick("No owned animations", hideOwn, (input) => {
              hideOwn = input.checked;
              refilter();
            }),
          );
        if (view === "gestures")
          find.append(
            tick("Only active", active, (input) => {
              active = input.checked;
              offset = 0;
              selected = "";
              read();
            }),
          );
      }
      read();
    }
    function refilter() {
      selected = "";
      offset = 0;
      pendingReads = 0;
      fingerprint = "";
      list.replaceChildren();
      actions.replaceChildren();
      page.replaceChildren();
      details.replaceChildren();
      read();
    }
    function request() {
      const req = { action: view, offset };
      if (query) req.query = query;
      if (view === "gestures")
        req.changes = { active, sort: order, descending };
      if (view === "outfit") req.target = outfit;
      if (view === "worn" || view === "outfit") req.changes = { category };
      if (view === "ao_steps") req.target = aoSlot;
      if (view === "wearableFavorites") {
        if (favoriteFolder) req.target = favoriteFolder;
        req.changes = { sort: order };
      }
      if (view === "animationExplorer")
        req.changes = { hide_own: hideOwn, sort: order, descending };
      return req;
    }
    function schedule(wait) {
      clearTimeout(poll);
      poll = setTimeout(() => read(true), wait);
    }
    async function read(background = false) {
      if (!alive || writing) return;
      const ticket = ++sequence;
      clearTimeout(poll);
      if (document.hidden && background) {
        schedule(4500);
        return;
      }
      if (!background) status("Loading…");
      try {
        const result = await command("avatar", request());
        if (!alive || ticket !== sequence) return;
        if (
          background &&
          view === "ao_steps" &&
          result.cycle?.revision === data?.cycle?.revision &&
          list.querySelector(
            ".avCycle:focus-within,.avCycle[data-editing=true]",
          )
        ) {
          schedule(3500);
          return;
        }
        if (offset && offset >= result.total) {
          offset = 0;
          return read();
        }
        const next = JSON.stringify([view, offset, result]);
        status();
        if (fingerprint !== next) {
          data = result;
          fingerprint = next;
          const scroll = offset === lastOffset ? list.scrollTop : 0;
          const focused = shell.contains(document.activeElement)
            ? document.activeElement.dataset.avKey
            : null;
          render();
          lastOffset = offset;
          list.scrollTop = scroll;
          if (focused) {
            const same = Array.from(
              shell.querySelectorAll("[data-av-key]"),
            ).find((n) => n.dataset.avKey === focused);
            same?.focus({ preventScroll: true });
          }
        }
        const loading =
          result.loading ||
          result.busy ||
          (result.ready === false &&
            ["outfit", "worn", "wearableFavorites"].includes(view));
        if (["ao", "ao_steps", "movelock", "animationExplorer"].includes(view))
          schedule(3500);
        else if (loading && pendingReads++ < 6) schedule(1250);
        else if (view === "worn" && !loading) schedule(8000);
        else if (view === "gestures" && result.rows.some((r) => r.playing))
          schedule(1700);
        if (loading)
          status(
            pendingReads > 6
              ? "Still loading. Refresh to check again."
              : result.busy
                ? "Applying changes…"
                : "Loading inventory…",
          );
        else pendingReads = 0;
      } catch (error) {
        if (!alive || ticket !== sequence) return;
        data = null;
        fingerprint = "";
        list.replaceChildren();
        details.replaceChildren();
        actions.replaceChildren();
        page.replaceChildren();
        status(error.message || "Could not load this window.", true);
        actions.append(button("Refresh", () => read()));
        if (view === "outfit")
          actions.prepend(button("Back", () => change("appearance")));
        if (view === "wearableFavorites" && favoriteFolder)
          actions.prepend(
            button("All favorites", () => {
              favoriteFolder = "";
              refilter();
            }),
          );
        if (view === "ao_steps")
          actions.prepend(button("Back", () => change("ao")));
      }
    }
    async function write(action, args = {}, confirmText = "") {
      if (!alive || writing || !data) return;
      if (confirmText && !window.confirm(confirmText)) return;
      writing = true;
      sequence++;
      clearTimeout(poll);
      shell.inert = true;
      status("Applying…");
      let failure;
      try {
        await command("avatar", { action, ...args });
      } catch (error) {
        failure = error.message || "Action failed.";
      }
      if (!alive) return;
      writing = false;
      shell.inert = false;
      pendingReads = 0;
      fingerprint = "";
      await read();
      if (!alive) return;
      if (failure) {
        status(failure, true);
        notice(failure);
      } else if (
        /^(gesture_|outfit_|favorite_|layer_|worn_|animation_|ao_option|ao_cycle)/.test(
          action,
        )
      )
        schedule(950);
    }
    function render() {
      for (const bar of [head, list, details, actions, page])
        bar.replaceChildren();
      if (view === "gestures") gestures();
      else if (view === "ao") ao();
      else if (view === "ao_steps") aoSteps();
      else if (view === "animationExplorer") animations();
      else if (view === "movelock") movelock();
      else appearance();
      if (data.rows) {
        if (!data.rows.length && !data.temporary?.length)
          list.append(
            node(
              "p",
              "avEmpty",
              query
                ? "No matches"
                : data.loading
                  ? "Loading…"
                  : view === "wearableFavorites"
                    ? data.absent
                      ? "No Favorite Wearables folder"
                      : "No favorite wearables"
                    : view === "animationExplorer" || view === "ao_steps"
                      ? "No animations"
                      : view === "gestures"
                        ? "No gestures"
                        : view === "worn"
                          ? "No worn items"
                          : view === "outfit"
                            ? "No items"
                            : "No outfits",
            ),
          );
        if (offset || data.total > data.page) {
          const prev = button("Previous", () => {
            offset = Math.max(0, offset - data.page);
            read();
          });
          const next = button("Next", () => {
            offset += data.page;
            read();
          });
          prev.disabled = offset === 0;
          next.disabled = offset + data.page >= data.total;
          page.append(
            prev,
            cell(
              offset +
                1 +
                "–" +
                (offset + data.rows.length) +
                " / " +
                data.total,
            ),
            next,
          );
        }
      }
    }
    function refresh() {
      return button("Refresh", () => {
        pendingReads = 0;
        read();
      });
    }
    function gestures() {
      columns([
        ["name", "Name"],
        ["trigger", "Trigger"],
        ["key", "Key"],
      ]);
      const rows = data.rows;
      let current = rows.find((r) => r.id === selected) ?? rows[0];
      selected = current?.id || "";
      const picked = new Set();
      const desired = () =>
        rows.some((row) => picked.has(row.id) && !row.active);
      const play = button("", () => run(current), "avPrimary");
      const reveal = button("Show in Inventory", () => {
        if (picked.size === 1 && current?.reveal)
          document.dispatchEvent(
            new CustomEvent("cypher-inventory-gesture", {
              detail: { token: current.id },
            }),
          );
      });
      const activate = button("", () => {
        if (!picked.size) return;
        const enabled = desired();
        if (picked.size === 1)
          return write("gesture_active", { target: current.id, enabled });
        write(
          "gesture_active",
          { enabled, changes: { confirmed: true, items: [...picked] } },
          (enabled ? "Activate" : "Deactivate") +
            " " +
            picked.size +
            " selected gestures?",
        );
      });
      function run(row) {
        if (row && (row.playing || data.playable))
          write(
            row.playing ? "gesture_stop" : "gesture_play",
            {
              target: row.id,
              ...(row.playing
                ? {}
                : { changes: { confirmed: true, revision: row.play_key } }),
            },
            row.playing
              ? ""
              : (row.active ? "Play" : "Activate and play") +
                  " “" +
                  row.name +
                  "”? A gesture can send nearby chat.",
          );
      }
      function choose(row, event) {
        const anchor = rows.findIndex((r) => r.id === selected);
        if (event?.shiftKey && anchor >= 0) {
          const index = rows.indexOf(row);
          for (const entry of rows.slice(
            Math.min(index, anchor),
            Math.max(index, anchor) + 1,
          ))
            picked.add(entry.id);
        } else {
          selected = row?.id || "";
          if (!event?.ctrlKey && !event?.metaKey) picked.clear();
          if (row && !picked.delete(row.id)) picked.add(row.id);
        }
        current = rows.find((r) => picked.has(r.id));
        for (const el of list.children)
          el.classList.toggle("avCurrent", picked.has(el.dataset.row));
        activate.disabled = !current;
        reveal.disabled = picked.size !== 1 || !current?.reveal;
        activate.textContent =
          (desired() ? "Activate" : "Deactivate") +
          (picked.size > 1 ? " (" + picked.size + ")" : "");
        play.disabled =
          picked.size !== 1 || (!data.playable && !current.playing);
        play.textContent = current?.playing ? "Stop" : "Play";
        play.title =
          current && !current.active
            ? "Playing also activates this gesture."
            : "";
      }
      for (const row of rows) {
        const line = node("div", "avGesture");
        line.dataset.row = row.id;
        const check = node("input");
        check.type = "checkbox";
        check.checked = row.active;
        check.setAttribute("aria-label", "Activate " + row.name);
        check.onchange = () => {
          choose(row);
          write("gesture_active", { target: row.id, enabled: check.checked });
        };
        const item = button("", (event) => choose(row, event), "avRow");
        item.dataset.avKey = row.id;
        item.ondblclick = () => run(row);
        item.onkeydown = (e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            choose(row);
            run(row);
          }
        };
        item.append(
          cell(row.name, row.failed ? "avError" : row.active ? "avStrong" : ""),
          cell(row.trigger || "—"),
          cell(row.key || "—"),
        );
        line.append(check, item);
        list.append(line);
      }
      actions.append(refresh(), reveal, activate, play);
      choose(current);
    }

    const wardrobeKinds = {
      all: "All items",
      body: "Body parts",
      clothing: "Clothing",
      attachments: "Attachments",
      hud: "HUDs",
      gestures: "Gestures",
      other: "Other",
    };
    function selectRow(id) {
      selected = id;
      for (const item of list.querySelectorAll("[data-av-key]"))
        item.classList.toggle("avCurrent", item.dataset.avKey === id);
    }
    // Review the worker's complete plan. A name, filtered list or single
    // page cannot identify what Add will replace or what Wear will remove.
    async function reviewOutfit(operation) {
      if (!alive || writing || !data || view !== "outfit") return;
      const ticket = ++sequence;
      const target = outfit,
        revision = data.revision,
        topBefore = list.scrollTop;
      clearTimeout(poll);
      shell.inert = true;
      status("Checking outfit…");
      try {
        const plan = await command("avatar", {
          action: "outfit_review",
          target,
          changes: { operation, revision },
        });
        if (!alive || ticket !== sequence) return;
        if (
          !plan?.approval ||
          plan.revision !== revision ||
          plan.operation !== operation ||
          !Array.isArray(plan.rows)
        )
          throw Error("The outfit changed. Refresh before trying again.");
        const label = {
          outfit_wear: "Wear",
          outfit_add: "Add",
          outfit_remove: "Take Off",
        }[operation];
        for (const bar of [head, list, details, actions, page])
          bar.replaceChildren();
        find.hidden = true;
        head.append(cell(label + " · " + plan.name, "avStrong"));
        const counts = [];
        for (const [effect, caption] of [
          ["remove", "Taking off"],
          ["add", "Putting on"],
          ["update", "Updating links"],
          ["keep", "Keeping"],
        ]) {
          const entries = plan.rows
            .filter((r) => r.effect === effect)
            .sort(
              (a, b) =>
                a.kind.localeCompare(b.kind) || a.name.localeCompare(b.name),
            );
          if (!entries.length) continue;
          const title = caption + " (" + entries.length + ")";
          if (effect !== "keep") counts.push(title);
          const group = node("section", "avReview");
          group.append(node("h4", "avGroup", title));
          for (const entry of entries) {
            const row = node("div", "avInventory avBar");
            row.append(cell(entry.name), cell(entry.kind, "avSoft"));
            group.append(row);
          }
          list.append(group);
        }
        list.scrollTop = 0;
        if (plan.base_changed) counts.push("Current outfit changes");
        status(counts.join(" · ") || "Already wearing these items.");
        const cancel = button("Cancel", () => {
          find.hidden = false;
          status();
          render();
          list.scrollTop = topBefore;
        });
        const commit = button(
          "Confirm " + label,
          () => {
            if (!confirm(label + " “" + plan.name + "”?\n" + counts.join("\n")))
              return;
            find.hidden = false;
            write(operation, {
              target,
              changes: { revision, approval: plan.approval, confirmed: true },
            });
          },
          "avPrimary",
        );
        commit.disabled = !counts.length;
        actions.append(cancel, commit);
      } catch (error) {
        if (alive && ticket === sequence)
          status(
            error.message || "Cannot review this outfit. Refresh the list.",
            true,
          );
      } finally {
        if (alive && ticket === sequence) shell.inert = false;
      }
    }
    function appearance() {
      const detail = view === "outfit";
      const favorites = view === "wearableFavorites";
      function apply(action, message, extra = {}) {
        const args = {
          changes: { confirmed: true, revision: data.revision, ...extra },
        };
        if (detail) args.target = outfit;
        if (favorites && favoriteFolder) args.target = favoriteFolder;
        write(action, args, message);
      }
      if (favorites) {
        const folder = node("select"),
          sort = node("select");
        folder.setAttribute("aria-label", "Favorites folder");
        folder.add(new Option("All favorites", ""));
        for (const row of data.folders)
          folder.add(new Option(row.name, row.id));
        folder.value = favoriteFolder;
        folder.disabled = !data.folders.length;
        folder.onchange = () => {
          favoriteFolder = folder.value;
          refilter();
        };
        sort.setAttribute("aria-label", "Sort wearables");
        for (const [key, label] of Object.entries({
          type: "Sort by type name",
          name: "Sort by name",
          recent: "Sort by most recent",
          custom: "Custom order",
        }))
          sort.add(new Option(label, key));
        sort.value = data.sort || "type";
        sort.disabled = !!data.absent;
        sort.onchange = () => {
          order = sort.value;
          refilter();
        };
        head.append(folder, sort);
        actions.append(
          cell(data.total + (data.total === 1 ? " item" : " items"), "avSoft"),
          refresh(),
        );
      } else if (detail) {
        outfitName = data.name || outfitName;
        head.append(
          button("Back", () => change("appearance")),
          cell(outfitName, "avStrong"),
        );
        const wear = button(
          "Wear",
          () => reviewOutfit("outfit_wear"),
          "avPrimary",
        );
        const add = button("Add", () => reviewOutfit("outfit_add"));
        const remove = button("Take Off", () => reviewOutfit("outfit_remove"));
        add.disabled = wear.disabled = data.busy || !data.wearable;
        remove.disabled = data.busy || !data.removable;
        actions.append(refresh(), remove, add, wear);
      } else {
        head.append(
          cell(
            (data.active || "Current Outfit") +
              (data.modified ? " (modified)" : ""),
            "avStrong",
          ),
        );
        const save = button("Save As…", () => {
          const name = window
            .prompt("Save current appearance as a new outfit", "")
            ?.trim();
          if (!name) return;
          if (name.length > 63)
            return status(
              "Choose an outfit name of 63 characters or fewer.",
              true,
            );
          apply(
            "outfit_save_as",
            "Save your current appearance as “" + name + "”?",
            { name },
          );
        });
        save.disabled = !data.can_save;
        const noun =
          view === "worn"
            ? data.total === 1
              ? "item"
              : "items"
            : data.total === 1
              ? "entry"
              : "entries";
        actions.append(
          cell(data.total + " " + noun, "avSoft"),
          refresh(),
          save,
        );
      }
      if (view === "appearance") {
        for (const row of data.rows) {
          const item = row.group
            ? node("div", "avInventory avGroup")
            : button(
                "",
                () => {
                  outfit = row.id;
                  outfitName = row.name;
                  change("outfit");
                },
                "avInventory avRow avBar",
              );
          item.style.paddingInlineStart =
            8 + Math.min(6, row.depth) * 13 + "px";
          item.append(cell(row.name, row.current ? "avStrong" : ""));
          if (row.group) item.append(cell(" (" + row.count + ")", "avSoft"));
          else if (row.current) item.append(cell("Worn", "avStrong"));
          list.append(item);
        }
        return;
      }
      function choose(row) {
        selectRow(row.id);
        details.replaceChildren();
        if (row.temporary) {
          details.append(
            node(
              "span",
              "avTransient avSoft",
              "Attached by an experience or script. This item isn’t in Inventory and disappears at logout.",
            ),
          );
          if (row.touch)
            details.append(
              button("Touch", () =>
                write(
                  "temporary_touch",
                  { target: row.id, changes: { confirmed: true } },
                  "Touch “" +
                    row.name +
                    "” on " +
                    row.place +
                    "? This can trigger an attached script.",
                ),
              ),
            );
          return;
        }
        if (row.bridge || row.locked || row.favorite)
          details.append(
            cell(
              [
                row.bridge ? "Cypher bridge" : "",
                row.locked ? "Locked" : "",
                row.favorite ? "Favorite" : "",
              ]
                .filter(Boolean)
                .join(" · "),
              "avSoft",
            ),
          );
        if (row.worn && row.id) {
          const reveal = button("Show in Inventory", () =>
            document.dispatchEvent(
              new CustomEvent("cypher-inventory-worn", {
                detail: { name: row.name, token: row.id },
              }),
            ),
          );
          details.append(reveal);
        }
        if (!data.ready || data.busy || !row.id || !row.action) return;
        const item = { item: row.id };
        if (view === "worn" && row.action === "detach" && row.touch) {
          details.append(
            button("Touch", () =>
              apply(
                "worn_touch",
                "Touch “" +
                  row.name +
                  "”? This can trigger an attached script.",
                { ...item, touch: row.touch },
              ),
            ),
          );
        }
        if (row.action === "attach" && (detail || favorites)) {
          const select = createAttachmentChoice([]);
          select.disabled = true;
          const attach = button("Attach", () => {
            const extra = { ...item };
            let destination = "";
            if (select.value) {
              extra.point = select.value;
              const choice = select.selectedOptions[0];
              destination =
                " to " +
                (choice.parentElement.label === "Attach to HUD" ? "HUD " : "") +
                choice.textContent;
            }
            apply(
              favorites ? "favorite_wear" : "outfit_item",
              "Attach “" + row.name + "”" + destination + "?",
              extra,
            );
          });
          attach.disabled = true;
          details.append(select, attach);
          // Fetch only for this selected object. Discard any earlier reply
          // after navigation or a fresh wardrobe revision.
          const req = request();
          req.changes = {
            ...req.changes,
            point_for: row.id,
            revision: data.revision,
          };
          const current = () =>
            alive && selected === row.id && details.contains(select);
          command("avatar", req)
            .then((response) => {
              if (!current()) return;
              if (!Array.isArray(response.points))
                throw new Error("Refresh your wardrobe.");
              const options = createAttachmentChoice(response.points);
              select.replaceChildren(...options.children);
              select.disabled = !response.points.length;
              attach.disabled = false;
            })
            .catch((error) => {
              if (current())
                status(error.message || "Refresh your wardrobe.", true);
            });
          return;
        }
        if (view === "worn" && row.layer?.[1] > 1) {
          for (const [action, label, blocked] of [
            ["layer_out", "Move layer up", row.layer[0] === row.layer[1]],
            ["layer_in", "Move layer down", row.layer[0] === 1],
          ]) {
            const move = button(label, () =>
              apply(
                action,
                "Move “" +
                  row.name +
                  "” one layer " +
                  (action === "layer_in" ? "closer to" : "further from") +
                  " your body?",
                item,
              ),
            );
            move.disabled = blocked;
            details.append(move);
          }
        }
        const label = {
          attach: "Attach",
          detach: "Detach",
          replace: "Replace",
          add: "Add item",
          take_off: "Take off item",
        }[row.action];
        if (!label) return;
        const question =
          row.action === "replace"
            ? "Replace the worn " +
              (row.place || "body part") +
              " with “" +
              row.name +
              "”?"
            : label + " “" + row.name + "”?";
        details.append(
          button(label, () =>
            apply(
              favorites
                ? "favorite_wear"
                : detail
                  ? "outfit_item"
                  : "worn_remove",
              question,
              item,
            ),
          ),
        );
      }
      for (const row of data.rows) {
        const item = button("", () => choose(row), "avInventory avRow avBar");
        item.dataset.avKey = row.id;
        const place = row.place || wardrobeKinds[row.kind] || "";
        const layer = row.layer?.[1] > 1 ? " · " + row.layer.join("/") : "";
        item.append(
          cell(row.name, row.worn && (detail || favorites) ? "avStrong" : ""),
          cell(
            ((detail || favorites) && row.worn && !/^worn\b/i.test(place)
              ? "Worn · "
              : "") +
              place +
              layer +
              (row.locked ? " · Locked" : row.bridge ? " · Protected" : ""),
            "avSoft",
          ),
        );
        list.append(item);
      }
      const temporary = view === "worn" ? data.temporary || [] : [];
      if (view === "worn" && ["all", "attachments", "hud"].includes(category)) {
        const group = node("details", "avTemporary");
        if (temporary.length > seenTemporary) showTemporary = true;
        seenTemporary = temporary.length;
        group.open = showTemporary;
        const title = node(
          "summary",
          "avGroup",
          "Temporary attachments (" + temporary.length + ")",
        );
        group.append(title);
        group.ontoggle = () => {
          if (!group.isConnected) return;
          showTemporary = group.open;
          if (!group.open && temporary.some((row) => row.id === selected)) {
            selected = "";
            details.replaceChildren();
          }
        };
        if (!temporary.length)
          group.append(
            node(
              "p",
              "avEmpty",
              query ? "No matches" : "No temporary attachments worn",
            ),
          );
        for (const entry of temporary) {
          const row = { ...entry, temporary: true };
          const pick = button("", () => choose(row), "avInventory avRow avBar");
          pick.dataset.avKey = row.id;
          pick.append(
            cell(row.name),
            cell(
              (entry.hud ? "HUD · " : "") +
                row.place +
                (row.locked ? " · Locked" : ""),
              "avSoft",
            ),
          );
          group.append(pick);
        }
        list.append(group);
      }
      const selection = data.rows.find((row) => row.id === selected);
      const temp = temporary.find((row) => row.id === selected);
      if (selection) choose(selection);
      else if (temp) choose({ ...temp, temporary: true });
      else selected = "";
    }

    function columns(titles) {
      for (const [sort, title] of titles) {
        const header = button(
          title + (order === sort ? (descending ? " ↓" : " ↑") : ""),
          () => {
            descending = order === sort && !descending;
            order = sort;
            refilter();
          },
        );
        header.setAttribute("aria-label", title);
        head.append(header);
      }
    }
    function animations() {
      columns([
        ["name", "Played by"],
        ["playing", "Played"],
        ["priority", "Priority"],
      ]);
      const stop = button("Stop", () => {
        const row = data.rows.find((row) => row.id === selected);
        if (row?.playing)
          write(
            "animation_stop",
            { target: row.id, changes: { confirmed: true } },
            "Stop this animation played by “" + row.name + "”?",
          );
      });
      stop.disabled = true;
      for (const row of data.rows) {
        const item = button(
          "",
          () => {
            selectRow(row.id);
            stop.disabled = !row.playing;
          },
          "avRow",
        );
        item.dataset.avKey = row.id;
        item.append(
          cell(row.name),
          cell(
            row.playing
              ? "Still playing"
              : row.seconds +
                  (row.seconds === 1 ? " second ago" : " seconds ago"),
            row.playing ? "avStrong" : "avSoft",
          ),
          cell(row.priority ?? "Unknown"),
        );
        list.append(item);
        if (row.id === selected) stop.disabled = !row.playing;
      }
      selectRow(data.rows.some((row) => row.id === selected) ? selected : "");
      actions.append(refresh(), stop);
    }

    function cycleEditor(cycle) {
      const controls = node("div", "avCycle");
      const turn = node("select"),
        seconds = node("input");
      turn.setAttribute("aria-label", "How they take turns");
      for (const [key, text] of [
        ["sequence", "In order"],
        ["shuffle", "Shuffle"],
        ["manual", "Manual"],
      ])
        turn.add(new Option(text, key));
      turn.value = cycle.order;
      seconds.type = "number";
      seconds.min = "0";
      seconds.max = "86400";
      seconds.step = "0.01";
      seconds.value = String(Number(cycle.seconds.toFixed(2)));
      seconds.setAttribute("aria-label", "Switch interval in seconds");
      const desc = node("small", "avSoft");
      const save = button("Save", () => {
        if (save.disabled) return;
        const details = turn.selectedOptions[0].text + " · " + desc.textContent;
        write(
          "ao_cycle",
          {
            target: aoSlot,
            changes: {
              confirmed: true,
              revision: cycle.revision,
              order: turn.value,
              seconds: seconds.valueAsNumber,
            },
          },
          "Save animation order for “" +
            data.set +
            "” · " +
            data.name +
            "?\n" +
            details,
        );
      });
      const update = () => {
        const n = seconds.valueAsNumber;
        const manual = turn.value === "manual";
        seconds.disabled = data.busy || manual;
        const valid = manual || (seconds.checkValidity() && Number.isFinite(n));
        desc.textContent = manual
          ? "You switch them yourself"
          : !valid
            ? "Use 0 to 86400 seconds."
            : n === 0
              ? "A different one each time it starts"
              : "Switches every " + n + " s";
        controls.dataset.editing = String(
          turn.value !== cycle.order ||
            (!manual && n !== Number(cycle.seconds.toFixed(2))),
        );
        save.disabled =
          data.busy ||
          !valid ||
          (turn.value === cycle.order &&
            (manual || n === Number(cycle.seconds.toFixed(2))));
      };
      turn.disabled = !!data.busy;
      turn.onchange = seconds.oninput = update;
      update();
      controls.append(turn, seconds, save, desc);
      list.append(controls);
    }
    function aoSteps() {
      head.append(
        button("Back", () => change("ao")),
        cell(data.set + " · " + data.name, "avStrong"),
      );
      if (data.cycle) cycleEditor(data.cycle);
      for (const row of data.rows) {
        const step = button(
          "",
          () =>
            write("ao_choose", { target: aoSlot, changes: { step: row.id } }),
          "avRow avBar",
        );
        step.dataset.avKey = row.id;
        step.disabled = !!data.busy;
        step.classList.toggle("avCurrent", row.selected);
        step.append(cell(row.name));
        if (row.members > 1) {
          if (row.stack?.length) step.title = row.stack.join("\n");
          step.append(cell(row.members + " animations", "avSoft"));
        }
        if (row.selected)
          step.append(cell(data.active ? "Playing" : "Selected", "avStrong"));
        list.append(step);
        if (row.selected && row.stack?.length) {
          const group = node("div", "avStack");
          for (const member of row.stack) group.append(cell(member, "avSoft"));
          if (row.members > row.stack.length)
            group.append(
              cell("+" + (row.members - row.stack.length), "avSoft"),
            );
          list.append(group);
        }
      }
      actions.append(
        cell(
          data.active
            ? "Choose an animation"
            : "Choose for next " + data.name.toLowerCase(),
          "avSoft",
        ),
        refresh(),
      );
    }

    function ao() {
      const power = tick("Enable AO", data.enabled, (input) =>
        write("ao_enabled", { enabled: input.checked }),
      );
      const reload = button("Reload", () => write("ao_reload"));
      reload.disabled = data.busy;
      head.append(power, reload);
      const columns = node("div", "avBoard"),
        sets = node("div", "avSets"),
        states = node("div", "avSlots");
      sets.append(node("h4", "", "Sets"));
      for (const row of data.sets) {
        const option = button(
          "",
          () => write("ao_set", { target: row.id }),
          "avRow",
        );
        option.dataset.avKey = row.id;
        option.append(cell(row.name));
        if (row.default) option.append(node("small", "", "Loads at login"));
        option.setAttribute("aria-pressed", String(row.selected));
        option.disabled = data.busy || row.selected;
        sets.append(option);
      }
      if (!data.sets.length)
        sets.append(
          node("p", "avEmpty", data.busy ? "Loading…" : "No animation sets"),
        );
      states.append(node("h4", "", "Animations"));
      let active;
      for (const row of data.states) {
        const slot = button(
          "",
          () => {
            aoSlot = row.slot;
            change("ao_steps");
          },
          "avSlot avRow",
        );
        slot.dataset.avKey = row.slot;
        slot.disabled = !row.slot || data.busy;
        if (row.active) active = row;
        slot.classList.toggle(
          "avLive",
          row.active && data.enabled && !data.paused,
        );
        slot.append(cell(row.name, "avSoft"), cell(row.animation));
        if (row.total > 1)
          slot.append(
            cell(
              row.index +
                " / " +
                row.total +
                (row.cycle
                  ? row.seconds > 0
                    ? " · " + row.seconds + "s"
                    : " · Auto"
                  : ""),
              "avSoft",
            ),
          );
        states.append(slot);
      }
      columns.append(sets, states);
      list.append(columns);
      if (data.options) {
        const controls = node("div", "avSetOptions");
        controls.append(node("h4", "", "Set options"));
        for (const [key, label, hint] of [
          ["sits", "Override sits", "Your sits, even on furniture"],
          ["smart", "Smart sits", "Furniture with its own pose keeps it"],
          [
            "mouselook",
            "Disable stands in mouselook",
            "Stand still while you aim",
          ],
        ]) {
          const option = tick(label, data.options[key], (input) => {
            const enabled = input.checked;
            input.checked = data.options[key];
            const set = data.sets.find((row) => row.selected);
            write(
              "ao_option",
              {
                target: data.options.id,
                enabled,
                changes: { confirmed: true, option: key },
              },
              (enabled ? "Enable" : "Disable") +
                " “" +
                label +
                "” and save this change to “" +
                (set?.name || "current set") +
                "”?",
            );
          });
          option.title = hint;
          option.firstChild.disabled = !!data.busy;
          option.firstChild.dataset.avKey = "option-" + key;
          controls.append(option);
        }
        sets.append(controls);
      }
      const prev = button("Previous", () =>
        write("ao_previous", { target: active.id }),
      );
      const next = button("Next", () =>
        write("ao_next", { target: active.id }),
      );
      prev.disabled = next.disabled = !data.enabled || !(active?.total > 1);
      actions.append(
        prev,
        cell(
          !data.enabled ? "Off" : data.paused ? "Paused" : data.state,
          "avStrong",
        ),
        next,
      );
    }

    function movelock() {
      const prompt =
        "MoveLock can install, attach or update the Cypher bridge and its scripts. Native sitting can fall back to the bridge. Continue?";
      const on = tick("Enable Movelock", data.enabled, (input) => {
        const next = input.checked;
        input.checked = data.enabled;
        write(
          "lock_enabled",
          { enabled: next, changes: { confirmed: next } },
          next ? prompt : "",
        );
      });
      list.append(
        node(
          "p",
          "",
          "Choose how to hold your position when you stop. Movement releases the hold, which resumes automatically afterwards.",
        ),
        node("h4", "", "Lock method"),
      );
      const methods = [];
      for (const [mode, title] of [
        ["bridge", "Cypher bridge (classic method)"],
        ["sit", "Native sitting, with Cypher’s integrated AO"],
      ]) {
        const line = tick(
          title,
          data.mode === mode,
          () => {
            methods.forEach(
              (input) => (input.checked = input.value === data.mode),
            );
            write(
              "lock_mode",
              { target: mode, changes: { confirmed: data.enabled } },
              data.enabled ? prompt : "",
            );
          },
          "radio",
        );
        const input = line.firstChild;
        input.name = "avLockMethod";
        input.value = mode;
        methods.push(input);
        list.append(line);
      }
      if (data.mode === "bridge")
        list.append(
          node(
            "p",
            "avSoft",
            "The bridge holds your position against pushes. Sitting pauses the hold.",
          ),
        );
      list.append(on, node("p", "avStrong", data.status));
      if (data.mode === "bridge" || data.fallback) {
        const state = !data.bridge
          ? "Bridge disabled in viewer preferences"
          : data.failed
            ? "Bridge unavailable"
            : data.ready
              ? "Bridge ready"
              : data.progress || "Bridge unavailable";
        list.append(node("p", data.failed ? "avError" : "avSoft", state));
        const repair = button("Repair bridge", () =>
          write("lock_repair", { changes: { confirmed: true } }, prompt),
        );
        repair.disabled = !data.bridge;
        actions.append(repair);
      }
      actions.prepend(refresh());
    }

    change(name);
    return () => {
      alive = false;
      sequence++;
      clearTimeout(poll);
      root.replaceChildren();
    };
  }
  return { update };
}
