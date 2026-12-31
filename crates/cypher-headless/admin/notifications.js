"use strict";

// The hosted viewer owns the queue. Never infer a button's wire index from
// its label or position, or keep a prompt or reply after the session ends.
function createNotifications(command, notice) {
  const mount = document.getElementById("nativeNotifications");
  let scope = "",
    active = false,
    ticket = 0,
    timer,
    busy = false,
    archive = false,
    latest,
    offset = 0,
    signature = "";
  const pane = el("section", "avPane notesPane"),
    bar = el("div", "avBar"),
    count = el("span", "avCell avStrong");
  const list = el("div", "avList notesList"),
    pages = el("div", "avBar avPages"),
    message = el("div", "avMessage");
  const all = button("Mark all read", () => load("read_all"));
  const tabs = el("nav", "avBar");
  const todo = button("To do", () => select(false));
  const past = button("History", () => select(true));
  const query = el("input", "avSearch");
  query.type = "search";
  query.autocomplete = "off";
  query.maxLength = 120;
  query.placeholder = "Search history…";
  query.setAttribute("aria-label", "Search history");
  const drafts = new Map();
  query.oninput = () => {
    clearTimeout(timer);
    ticket++;
    offset = 0;
    list.replaceChildren();
    pages.replaceChildren();
    message.textContent = "Searching…";
    signature = "";
    timer = setTimeout(() => load(), 230);
  };
  tabs.append(todo, past);
  message.setAttribute("role", "status");
  bar.append(
    count,
    all,
    button("Refresh", () => load()),
  );
  pane.append(bar, tabs, query, list, pages, message);
  function select(show, fetch = true) {
    if (fetch && archive === show) return;
    if (!archive && show) {
      // Keep an unfinished textbox reply only in this open login. An
      // expired prompt must not restore the editor or its buttons.
      drafts.clear();
      for (const item of list.children) {
        const field = item.querySelector("textarea");
        if (field?.value) drafts.set(item.dataset.key, field.value);
      }
    }
    archive = show;
    todo.textContent = "To do";
    todo.setAttribute("aria-pressed", String(!show));
    past.setAttribute("aria-pressed", String(show));
    all.hidden = show;
    query.hidden = !show;
    query.value = signature = "";
    offset = 0;
    list.replaceChildren();
    pages.replaceChildren();
    if (fetch) {
      message.textContent = "Loading…";
      load();
      if (show) query.focus({ preventScroll: true });
    }
  }

  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  function button(label, click, cls) {
    const b = el("button", cls, label);
    b.type = "button";
    b.onclick = click;
    return b;
  }
  function badge(n) {
    document.dispatchEvent(
      new CustomEvent("cypher-notification-count", { detail: { count: n } }),
    );
  }
  function reset() {
    clearTimeout(timer);
    ticket++;
    pane.inert = busy = false;
    drafts.clear();
    select(false, false);
    mount.replaceChildren();
    message.textContent = count.textContent = "";
  }
  function update(visible, selected, current) {
    const next = current && selected ? selected : "";
    const open =
      !!next &&
      (visible instanceof Set
        ? visible.has("notifications")
        : visible === "notifications");
    if (scope === next && active === open) return;
    reset();
    if (scope !== next) {
      latest = undefined;
      badge(0);
    }
    scope = next;
    active = open;
    if (!scope) return;
    if (active) {
      mount.replaceChildren(pane);
      message.textContent = "Loading…";
    }
    load();
  }
  async function load(action, target, changes) {
    if (!scope || busy) return;
    clearTimeout(timer);
    if (document.hidden && !action) return;
    const request = ++ticket;
    const counts = action === "count";
    if (action && !counts) pane.inert = busy = true;
    try {
      const data = await command("notifications", {
        action: action || (active ? (archive ? "history" : "list") : "count"),
        ...(archive && !counts ? { query: query.value } : {}),
        target,
        changes,
        offset,
      });
      if (request !== ticket) return;
      if (
        !Number.isInteger(data.count) ||
        (active && !counts && !Array.isArray(data.rows))
      )
        throw Error();
      badge(data.count);
      const arrived =
        data.latest && latest !== undefined && data.latest !== latest;
      latest = data.latest ?? null;
      todo.textContent =
        archive && data.count ? "To do (" + data.count + ")" : "To do";
      if (counts) {
        count.textContent = data.count + " unread";
        if (arrived)
          message.textContent = "A new script prompt is waiting in To do.";
        return;
      }
      if (arrived && !active) {
        document.dispatchEvent(new Event("cypher-script-dialog"));
      } else if (active) {
        message.textContent = "";
        count.textContent = data.count + " unread";
        all.disabled = !data.count;
        if (arrived && !archive && offset && !action) {
          offset = 0;
          load();
          return;
        }
        offset = data.offset;
        const next = JSON.stringify(data);
        if (signature !== next) {
          const previous = new Map(
            Array.from(list.children).map((e) => [e.dataset.key, e]),
          );
          const rows = data.rows.map((card) => {
            // Keep the live editor when the read bit changes. A saved
            // attachment switches kinds and must lose its old buttons.
            const key = card.id + "/" + card.kind;
            const item = previous.get(key) || draw(card);
            if (!archive && drafts.has(key)) {
              const field = item.querySelector("textarea");
              if (field) {
                field.value = drafts.get(key);
                field.dispatchEvent(new Event("input"));
              }
            }
            item.dataset.key = key;
            item.classList.toggle("noteUnread", !card.read);
            return item;
          });
          if (!archive) drafts.clear();
          const end = offset + rows.length;
          const focus = document.activeElement;
          const y = list.scrollTop;
          if (archive) {
            const grouped = [];
            let day = "";
            for (const [index, row] of rows.entries()) {
              const label = data.rows[index].day;
              if (label && label !== day)
                grouped.push(el("h4", "noteDay", label));
              day = label;
              grouped.push(row);
            }
            list.replaceChildren(...grouped);
          } else list.replaceChildren(...rows);
          if (!rows.length)
            list.append(
              el(
                "p",
                "avEmpty",
                archive
                  ? query.value
                    ? "No matching notifications."
                    : "No notification history."
                  : "No notifications.",
              ),
            );
          if (focus && list.contains(focus))
            focus.focus({ preventScroll: true });
          list.scrollTop = arrived && !list.contains(focus) ? 0 : y;
          pages.replaceChildren();
          if (offset || end < data.total) {
            const prev = button("Previous", () => {
              offset = Math.max(offset - 30, 0);
              list.scrollTop = 0;
              load();
            });
            const more = button("Next", () => {
              offset = end;
              list.scrollTop = 0;
              load();
            });
            prev.disabled = !offset;
            more.disabled = end >= data.total;
            pages.append(
              prev,
              el(
                "span",
                "avSoft",
                offset + 1 + "–" + end + " of " + data.total,
              ),
              more,
            );
          }
          signature = next;
        }
      }
    } catch {
      if (request !== ticket) return;
      if (action && !counts)
        notice(
          "That request could not be answered. Refresh and check its status.",
        );
      message.textContent = "Notifications unavailable. Refresh to try again.";
    } finally {
      if (request === ticket) {
        pane.inert = busy = false;
        timer = setTimeout(
          () => load(archive ? "count" : undefined),
          active ? 1800 : 3000,
        );
      }
    }
  }

  function draw(card) {
    const row = el("article", "noteCard");
    row.classList.toggle("noteUnread", !card.read);
    const title = el("div", "avBar");
    const heading = el("strong", "", card.title || "Notification");
    const at = new Date(card.time * 1000);
    title.append(
      heading,
      el(
        "small",
        "avSoft",
        window.cypherClock?.(at) || at.toLocaleTimeString(),
      ),
    );
    row.append(title);
    if (card.body) row.append(el("p", "noteText", card.body));
    if (card.kind === "history") {
      row.classList.add("noteHistory");
      row.append(el("small", "avSoft", card.outcome));
      return row;
    }
    const actions = el("div", "avBar noteActions");
    const act = (action, changes) => load(action, card.id, changes);
    const confirmAction = (name, action, info = "", primary = false) => {
      actions.append(
        button(
          name,
          () => {
            if (
              confirm(
                name + "?\n" + (card.title || "") + (info ? "\n" + info : ""),
              )
            )
              act(action, { confirmed: true });
          },
          primary ? "avPrimary" : "",
        ),
      );
    };
    if (card.kind === "dialog") {
      // ui/notifications.rs::script_rows — three columns, bottom row first.
      const buttons = card.buttons || [];
      for (
        let start = Math.floor((buttons.length - 1) / 3) * 3;
        start >= 0;
        start -= 3
      ) {
        const line = el("div", "noteButtons");
        buttons.slice(start, start + 3).forEach((label, i) => {
          const index = start + i;
          const b = button(label, () => act("choose", { index }));
          b.title = label;
          if (!label) b.setAttribute("aria-label", "Button " + (index + 1));
          line.append(b);
        });
        row.append(line);
      }
      if (card.block)
        confirmAction(
          "Block object",
          "block",
          "Also discards this object’s other prompts.",
        );
      actions.append(button("Ignore", () => act("ignore")));
    } else if (card.kind === "text") {
      const input = el("textarea");
      input.rows = 3;
      input.maxLength = card.limit;
      input.autocomplete = "off";
      input.setAttribute("aria-label", "Reply");
      const remaining = el("small", "avSoft");
      const send = button(
        "Send",
        () => act("reply", { text: input.value }),
        "avPrimary",
      );
      input.oninput = () => {
        const n = new TextEncoder().encode(input.value).length;
        remaining.textContent = n + " / " + card.limit + " bytes";
        send.disabled = n > card.limit;
      };
      input.oninput();
      row.append(input);
      actions.append(
        remaining,
        button("Ignore", () => act("ignore")),
        send,
      );
    } else if (card.kind === "permission") {
      if (card.permissions.length) {
        const items = el("ul");
        for (const text of card.permissions) items.append(el("li", "", text));
        row.append(items);
      }
      actions.append(button("Deny", () => act("deny")));
      if (card.grant)
        confirmAction(
          "Allow access",
          "accept",
          [card.body, ...card.permissions].filter(Boolean).join("\n"),
        );
      else
        row.append(
          el("p", "avSoft", "This permission requires the desktop viewer."),
        );
    } else if (card.interactive) {
      const labels = {
        friend: ["Accept friendship", "Decline"],
        inventory: ["Keep", "Discard"],
        attachment: ["Save", "Decline"],
        teleport: ["Teleport", "Decline"],
        request: ["Offer teleport", "Decline"],
        invitation: ["Join group", "Decline"],
        card: ["Accept", "Decline"],
      }[card.kind];
      if (labels) {
        confirmAction(labels[1], "deny", card.body);
        if (card.grant !== false)
          confirmAction(labels[0], "accept", card.body, true);
        else row.append(el("p", "avSoft", "Accept in the desktop viewer."));
      }
    } else actions.append(button("Dismiss", () => act("dismiss")));
    row.append(actions);
    return row;
  }
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) load();
  });
  return { update };
}
