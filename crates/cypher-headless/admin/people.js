"use strict";

// Mirrors ui/people/{nearby,friends,sheet}. Keep a peer's selection by id,
// never by row number. A coarse marker without an id has no resident actions.
function createPeople({ command, read, readRecent, fit, notice }) {
  const root = $("people"),
    list = $("peopleList"),
    filter = $("peopleFilter"),
    sort = $("peopleSort");
  const sheet = $("personDetails"),
    hint = $("peopleStatus");
  const state = {
    nearby: { query: "", sort: "distance", compact: false },
    friends: { query: "", sort: "status", compact: false },
    recent: { query: "", sort: "recent", compact: false },
    sets: { query: "", sort: "status", compact: false },
  };
  let key = "",
    tab = "nearby",
    selected,
    data,
    issued = 0,
    pending = false,
    active = false,
    timer;
  const valid = (id) =>
    typeof id === "string" &&
    /^[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}$/i.test(id) &&
    /[a-f1-9]/i.test(id);
  const position = (p) =>
    Array.isArray(p) && p.length === 3 && p.every(Number.isFinite);
  const rounded = (n) => n.toFixed(n < 10 ? 1 : 0) + " m";
  const coords = (p) => p.map(Math.round).join(", ");
  const pointText = (row) =>
    row.altitude_known === false
      ? coords(row.position.slice(0, 2)) + ", —"
      : coords(row.position);
  const where = (row) =>
    position(row.position)
      ? [data.region, pointText(row)].filter(Boolean).join(" ")
      : "";
  const initial = (row) => Array.from(row.name)[0]?.toUpperCase() || "?";
  const band = (row) =>
    row.distance <= 10
      ? 0
      : row.distance <= 20
        ? 1
        : row.distance <= 100
          ? 2
          : 3;
  const presence = (row) =>
    row.online === true
      ? "Online"
      : row.online === false
        ? "Offline"
        : "Status unknown";
  const label = (row) =>
    row.display_name ||
    row.name ||
    row.username ||
    row.id ||
    "Unknown resident";
  // Use the scoped cache fields returned by the viewer, following
  // world/names.rs AvatarName::tag_lines. A decorated label from an older
  // worker is opaque: never split it to infer an account name.
  function names(row) {
    const n = row.names;
    if (!n)
      return {
        name: label(row),
        username: row.username,
        subtitle: row.username,
      };
    const first = n.legacy_first;
    const last = n.legacy_last || "Resident";
    const legacy = first
      ? last === "Resident" && $("prefsTrimResident").checked
        ? first
        : first + " " + last
      : n.username || n.display_name;
    const display =
      $("prefsDisplayNames").checked && !n.is_default && n.display_name;
    const subtitle =
      display && $("prefsUsernames").checked
        ? $("prefsLegacyNames").checked
          ? legacy
          : n.username
        : "";
    return {
      name: display || legacy || label(row),
      username: n.username || row.username,
      subtitle,
    };
  }
  document.addEventListener("cypher-social-settings", () => {
    if (active && data) render();
  });
  function normalize(row, nearby) {
    const id = valid(row.id) ? row.id.toLowerCase() : "";
    const p = nearby && position(row.position) ? row.position : null;
    let distance = Infinity;
    if (nearby && row.distance >= 0 && Number.isFinite(row.distance))
      distance = row.distance;
    else if (p && row.altitude_known !== false && position(data.position))
      distance = Math.hypot(...p.map((n, i) => n - data.position[i]));
    return {
      id,
      ...names(row),
      position: p,
      distance,
      altitude_known: row.altitude_known,
      typing: row.typing,
      sitting: row.sitting,
      online: nearby ? true : row.online,
      friend: !nearby,
      nearby,
    };
  }
  function members() {
    const nearby = (data?.nearby || []).map((row) => normalize(row, true));
    const friends = (data?.friends || []).map((row) => normalize(row, false));
    const roster = new Map(friends.filter((r) => r.id).map((r) => [r.id, r]));
    for (const row of nearby) {
      const friend = roster.get(row.id);
      if (!friend) continue;
      row.friend = true;
      if (!row.username) row.username = friend.username;
      if (row.name === row.id) row.name = friend.name;
      Object.assign(friend, {
        nearby: true,
        online: true,
        altitude_known: row.altitude_known,
        typing: row.typing,
        sitting: row.sitting,
        distance: row.distance,
        position: row.position,
      });
    }
    const here = new Map(nearby.filter((r) => r.id).map((r) => [r.id, r]));
    const recent = (data?.recent || []).map((row) => {
      const r = normalize(row, false);
      return {
        ...r,
        ...(here.get(r.id) || roster.get(r.id)),
        friend: roster.has(r.id),
        recent: true,
        when: row.when,
        met: row.region,
      };
    });
    const sets = (data?.sets || []).map((row) => {
      const r = normalize(row, false);
      return {
        ...r,
        ...(here.get(r.id) || roster.get(r.id)),
        friend: !!row.friend,
        contact: true,
        otherSets: row.sets.join(" · "),
      };
    });
    return { nearby, friends, recent, sets };
  }
  function ago(time) {
    const elapsed = Math.max(0, Date.now() / 1000 - time);
    if (!Number.isFinite(elapsed)) return "";
    if (elapsed < 60) return "Now";
    if (elapsed < 3600) return Math.floor(elapsed / 60) + " min";
    if (elapsed < 86400) return Math.floor(elapsed / 3600) + " h";
    return Math.floor(elapsed / 86400) + " d";
  }
  function canMap(row) {
    return (
      row.nearby &&
      row.altitude_known !== false &&
      position(row.position) &&
      data.region &&
      Array.isArray(data.grid) &&
      data.grid.length === 2 &&
      data.grid.every(Number.isFinite)
    );
  }
  function showMap(row) {
    if (canMap(row))
      document.dispatchEvent(
        new CustomEvent("cypher-map-position", {
          detail: {
            region: data.region,
            grid: data.grid,
            position: row.position,
          },
        }),
      );
  }
  function chat(row) {
    if (row.id)
      document.dispatchEvent(
        new CustomEvent("cypher-im", {
          detail: { id: row.id, name: row.name },
        }),
      );
  }
  // ui/people/sheet.rs::nickname_and_sets. A hosted detail sheet keeps
  // edits local until the user saves; blur and avatar switches never write.
  const contact = node("section", "");
  contact.id = "personContact";
  contact.hidden = true;
  const access = node("section", "");
  const zoom = node("button", "Zoom in");
  zoom.type = "button";
  zoom.hidden = true;
  access.id = "personAccess";
  access.hidden = true;
  $("personMap").before(zoom);
  $("personFacts").before(access, contact);
  let contactVersion = 0;
  function rights(handle, friend) {
    access.replaceChildren();
    access.hidden = !handle || !friend;
    if (access.hidden || !selected?.id || !active) return;
    const ticket = contactVersion,
      target = selected.id;
    const current = () =>
      active && ticket === contactVersion && target === selected?.id;
    access.append(
      friendPermissions(selected.name, friend, async (action, options) => {
        if (!current() || access.inert) return;
        access.inert = true;
        try {
          const result = await command("social", {
            action,
            target,
            ...options,
            changes: { handle, confirmed: true },
          });
          if (!current()) return;
          rights(result.handle, result.friend);
          document.dispatchEvent(
            new CustomEvent("cypher-friend-rights", {
              detail: { source: "people", id: target },
            }),
          );
        } catch {
          if (current()) {
            rights(null, null);
            notice("Friend permissions changed. Select the friend again.");
          }
        } finally {
          if (current()) access.inert = false;
        }
      }),
    );
  }
  document.addEventListener("cypher-friend-rights", ({ detail }) => {
    if (
      active &&
      selected?.id &&
      detail?.source === "profile" &&
      detail.id === selected.id
    )
      rights(detail.handle, detail.friend);
  });
  function clearContact() {
    contactVersion++;
    access.inert = false;
    rights(null, null);
    zoom.hidden = true;
    zoom.onclick = null;
    zoom.disabled = false;
    contact.hidden = true;
    contact.inert = false;
    contact.replaceChildren();
  }
  async function loadContact(row) {
    clearContact();
    if (
      !active ||
      !command ||
      !row?.id ||
      !(row.nearby || row.friend || row.contact || row.recent)
    )
      return;
    const target = row.id,
      ticket = contactVersion;
    const current = () =>
      active && ticket === contactVersion && selected?.id === target;
    async function change(args, question) {
      if (!current() || contact.inert || !confirm(question)) return;
      contact.inert = true;
      try {
        await command("social", args);
        if (!current()) return;
        loadContact(selected);
        poll();
      } catch {
        if (!current()) return;
        notice(
          "Contact changed or unavailable. Check the selection and try again.",
        );
        loadContact(selected);
      }
    }
    try {
      const state = await command("social", {
        action: "contact_detail",
        target,
      });
      if (!current() || !state.handle || !Array.isArray(state.sets)) return;
      if (state.zoom && state.resident) {
        zoom.hidden = false;
        zoom.onclick = async () => {
          if (!current() || zoom.disabled) return;
          zoom.disabled = true;
          try {
            await command("social", {
              action: "zoom",
              target,
              changes: { handle: state.resident },
            });
            if (current()) notice("Camera focused on " + row.name + ".");
          } catch {
            if (current()) notice("Could not focus on this resident.");
          } finally {
            if (current()) zoom.disabled = false;
          }
        };
      }
      rights(state.resident, state.friend);
      const heading = node("strong", "Nickname and contact sets");
      contact.append(heading);
      if (state.can_name) {
        const form = node("form", ""),
          alias = node("input", "");
        alias.placeholder = "Private nickname";
        alias.setAttribute("aria-label", "Private nickname");
        alias.autocomplete = "off";
        alias.maxLength = 64;
        alias.value = state.nickname || "";
        const save = node("button", "Save");
        save.type = "submit";
        save.disabled = true;
        alias.oninput = () => {
          save.disabled = alias.value.trim() === (state.nickname || "");
        };
        const update = (name) =>
          change(
            {
              action: "contact_nickname",
              target,
              changes: { handle: state.handle, confirmed: true, name },
            },
            name
              ? "Set a private nickname for " + row.name + "?"
              : "Remove the private nickname for " + row.name + "?",
          );
        form.onsubmit = (e) => {
          e.preventDefault();
          if (!save.disabled) update(alias.value.trim());
        };
        form.append(alias, save);
        if (state.nickname) {
          const remove = action("Remove nickname", "x", () => update(""));
          form.append(remove);
        }
        contact.append(form);
      }
      const chips = node("div", "");
      const membership = (s, enabled) =>
        change(
          {
            action: "set_member",
            target: s.id,
            enabled,
            changes: {
              confirmed: true,
              revision: state.revision,
              resident: target,
            },
          },
          (enabled ? "Add " : "Remove ") +
            row.name +
            (enabled ? " to “" : " from “") +
            s.name +
            "”?",
        );
      const menu = node("select", "");
      menu.append(new Option("Add to set…", ""));
      menu.setAttribute("aria-label", "Add to contact set");
      for (const set of state.sets) {
        if (!set.member) {
          menu.append(new Option(set.name, set.id));
          continue;
        }
        const b = action("Remove from " + set.name, "x", () =>
          membership(set, false),
        );
        b.prepend(node("span", set.name));
        chips.append(b);
      }
      if (menu.length > 1 && state.can_add) {
        menu.onchange = () => {
          const set = state.sets.find((s) => s.id === menu.value);
          menu.value = "";
          if (set) membership(set, true);
        };
        chips.append(menu);
      }
      contact.append(chips);
      contact.hidden = !state.can_name && !chips.childElementCount;
    } catch {
      if (current()) clearContact();
    }
  }
  function detail(row) {
    const changed =
      row?.id !== selected?.id ||
      row?.friend !== selected?.friend ||
      row?.nearby !== selected?.nearby;
    selected = row;
    if (changed || !row) loadContact(row);
    sheet.hidden = !row;
    root.classList.toggle("withPerson", !!row);
    if (!row) return;
    $("personAvatar").textContent = initial(row);
    $("personName").textContent = row.name;
    $("personStatus").textContent = [
      row.friend ? "Friend" : "",
      row.online != null ? presence(row) : "",
    ]
      .filter(Boolean)
      .join(" · ");
    const fields = $("personFacts");
    fields.replaceChildren();
    for (const [name, value] of [
      ["Username", row.username],
      [
        "Last interaction",
        row.when ? new Date(1000 * row.when).toLocaleString() : "",
      ],
      ["Met in", row.met],
      ["Other sets", row.otherSets],
      ["Region", row.nearby ? data?.region : ""],
      ["Position", position(row.position) ? pointText(row) : ""],
      ["Distance", Number.isFinite(row.distance) ? rounded(row.distance) : ""],
      ["UUID", row.id],
    ]) {
      if (!value) continue;
      fields.append(node("dt", name), node("dd", value));
    }
    $("personMap").hidden = !canMap(row);
    profile.disabled =
      !row.id || (!row.friend && !row.nearby && !row.recent && !row.contact);
    remove.hidden = !row.contact || !selectedSet() || !!selectedSet().smart;
    $("personIM").disabled = $("personCopy").disabled = !row.id;
    history.disabled = profile.disabled;
    invite.hidden = profile.disabled || !(row.nearby || row.friend);
    invite.disabled = row.friend && !row.nearby && row.online !== true;
    requestTeleport.hidden = profile.disabled || !(row.nearby || row.friend);
    requestTeleport.disabled = row.friend && row.online !== true;
    addFriend.hidden = profile.disabled || row.friend;
  }
  function choose(row) {
    detail(row);
    fit(!!row);
    for (const b of list.querySelectorAll("[data-resident]"))
      b.setAttribute(
        "aria-current",
        String(!!row && b.dataset.resident === row.id),
      );
  }
  $("personBack").onclick = () => choose(null);
  const profile = node("button", "Profile");
  profile.type = "button";
  profile.onclick = () => {
    if (
      selected?.id &&
      (selected.friend ||
        selected.nearby ||
        selected.recent ||
        selected.contact)
    )
      document.dispatchEvent(
        new CustomEvent("cypher-resident-profile", {
          detail: { id: selected.id },
        }),
      );
  };
  // Launch the same profile/offer dialogs as the resident menu. The
  // viewer checks permissions again at confirmation, before sending.
  function residentAction(title, detail) {
    const b = node("button", title);
    b.type = "button";
    b.onclick = () => {
      if (!selected?.id) return;
      document.dispatchEvent(
        new CustomEvent("cypher-resident-profile", {
          detail: { id: selected.id, ...detail },
        }),
      );
    };
    return b;
  }
  const history = residentAction("History", { history: true }),
    invite = residentAction("Offer teleport", { offer: true }),
    requestTeleport = residentAction("Request teleport", {
      requestTeleport: true,
    }),
    addFriend = residentAction("Add friend", { friend: true });
  $("personIM").after(profile, requestTeleport, invite, addFriend, history);
  if (readRecent) {
    const recent = node("button", "Recent");
    recent.type = "button";
    recent.dataset.people = "recent";
    recent.append(node("small", ""));
    root.querySelector(".peopleTabs").append(recent);
  }
  const setTools = node("div", ""),
    setEdit = node("div", ""),
    pages = node("div", "");
  for (const el of [setTools, setEdit, pages]) {
    el.className = "contactSetTools";
    el.hidden = true;
  }
  let setTarget = "",
    setOffset = 0,
    editing = false;
  const setList = node("select", "");
  setList.setAttribute("aria-label", "Contact set");
  const btn = (label, onclick) => {
    const b = node("button", label);
    b.type = "button";
    b.onclick = onclick;
    return b;
  };
  const selectedSet = () =>
    data?.contacts?.options.find((s) => s.id === data.contacts.selected);
  function clearSetEdit() {
    setEdit.hidden = true;
    setEdit.replaceChildren();
  }
  function selectSet(target, offset = 0) {
    issued++;
    pending = false;
    editing = false;
    setTarget = target;
    setOffset = offset;
    choose(null);
    clearSetEdit();
    list.scrollTop = 0;
    list.replaceChildren();
    setTools.inert = true;
    options.hidden = true;
    pages.hidden = true;
    poll();
  }
  async function editSet(action, changes, enabled) {
    if (!active || editing || tab !== "sets" || !data?.contacts) return;
    const request = ++issued;
    clearTimeout(timer);
    pending = editing = true;
    setTools.inert = setEdit.inert = pages.inert = true;
    options.inert = true;
    try {
      const contacts = await command("social", {
        action,
        target: setTarget,
        offset: setOffset,
        ...(enabled == null ? {} : { enabled }),
        changes: {
          ...changes,
          confirmed: true,
          revision: data.contacts.revision,
        },
      });
      if (request !== issued) return;
      if (!Array.isArray(contacts?.rows)) throw Error();
      data.contacts = contacts;
      data.sets = contacts.rows;
      setTarget = contacts.selected;
      setOffset = contacts.offset;
      clearSetEdit();
      if (action === "set_online" || action === "set_create")
        state.sets.sort = sort.value = contacts.status ? "status" : "name";
      if (action !== "set_online" && action !== "set_section") {
        choose(null);
        filter.value = state.sets.query = "";
      }
      render();
    } catch {
      if (request === issued)
        notice(
          "Could not update the contact set. Check the selection and try again.",
        );
    } finally {
      if (request === issued) {
        pending = editing = false;
        setTools.inert = setEdit.inert = pages.inert = false;
        options.inert = false;
        timer = setTimeout(poll, 2500);
      }
    }
  }
  setList.onchange = () => selectSet(setList.value);
  const create = btn("New set", () => {
    const input = node("input", "");
    input.type = "text";
    input.maxLength = 64;
    input.placeholder = "Contact set name";
    input.setAttribute("aria-label", input.placeholder);
    const save = btn("Create", () => {
      const name = input.value.trim();
      if (
        name &&
        confirm("Create the contact set “" + name + "” for this account?")
      )
        editSet("set_create", { name });
    });
    save.disabled = true;
    input.oninput = () => (save.disabled = !input.value.trim());
    setEdit.replaceChildren(input, btn("Cancel", clearSetEdit), save);
    setEdit.hidden = false;
    input.focus();
  });
  const add = btn("Add people", () => {
    const picker = node("select", "");
    picker.setAttribute("aria-label", "Add resident");
    const all = members();
    const ids = new Set(all.sets.map((r) => r.id));
    picker.append(new Option("Choose a friend or nearby resident…", ""));
    for (const row of [...all.friends, ...all.nearby].sort((a, b) =>
      a.name.localeCompare(b.name),
    )) {
      if (!row.id || ids.has(row.id)) continue;
      ids.add(row.id);
      picker.append(
        new Option(
          row.username ? row.name + " · " + row.username : row.name,
          row.id,
        ),
      );
    }
    const save = btn("Add", () => {
      if (
        picker.value &&
        confirm(
          "Add " +
            picker.selectedOptions[0].text +
            " to “" +
            selectedSet().name +
            "”?",
        )
      )
        editSet("set_member", { resident: picker.value }, true);
    });
    save.disabled = true;
    picker.onchange = () => (save.disabled = !picker.value);
    if (picker.length === 1)
      picker.options[0].text = "No new friends or residents nearby.";
    setEdit.replaceChildren(picker, btn("Cancel", clearSetEdit), save);
    setEdit.hidden = false;
    picker.focus();
  });
  const remove = btn("Remove from set", () => {
    if (
      selected?.contact &&
      confirm(
        "Remove " +
          selected.name +
          " from “" +
          selectedSet().name +
          "”? This keeps your friendship unchanged.",
      )
    )
      editSet("set_member", { resident: selected.id }, false);
  });
  remove.hidden = true;
  // ui/contacts/set_editor.rs. These per-set preferences are independent
  // of transient sort and filter choices in this People window.
  const options = node("div", "");
  options.className = "contactSetOptions";
  options.hidden = true;
  function setting(action, label, tip) {
    const row = node("label", "");
    const input = node("input", "");
    input.type = "checkbox";
    row.title = tip;
    row.append(input, label);
    options.append(row);
    input.onchange = () => {
      const set = selectedSet();
      const on = input.checked;
      // Display the existing setting until the worker confirms the edit.
      input.checked = !on;
      if (
        !editing &&
        set &&
        !set.smart &&
        confirm(
          (on ? "Enable" : "Disable") +
            " “" +
            label +
            "” for “" +
            set.name +
            "” on this account?",
        )
      )
        editSet(action, {}, on);
    };
    return input;
  }
  const onlineFirst = setting(
    "set_online",
    "Sort by online status",
    "Show online members first whenever this set is opened.",
  );
  const separate = setting(
    "set_section",
    "Display contact set members separately from others",
    "Show IMs with these residents in their own section in Conversations. If several sets apply, the highest priority one wins.",
  );
  setTools.append(setList, create, add);
  root.querySelector(".peopleToolbar").before(setTools, setEdit, options);
  list.after(pages);
  root.querySelector(".personLinks").append(remove);
  function drawSets() {
    const c = data?.contacts;
    setTools.hidden = tab !== "sets" || !c;
    options.hidden = true;
    options.inert = editing;
    pages.hidden = true;
    if (setTools.hidden) {
      clearSetEdit();
      return;
    }
    setList.replaceChildren(...c.options.map((s) => new Option(s.name, s.id)));
    setList.value = c.selected;
    add.disabled = !selectedSet() || !!selectedSet().smart;
    options.hidden = add.disabled || typeof c.separate !== "boolean";
    onlineFirst.checked = !!c.status;
    separate.checked = !!c.separate;
    if (c.total > c.page_size) {
      const prev = btn("Previous", () =>
        selectSet(c.selected, c.offset - c.page_size),
      );
      const next = btn("Next", () =>
        selectSet(c.selected, c.offset + c.page_size),
      );
      prev.disabled = !c.offset;
      next.disabled = c.offset + c.page_size >= c.total;
      pages.replaceChildren(
        prev,
        node(
          "small",
          c.offset +
            1 +
            "–" +
            Math.min(c.total, c.offset + c.page_size) +
            " of " +
            c.total,
        ),
        next,
      );
      pages.hidden = false;
    }
  }
  if (command) {
    const sets = node("button", "Contact Sets");
    sets.type = "button";
    sets.dataset.people = "sets";
    sets.append(node("small", ""));
    root.querySelector(".peopleTabs").append(sets);
  }
  for (const [name, title] of [
    ["groups", "Groups"],
    ["blocked", "Blocked"],
  ]) {
    const b = node("button", title);
    b.type = "button";
    b.onclick = () =>
      document.dispatchEvent(
        new CustomEvent("cypher-social-open", { detail: { name } }),
      );
    root.querySelector(".peopleTabs").append(b);
  }
  $("personIM").onclick = () => chat(selected);
  $("personMap").onclick = () => showMap(selected);
  $("personCopy").onclick = async () => {
    try {
      await navigator.clipboard.writeText(selected.id);
      notice("Resident UUID copied.");
    } catch {
      notice("Select the UUID in Details to copy it.");
    }
  };
  function action(name, icon, fn) {
    const b = node("button", "");
    b.type = "button";
    b.title = name;
    b.setAttribute("aria-label", name);
    b.append($("floater-" + icon).content.cloneNode(true));
    b.onclick = fn;
    return b;
  }
  function makeRow(row) {
    const item = node("div", "");
    item.className = "personRow";
    item.dataset.band = band(row);
    item.dataset.status = presence(row);
    item.dataset.resident = row.id;
    item.setAttribute(
      "aria-current",
      String(!!row.id && selected?.id === row.id),
    );
    const b = node("button", "");
    b.type = "button";
    b.className = "pickPerson";
    b.title = [row.name, row.username, where(row)].filter(Boolean).join(" · ");
    b.disabled = !row.id;
    b.onclick = () => choose(row);
    const disc = node("span", initial(row));
    disc.className = "peopleDisc";
    const names = node("span", "");
    names.className = "personNames";
    const name = node("strong", row.name);
    name.dir = "auto";
    const sub =
      row.otherSets ||
      (row.recent
        ? row.met
        : row.subtitle && row.name !== row.subtitle
          ? row.subtitle
          : row.nearby
            ? where(row)
            : "");
    names.append(
      name,
      node(
        "small",
        [row.typing ? "Typing…" : row.sitting ? "Sitting" : "", sub]
          .filter(Boolean)
          .join(" · "),
      ),
    );
    b.append(disc, names);
    if (row.friend && tab !== "friends") b.append(node("small", "Friend"));
    const value = node(
      "span",
      tab === "recent"
        ? ago(row.when)
        : tab === "friends" || tab === "sets"
          ? presence(row)
          : Number.isFinite(row.distance)
            ? rounded(row.distance)
            : "—",
    );
    value.className = "peopleValue";
    b.append(value);
    item.append(b);
    if (row.id) {
      const actions = node("div", "");
      actions.className = "personActions";
      actions.append(
        action("Details", "user-filled", () => choose(row)),
        action("Instant message", "message-filled", () => chat(row)),
      );
      if (canMap(row))
        actions.append(action("Show on map", "map", () => showMap(row)));
      item.append(actions);
    }
    return item;
  }
  function render() {
    drawSets();
    const all = members(),
      current = all[tab];
    const needle = filter.value.trim().toLowerCase();
    const visible = current.filter((r) =>
      [r.name, r.username, r.id, r.met, r.otherSets].some((s) =>
        s?.toLowerCase().includes(needle),
      ),
    );
    const online = (r) => (r.online === true ? 0 : r.online === false ? 1 : 2);
    const byName = (a, b) => a.name.localeCompare(b.name);
    visible.sort((a, b) => {
      if (sort.value === "recent") return b.when - a.when || byName(a, b);
      if (sort.value === "distance")
        return a.distance - b.distance || byName(a, b);
      if (sort.value === "status") return online(a) - online(b) || byName(a, b);
      if (sort.value === "username")
        return (a.username || a.name).localeCompare(b.username || b.name);
      return byName(a, b);
    });
    const compact = state[tab].compact;
    root.classList.toggle("dense", compact);
    $("peopleCompact").setAttribute("aria-pressed", String(compact));
    $("peopleRich").setAttribute("aria-pressed", String(!compact));
    for (const b of root.querySelectorAll("[data-people]")) {
      const selected = b.dataset.people === tab;
      b.setAttribute("aria-pressed", String(selected));
      b.querySelector("small").textContent =
        selected && Array.isArray(data?.[tab]) ? current.length : "";
    }
    const count = $("peopleCounts");
    const n =
      tab === "nearby"
        ? current.filter((r) => r.friend).length
        : current.length;
    const friends = n + (n === 1 ? " friend" : " friends");
    count.textContent = !Array.isArray(data?.[tab])
      ? ""
      : tab === "recent"
        ? current.length + " recent"
        : tab === "sets"
          ? current.length +
            " people · " +
            current.filter((r) => r.online).length +
            " online"
          : tab === "nearby"
            ? current.length +
              " near you · " +
              current.filter((r) => r.distance <= 20).length +
              " within earshot · " +
              friends
            : current.filter((r) => r.online === true).length +
              " online · " +
              friends;
    const items = [];
    let last = "";
    for (const row of visible) {
      const title =
        sort.value === "distance" && !compact
          ? ["Whisper · 10 m", "Say · 20 m", "Shout · 100 m", "Beyond"][
              band(row)
            ]
          : sort.value === "status"
            ? presence(row)
            : "";
      if (title && title !== last) {
        const heading = node(
          "h3",
          title +
            (sort.value === "status"
              ? " · " + current.filter((r) => presence(r) === title).length
              : ""),
        );
        items.push(heading);
        last = title;
      }
      items.push(makeRow(row));
    }
    if (!items.length && data)
      items.push(
        node(
          "p",
          !Array.isArray(data[tab])
            ? "This list is unavailable."
            : needle
              ? "No matches."
              : tab === "nearby"
                ? "Nobody nearby."
                : tab === "recent"
                  ? "No recent interactions."
                  : tab === "sets"
                    ? "No members."
                    : "No friends to show.",
        ),
      );
    const y = list.scrollTop;
    const focus = list.contains(document.activeElement)
      ? document.activeElement.closest("[data-resident]")?.dataset.resident
      : null;
    list.replaceChildren(...items);
    list.scrollTop = y;
    if (focus)
      list
        .querySelector('[data-resident="' + focus + '"] .pickPerson')
        ?.focus({ preventScroll: true });
    if (selected) {
      const row =
        (tab === "recent" && all.recent.find((r) => r.id === selected.id)) ||
        (tab === "sets" && all.sets.find((r) => r.id === selected.id)) ||
        all.nearby.find((r) => r.id === selected.id) ||
        all.friends.find((r) => r.id === selected.id);
      detail(
        row || {
          name: selected.name,
          id: selected.id,
          username: selected.username,
        },
      );
    }
  }
  function showTab(name) {
    const reload =
      tab !== name && [tab, name].some((s) => s === "sets" || s === "recent");
    if (reload) {
      clearSetEdit();
      setTools.inert = setEdit.inert = pages.inert = editing = false;
    }
    tab = name;
    choose(null);
    filter.value = state[tab].query;
    filter.placeholder =
      tab === "nearby"
        ? "Filter by name…"
        : tab === "recent"
          ? "Filter by name or region…"
          : tab === "sets"
            ? "Filter this page…"
            : "Filter friends…";
    sort.replaceChildren(
      ...(tab === "nearby"
        ? [
            ["distance", "Distance"],
            ["name", "Name"],
            ["username", "Username"],
          ]
        : [
            tab === "recent"
              ? ["recent", "Most recent"]
              : ["status", "Online first"],
            ["name", "Name"],
            ["username", "Username"],
          ]
      ).map(([value, label]) => new Option(label, value)),
    );
    sort.value = state[tab].sort;
    list.scrollTop = 0;
    render();
    if (reload && active) {
      issued++;
      pending = false;
      if (tab === "recent" || tab === "sets") {
        list.replaceChildren();
        hint.hidden = false;
        hint.querySelector("span").textContent = "Loading…";
        $("peopleRetry").hidden = true;
      }
      poll();
    }
  }
  for (const b of root.querySelectorAll("[data-people]"))
    b.onclick = () => showTab(b.dataset.people);
  filter.oninput = () => {
    state[tab].query = filter.value;
    render();
  };
  sort.onchange = () => {
    state[tab].sort = sort.value;
    render();
  };
  $("peopleCompact").onclick = () => {
    state[tab].compact = true;
    render();
  };
  $("peopleRich").onclick = () => {
    state[tab].compact = false;
    render();
  };
  $("peopleRetry").onclick = () => poll();
  async function poll() {
    if (!active || pending || document.hidden) return;
    const request = issued;
    clearTimeout(timer);
    pending = true;
    try {
      const [result, recents, contacts] = await Promise.all([
        read(),
        tab === "recent" ? readRecent().catch(() => null) : null,
        tab === "sets"
          ? command("social", {
              action: "sets",
              target: setTarget,
              offset: setOffset,
            })
          : null,
      ]);
      if (request !== issued) return;
      if (contacts) {
        if (!Array.isArray(contacts.rows)) throw Error();
        if (
          setTarget !== contacts.selected ||
          data?.contacts?.selected !== contacts.selected ||
          data?.contacts?.status !== contacts.status
        ) {
          state.sets.sort = sort.value = contacts.status ? "status" : "name";
        }
        result.contacts = contacts;
        result.sets = contacts.rows;
        setTarget = contacts.selected;
        setOffset = contacts.offset;
      }
      if (recents) result.recent = recents.recent;
      if (!Array.isArray(result.nearby) && !Array.isArray(result.friends))
        throw Error();
      const changed = JSON.stringify(result) !== JSON.stringify(data);
      data = result;
      hint.hidden = true;
      if (changed || !list.children.length) render();
    } catch {
      if (request !== issued) return;
      if (tab === "sets") {
        setTarget = "";
        setOffset = 0;
      }
      data = null;
      render();
      hint.hidden = false;
      hint.querySelector("span").textContent =
        "People is unavailable on this worker.";
      $("peopleRetry").hidden = false;
    } finally {
      if (request === issued) {
        setTools.inert = false;
        pending = false;
        if (data) timer = setTimeout(poll, tab === "nearby" ? 2500 : 6500);
      }
    }
  }
  function update(next, visible) {
    if (next !== key || (!visible && active)) {
      clearTimeout(timer);
      issued++;
      pending = false;
      active = false;
      clearContact();
      editing = setTools.inert = setEdit.inert = pages.inert = false;
      clearSetEdit();
      if (next !== key) {
        data = null;
        setTarget = "";
        setOffset = 0;
        state.sets.query = "";
        setList.replaceChildren();
        pages.replaceChildren();
        key = next;
        state.nearby.query = state.friends.query = state.recent.query = "";
        showTab("nearby");
      }
    }
    if (!next || !visible || active) return;
    active = true;
    if (selected) loadContact(selected);
    hint.hidden = !!data;
    hint.querySelector("span").textContent = "Loading…";
    $("peopleRetry").hidden = true;
    poll();
  }
  function inspect(row) {
    if (!valid(row.id)) return;
    const all = members();
    const id = row.id.toLowerCase();
    choose(
      all.nearby.find((r) => r.id === id) ||
        all.friends.find((r) => r.id === id) || { id, name: row.name || id },
    );
  }
  document.addEventListener("visibilitychange", () => {
    if (active && !document.hidden) poll();
  });
  return { update, inspect };
}
