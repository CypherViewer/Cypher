"use strict";

function socialToggle(label, checked, onchange) {
  const line = document.createElement("label");
  line.className = "avTick";
  const input = document.createElement("input");
  input.type = "checkbox";
  input.disabled = !onchange;
  input.checked = checked;
  input.onchange = () => {
    input.checked = checked;
    onchange?.(!checked);
  };
  line.append(input, label);
  return line;
}

// ui/people/sheet::granted and received, shared with the profile. Only
// presence and location are editable. The viewer rechecks the old rights.
function friendPermissions(who, friend, change) {
  const body = document.createElement("section");
  body.className = "friendPermissions";
  for (const [title, bits, edit] of [
    ["They can", friend.given, true],
    ["I can", friend.received, false],
  ]) {
    const heading = document.createElement("h4");
    heading.textContent = title;
    body.append(heading);
    for (const [key, mine, theirs] of [
      ["online", "See when I’m online", "See when they’re online"],
      ["map", "Find me on the map", "Find them on the map"],
      ["modify", "Edit my objects", "Edit their objects"],
    ]) {
      const cb =
        edit && key !== "modify"
          ? (enabled) => {
              let prompt =
                (enabled ? "Allow " : "Stop allowing ") +
                who +
                " to " +
                mine.toLowerCase().replace("i’m", "I’m") +
                "?";
              if (key === "map" && enabled && !bits.online)
                prompt += " This also shares your online status.";
              if (key === "online" && !enabled && bits.map)
                prompt += " This also stops sharing your map location.";
              if (confirm(prompt)) change(key, { enabled });
            }
          : null;
      body.append(socialToggle(edit ? mine : theirs, bits[key], cb));
    }
  }
  return body;
}

// Social floaters follow ui/profile/aurora, ui/group_titles and ui/people.
// No browser persistence. A hidden floater or a replaced session immediately
// drops both its data and its outstanding request's right to update the UI.
function createSocial(command, notice) {
  const panels = new Map();
  let scope = "",
    resident = "";
  let intent = "";
  let selectedGroup = "";
  document.addEventListener("cypher-friend-rights", ({ detail }) => {
    if (
      scope &&
      resident &&
      detail?.source === "people" &&
      detail.id === resident
    )
      panels.get("profile")?.refresh();
  });
  document.addEventListener(
    "cypher-group-profile",
    (e) => {
      close("groupProfile");
      selectedGroup = e.detail?.id || "";
    },
    true,
  );
  function close(name, sameLogin = true) {
    panels.get(name)?.(sameLogin);
    panels.delete(name);
  }
  document.addEventListener(
    "cypher-resident-profile",
    (e) => {
      close("profile");
      resident = e.detail?.id || "";
      intent = e.detail?.offer
        ? "offer_tp"
        : e.detail?.requestTeleport
          ? "request_tp"
          : e.detail?.friend
            ? "offer_friend"
            : e.detail?.history
              ? "history"
              : e.detail?.block
                ? "block"
                : "";
    },
    true,
  );

  function update(active, selected, current) {
    const visible = active instanceof Set ? active : new Set([active]);
    const next = current && selected ? selected : "";
    for (const name of panels.keys())
      if (next !== scope || !visible.has(name)) close(name, next === scope);
    if (!visible.has("profile") || scope !== next) resident = intent = "";
    if (!visible.has("groupProfile") || scope !== next) selectedGroup = "";
    scope = next;
    if (!scope) return;
    if (
      selectedGroup &&
      !panels.has("groupProfile") &&
      document.getElementById("groupProfile")
    )
      panels.set(
        "groupProfile",
        groupProfile(document.getElementById("groupProfile"), selectedGroup),
      );
    for (const name of ["profile", "groups", "blocked"]) {
      const mount = document.getElementById(
        name === "profile" ? "residentProfile" : name,
      );
      if (mount && visible.has(name) && !panels.has(name))
        panels.set(name, create(name, mount, resident));
    }
  }

  function node(tag, cls, text) {
    const el = document.createElement(tag);
    if (cls) el.className = cls;
    if (text != null) el.textContent = text;
    return el;
  }
  function button(text, fn, cls) {
    const b = node("button", cls, text);
    b.type = "button";
    b.onclick = fn;
    return b;
  }
  const tick = socialToggle;
  function cell(text, cls = "") {
    const el = node("span", "avCell " + cls, text);
    el.title = text || "";
    return el;
  }

  // Native Group Profile. Membership powers and available data are supplied
  // by the host each time a group, notice or page is selected.
  function membershipFlags(current, act, includeFavorite = false) {
    const flags = node("div", "avBar socialFlags");
    flags.append(
      tick(
        "Receive group chat",
        current.chat === true,
        current.chat == null
          ? null
          : (enabled) => {
              if (
                confirm(
                  enabled
                    ? "Receive group chat from " + current.name + "?"
                    : "Mute " + current.name + " and close its chat?",
                )
              )
                act("group_chat", { enabled, changes: { confirmed: true } });
            },
      ),
      ...(includeFavorite
        ? [
            tick("Favorite", current.favorite, (on) =>
              act("favorite", { enabled: on }),
            ),
          ]
        : []),
      tick("Receive notices", current.notices, (on) =>
        act("notices", { enabled: on }),
      ),
      tick("Show in my profile", current.visible, (on) => {
        if (
          confirm(
            (on ? "Show " : "Hide ") +
              current.name +
              (on ? " in my profile?" : " from my profile?"),
          )
        )
          act("visible", { enabled: on, changes: { confirmed: true } });
      }),
    );
    return flags;
  }

  function groupProfile(mount, id) {
    let closed = false,
      request = 0,
      timer,
      page = "Home",
      data,
      sort = "status",
      reverse = false,
      offset = 0,
      noticeId = "";
    const pane = node("section", "avPane socialPane");
    const hero = node("div", "groupBanner");
    const tabs = node("nav", "avBar socialTabs");
    const tools = node("div", "avBar");
    const list = node("div", "avList");
    const pager = node("div", "avBar avActions");
    const status = node("div", "avMessage");
    status.setAttribute("role", "status");
    const filter = node("input", "avSearch");
    filter.type = "search";
    filter.maxLength = 120;
    filter.oninput = () => {
      if (page !== "Members") return paint();
      clearTimeout(timer);
      request++;
      offset = 0;
      list.scrollTop = 0;
      list.replaceChildren();
      pager.replaceChildren();
      status.textContent = "Searching…";
      timer = setTimeout(() => load("group_view", 0, true), 225);
    };
    const columns = node("div", "memberColumns");
    tools.classList.add("memberFilters");
    const show = node("select");
    show.setAttribute("aria-label", "Show members");
    show.append(
      new Option("All members", "all"),
      new Option("Online", "online"),
    );
    show.onchange = () => {
      offset = 0;
      noticeId = "";
      load("group_view");
    };
    const refresh = button("Refresh", () => {
      noticeId = "";
      offset = 0;
      show.value = "all";
      load("group_refresh");
    });
    pane.append(hero, tabs, tools, columns, list, pager, status);
    mount.replaceChildren(pane);
    const date = (time) =>
      time ? new Date(time * 1000).toLocaleDateString() : "";
    function navigate(name) {
      const reset = page === "Members" && !!filter.value;
      page = name;
      noticeId = "";
      filter.value = "";
      render();
      list.scrollTop = 0;
      if (reset) load("group_view");
    }
    function render() {
      const d = data;
      const heading = node("div", "avBar");
      const im = button("Group IM", () =>
        document.dispatchEvent(
          new CustomEvent("cypher-group-im", { detail: { name: d.name, id } }),
        ),
      );
      im.disabled = !d.can_chat;
      heading.append(cell(d.name, "avStrong"), im, refresh);
      const sub = [
        d.active ? "Active" : "",
        d.title ? "Member as " + d.title : "Member",
        d.members != null ? d.members + " members" : "",
        d.online != null ? d.online + " online" : "",
      ]
        .filter(Boolean)
        .join(" · ");
      hero.replaceChildren(heading, cell(sub, "avSoft"));
      if (page === "Notices" && !d.notices) page = "Home";
      tabs.replaceChildren();
      for (const title of ["Home", "Members", "Notices"]) {
        const tab = button(
          title +
            (title === "Notices" && d.unread ? " (" + d.unread + ")" : ""),
          () => navigate(title),
        );
        tab.disabled = title === "Notices" && !d.notices;
        tab.setAttribute("aria-pressed", String(page === title));
        tabs.append(tab);
      }
      columns.replaceChildren();
      filter.placeholder =
        page === "Members" ? "Filter members…" : "Filter notices…";
      filter.setAttribute(
        "aria-label",
        page === "Members" ? "Filter members" : "Filter notices",
      );
      if (page === "Members") {
        const selected = show.value;
        show.replaceChildren(
          new Option("All members", "all"),
          new Option("Online", "online"),
        );
        for (const role of d.filters || [])
          show.add(new Option(role.name, role.id));
        if ([...show.options].some((o) => o.value === selected))
          show.value = selected;
        if (show.parentNode !== tools) tools.replaceChildren(filter, show);
        const headers = [
          ["name", "Name"],
          ["title", "Title"],
          ["status", "Status"],
        ];
        if (d.manage) headers.push(["donation", "Donation"]);
        columns.classList.toggle("canManage", !!d.manage);
        for (const [key, title] of headers) {
          const header = button(
            title + (sort === key ? (reverse ? " ↓" : " ↑") : ""),
            () => {
              reverse = sort === key && !reverse;
              sort = key;
              offset = 0;
              list.scrollTop = 0;
              load("group_view");
            },
          );
          header.setAttribute("aria-label", title);
          columns.append(header);
        }
      } else if (page === "Notices" && !noticeId) tools.replaceChildren(filter);
      else tools.replaceChildren();
      paint();
    }
    async function setMembership(action, args) {
      if (closed || pane.inert) return;
      clearTimeout(timer);
      const ticket = ++request;
      pane.inert = true;
      try {
        await command("social", { action, target: id, ...args });
        if (closed || ticket !== request) return;
        if (action === "group_chat" && !args.enabled)
          document.dispatchEvent(
            new CustomEvent("cypher-group-closed", { detail: { id } }),
          );
        panels.get("groups")?.refresh();
        await load("group_view");
      } catch {
        if (!closed && ticket === request) {
          pane.inert = false;
          status.textContent =
            "Could not update this group. Refresh and try again.";
        }
      }
    }
    function membership(body, m) {
      body.append(membershipFlags(m, setMembership));
      if (!m.titles?.length) return;
      const row = node("label", "avBar");
      const selector = node("select");
      selector.setAttribute("aria-label", "My group title");
      const empty = new Option("Choose a title…", "");
      empty.disabled = true;
      selector.append(empty);
      for (const t of m.titles) selector.append(new Option(t.title, t.id));
      const selected = m.titles.find((t) => t.selected)?.id || "";
      selector.value = selected;
      selector.disabled = !m.can_title;
      selector.onchange = () => {
        const title = m.titles.find((t) => t.id === selector.value);
        selector.value = selected;
        if (
          !title ||
          title.selected ||
          !confirm("Use the title “" + title.title + "” in " + m.name + "?")
        )
          return;
        load("group_profile_title", 0, false, title.id);
      };
      row.append("Title", selector);
      body.append(row);
    }
    function noticeRow(n) {
      const row = button(
        "",
        () => {
          page = "Notices";
          noticeId = n.id;
          load("group_notice");
          list.scrollTop = 0;
        },
        "avRow groupLine",
      );
      row.append(
        cell(n.subject || "(No subject)", n.read ? "" : "avStrong"),
        cell(
          [n.from, date(n.time), n.attachment ? "Attachment" : ""]
            .filter(Boolean)
            .join(" · "),
          "avSoft",
        ),
      );
      return row;
    }
    function paint() {
      const scroll = list.scrollTop;
      list.replaceChildren();
      pager.replaceChildren();
      const d = data;
      const matches = (...values) =>
        values.some((v) =>
          v?.toLowerCase().includes(filter.value.toLowerCase().trim()),
        );
      if (page === "Home") {
        const body = node("div", "socialBody");
        const about = d.profile;
        if (about) {
          body.append(
            cell(
              [
                about.moderate ? "Moderate" : "General",
                about.open ? "Open enrollment" : "Invitation only",
                about.fee > 0 ? "L$" + about.fee : "Free",
              ].join(" · "),
              "avSoft",
            ),
            node("h4", "", "Charter"),
            node("p", "socialBio", about.charter || "No charter."),
          );
        }
        if (d.notices?.length) {
          body.append(node("h4", "", "Latest notices"));
          for (const n of d.notices.slice(0, 3)) body.append(noticeRow(n));
        }
        if (d.roles.length || d.membership) {
          body.append(node("h4", "", "Me in this group"));
          if (d.membership) membership(body, d.membership);
          for (const role of d.roles) {
            body.append(
              cell(
                [role.name, role.title].filter(Boolean).join(" · "),
                "avStrong",
              ),
            );
            if (role.description)
              body.append(node("p", "socialBio", role.description));
          }
        }
        list.append(body);
      } else if (page === "Members") {
        for (const member of d.rows) {
          const name = member.name || "…";
          const row = member.resident
            ? button(
                "",
                () =>
                  document.dispatchEvent(
                    new CustomEvent("cypher-resident-profile", {
                      detail: { id: member.resident },
                    }),
                  ),
                "avRow",
              )
            : node("div", "avRow");
          if (member.resident) row.title = "Profile";
          row.classList.add("memberColumns");
          row.classList.toggle("canManage", !!d.manage);
          const summary = node("div", "socialName");
          summary.append(cell(name));
          if (member.badge) summary.append(cell(member.badge, "avStrong"));
          const title = node("div", "socialName memberTitle");
          title.append(cell(member.title, "avSoft"));
          if (d.manage && member.roles?.length)
            title.append(cell(member.roles.join(", "), "avSoft"));
          row.append(summary, title, cell(member.status, "socialMeta"));
          if (d.manage)
            row.append(
              cell(
                member.donation != null ? member.donation + " m²" : "—",
                "socialMeta",
              ),
            );
          list.append(row);
        }
        const pageBy = (n) => {
          offset = n;
          load("group_view");
          list.scrollTop = 0;
        };
        const prev = button("Previous", () =>
          pageBy(Math.max(0, d.offset - 48)),
        );
        const next = button("Next", () => pageBy(d.offset + 48));
        prev.disabled = d.offset === 0;
        next.disabled = d.offset + 48 >= d.total;
        pager.append(
          prev,
          cell(
            d.total
              ? d.offset +
                  1 +
                  "–" +
                  Math.min(d.offset + 48, d.total) +
                  " of " +
                  d.total
              : "0 members",
            "avSoft",
          ),
          next,
        );
      } else if (noticeId) {
        const n = d.notice;
        pager.append(button("All notices", () => navigate("Notices")));
        if (n?.id === noticeId) {
          const body = node("div", "socialBody");
          body.append(
            node("h4", "", n.subject || "(No subject)"),
            cell([n.from, date(n.time)].filter(Boolean).join(" · "), "avSoft"),
            node("p", "socialBio", n.body),
          );
          if (n.attachment)
            body.append(cell("Attachment · " + n.attachment, "avSoft"));
          list.append(body);
        } else list.append(node("p", "avEmpty", "Loading notice…"));
      } else {
        for (const n of d.notices)
          if (matches(n.subject, n.from)) list.append(noticeRow(n));
      }
      if (!list.children.length)
        list.append(
          node(
            "p",
            "avEmpty",
            filter.value
              ? "No matches."
              : d.pending
                ? "Loading…"
                : page === "Members"
                  ? "No members."
                  : "No notices.",
          ),
        );
      list.scrollTop = scroll;
    }
    async function load(action, polls = 0, typing = false, role = "") {
      const ticket = ++request;
      clearTimeout(timer);
      if (!polls) {
        status.textContent = "Loading…";
        pane.inert = !typing;
      }
      try {
        const result = await command("social", {
          action,
          target: id,
          offset,
          filter: show.value || "all",
          query: page === "Members" ? filter.value.trim() : "",
          changes: {
            sort,
            reverse,
            ...(noticeId ? { notice: noticeId } : {}),
            ...(role ? { role, confirmed: true } : {}),
          },
        });
        if (ticket !== request || closed) return;
        if (result?.id !== id || !Array.isArray(result.rows)) throw Error();
        const changed =
          !polls || JSON.stringify(data) !== JSON.stringify(result);
        data = result;
        offset = data.offset;
        if (action === "group_profile_title") panels.get("groups")?.refresh();
        if (changed) render();
        const pending = noticeId ? !data.notice : data.pending;
        if (pending && polls < 7)
          timer = setTimeout(
            () => load("group_view", polls + 1),
            polls < 3 ? 700 : 1600,
          );
        status.textContent = !pending
          ? page === "Members" && data.unknown
            ? data.unknown + " member names are not yet cached."
            : ""
          : polls < 7
            ? "Loading…"
            : "Still waiting for the grid. Use Refresh to try again.";
      } catch {
        if (ticket !== request || closed) return;
        data = null;
        hero.replaceChildren(refresh);
        for (const el of [tabs, tools, columns, list, pager])
          el.replaceChildren();
        status.textContent =
          "Group unavailable. Refresh or choose another group.";
      } finally {
        if (ticket === request && !closed) pane.inert = false;
      }
    }
    load("group_open");
    const close = () => {
      closed = true;
      clearTimeout(timer);
      mount.replaceChildren();
    };
    close.refresh = () => {
      if (!closed && !pane.inert) load("group_view");
    };
    return close;
  }

  function create(name, mount, target) {
    const profile = name === "profile",
      groups = name === "groups";
    const pane = node("section", "avPane socialPane");
    const bar = node("div", "avBar"),
      main = node("div", "avList"),
      details = node("div", "socialDetails"),
      footer = node("div", "avBar avActions"),
      status = node("div", "avMessage");
    status.setAttribute("role", "status");
    const heading = cell("", "avStrong");
    const search = node("input", "avSearch");
    search.type = "search";
    search.placeholder = groups ? "Filter groups…" : "Filter blocked…";
    search.maxLength = 120;
    search.setAttribute("aria-label", search.placeholder.slice(0, -1));
    const refresh = button("Refresh", () =>
      load(name === "blocked" ? name : name + "_refresh"),
    );
    bar.append(profile ? heading : search, refresh);
    pane.append(bar, main, details, footer, status);
    mount.replaceChildren(pane);
    let data = null,
      chosen = "",
      currentPick = "",
      pickTimer,
      offset = 0,
      page = profile && intent === "history" ? "History" : "About",
      reviewBlock = profile && intent === "block",
      proposal =
        profile && ["offer_tp", "request_tp", "offer_friend"].includes(intent)
          ? intent
          : "",
      draft = null,
      polls = 0,
      pending = 0,
      filterTimer,
      timer,
      closed = false;
    const roleChoice = new Map();
    function message(text, bad = false) {
      status.classList.toggle("avError", bad);
      status.textContent = text;
    }
    search.oninput = () => {
      offset = 0;
      main.scrollTop = 0;
      if (groups) {
        if (data) render();
        return;
      }
      clearTimeout(filterTimer);
      clearTimeout(timer);
      pending++;
      pane.inert = false;
      main.replaceChildren();
      footer.replaceChildren();
      filterTimer = setTimeout(() => load(name), 220);
    };
    async function load(action, args = {}, retry = false) {
      if (closed) return;
      clearTimeout(timer);
      clearTimeout(filterTimer);
      const ticket = ++pending;
      const edit = action !== name && !action.endsWith("_refresh");
      if (!retry) polls = 0;
      if (edit) pane.inert = true;
      if (!retry) message(edit ? "Updating…" : "Loading…");
      try {
        const result = await command("social", {
          action,
          ...(profile
            ? { target }
            : groups
              ? {}
              : { query: search.value.trim(), offset }),
          ...args,
        });
        if (closed || ticket !== pending) return;
        if (!result || (profile ? !result.handle : !Array.isArray(result.rows)))
          throw Error();
        const changed =
          !retry || JSON.stringify(result) !== JSON.stringify(data);
        data = result;
        if (["offer_tp", "request_tp", "offer_friend"].includes(action)) {
          proposal = "";
          draft = null;
          notice(
            action === "request_tp" ? "Teleport request sent." : "Offer sent.",
          );
        }
        if (action === "group_chat" && !args.enabled)
          document.dispatchEvent(
            new CustomEvent("cypher-group-closed", {
              detail: { id: args.target },
            }),
          );
        if (!profile && !groups) offset = data.offset;
        if (changed) render();
        const awaiting =
          data.pending || ["activate", "deactivate", "title"].includes(action);
        if (awaiting && polls++ < 5) {
          message(
            profile
              ? "Loading profile…"
              : groups
                ? "Waiting for group titles…"
                : "Loading block list…",
          );
          timer = setTimeout(
            () => load(name, {}, true),
            polls < 3 ? 900 : 2000,
          );
        } else if (awaiting)
          message("Still waiting for the grid. Use Refresh to try again.");
        else if (name === "blocked" && !data.writable)
          message("Cached list. Editing is unavailable.");
        else message("");
        if (edit && ((profile && action === "block") || name === "blocked")) {
          const sibling = profile ? "blocked" : "profile";
          panels.get(sibling)?.refresh();
        }
        if (groups && edit && args.target === selectedGroup)
          panels.get("groupProfile")?.refresh();
        if (
          profile &&
          ["online", "map", "block", "end_friend"].includes(action)
        )
          document.dispatchEvent(
            new CustomEvent("cypher-friend-rights", {
              detail: {
                source: "profile",
                id: target,
                handle: data.handle,
                friend: data.blocked ? null : data.friend,
              },
            }),
          );
        if (action === "zoom")
          notice("Camera focused on " + (data.name || "resident") + ".");
      } catch {
        if (closed || ticket !== pending) return;
        if (profile && !edit) {
          dropHistory();
          details.replaceChildren();
          main.replaceChildren();
          footer.replaceChildren();
          heading.textContent = "";
        }
        message(
          edit
            ? "Could not apply that change. Refresh and try again."
            : "Unavailable. Refresh or select again.",
          true,
        );
      } finally {
        if (!closed && ticket === pending) pane.inert = false;
      }
    }

    function render() {
      clearTimeout(pickTimer);
      const scroll = main.scrollTop,
        detailScroll = details.scrollTop;
      main.replaceChildren();
      details.replaceChildren();
      footer.replaceChildren();
      if (profile) renderProfile();
      else if (groups) renderGroups();
      else renderBlocked();
      main.scrollTop = scroll;
      details.scrollTop = detailScroll;
    }
    function change(action, args = {}) {
      load(action, {
        ...args,
        changes: { handle: data.handle, confirmed: true, ...args.changes },
      });
    }
    let archive;
    function dropHistory(sameLogin = true) {
      archive?.close(sameLogin);
      archive = null;
    }
    // Keep the draft inside the selected login's floater. A review request
    // only validates text. Publishing needs its matching one-value proof,
    // a deliberate second click and a final grid-facing confirmation.
    function editProfile(body, original, pick = "") {
      if (
        closed ||
        !data.own ||
        data.pending ||
        !original.revision ||
        !body.isConnected
      )
        return;
      const subject = pick ? "pick" : "About";
      const op = pick ? "profile_pick" : "profile_about";
      const who = data.name || data.username || "the signed-in avatar";
      const editor = node("section", "profileEditor");
      const feedback = node("div", "avSoft");
      feedback.setAttribute("role", "status");
      const fields = node("div", "profileFields");
      const counter = node("small", "avSoft");
      const title = node("input");
      title.setAttribute("aria-label", "Pick name");
      title.autocomplete = "off";
      title.value = pick ? original.name : "";
      const text = node("textarea");
      text.setAttribute("aria-label", pick ? "Pick description" : "About text");
      text.value = pick ? original.description : original.about;
      text.autocomplete = "off";
      const before = text.value;
      const limit = pick ? 1023 : 4096;
      const review = button("Review changes", () => submit(false), "avPrimary");
      const back = button("Back to edit", () => write());
      const publish = button(
        "Publish changes",
        () => submit(true),
        "avPrimary",
      );
      const cancel = button("Cancel", () => {
        refresh.disabled = false;
        render();
      });
      const commands = node("div", "avBar");
      const content = node("div", "profileFields");
      editor.append(
        node("strong", "", (pick ? "Edit pick" : "Edit About") + " · " + who),
        content,
        feedback,
        commands,
      );
      body.replaceChildren(editor);
      main.querySelector(".socialTabs").inert = true;
      refresh.disabled = true;
      const current = () => !closed && editor.isConnected;
      let proof = "",
        values;
      function changed() {
        const bytes = new TextEncoder().encode(text.value).length;
        const titleLength = Array.from(title.value).length;
        const validName = !pick || (title.value.trim() && titleLength <= 63);
        const dirty =
          text.value !== before || (pick && title.value !== original.name);
        review.disabled =
          !dirty ||
          !validName ||
          (!pick && !text.value.trim()) ||
          bytes > limit;
        counter.textContent =
          (pick ? "Name " + titleLength + "/63 · Description " : "") +
          bytes +
          "/" +
          limit +
          " bytes";
        counter.classList.toggle("avError", bytes > limit || !validName);
        feedback.textContent = "";
      }
      function write() {
        proof = "";
        content.replaceChildren(fields);
        commands.replaceChildren(cancel, review);
        changed();
        main.scrollTop = 0;
        text.focus({ preventScroll: true });
      }
      if (pick) fields.append(node("span", "", "Name"), title);
      fields.append(
        node("span", "", pick ? "Description" : "About"),
        text,
        counter,
      );
      title.oninput = text.oninput = changed;
      async function submit(save) {
        if (!current() || editor.inert || (!save && review.disabled)) return;
        if (
          save &&
          (!proof ||
            !confirm(
              "Publish these public " + subject + " changes for " + who + "?",
            ))
        )
          return;
        if (!save)
          values = {
            handle: data.handle,
            revision: original.revision,
            ...(pick
              ? { pick, name: title.value, description: text.value }
              : { about: text.value }),
          };
        editor.inert = true;
        feedback.textContent = save
          ? "Requesting update…"
          : "Checking changes…";
        try {
          const result = await command("social", {
            action: op + (save ? "_save" : "_review"),
            target: "",
            changes: save
              ? { ...values, confirmed: true, review: proof }
              : values,
          });
          if (!current()) return;
          if (save) {
            if (!result.requested) throw Error();
            refresh.disabled = false;
            notice("Update requested. Refresh to verify the grid’s response.");
            editor.replaceChildren(node("div", "", "Update requested."));
            await load("profile");
            return;
          }
          if (!result.review) throw Error();
          proof = result.review;
          const snapshot = (label, name, description) => {
            const part = node("div", "profileFields");
            part.append(node("strong", "avSoft", label));
            if (pick) part.append(node("strong", "", name));
            part.append(node("div", "socialBio", description || "(empty)"));
            return part;
          };
          content.replaceChildren(
            snapshot("Current", original.name, before),
            snapshot(
              "Proposed",
              values.name,
              pick ? values.description : values.about,
            ),
          );
          feedback.textContent = pick
            ? "Only the public name and description will change. The picture and location stay the same."
            : "This text will appear on your public profile.";
          commands.replaceChildren(cancel, back, publish);
          main.scrollTop = 0;
        } catch {
          if (!current()) return;
          if (save) {
            proof = "";
            commands.replaceChildren(cancel);
            feedback.textContent =
              "Update not confirmed. Refresh the profile before trying again.";
          } else
            feedback.textContent =
              "Could not review. Use plain text without links or IDs, or refresh the profile.";
        } finally {
          if (current()) editor.inert = false;
        }
      }
      write();
    }
    function visibilityCard(body, settings) {
      const section = node("section", "profileVisibility");
      section.append(node("strong", "", "Visibility"));
      body.append(section);
      for (const [field, label, on, off] of [
        [
          "search",
          "Show in search",
          "Residents will be able to find your profile in search.",
          "Your profile will no longer appear in search.",
        ],
        [
          "full",
          "Show full birth date",
          "Residents will see the year you joined, along with the month and day.",
          "Residents will see only the month and day you joined.",
        ],
      ]) {
        if (typeof settings[field] !== "boolean") continue;
        section.append(
          socialToggle(label, settings[field], (enabled) =>
            review(field, label, enabled, enabled ? on : off),
          ),
        );
      }
      async function review(field, label, enabled, impact) {
        const current = () => !closed && section.isConnected;
        if (!current() || section.inert || !data.own) return;
        const changes = {
          field,
          enabled,
          revision: settings.revision,
          handle: data.handle,
        };
        const description = label + " · " + (enabled ? "Off → On" : "On → Off");
        const who = data.name || data.username || "the signed-in avatar";
        section.inert = true;
        try {
          const result = await command("social", {
            action: "profile_visibility_review",
            target: "",
            changes,
          });
          if (!current()) return;
          if (!result.review) throw Error();
          const confirmButton = button(
            "Publish changes",
            async () => {
              if (
                !current() ||
                section.inert ||
                !confirm(
                  "Update profile visibility for " + who + "?\n\n" + impact,
                )
              )
                return;
              pane.inert = true;
              try {
                const saved = await command("social", {
                  action: "profile_visibility_save",
                  target: "",
                  changes: {
                    ...changes,
                    review: result.review,
                    confirmed: true,
                  },
                });
                if (!current()) return;
                if (!saved.requested) throw Error();
                notice("Visibility update requested. Refresh to verify.");
                await load("profile");
              } catch {
                if (current()) {
                  pane.inert = false;
                  render();
                  message(
                    "Update not confirmed. Refresh the profile before trying again.",
                    true,
                  );
                }
              }
            },
            "avPrimary",
          );
          const controls = node("div", "avBar");
          controls.append(button("Cancel", render), confirmButton);
          section.replaceChildren(
            node("strong", "", description),
            node("div", "", impact),
            controls,
          );
          section.scrollIntoView({ block: "nearest" });
        } catch {
          if (current())
            message(
              "Visibility changed. Refresh the profile and try again.",
              true,
            );
        } finally {
          if (current()) section.inert = false;
        }
      }
    }

    // ui/profile/aurora/tabs::picks features the selected pick above
    // the chooser. No thumbnails or snapshot asset keys cross the bridge.
    function profilePicks(body, rows) {
      const choices = node("div", "socialChoices");
      body.append(choices);
      const feature = node("div", "socialPick");
      let version = 0;
      function show(row) {
        clearTimeout(pickTimer);
        currentPick = row.pick;
        const ticket = ++version;
        const current = () =>
          !closed &&
          page === "Picks" &&
          feature.isConnected &&
          ticket === version;
        for (const choice of choices.querySelectorAll("button")) {
          choice.setAttribute(
            "aria-pressed",
            String(choice.dataset.pick === currentPick),
          );
        }
        feature.replaceChildren(
          node("strong", "", row.name),
          node("span", "avSoft", "Loading…"),
        );
        body.prepend(feature);
        main.scrollTop = 0;
        async function read(attempt) {
          if (!current()) return;
          try {
            const result = await command("social", {
              action: attempt ? "profile_pick_check" : "profile_pick",
              target,
              changes: { handle: data.handle, pick: row.pick },
            });
            if (!current()) return;
            if (result.pending) {
              if (attempt < 6) {
                pickTimer = setTimeout(
                  () => read(attempt + 1),
                  attempt < 3 ? 650 : 1500,
                );
                return;
              }
              throw Error();
            }
            feature.replaceChildren(
              node("strong", "", result.name || row.name),
            );
            const dest = result.location;
            if (dest)
              feature.append(
                node(
                  "div",
                  "avSoft",
                  dest.region +
                    " (" +
                    dest.position.map(Math.round).join(", ") +
                    ")",
                ),
              );
            if (result.description)
              feature.append(node("div", "socialBio", result.description));
            if (dest) {
              const controls = node("div", "avBar");
              const dispatch = (event) => {
                if (current())
                  document.dispatchEvent(
                    new CustomEvent(event, { detail: dest }),
                  );
              };
              controls.append(
                button(
                  "Teleport",
                  () => dispatch("cypher-profile-teleport"),
                  "avPrimary",
                ),
              );
              if (result.map)
                controls.append(
                  button("Map", () => dispatch("cypher-map-position")),
                );
              feature.append(controls);
            }
            if (data.own && !data.pending && result.revision) {
              feature.append(
                button("Edit pick", () => editProfile(body, result, row.pick)),
              );
            }
          } catch {
            if (current())
              feature.replaceChildren(
                node("span", "avSoft", "Pick unavailable."),
                button("Retry", () => show(row)),
              );
          }
        }
        read(0);
      }
      for (const row of rows) {
        if (!row.pick) {
          choices.append(node("p", "", row.name ?? row));
          continue;
        }
        const pick = button("", () => show(row), "avRow");
        pick.append(cell(row.name));
        pick.dataset.pick = row.pick;
        choices.append(pick);
      }
      const selected =
        rows.find((row) => row.pick && row.pick === currentPick) ??
        rows.find((row) => row.pick);
      if (selected) show(selected);
    }
    function offerPane(d, who) {
      const tp = proposal === "offer_tp",
        request = proposal === "request_tp",
        currentPlace = tp ? d.offer?.place : "";
      if (
        d.blocked ||
        (tp ? !d.offer : request ? !d.request : !d.friend_offer)
      ) {
        if (request)
          details.append(
            node(
              "p",
              "avSoft",
              "Teleport requests are unavailable. Check your online status and their availability.",
            ),
          );
        proposal = "";
        draft = null;
        return;
      }
      const title = tp
        ? "Offer teleport"
        : request
          ? "Request teleport"
          : "Add friend";
      if (!draft || draft.action !== proposal || draft.place !== currentPlace) {
        const field = node("input", "avSearch");
        field.type = "text";
        field.setAttribute(
          "aria-label",
          request ? "Request message" : "Offer message",
        );
        if (request) field.placeholder = "Message (optional)";
        field.value = tp
          ? "Join me in " + d.offer.region + "."
          : request
            ? ""
            : "Would you like to be friends?";
        draft = { action: proposal, place: currentPlace, field };
      }
      const input = draft.field;
      const send = button(
        request ? "Send request" : "Send offer",
        () => {
          if (send.disabled || closed) return;
          const text = input.value;
          const question = tp
            ? "Send " +
              who +
              " a teleport offer and share your current location in " +
              d.offer.region +
              "?"
            : request
              ? "Ask " + who + " to teleport you to their location?"
              : "Send " + who + " a friendship offer?";
          if (confirm(question + "\n\n" + text))
            change(proposal, {
              changes: { text, ...(tp ? { place: currentPlace } : {}) },
            });
        },
        "avPrimary",
      );
      const count = cell("", "avSoft");
      const limit = tp ? d.offer.limit : 1023;
      input.oninput = () => {
        const bytes = new TextEncoder().encode(input.value).length;
        const length = tp ? Array.from(input.value).length : bytes;
        count.textContent = length + " / " + limit + (tp ? "" : " bytes");
        send.disabled =
          length > limit || bytes > 1023 || (!request && !input.value.trim());
      };
      input.oninput();
      const actions = node("div", "avBar avActions");
      actions.append(
        count,
        button("Cancel", () => {
          proposal = "";
          draft = null;
          render();
        }),
        send,
      );
      details.append(cell(title + " · " + who, "avStrong"), input, actions);
    }
    function renderProfile() {
      const d = data,
        who = d.name || d.username || (d.own ? "My profile" : "Resident");
      heading.textContent = heading.title = who;
      const summary = node("div", "socialSummary"),
        text = node("div", "socialName");
      summary.append(
        node("span", "peopleDisc", Array.from(who)[0].toUpperCase()),
        text,
      );
      if (d.username && d.username !== who) text.append(cell(d.username));
      text.append(
        cell(
          [
            d.status,
            d.friend ? "Friend" : "",
            d.nearby ? "Nearby" : "",
            d.nearby?.typing ? "Typing" : "",
            d.nearby?.sitting ? "Sitting" : "",
            d.blocked ? "Blocked" : "",
          ]
            .filter(Boolean)
            .join(" · "),
          "avSoft",
        ),
      );
      if (d.detail?.born) text.append(cell("Born " + d.detail.born, "avSoft"));
      const tabs = node("nav", "avBar socialTabs");
      const tabNames = ["About", "Groups", "Picks"];
      if (d.friend) tabNames.push("Permissions");
      if (!d.own) tabNames.push("History");
      if (!tabNames.includes(page)) page = "About";
      for (const name of tabNames) {
        const b = button(name, () => {
          if (page === "History" && name !== "History") dropHistory();
          page = name;
          render();
          main.scrollTop = 0;
        });
        b.setAttribute("aria-pressed", String(page === name));
        tabs.append(b);
      }
      const body = node("div", "socialBody");
      main.append(summary, tabs, body);
      if (page === "History") {
        archive ??= createHistoryViewer(command, target, main);
        body.append(archive.view);
      } else if (page === "Permissions") {
        body.append(friendPermissions(who, d.friend, change));
      } else if (!d.detail)
        body.append(
          node(
            "p",
            "avSoft",
            d.pending ? "Loading…" : "No profile information.",
          ),
        );
      else if (page === "About") {
        body.append(
          node("p", "socialBio", d.detail.about || "No description."),
        );
        if (d.own && !d.pending && d.detail.revision)
          body.append(button("Edit About", () => editProfile(body, d.detail)));
        if (d.own && !d.pending && d.detail.visibility?.revision)
          visibilityCard(body, d.detail.visibility);
      } else {
        const values = page === "Groups" ? d.detail.groups : d.detail.picks;
        if (page === "Picks") profilePicks(body, values);
        else
          for (const row of values) {
            if (!row.group) {
              body.append(node("p", "", row.name ?? row));
              continue;
            }
            const open = button(
              "",
              () =>
                document.dispatchEvent(
                  new CustomEvent("cypher-group-profile", {
                    detail: { id: row.group },
                  }),
                ),
              "avRow",
            );
            open.append(
              cell(row.name),
              cell("Group Profile", "avSoft socialMeta"),
            );
            body.append(open);
          }
        if (!values.length)
          body.append(
            node(
              "p",
              "avSoft",
              page === "Groups" ? "No groups listed." : "No picks.",
            ),
          );
      }
      if (!d.own) {
        const im = button(
          "IM",
          () =>
            document.dispatchEvent(
              new CustomEvent("cypher-im", {
                detail: { id: target, name: who },
              }),
            ),
          "avPrimary",
        );
        im.disabled = d.blocked;
        footer.append(im);
        const start = (action) => {
          reviewBlock = false;
          proposal = action;
          render();
          draft?.field.focus();
        };
        if (!d.blocked && d.offer)
          footer.append(button("Offer teleport", () => start("offer_tp")));
        if (!d.blocked && d.request)
          footer.append(button("Request teleport", () => start("request_tp")));
        if (!d.blocked && d.friend_offer)
          footer.append(button("Add friend", () => start("offer_friend")));
        if (d.friend)
          footer.append(
            button("Remove friend", () => {
              if (
                confirm(
                  "Remove " +
                    who +
                    " from your friends list? This ends your friendship.",
                )
              )
                change("end_friend");
            }),
          );
        if (proposal) offerPane(d, who);
        if (d.nearby?.loaded)
          footer.append(button("Zoom in", () => change("zoom")));
        if (d.allow_block) {
          const action = d.blocked ? "Unblock" : "Block";
          const apply = () => {
            if (
              confirm(
                action +
                  " " +
                  who +
                  "?" +
                  (d.blocked ? " This also clears their local blocks." : ""),
              )
            ) {
              reviewBlock = false;
              change("block", { enabled: !d.blocked });
            }
          };
          if (reviewBlock && !d.blocked) {
            const actions = node("div", "avBar avActions");
            actions.append(
              button("Cancel", () => {
                reviewBlock = false;
                render();
              }),
              button("Confirm block", apply),
            );
            details.append(cell("Block " + who + "?", "avStrong"), actions);
          } else {
            reviewBlock = false;
            footer.append(button(action, apply));
          }
        }
      }
    }

    function renderGroups() {
      const d = data;
      const active = d.rows.find((r) => r.active);
      const rows = d.rows
        .filter((r) =>
          r.name.toLowerCase().includes(search.value.trim().toLowerCase()),
        )
        .sort(
          (a, b) =>
            Number(b.favorite) - Number(a.favorite) ||
            a.name.localeCompare(b.name),
        );
      const current =
        rows.find((r) => r.id === chosen) ||
        rows.find((r) => r.active) ||
        rows[0];
      chosen = current?.id;
      for (const r of rows) {
        const b = button(
          "",
          () => {
            chosen = r.id;
            render();
          },
          "avRow",
        );
        b.setAttribute("aria-pressed", String(r.id === chosen));
        b.append(
          cell(r.name),
          cell(
            [r.favorite ? "Favorite" : "", r.active ? "Active" : ""]
              .filter(Boolean)
              .join(" · "),
            "socialMeta",
          ),
        );
        main.append(b);
      }
      footer.append(
        cell(
          active
            ? [active.name, d.title].filter(Boolean).join(" · ")
            : "No active group",
          "avSoft",
        ),
      );
      if (!current) {
        main.append(
          node("p", "avEmpty", search.value ? "No matches." : "No groups."),
        );
        return;
      }
      const act = (action, args = {}) =>
        load(action, { target: chosen, ...args });
      const flags = membershipFlags(current, act, true);
      details.append(cell(current.name, "avStrong"), flags);
      if (current.roles.length) {
        const line = node("div", "avBar");
        const selector = node("select");
        selector.setAttribute("aria-label", "Group title");
        for (const r of current.roles)
          selector.append(new Option(r.title || "(No title)", r.id));
        selector.value =
          current.roles.find((r) => r.id === roleChoice.get(chosen))?.id ||
          current.roles.find((r) => r.selected)?.id ||
          current.roles[0].id;
        selector.onchange = () => roleChoice.set(chosen, selector.value);
        const wear = button("Activate title", () =>
          act("title", { changes: { role: selector.value } }),
        );
        wear.disabled = !d.can_activate;
        line.append(selector, wear);
        details.append(line);
      } else if (!d.pending)
        details.append(cell("No titles available", "avSoft"));
      const select = button(
        current.active ? "Deactivate" : "Activate",
        () => act(current.active ? "deactivate" : "activate"),
        current.active ? "" : "avPrimary",
      );
      select.disabled = !d.can_activate;
      const chat = button("Group IM", () =>
        document.dispatchEvent(
          new CustomEvent("cypher-group-im", {
            detail: { id: current.id, name: current.name },
          }),
        ),
      );
      chat.disabled = !current.can_chat || !current.chat;
      if (chat.disabled)
        chat.title = !current.can_chat
          ? "Your role cannot join this group chat."
          : current.chat == null
            ? "Waiting for block list."
            : "Enable Receive group chat first.";
      footer.append(
        button("Profile", () =>
          document.dispatchEvent(
            new CustomEvent("cypher-group-profile", {
              detail: { id: current.id },
            }),
          ),
        ),
        chat,
        select,
      );
    }

    const byName = node("input", "avSearch");
    byName.placeholder = "Exact object name…";
    byName.maxLength = 254;
    byName.setAttribute("aria-label", "Exact object name");
    function renderBlocked() {
      const d = data;
      for (const r of d.rows) {
        const row = node("div", "socialMute");
        const description = node("div", "socialName");
        description.append(cell(r.name || "Unknown"));
        const kinds = ["text", "voice", "particles", "sounds"].filter(
          (k) => r[k],
        );
        description.append(
          cell(
            [
              r.kind,
              r.local
                ? "Local only"
                : kinds.length === 4
                  ? "All"
                  : kinds.join(", "),
            ]
              .filter(Boolean)
              .join(" · "),
            "avSoft",
          ),
        );
        const remove = button("Unblock", () => {
          if (confirm("Unblock " + r.name + " and clear its local blocks?"))
            change("unblock", { target: r.id });
        });
        remove.disabled = !d.writable;
        row.append(description, remove);
        main.append(row);
      }
      if (!d.rows.length)
        main.append(
          node(
            "p",
            "avEmpty",
            d.pending
              ? "Loading…"
              : search.value
                ? "No matches."
                : "Nobody blocked.",
          ),
        );
      if (d.writable) {
        const form = node("form", "avBar");
        const add = node("button", "", "Block by name");
        add.type = "submit";
        form.onsubmit = async (e) => {
          e.preventDefault();
          const value = byName.value.trim();
          if (value && confirm("Block all objects named " + value + "?")) {
            const old = data;
            await load("block_name", {
              target: d.handle,
              changes: { name: value, confirmed: true },
            });
            if (old !== data) byName.value = "";
          }
        };
        form.append(byName, add);
        details.append(form);
      }
      const end = d.offset + d.rows.length;
      const count = cell(
        d.total ? d.offset + 1 + "–" + end + " of " + d.total : "0 blocked",
        "avSoft",
      );
      if (d.offset || end < d.total) {
        const prev = button("Previous", () => {
          offset = Math.max(0, d.offset - 60);
          main.scrollTop = 0;
          load(name);
        });
        const next = button("Next", () => {
          offset = end;
          main.scrollTop = 0;
          load(name);
        });
        prev.disabled = !d.offset;
        next.disabled = end >= d.total;
        footer.append(prev, count, next);
      } else footer.append(count);
    }
    load(profile ? "profile_refresh" : name);
    function close(sameLogin) {
      clearTimeout(pickTimer);
      dropHistory(sameLogin);
      closed = true;
      clearTimeout(timer);
      clearTimeout(filterTimer);
      mount.replaceChildren();
    }
    close.refresh = () => {
      if (!pane.inert) load(name);
    };
    return close;
  }
  return { update };
}

// Direct history is one native reader shared by Profile and Conversations.
// The group and nearby windows each have an independent reader.
let activeDirectArchive = null;
// Tickets are never used after a session switch, including to close a view.
function createHistoryViewer(command, target, main, group = false) {
  const prefix = group ? "group_" : target ? "" : "nearby_";
  let closed = false;
  const node = (tag, cls, text) => {
    const value = document.createElement(tag);
    value.className = cls;
    if (text != null) value.textContent = text;
    return value;
  };
  const cell = (text, cls) => node("span", "avCell " + cls, text);
  const button = (label, fn) => {
    const b = node("button", "", label);
    b.type = "button";
    b.onclick = fn;
    return b;
  };
  let historyTicket = "",
    historyTimer,
    historyRequest = 0,
    historyPane = node("div", "socialHistory");
  function close(sameLogin = true) {
    if (activeDirectArchive === retire) activeDirectArchive = null;
    clearTimeout(historyTimer);
    historyRequest++;
    if (historyTicket && sameLogin)
      command("social", {
        action: prefix + "history_close",
        target,
        changes: { ticket: historyTicket },
      }).catch(() => {});
    historyTicket = "";
    closed = true;
    historyPane.replaceChildren();
  }
  // Search only permission-filtered rows. A count or jump from the
  // raw transcript would also reveal hits inside undisclosed messages.
  let query = "";
  function matches(line) {
    const q = query.trim().toLowerCase();
    return (
      !q ||
      [line.own ? "You" : line.from || "System", line.text].some((value) =>
        value.toLowerCase().includes(q),
      )
    );
  }
  function matchPattern() {
    const q = query.trim();
    if (!q) return null;
    const escaped = Array.from(q, (c) =>
      ".*+?^$()[]{}|\\".includes(c) ? "\\" + c : c,
    ).join("");
    return new RegExp(escaped, "giu");
  }
  function appendText(el, text, expression) {
    if (!expression) {
      el.textContent = text;
      return;
    }
    let offset = 0,
      highlights = 0;
    for (const hit of text.matchAll(expression)) {
      el.append(text.slice(offset, hit.index), node("mark", "", hit[0]));
      offset = hit.index + hit[0].length;
      // A common single letter should not create thousands of DOM nodes.
      if (++highlights === 16) break;
    }
    el.append(text.slice(offset));
  }
  async function readHistory(offset, polls = 0, direction = 0, remaining = 10) {
    const request = ++historyRequest;
    const row = historyPane;
    clearTimeout(historyTimer);
    if (!polls)
      row.replaceChildren(
        node(
          "p",
          "avSoft",
          direction ? "Searching history…" : "Loading history…",
        ),
      );
    try {
      const result = await command("social", {
        action: prefix + (historyTicket ? "history_page" : "history"),
        target,
        ...(offset == null ? {} : { offset }),
        ...(historyTicket ? { changes: { ticket: historyTicket } } : {}),
      });
      if (request !== historyRequest || closed) return;
      if (!result?.ticket || (historyTicket && result.ticket !== historyTicket))
        throw Error();
      historyTicket = result.ticket;
      if (result.pending && polls < 22) {
        if (Number.isFinite(result.progress))
          row.firstElementChild.textContent =
            "Loading history… " + Math.round(result.progress * 100) + "%";
        historyTimer = setTimeout(
          () => readHistory(offset, polls + 1, direction, remaining),
          polls < 5 ? 180 : 650,
        );
        return;
      }
      if (!Array.isArray(result.rows)) throw Error();
      const { page, pages, rows } = result;
      const move = (step) => readHistory(page + step);
      const inBounds = (step) => page + step >= 0 && page + step < pages;
      if (
        direction &&
        !rows.some(matches) &&
        remaining > 1 &&
        inBounds(direction)
      )
        return readHistory(page + direction, 0, direction, remaining - 1);
      const prev = button("Previous", () => move(-1));
      const next = button("Next", () => move(1));
      prev.disabled = !inBounds(-1);
      next.disabled = !inBounds(1);
      const controls = node("div", "avBar socialPages");
      const jump = node("input", "historyPage");
      jump.type = "number";
      jump.min = 1;
      jump.max = Math.max(1, pages);
      jump.value = page + 1;
      jump.inputMode = "numeric";
      jump.disabled = pages < 2;
      jump.setAttribute("aria-label", "Page number");
      const go = button("Go", () => {
        if (
          jump.value &&
          jump.checkValidity() &&
          jump.valueAsNumber !== page + 1
        )
          readHistory(jump.valueAsNumber - 1);
      });
      go.disabled = jump.disabled;
      jump.onkeydown = (e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          go.click();
        }
      };
      const middle = node("div", "avBar historyJump");
      if (pages > 1) middle.append(jump, cell("of " + pages, "avSoft"), go);
      else middle.append(cell(pages ? "1 of 1" : "No pages", "avSoft"));
      controls.append(prev, middle, next);
      const filter = node("input", "avSearch");
      filter.type = "search";
      filter.autocomplete = "off";
      filter.placeholder = "Find in history…";
      filter.setAttribute("aria-label", "Find on this page");
      filter.maxLength = 160;
      filter.value = query;
      const messages = node("div", "socialMessages");
      const findBar = node("div", "avBar historyFind");
      const count = node("span", "avSoft");
      count.setAttribute("role", "status");
      const hits = [];
      let current = -1;
      function position(scroll) {
        for (let i = 0; i < hits.length; i++)
          hits[i].classList.toggle("historyHit", i === current);
        if (scroll && hits[current])
          hits[current].scrollIntoView({ block: "nearest" });
        const active = !!query.trim();
        count.textContent = active ? current + 1 + " / " + hits.length : "";
        before.disabled = !active || (current <= 0 && !inBounds(-1));
        after.disabled =
          !active || (current >= hits.length - 1 && !inBounds(1));
      }
      function step(dir) {
        if (!query.trim()) return;
        const index = current + dir;
        if (index >= 0 && index < hits.length) {
          current = index;
          position(true);
        } else if (inBounds(dir)) readHistory(page + dir, 0, dir);
      }
      const arrows = (id, label, dir) => {
        const b = button("", () => step(dir));
        b.title = label;
        b.setAttribute("aria-label", label);
        b.append(
          document.getElementById(id).querySelector("svg").cloneNode(true),
        );
        return b;
      };
      const before = arrows("imEarlier", "Previous match", -1),
        after = arrows("imLater", "Next match", 1);
      findBar.append(filter, count, before, after);
      function display(dir = 0) {
        query = filter.value;
        const expression = matchPattern();
        messages.replaceChildren();
        hits.length = 0;
        let day = "";
        for (const line of rows) {
          const name = line.own ? "You" : line.from || "System";
          const when = new Date(line.time * 1000);
          const date = chatDay(line.time);
          if (date && date !== day) {
            messages.append(
              node("div", "avSoft historyDate", chatDayText(date)),
            );
            day = date;
          }
          const section = node("div", "socialLine");
          const sender = cell("", "avStrong");
          const body = node("div", "socialBio");
          const found = !!query.trim() && matches(line);
          if (found) hits.push(section);
          appendText(sender, name, expression);
          appendText(body, line.text, expression);
          section.append(
            sender,
            node(
              "time",
              "avSoft",
              line.time
                ? window.cypherClock?.(when) || when.toLocaleTimeString()
                : "",
            ),
            body,
          );
          messages.append(section);
        }
        if (!rows.length || (query.trim() && !hits.length)) {
          messages.prepend(
            node(
              "p",
              "avSoft",
              query.trim() ? "No matches." : "No history available.",
            ),
          );
          if (dir && inBounds(dir))
            messages.prepend(
              node("p", "avSoft", "Use the arrow again to keep searching."),
            );
        }
        current = hits.length ? (dir > 0 ? 0 : hits.length - 1) : -1;
        position(!!dir);
      }
      filter.oninput = () => display();
      filter.onkeydown = (e) => {
        if (!e.isComposing && e.key === "Enter") {
          e.preventDefault();
          step(e.shiftKey ? 1 : -1);
        }
      };
      const toolbar = node("div", "historyTools");
      toolbar.append(controls, findBar);
      row.replaceChildren(toolbar, messages);
      main.scrollTop = 0;
      display(direction);
      if (direction) filter.focus({ preventScroll: true });
    } catch {
      if (request !== historyRequest || closed) return;
      row.replaceChildren(
        node("p", "avSoft", "Could not open conversation history."),
        button("Try again", () => {
          historyTicket = "";
          readHistory();
        }),
      );
    }
  }
  function retire() {
    close();
    query = "";
    historyPane.append(
      node("p", "avSoft", "Another conversation history is open."),
      button("Reopen", open),
    );
  }
  function open() {
    closed = false;
    if (!prefix) {
      activeDirectArchive?.();
      activeDirectArchive = retire;
    }
    readHistory();
  }
  open();
  return { view: historyPane, close };
}
