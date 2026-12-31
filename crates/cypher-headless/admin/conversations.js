"use strict";

// Cypher ui/chat/{workspace,sidebar,thread}. Only the worker owns the transcript.
// Scope draft text, peer names and read positions to the current avatar instance.
function createConversations({ command, read, send, notice }) {
  const { timeline, stamp } = createChatView("prefsIMTime");
  const frame = $("window-messages"),
    feed = $("feed"),
    list = $("imList"),
    entries = $("entries");
  const filter = $("imFilter"),
    form = $("compose");
  const to = form.elements.to,
    input = form.elements.message;
  const threads = new Map();
  const picker = createMentionPicker(command, [input], () =>
    threads.get(selected),
  );
  const baseTitle = document.title;
  let decisions = new Map();
  let scope = "",
    generation = 0,
    me = "",
    selected = "",
    newTo = "",
    draft = "",
    opened = false;
  let signature = "",
    polling = false,
    timer,
    sending = false,
    settings = "";
  const transcript = createTranscript("im", frame, entries, input, drawThread);
  let expanded = false,
    chooseOnOpen = true;
  // ui/notifications.rs::person_card and ui/notification_center.rs.
  // One card per conversation, with the newest excerpt. A hover pauses
  // its remaining lifetime; opening it only focuses the reply field.
  const stack = node("div", "");
  stack.id = "imToasts";
  $("windowLayer").append(stack);
  const cards = new Map();
  function dismiss(id, animate = false) {
    const card = cards.get(id);
    if (!card) return;
    cards.delete(id);
    clearTimeout(card.timer);
    if (!animate || reduced()) {
      card.element.remove();
      return;
    }
    card.element.inert = true;
    const fold = card.element.animate(
      [{ clipPath: "inset(0)" }, { clipPath: "inset(0 0 100% 0)" }],
      { duration: 260, fill: "forwards" },
    );
    fold.onfinish = () => card.element.remove();
  }
  function dismissAll() {
    for (const id of cards.keys()) dismiss(id);
    stack.replaceChildren();
  }
  function popup(item, line, duration) {
    const { id } = item;
    if (
      document.hidden ||
      !scope ||
      !line ||
      line.outgoing ||
      !unread(item).length
    )
      return;
    if (item.id === selected && opened && frame.classList.contains("front"))
      return;
    dismiss(id);
    if (cards.size >= 3) dismiss(cards.keys().next().value);
    const element = node("div", "");
    element.className = "imToast";
    const reply = node("button", "");
    reply.type = "button";
    reply.setAttribute("aria-label", "Reply to " + peer(item));
    const picture = node(
      "span",
      Array.from(peer(item))[0]?.toUpperCase() || "?",
    );
    picture.className = "imPicture";
    const count = unread(item).length;
    const name = node(
      "strong",
      peer(item) + (count > 1 ? " (" + count + ")" : ""),
    );
    name.dir = "auto";
    const when = stamp(line) || node("span", "");
    const speaker = item.group ? line.from : peer(item);
    const body = /^\/me[ '’]/i.test(line.text)
      ? speaker + line.text.slice(3)
      : item.group
        ? speaker + ": " + line.text
        : line.text;
    const chars = Array.from(body);
    const excerpt = node(
      "span",
      chars.slice(0, 160).join("") + (chars.length > 160 ? "…" : ""),
    );
    excerpt.dir = "auto";
    reply.append(picture, name, when, excerpt);
    const close = node("button", "");
    close.type = "button";
    close.setAttribute("aria-label", "Dismiss message");
    close.append($("floater-x").content.cloneNode(true));
    close.onclick = () => dismiss(id, true);
    reply.onclick = () => {
      if (threads.get(id) !== item) return;
      dismiss(id);
      document.dispatchEvent(
        new CustomEvent(item.group ? "cypher-group-im" : "cypher-im", {
          detail: { id: item.group || id, name: item.name },
        }),
      );
    };
    element.append(reply, close);
    stack.prepend(element);
    if (!reduced())
      element.animate(
        [{ clipPath: "inset(0 0 100% 0)" }, { clipPath: "inset(0)" }],
        { duration: 220 },
      );
    const card = { element };
    cards.set(id, card);
    let left = duration * 1000,
      started;
    const pause = () => {
      if (card.timer == null) return;
      clearTimeout(card.timer);
      card.timer = null;
      left = Math.max(0, left - performance.now() + started);
    };
    const resume = () => {
      if (
        cards.get(id) !== card ||
        card.timer != null ||
        element.matches(":hover,:focus-within")
      )
        return;
      started = performance.now();
      card.timer = setTimeout(() => dismiss(id, true), left);
    };
    element.onpointerenter = element.onfocusin = pause;
    element.onpointerleave = resume;
    element.onfocusout = () => queueMicrotask(resume);
    resume();
  }
  let typing = new Set();
  let presence = {};
  function statusOf(item) {
    const status = item && !item.group && presence[item.id];
    if (status && status.state !== "unknown") return status;
  }
  function describe(item) {
    const status = statusOf(item);
    const state = item?.group
      ? item.state || "Connecting…"
      : typing.has(item?.id)
        ? "Typing…"
        : status && status.state !== "online"
          ? status.label
          : "";
    $("description").textContent = item
      ? peer(item) + (state ? " · " + state : "")
      : "New instant message";
    $("description").title = item ? title(item) : "";
  }
  function thread(id, name) {
    if (!threads.has(id))
      threads.set(id, {
        id,
        name: "",
        lines: [],
        seen: 0,
        draft: "",
        sent: createSentHistory(),
        pinned: true,
        top: 0,
      });
    const item = threads.get(id);
    if (name) item.name = name;
    return item;
  }
  function peer(item) {
    return item.name || item.id;
  }
  function unread(item) {
    if (item.closed) return [];
    return item.lines.filter(
      (line) => !line.system && !line.outgoing && line.seq > item.seen,
    );
  }
  function title(item) {
    if (item.group) return peer(item) + " · " + (item.state || "Group chat");
    const status = statusOf(item);
    return [peer(item), status?.label, status?.nearby ? "Nearby" : ""]
      .filter(Boolean)
      .join(" · ");
  }
  // ui/chat/sidebar.rs::sub_line. Keep local drafts first after typing.
  // Emotes need the name even in a direct conversation.
  function previewText(item, status) {
    if (typing.has(item.id)) return "Typing…";
    if (item.draft) return "Draft: " + item.draft;
    const last = item.lines.at(-1);
    const label = item.group
      ? item.state === "Muted"
        ? item.state
        : ""
      : status?.state !== "online"
        ? status?.label
        : "";
    if (!last) return label || (item.group ? "Group chat" : "");
    const speaker = last.outgoing ? "You" : item.group ? last.from : peer(item);
    const text = last.system
      ? last.text
      : /^\/me[ '’]/i.test(last.text)
        ? speaker + last.text.slice(3)
        : (item.group || last.outgoing ? speaker + ": " : "") + last.text;
    return [label, text.replace(/\s+/g, " ").trim()]
      .filter(Boolean)
      .join(" · ");
  }
  function badge() {
    let total = 0;
    for (const item of threads.values()) total += unread(item).length;
    document.title =
      total && $("prefsUnreadTitle")?.checked
        ? "(" + total + ") " + baseTitle
        : baseTitle;
    const icon = $("imBadge");
    icon.hidden = !total;
    icon.textContent = total > 99 ? "99+" : String(total);
    $("windowTitle-messages").textContent =
      "Conversations" + (total ? " (" + total + ")" : "");
  }
  function recent() {
    return Array.from(threads.values())
      .filter((item) => !item.closed)
      .sort(
        (a, b) =>
          (b.lines.at(-1)?.time || 0) - (a.lines.at(-1)?.time || 0) ||
          (b.lines.at(-1)?.seq || 0) - (a.lines.at(-1)?.seq || 0),
      );
  }
  // Keep latest/unread selection based on recency. The visible sidebar
  // and its keyboard navigation use the native section order instead.
  let groupsFirst = false;
  function rank(item) {
    if (item.section) return item.section.rank;
    return Number.MAX_SAFE_INTEGER - Number(!!item.group === groupsFirst);
  }
  function heading(item) {
    const label = item.section?.name || (item.group ? "Groups" : "IMs");
    const row = node("h3", label);
    row.className = "imListTitle imSection";
    row.dir = "auto";
    row.title = label;
    const color = item.section?.color;
    if (
      Array.isArray(color) &&
      color.length === 4 &&
      color.every(Number.isFinite)
    ) {
      const dot = node("span", "");
      dot.style.backgroundColor =
        "rgba(" + color.slice(0, 3).join(",") + "," + color[3] / 255 + ")";
      row.prepend(dot);
    }
    return row;
  }
  function drawList() {
    badge();
    const q = filter.value.trim().toLowerCase();
    const items =
      starting && !feed.classList.contains("rail")
        ? []
        : recent()
            .filter(
              (item) =>
                peer(item).toLowerCase().includes(q) ||
                item.id.toLowerCase().includes(q),
            )
            .sort((a, b) => rank(a) - rank(b));
    const top = list.scrollTop;
    const focused = list.contains(document.activeElement)
      ? document.activeElement.dataset.peer
      : null;
    list.replaceChildren(
      ...items.flatMap((item, i) => {
        const b = node("button", "");
        b.type = "button";
        b.dataset.peer = item.id;
        b.setAttribute("aria-current", String(selected === item.id));
        const n = unread(item).length;
        const pic = node(
          "span",
          Array.from(peer(item))[0]?.toUpperCase() || "?",
        );
        pic.className = "imPicture";
        const status = statusOf(item);
        if (status) pic.dataset.presence = status.state;
        if (item.group && item.state === "Muted") pic.dataset.muted = "true";
        const detail = node("span", "");
        detail.className = "imSummary";
        const name = node("strong", peer(item));
        name.dir = "auto";
        const last = item.lines.at(-1);
        const preview = node("small", previewText(item, status));
        preview.dir = "auto";
        detail.append(name, preview);
        b.append(pic, detail);
        if (n) {
          const seq = unread(item).at(-1).seq;
          if (
            item.flash !== seq &&
            flashUnread &&
            !reduced() &&
            selected !== item.id
          ) {
            b.classList.add("imFlash");
          }
          item.flash = seq;
          if (unread(item).some((l) => l.mentioned))
            b.classList.add("imMention");
          const count = node("span", String(n));
          count.className = "imUnread";
          b.append(count);
        } else if (last) {
          const when = stamp(last);
          if (when) b.append(when);
        }
        b.title =
          title(item) +
          (typing.has(item.id) ? " · Typing…" : "") +
          (n ? " · " + n + " unread" : "");
        b.setAttribute("aria-label", b.title);
        b.onclick = () => select(item.id);
        return !i || rank(items[i - 1]) !== rank(item)
          ? [heading(item), b]
          : [b];
      }),
    );
    showStarters();
    list.scrollTop = top;
    if (focused)
      Array.from(list.children)
        .find((b) => b.dataset.peer === focused)
        ?.focus({ preventScroll: true });
  }
  function resize() {
    const narrow = feed.clientWidth < 600;
    feed.classList.toggle("rail", narrow ? !expanded : expanded);
    $("imToggle").setAttribute(
      "aria-expanded",
      String(!feed.classList.contains("rail")),
    );
  }
  $("imToggle").onclick = () => {
    expanded = !expanded;
    resize();
  };
  let flashUnread = true;
  // ui/chat/sidebar.rs: Search or start and the New conversation menu.
  // The directory is opened only by the search row, never while typing.
  let starterRequest = 0,
    starterTimer,
    starterRows = [],
    starting = false;
  filter.placeholder = "Search or start…";
  $("imNew").setAttribute("aria-expanded", "false");
  function cancelStarters(clear = false) {
    ++starterRequest;
    clearTimeout(starterTimer);
    starterRows = [];
    starting = false;
    $("imNew").setAttribute("aria-expanded", "false");
    if (clear) filter.value = "";
  }
  function showStarters() {
    if (feed.classList.contains("rail")) return;
    const query = filter.value.trim();
    if (!starting && !query) return;
    const head = (label) => {
      const title = node("strong", label);
      title.className = "imListTitle";
      list.append(title);
    };
    const offer = (name, sub, action) => {
      const b = node("button", "");
      b.type = "button";
      b.className = "imStart";
      const detail = node("span", "");
      detail.className = "imSummary";
      detail.append(node("strong", name));
      if (sub) detail.append(node("small", sub));
      b.append(detail);
      b.onclick = () => {
        cancelStarters(true);
        drawList();
        action();
      };
      list.append(b);
    };
    if (starting) {
      offer("Start private IM", "", () => select(""));
      const closed = Array.from(threads.values())
        .filter((t) => t.closed)
        .sort((a, b) => b.closed - a.closed);
      if (closed.length) head("Recently closed");
      for (const item of closed.slice(0, 8))
        offer(peer(item), item.draft ? "Unsent draft" : "Reopen", () =>
          select(item.id),
        );
      head("Start group chat");
      if (!starterRows.length) {
        const empty = node("small", "No groups available.");
        empty.className = "imListTitle";
        list.append(empty);
      }
      for (const g of starterRows)
        offer(g.name, "", () =>
          document.dispatchEvent(
            new CustomEvent("cypher-group-im", { detail: g }),
          ),
        );
      return;
    }
    const friends = starterRows
      .filter((f) => !threads.has(f.id) || threads.get(f.id).closed)
      .slice(0, 8);
    if (friends.length) head("Start with");
    for (const f of friends)
      offer(f.name, "Start IM", () => select(f.id, f.name));
    offer("Find a resident", query, () => {
      window.cypherOpenTool?.("search");
      $("dirTypes")?.querySelector('[value="people"]')?.click();
      const directory = $("findDirectory");
      if (directory) {
        directory.elements.query.value = query;
        directory.elements.query.focus();
        directory.requestSubmit();
      }
    });
  }
  function requestStarters(groups) {
    cancelStarters(groups);
    starting = groups;
    $("imNew").setAttribute("aria-expanded", String(groups));
    if (groups) {
      expanded = feed.clientWidth < 600;
      resize();
    }
    drawList();
    const ticket = starterRequest;
    const query = filter.value.trim();
    if (!scope || !command || (!query && !groups)) return;
    starterTimer = setTimeout(
      async () => {
        try {
          const data = await command("social", { action: "starters", query });
          if (ticket !== starterRequest) return;
          starterRows = (groups ? data.groups : data.friends) || [];
          starterRows.sort((a, b) =>
            a.name.localeCompare(b.name, undefined, { numeric: true }),
          );
          drawList();
        } catch {
          if (ticket === starterRequest && groups)
            notice("Could not load group chats.");
        }
      },
      groups ? 0 : 160,
    );
  }
  filter.oninput = () => requestStarters(false);
  filter.onkeydown = (e) => {
    if (e.key === "Escape" && (starting || filter.value)) {
      e.preventDefault();
      e.stopPropagation();
      cancelStarters(true);
      drawList();
    }
  };
  $("imNew").onclick = () => {
    if (starting) {
      cancelStarters();
      drawList();
    } else requestStarters(true);
  };
  function markRead() {
    const item = threads.get(selected);
    if (
      !opened ||
      !item ||
      !item.pinned ||
      !!archive ||
      !members.hidden ||
      transcript.filtered() ||
      !entries.clientHeight ||
      !frame.classList.contains("front") ||
      document.hidden
    )
      return;
    const end = item.lines.at(-1)?.seq;
    if (end && end > item.seen) {
      item.seen = end;
      dismiss(item.id);
      drawList();
    }
  }
  function follow() {
    if (archive) return;
    const item = threads.get(selected);
    if (item) item.pinned = true;
    entries.scrollTop = entries.scrollHeight;
    $("imLatest").hidden = true;
    markRead();
  }
  entries.onscroll = () => {
    const item = threads.get(selected);
    if (!opened || !item || archive) return;
    item.top = entries.scrollTop;
    item.pinned =
      entries.scrollHeight - entries.clientHeight - entries.scrollTop < 16;
    $("imLatest").hidden = item.pinned || !$("prefsChatLatest").checked;
    markRead();
  };
  $("imLatest").onclick = follow;
  frame.addEventListener("focusin", markRead);
  frame.addEventListener("pointerdown", markRead);
  const commands = document.createElement("div");
  commands.className = "imCommands";
  $("recipient").before(commands);
  let commandItem;
  function forgetGroup(id) {
    const item = threads.get("group:" + id);
    if (!item) return;
    roomVersion++;
    dismiss(item.id);
    item.request = (item.request || 0) + 1;
    threads.delete(item.id);
    if (selected === item.id) select("", undefined, false);
    else drawList();
    badge();
  }
  document.addEventListener("cypher-group-closed", (e) =>
    forgetGroup(e.detail?.id),
  );
  async function closeGroup(item, minutes) {
    if (sending || item.closing || threads.get(item.id) !== item) return;
    const prompt = minutes
      ? "Snooze " + peer(item) + " for " + minutes + " minutes?"
      : "Close " + peer(item) + " chat? You will remain a group member.";
    if (
      !confirm(
        prompt + (item.draft ? " Your unsent draft will be discarded." : ""),
      )
    )
      return;
    item.closing = true;
    commands.inert = true;
    item.request = (item.request || 0) + 1;
    item.loading = true;
    drawThread();
    try {
      const result = await command("notifications", {
        action: minutes ? "group_snooze" : "group_close",
        target: item.group,
        changes: { confirmed: true, ...(minutes ? { minutes } : {}) },
      });
      if (threads.get(item.id) !== item) return;
      if (!result.closed) throw Error();
      forgetGroup(item.group);
    } catch {
      if (threads.get(item.id) !== item) return;
      item.loading = item.closing = false;
      if (selected === item.id) {
        commands.inert = false;
        drawThread();
      }
      notice("Could not close this group chat.");
    }
  }
  // ui/chat/members.rs. Only a visible panel requests the active room's
  // participants. Ordinary reads never start a voice call or change a role.
  const membersButton = node("button", "");
  membersButton.type = "button";
  membersButton.title = "Participants";
  membersButton.setAttribute("aria-label", "Participants");
  membersButton.setAttribute("aria-expanded", "false");
  membersButton.hidden = true;
  membersButton.append($("floater-users").content.cloneNode(true));
  $("imSearch").before(membersButton);
  const members = node("aside", ""),
    memberQuery = node("input", ""),
    memberList = node("div", ""),
    memberPage = node("div", "");
  members.id = "imMembers";
  members.hidden = true;
  members.setAttribute("aria-label", "Chat participants");
  memberQuery.type = "search";
  memberQuery.setAttribute("aria-label", "Filter participants");
  memberQuery.placeholder = "Filter participants…";
  memberQuery.maxLength = 96;
  memberList.className = "imMemberRows";
  memberPage.className = "imMemberPage";
  members.append(memberQuery, memberList, memberPage);
  entries.parentNode.append(members);
  let memberTimer,
    memberVersion = 0,
    memberKey = "",
    memberOffset = 0;
  function closeMembers() {
    ++memberVersion;
    clearTimeout(memberTimer);
    members.hidden = true;
    membersButton.setAttribute("aria-expanded", "false");
    memberQuery.value = memberKey = "";
    memberOffset = 0;
    memberList.replaceChildren();
    memberPage.replaceChildren();
  }
  function renderMembers(data) {
    const top = memberList.scrollTop;
    const focused = document.activeElement?.dataset?.participant;
    const key = JSON.stringify(data);
    if (memberKey === key) return;
    memberKey = key;
    memberOffset = data.offset;
    memberList.replaceChildren();
    memberPage.replaceChildren();
    for (const mod of [true, false]) {
      const subset = data.rows.filter((p) => !!p.moderator === mod);
      if (!subset.length) continue;
      memberList.append(node("strong", mod ? "Moderators" : "Participants"));
      for (const person of subset) {
        const row = node("div", ""),
          view = node("button", "");
        row.className = "imMember";
        view.type = "button";
        view.dataset.participant = person.id;
        const pic = node(
          "span",
          Array.from(person.name)[0]?.toUpperCase() || "?",
        );
        pic.className = "imPicture";
        view.append(pic, node("span", person.name));
        if (person.friend || person.own)
          view.append(node("small", person.own ? "You" : "Friend"));
        view.title = "Profile · " + person.name;
        view.onclick = () =>
          document.dispatchEvent(
            new CustomEvent("cypher-resident-profile", {
              detail: { id: person.id },
            }),
          );
        row.append(view);
        if (person.can_im) {
          const im = node("button", "IM");
          im.type = "button";
          im.setAttribute("aria-label", "Message " + person.name);
          im.onclick = () => select(person.id, person.name);
          row.append(im);
        }
        memberList.append(row);
        if (focused === person.id) view.focus({ preventScroll: true });
      }
    }
    if (!data.rows.length)
      memberList.append(node("small", "No visible participants."));
    memberList.scrollTop = top;
    if (data.total > data.rows.length) {
      const prev = node("button", "Previous"),
        next = node("button", "Next");
      prev.type = next.type = "button";
      prev.disabled = !memberOffset;
      next.disabled = memberOffset + data.rows.length >= data.total;
      prev.onclick = () => loadMembers(memberOffset - 64);
      next.onclick = () => loadMembers(memberOffset + 64);
      memberPage.append(
        prev,
        node(
          "small",
          memberOffset +
            1 +
            "–" +
            (memberOffset + data.rows.length) +
            " / " +
            data.total,
        ),
        next,
      );
    }
  }
  async function loadMembers(offset) {
    clearTimeout(memberTimer);
    const item = threads.get(selected);
    if (!item?.group || members.hidden || !opened || document.hidden) return;
    const ticket = ++memberVersion;
    try {
      const data = await command("notifications", {
        action: "group_members",
        target: item.group,
        query: memberQuery.value.trim(),
        offset,
      });
      if (ticket !== memberVersion) return;
      if (
        !Array.isArray(data.rows) ||
        !Number.isInteger(data.total) ||
        !Number.isInteger(data.offset)
      )
        throw Error();
      renderMembers(data);
    } catch {
      if (ticket !== memberVersion) return;
      memberKey = "";
      memberList.replaceChildren(node("small", "Participants unavailable."));
      memberPage.replaceChildren();
    }
    if (ticket === memberVersion)
      memberTimer = setTimeout(() => loadMembers(memberOffset), 6000);
  }
  membersButton.onclick = () => {
    if (!members.hidden) {
      closeMembers();
      markRead();
      return;
    }
    members.hidden = false;
    membersButton.setAttribute("aria-expanded", "true");
    memberList.replaceChildren(node("small", "Loading…"));
    memberQuery.focus();
    loadMembers(0);
  };
  memberQuery.oninput = () => {
    clearTimeout(memberTimer);
    ++memberVersion;
    memberTimer = setTimeout(() => loadMembers(0), 160);
  };
  members.onkeydown = (e) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeMembers();
      membersButton.focus();
    }
  };
  // Closing a 1:1 tab in this browser must not tear down the shared
  // viewer's IM session on another device. A new message reopens it.
  function closeDirect(item) {
    if (sending || item.group || threads.get(item.id) !== item) return;
    item.seen = Math.max(item.seen, item.lines.at(-1)?.seq || 0);
    item.closed = Date.now();
    dismiss(item.id);
    select("", undefined, false);
  }
  // Keep live, per-thread scroll and read positions separate from the
  // native History reader. New lines still land in the conversation list.
  let archive;
  const archivePanel = node("section", "");
  archivePanel.id = "imArchive";
  archivePanel.className = "chatArchive";
  archivePanel.hidden = true;
  const archiveBody = node("div", "");
  archiveBody.className = "chatArchiveBody";
  const archiveHeader = node("div", "");
  archiveHeader.className = "avBar";
  const returnLive = node("button", "Back to live chat");
  returnLive.type = "button";
  const archiveTitle = node("strong", "");
  archiveTitle.className = "avCell";
  archiveHeader.append(returnLive, archiveTitle);
  archivePanel.append(archiveHeader, archiveBody);
  $("imMain").append(archivePanel);
  function closeArchive(sameLogin = true) {
    if (!archive) return;
    archive.close(sameLogin);
    archive = null;
    archiveBody.replaceChildren();
    archiveTitle.textContent = "";
    archivePanel.hidden = true;
  }
  returnLive.onclick = () => {
    closeArchive();
    if (!opened) return;
    drawThread();
    if (!input.disabled) input.focus({ preventScroll: true });
  };
  function openArchive(item) {
    if (!scope || !opened || !command || item.id !== selected || archive)
      return;
    picker.close();
    closeMembers();
    archiveTitle.textContent = "History · " + peer(item);
    archivePanel.hidden = false;
    archive = createHistoryViewer(
      command,
      item.group || item.id,
      archiveBody,
      !!item.group,
    );
    archiveBody.replaceChildren(archive.view);
    returnLive.focus({ preventScroll: true });
  }
  frame.addEventListener(
    "keydown",
    (e) => {
      if (
        !archive ||
        e.isComposing ||
        e.defaultPrevented ||
        !archivePanel.contains(e.target)
      )
        return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        returnLive.click();
      } else if ((e.ctrlKey || e.metaKey) && e.code === "KeyF") {
        e.preventDefault();
        e.stopPropagation();
        archiveBody.querySelector('input[type="search"]')?.focus();
      }
    },
    true,
  );
  function drawCommands(item) {
    if (commandItem === item) return;
    commandItem = item;
    closeMembers();
    membersButton.hidden = !item?.group;
    commands.replaceChildren();
    commands.inert = !!item?.closing;
    if (!item || !command) return;
    const add = (label, action) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.onclick = action;
      commands.append(button);
    };
    if (!item.group) {
      const profile = (options) =>
        document.dispatchEvent(
          new CustomEvent("cypher-resident-profile", {
            detail: { id: item.id, ...options },
          }),
        );
      add("Profile", () => profile({}));
      add("History", () => openArchive(item));
      add("Offer teleport", () => profile({ offer: true }));
      add("Request teleport", () => profile({ requestTeleport: true }));
      add("Close chat", () => closeDirect(item));
      return;
    }
    add("Profile", () =>
      document.dispatchEvent(
        new CustomEvent("cypher-group-profile", { detail: { id: item.group } }),
      ),
    );
    add("History", () => openArchive(item));
    const minutes = document.createElement("select");
    minutes.setAttribute("aria-label", "Snooze duration");
    for (const n of [15, 30, 60, 120, 240, 480, 1440])
      minutes.append(new Option(n < 60 ? n + " min" : n / 60 + " h", n));
    minutes.value = "60";
    commands.append(minutes);
    add("Snooze", () => closeGroup(item, Number(minutes.value)));
    add("Close chat", () => closeGroup(item));
  }
  function drawThread() {
    const item = threads.get(selected);
    if (archive && item === commandItem) return;
    closeArchive();
    drawCommands(item);
    $("recipient").hidden = !!item;
    $("imSearch").disabled = !item;
    describe(item);
    input.disabled = form.querySelector("button[type=submit]").disabled =
      !!item?.group && (!item.ready || !!item.closing);
    entries.replaceChildren();
    $("imLatest").hidden = true;
    if (!item) return;
    const compact = $("prefsCompactChat")?.checked;
    const first = unread(item)[0];
    const entering = first && item.boundary === undefined;
    if (opened && entries.clientHeight && first && !transcript.filtered())
      item.boundary ??= first.seq;
    const lines = transcript.filter(
      item.lines.map((line) => ({
        name: line.outgoing
          ? $("prefsShowYou").checked
            ? "(You)"
            : me
          : item.group
            ? line.from
            : peer(item),
        text: line.text,
        profileId: item.group ? null : item.id,
        moderator: line.moderator,
        mentioned: line.mentioned,
        kind: line.system ? "system" : line.outgoing ? "own" : "resident",
        time: line.time,
        seq: line.seq,
      })),
    );
    const pos = lines.findIndex((line) => line.seq === item.boundary);
    const paint = (rows, previous) =>
      entries.append(...timeline(rows, compact, previous));
    if (pos >= 0) {
      paint(lines.slice(0, pos));
      const marker = node("div", "New");
      marker.className = "imBoundary";
      entries.append(marker);
      paint(lines.slice(pos), lines[pos - 1]?.time);
    } else paint(lines);
    const marker = entries.querySelector(".imBoundary");
    if (entering && marker && item.pinned && opened && entries.clientHeight) {
      entries.scrollTop = marker.offsetTop;
      item.pinned =
        entries.scrollHeight - entries.clientHeight - entries.scrollTop < 16;
      item.top = entries.scrollTop;
    }
    if (item.pinned) follow();
    else {
      entries.scrollTop = item.top;
      $("imLatest").hidden = !$("prefsChatLatest").checked;
    }
    transcript.update(lines);
    const n = unread(item).length;
    $("imLatest").lastChild.textContent = n ? n + " new" : "Jump to latest";
  }
  function select(id, name, focus = true) {
    if (!scope) return;
    closeArchive();
    cancelStarters(true);
    picker.close();
    const previous = threads.get(selected);
    if (previous && !unread(previous).length) delete previous.boundary;
    chooseOnOpen = false;
    selected = String(id || "").toLowerCase();
    const item = selected ? thread(selected, name) : null;
    if (item) delete item.closed;
    expanded = false;
    resize();
    transcript.sync(item);
    to.value = item ? selected : newTo;
    input.value = item ? item.draft : draft;
    drawThread();
    drawList();
    if (focus) (item ? input : to).focus({ preventScroll: true });
  }
  // ui/chat/keys.rs keeps conversation cycling inside the active window.
  // Browsers often reserve Ctrl+Tab, so Alt+Up/Down also work.
  frame.addEventListener("keydown", (e) => {
    if (e.defaultPrevented || e.isComposing || e.metaKey) return;
    const action = window.cypherChatAction?.(e);
    if (
      action !== "chatPreviousConversation" &&
      action !== "chatNextConversation"
    )
      return;
    const order = Array.from(
      list.querySelectorAll("[data-peer]"),
      (b) => b.dataset.peer,
    );
    if (!order.length) return;
    e.preventDefault();
    e.stopPropagation();
    const back = action === "chatPreviousConversation";
    const at = order.indexOf(selected);
    const next =
      at < 0
        ? back
          ? order.length - 1
          : 0
        : (at + (back ? -1 : 1) + order.length) % order.length;
    select(order[next]);
    list
      .querySelectorAll("[data-peer]")
      [next]?.scrollIntoView({ block: "nearest" });
  });
  $("imBack").onclick = () => {
    expanded = false;
    resize();
  };
  // Group handles never enter the resident IM wire path. Read only the
  // selected room, and never join it just because the list was repainted.
  function roomRows(item, rows) {
    return rows.map((r, i) => ({
      from: r.from || item.name,
      moderator: !!r.moderator,
      system: r.system,
      text: String(r.text || ""),
      outgoing: !!r.own,
      mentioned: !!r.mentioned,
      time: r.timestamp,
      seq: Number(r.seq) || r.timestamp * 1000 + i + 1,
    }));
  }
  // Only previews of existing native rooms are admitted here. Selecting a
  // preview fetches its full transcript without implicitly joining a group.
  let roomSignature = "",
    roomVersion = 0;
  function rooms(data, version) {
    if (version !== roomVersion || !Array.isArray(data.rooms)) return;
    const next = JSON.stringify(data.rooms);
    if (next === roomSignature) return;
    const show = !!signature && data.group_toast;
    roomSignature = next;
    const found = new Set();
    for (const summary of data.rooms) {
      if (!summary.id || !Array.isArray(summary.rows)) continue;
      const id = "group:" + summary.id;
      found.add(id);
      const existing = threads.get(id);
      if (!existing && !summary.rows.some((r) => !r.system)) continue;
      const item = thread(id, summary.name);
      if (item.closing) continue;
      item.group = summary.id;
      item.active = true;
      item.ready = !summary.muted;
      item.state = summary.muted ? "Muted" : "Group chat";
      const rows = roomRows(item, summary.rows),
        latest = rows.at(-1);
      const previous = item.previewSeq ?? item.lines.at(-1)?.seq ?? 0;
      item.previewSeq = latest?.seq ?? 0;
      if (!opened || item.id !== selected) {
        const first = rows[0]?.seq;
        const older =
          first && rows.length === 4
            ? item.lines.filter((line) => line.seq < first)
            : [];
        item.lines = older.concat(rows).slice(-80);
        item.signature = "";
      }
      if (show && !latest?.system && latest?.seq > previous)
        popup(
          item,
          latest,
          Math.max(1, Math.min(60, Number(data.toast_seconds) || 6)),
        );
    }
    for (const item of threads.values())
      if (item.group && item.active && !item.closing && !found.has(item.id))
        forgetGroup(item.group);
    if (opened) drawList();
    else badge();
  }
  async function groupAction(item, action, text) {
    const request = generation;
    const token = (item.request = (item.request || 0) + 1);
    item.loading = true;
    try {
      const data = await command("notifications", {
        action,
        target: item.group,
        ...(text === undefined ? {} : { changes: { text } }),
      });
      if (request !== generation || token !== item.request) return;
      if (!Array.isArray(data.rows)) throw Error();
      item.name = data.name || item.name;
      item.ready = data.active && !data.closed && !data.muted;
      if (data.active && !data.closed && !item.active) {
        item.active = true;
        roomVersion++;
        roomSignature = "";
      }
      item.state = data.closed
        ? "Closed"
        : data.muted
          ? "Muted"
          : data.active
            ? "Group chat"
            : "Connecting…";
      const signature = JSON.stringify(data);
      if (item.signature === signature) return;
      item.signature = signature;
      item.lines = roomRows(item, data.rows);
    } catch {
      if (request !== generation || token !== item.request) return;
      item.ready = false;
      item.lines = [];
      dismiss(item.id);
      item.signature = "";
      item.state = "Unavailable";
      if (action !== "group_read")
        throw Error(
          "Group chat unavailable. Check the group and its block settings.",
        );
    } finally {
      if (request === generation && token === item.request) {
        item.loading = false;
        if (item.rendered !== item.signature || item.lastState !== item.state) {
          item.rendered = item.signature;
          item.lastState = item.state;
          if (opened && selected === item.id) drawThread();
          drawList();
        }
      }
    }
  }
  document.addEventListener(
    "cypher-group-im",
    (e) => {
      const { id, name } = e.detail || {};
      if (!scope || !command || !id) return;
      const item = thread("group:" + id, name);
      item.group = id;
      select(item.id, undefined, false);
      if (!item.loading)
        groupAction(item, item.active ? "group_read" : "group_start").catch(
          (error) => notice(error.message),
        );
    },
    true,
  );
  $("imBadge").onclick = () => {
    const item = recent().find((item) => unread(item).length);
    if (item) select(item.id, undefined, false);
  };
  to.oninput = () => {
    chooseOnOpen = false;
    if (!selected) newTo = to.value;
  };
  input.oninput = () => {
    chooseOnOpen = false;
    const item = threads.get(selected);
    if (item) {
      item.draft = input.value;
      drawList();
    } else draft = input.value;
  };
  input.addEventListener("keydown", (e) => {
    if (
      chatEditorKey(e, threads.get(selected)?.sent, picker, submitMessage, () =>
        input.oninput(),
      )
    )
      return;
    if (e.isComposing || e.defaultPrevented || e.key !== "Enter") return;
    e.preventDefault();
    if (e.repeat || e.altKey) return;
    if (input.value.trim()) return submitMessage();
    if (
      !input.value &&
      !e.ctrlKey &&
      !e.shiftKey &&
      !e.metaKey &&
      !e.altKey &&
      $("prefsChatEnterToggles").checked
    ) {
      e.preventDefault();
      focusChatWorld();
    }
  });
  form.onsubmit = (e) => {
    e.preventDefault();
    submitMessage();
  };
  async function submitMessage(action) {
    if (archive) return;
    const id = selected || to.value.trim().toLowerCase();
    if (!scope || sending || !input.value.trim()) return;
    const room = selected ? threads.get(selected) : null;
    if (room?.group && (!room.ready || room.closing)) return;
    if (
      !room?.group &&
      (!/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/.test(id) ||
        !/[1-9a-f]/.test(id))
    ) {
      notice("Enter a valid resident UUID.");
      to.focus();
      return;
    }
    const before = selected,
      request = generation,
      text = input.value;
    sending = true;
    try {
      const message = chatInput(text, action, false, picker, input);
      if (room?.group) await groupAction(room, "group_send", message);
      else await send(id, message);
      if (request !== generation) return;
      const item = thread(id);
      item.sent.record(input, text);
      if (before && item.draft === text) item.draft = "";
      if (!before && newTo.trim().toLowerCase() === id && draft === text)
        newTo = draft = "";
      if (selected === before && input.value === text && (before || !newTo))
        select(id, undefined, opened && form.contains(document.activeElement));
      poll();
    } catch (e) {
      if (request === generation) notice(e.message);
    } finally {
      if (request === generation) sending = false;
    }
  }
  function receive(data, version) {
    picker.enable(data.mentions);
    flashUnread = data.flash_unread !== false;
    list.dataset.mark = data.unread_mark || "Tick";
    rooms(data, version);
    const rows = data.messages || [];
    for (const id of cards.keys())
      if (!(threads.get(id)?.group ? data.group_toast : data.toast))
        dismiss(id);
    // Presence and typing can change independently of the message page.
    // Keep the transcript, selection and unread boundary in place.
    const changed = indicators(data);
    const next = JSON.stringify([rows, data.sections, data.groups_first]);
    if (signature === next) {
      if (opened && changed) {
        describe(threads.get(selected));
        drawList();
      }
      return;
    }
    const popups = new Map();
    const show = Boolean(signature && data.toast);
    signature = next;
    groupsFirst = !!data.groups_first;
    for (const item of threads.values())
      if (!item.group) {
        item.lines = [];
        item.section = null;
      }
    // Preserve decisions for the overlapping part of the worker's bounded
    // history. Polling and redraws must not count messages again.
    const previous = decisions;
    decisions = new Map();
    for (const [i, row] of rows.entries()) {
      if (!row.id) continue;
      const outgoing = row.outgoing ?? row.from === "You";
      if (!outgoing) {
        const key =
          row.key ??
          JSON.stringify([row.id, row.seq ?? i, row.timestamp, row.text]);
        const accepted =
          previous.get(key) ??
          window.cypherChatGuard?.allow(
            "im",
            row.id,
            row.from,
            String(row.text ?? ""),
            row.timestamp,
          ) ??
          true;
        decisions.set(key, accepted);
        if (!accepted) continue;
        if (show && !previous.has(key))
          popups.set(String(row.id).toLowerCase(), row);
      }
      const item = thread(
        String(row.id).toLowerCase(),
        outgoing ? row.peer_name : row.from,
      );
      item.section = data.sections?.[row.id];
      item.lines.push({
        text: String(row.text ?? ""),
        mentioned: !!row.mentioned,
        outgoing,
        time: Number(row.timestamp) || 0,
        seq: Number(row.seq) || i + 1,
      });
      if (item.closed && item.lines.at(-1).seq > item.seen) delete item.closed;
    }
    if (opened && chooseOnOpen && recent().length)
      select(recent()[0].id, undefined, false);
    else if (opened && selected) {
      const item = threads.get(selected);
      const restore = item.pinned ? null : transcript.anchor();
      if (
        item.boundary &&
        !item.lines.some((line) => line.seq === item.boundary)
      )
        delete item.boundary;
      drawThread();
      restore?.();
    }
    if (opened) drawList();
    else badge();
    for (const id of cards.keys())
      if (!threads.get(id)?.lines.length) dismiss(id);
    for (const [id, row] of popups) {
      const item = threads.get(id);
      if (item && item.lines.at(-1)?.seq === Number(row.seq))
        popup(
          item,
          item.lines.at(-1),
          Math.max(1, Math.min(60, Number(data.toast_seconds) || 6)),
        );
    }
  }
  function indicators(data) {
    const next = new Set(data.typing || []);
    const statuses = data.presence || {};
    const changed =
      typing.size !== next.size ||
      [...typing].some((id) => !next.has(id)) ||
      JSON.stringify(presence) !== JSON.stringify(statuses);
    typing = next;
    presence = statuses;
    return changed;
  }
  async function poll() {
    if (!scope || polling || document.hidden) return;
    clearTimeout(timer);
    const request = generation;
    polling = true;
    const version = roomVersion;
    const room = threads.get(selected);
    if (opened && room?.group && !room.loading) groupAction(room, "group_read");
    try {
      const data = await read();
      if (request === generation) receive(data, version);
    } catch (e) {
      if (request === generation) {
        const changed = indicators({});
        if (opened && changed) {
          describe(threads.get(selected));
          drawList();
        }
        if (opened) notice(e.message);
      }
    } finally {
      if (request === generation) {
        polling = false;
        timer = setTimeout(poll, opened ? 1500 : 3500);
      }
    }
  }
  function reset() {
    closeArchive(false);
    generation++;
    cancelStarters(true);
    roomVersion++;
    roomSignature = "";
    picker.close();
    clearTimeout(timer);
    scope = selected = newTo = draft = signature = settings = "";
    groupsFirst = false;
    polling = sending = opened = expanded = false;
    chooseOnOpen = true;
    threads.clear();
    typing.clear();
    presence = {};
    dismissAll();
    drawCommands(null);
    $("description").textContent = $("description").title = "";
    decisions.clear();
    entries.replaceChildren();
    list.replaceChildren();
    input.value = filter.value = to.value = "";
    input.disabled = form.querySelector("button[type=submit]").disabled = false;
    transcript.sync();
    badge();
  }
  function update(key, visible, avatar) {
    const changed = key !== scope;
    if (changed) {
      reset();
      scope = key;
    }
    if (!scope) return;
    me = avatar || "You";
    const opening = visible && !opened;
    if (!visible && opened) {
      closeArchive();
      cancelStarters(true);
      closeMembers();
    }
    if (!visible && opened) {
      const item = threads.get(selected);
      if (item && !unread(item).length) delete item.boundary;
    }
    opened = visible;
    const next = JSON.stringify([
      $("prefsCompactChat")?.checked,
      $("prefsIMTime")?.checked,
      window.cypherClock?.(new Date(0)),
    ]);
    if (opened && (opening || settings !== next)) {
      settings = next;
      if (chooseOnOpen && recent().length)
        select(recent()[0].id, undefined, false);
      else {
        resize();
        drawList();
        drawThread();
      }
    }
    if (changed || opening) poll();
  }
  document.addEventListener("cypher-social-settings", () => {
    badge();
    if (opened) drawThread();
  });
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) dismissAll();
    if (!document.hidden) {
      if (!members.hidden) loadMembers(memberOffset);
      markRead();
      poll();
    }
  });
  new ResizeObserver(() => {
    if (opened) {
      resize();
      if (threads.get(selected)?.pinned) follow();
    }
  }).observe(feed);
  return { update, reset, select };
}
