"use strict";

// Match LineRewrite in Cypher's ui/chat.rs. Script channels may carry
// arbitrary text. Only apply typing shortcuts on channel zero and in IMs.
function rewriteChat(text, nearby) {
  const prefix = nearby
    ? text.match(/^\s*(?:\/(?:shout|whisper)\s*)?(?:\/-?\d+\s*)?/i)[0]
    : "";
  const channel = prefix.match(/\/(-?\d+)\s*$/);
  if (channel && Number(channel[1]) !== 0) return text;
  let body = text.slice(prefix.length);
  if ($("prefsCloseOoc")?.checked) {
    for (const [open, close] of [
      ["((", "))"],
      ["[[", "]]"],
    ]) {
      if (body.includes(open) && !body.includes(close)) {
        if (body.includes(open + " ") || body.endsWith(close[0])) body += " ";
        body += close;
        break;
      }
    }
  }
  if (
    $("prefsColonEmote")?.checked &&
    body.startsWith(":") &&
    new TextEncoder().encode(body).length > 3
  ) {
    if (body[1] === "'") body = "/me" + body.slice(1);
    else if (/[a-z\u0080-\uffff]/i.test(body[1])) body = "/me " + body.slice(1);
  }
  return prefix + body;
}
// ui/chat/suggest.rs. Keep labels in the draft and expand only chosen
// names, at send time, within the same conversation and login.
function createMentionPicker(command, fields, owner) {
  const popup = node("div", "");
  popup.className = "chatMentions";
  popup.setAttribute("role", "listbox");
  popup.setAttribute("aria-label", "Mention a resident");
  popup.hidden = true;
  $("windowLayer").append(popup);
  let current,
    index,
    request = 0,
    enabled = true;
  const channel = /^\s*(?:\/(?:whisper|shout)\s*)?\/-?[1-9]\d*/i;
  function close() {
    request++;
    popup.hidden = true;
    popup.replaceChildren();
    current = null;
  }
  function term(field) {
    if (!enabled || field.selectionStart !== field.selectionEnd) return null;
    const item = owner(field);
    if (!item || (item.nearby && channel.test(field.value))) return null;
    const start = field.value.slice(0, field.selectionStart);
    const token = start.match(/(?:^|\s)@(\S*)$/u);
    return (
      token && {
        item,
        field,
        query: token[1].toLowerCase(),
        at: start.length - token[1].length - 1,
      }
    );
  }
  function accept(person) {
    if (!current) return;
    const { field, item, at } = current;
    const active = term(field);
    close();
    if (!active || active.at !== at || active.item !== item) return;
    const label = "@" + person.display;
    const replacement = label + " ";
    if (
      field.maxLength > 0 &&
      field.value.length - (field.selectionStart - at) + replacement.length >
        field.maxLength
    )
      return;
    const labels = (item.mentions ??= new Map());
    labels.delete(label);
    labels.set(label, person.id);
    if (labels.size > 32) labels.delete(labels.keys().next().value);
    field.setRangeText(replacement, at, field.selectionStart, "end");
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.focus({ preventScroll: true });
  }
  function highlight(i) {
    const n = popup.childElementCount;
    index = (i + n) % n;
    Array.from(popup.children).forEach((b, j) =>
      b.setAttribute("aria-selected", String(j === index)),
    );
    popup.children[index].scrollIntoView({ block: "nearest" });
  }
  function draw() {
    const { people, field, query } = current;
    const rank = (p) => {
      const names = [p.display, p.user || ""].map((s) => s.toLowerCase());
      if (names.some((s) => s.startsWith(query))) return 0;
      if (names.some((s) => s.split(/[ ._]/).some((t) => t.startsWith(query))))
        return 1;
      return names.some((s) => s.includes(query)) ? 2 : 3;
    };
    const rows = people
      .map((p) => [rank(p), p])
      .filter(([r]) => r < 3)
      .sort(([a], [b]) => a - b)
      .slice(0, 8);
    popup.replaceChildren(
      ...rows.map(([, p]) => {
        const b = node("button", "");
        b.type = "button";
        b.tabIndex = -1;
        b.setAttribute("role", "option");
        b.append(node("strong", p.display));
        if (p.user && p.display !== p.user) b.append(node("small", p.user));
        b.onpointerdown = (e) => e.preventDefault();
        b.onclick = () => accept(p);
        return b;
      }),
    );
    popup.hidden = !rows.length;
    if (!rows.length) return;
    const rect = field.getBoundingClientRect(),
      layer = $("windowLayer").getBoundingClientRect();
    const above = rect.top - layer.top,
      below = layer.bottom - rect.bottom;
    popup.style.maxHeight = Math.max(30, Math.max(above, below) - 8) + "px";
    popup.style.left =
      Math.max(
        0,
        Math.min(rect.left - layer.left, layer.width - popup.offsetWidth),
      ) + "px";
    popup.style.top =
      (above >= below
        ? above - popup.offsetHeight - 4
        : rect.bottom - layer.top + 4) + "px";
    highlight(0);
  }
  async function suggest(field) {
    const active = term(field);
    if (!command || !active || field !== document.activeElement) return close();
    const { item } = active;
    if (
      current?.item === item &&
      current.field === field &&
      current.at === active.at
    ) {
      current.query = active.query;
      if (current.people) draw();
      return;
    }
    close();
    current = active;
    const ticket = request;
    try {
      const data = await command("social", {
        action: "mentions",
        target: item.group || item.id || "",
        query: item.nearby ? "nearby" : item.group ? "group" : "direct",
      });
      if (ticket !== request) return;
      if (owner(field) !== item || document.activeElement !== field)
        return close();
      current.people = (data.people || []).filter(
        (p) =>
          p.display &&
          /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(p.id),
      );
      draw();
    } catch {
      if (ticket === request) close();
    }
  }
  for (const field of fields) {
    field.addEventListener("input", (e) => {
      if (!e.isComposing) suggest(field);
    });
    field.addEventListener("click", () => suggest(field));
    field.addEventListener("blur", close);
    field.addEventListener(
      "keydown",
      (e) => {
        if (
          current?.field !== field ||
          e.isComposing ||
          e.ctrlKey ||
          e.altKey ||
          e.metaKey
        )
          return;
        if (
          !["ArrowUp", "ArrowDown", "Tab", "Enter", "Escape"].includes(e.key)
        ) {
          if (["ArrowLeft", "ArrowRight", "End", "Home"].includes(e.key))
            close();
          return;
        }
        // A slow controller must not turn accepting a suggestion into a
        // send. Once the reply says there are no matches, Enter is normal.
        if (popup.hidden && e.key !== "Escape") {
          if (e.key === "Enter" && !current.people) {
            e.preventDefault();
            e.stopImmediatePropagation();
          }
          return;
        }
        e.preventDefault();
        e.stopImmediatePropagation();
        if (e.key === "Escape") close();
        else if (e.key === "Enter" || e.key === "Tab")
          popup.children[index].click();
        else highlight(index + (e.key === "ArrowUp" ? -1 : 1));
      },
      true,
    );
  }
  window.addEventListener("resize", close);
  document.addEventListener("visibilitychange", close);
  function expand(text, field) {
    close();
    const item = owner(field),
      labels = item?.mentions;
    if (
      !labels?.size ||
      !text.includes("@") ||
      (item.nearby && channel.test(text))
    )
      return text;
    const order = [...labels.keys()].sort((a, b) => b.length - a.length);
    const word = /[\p{L}\p{N}_]/u;
    let out = "",
      start = 0;
    for (let i = text.indexOf("@"); i >= 0; i = text.indexOf("@", i + 1)) {
      if (
        i < start ||
        (i > 0 && word.test(Array.from(text.slice(0, i)).at(-1)))
      )
        continue;
      const name = order.find(
        (label) =>
          text.startsWith(label, i) &&
          !/^[\p{L}\p{N}_]/u.test(text.slice(i + label.length)),
      );
      if (name) {
        out +=
          text.slice(start, i) +
          "secondlife:///app/agent/" +
          labels.get(name) +
          "/mention";
        start = i + name.length;
      }
    }
    return out + text.slice(start);
  }
  return {
    close,
    expand,
    enable(value) {
      enabled = value !== false;
      if (!enabled) close();
    },
  };
}

// ui/chat/input_history.rs keeps the original text, including the user's
// typed channel prefix. Nearby shares its entries across its two fields,
// with separate unsent drafts. Each direct and group thread owns its own.
function createSentHistory() {
  const entries = [],
    cursors = new WeakMap();
  function record(field, text) {
    if (text.trim() && entries.at(-1) !== text) entries.push(text);
    cursors.delete(field);
  }
  function step(field, older) {
    if (!entries.length) return;
    let cursor = cursors.get(field);
    if (!cursor) {
      if (!older) return;
      cursor = { position: entries.length, draft: field.value };
      cursors.set(field, cursor);
    }
    if (older && cursor.position === 0) return;
    cursor.position += older ? -1 : 1;
    if (cursor.position === entries.length) cursors.delete(field);
    field.value = entries[cursor.position] ?? cursor.draft;
    field.setSelectionRange(field.value.length, field.value.length);
  }
  return { record, step };
}

// Match ui/chat.rs::classify_send. Let the editor's capture-phase mention
// picker and chat movement handlers consume their own keys first.
function chatEditorKey(e, history, picker, submit, restore) {
  if (e.isComposing || e.defaultPrevented) return false;
  const action = window.cypherChatAction?.(e);
  if (
    !action ||
    action === "chatNextConversation" ||
    action === "chatPreviousConversation"
  )
    return false;
  e.preventDefault();
  e.stopPropagation();
  if (action === "chatNewLine") {
    const field = e.target;
    if (
      field.tagName === "TEXTAREA" &&
      field.value.length - field.selectionEnd + field.selectionStart <
        field.maxLength
    ) {
      picker.close();
      field.setRangeText("\n", field.selectionStart, field.selectionEnd, "end");
      field.dispatchEvent(new Event("input", { bubbles: true }));
    }
  } else if (action === "chatHistoryPrevious" || action === "chatHistoryNext") {
    picker.close();
    history?.step(e.target, action === "chatHistoryPrevious");
    restore?.();
  } else if (
    !e.repeat &&
    ["chatOoc", "chatWhisper", "chatShout"].includes(action)
  )
    submit(action);
  return true;
}

function chatInput(text, action, nearby, picker, field) {
  if (!nearby && /^\s*\/(?:-?\d|\/)/.test(text))
    throw Error("Use Nearby chat for channel commands. No message was sent.");
  if (action === "chatOoc") {
    // Wrapping would turn a private script-channel command into visible
    // chat. The same rule applies to a paste into an IM editor.
    if (/^\s*(?:\/(?:shout|whisper)\s*)?\/(?:-?\d|\/)/i.test(text))
      throw Error("Remove the channel prefix before sending out of character.");
    return "(( " + picker.expand(text.trim(), field) + " ))";
  }
  return picker.expand(rewriteChat(text, nearby), field);
}

function focusChatWorld() {
  // Enter must resume typing when the viewport is off, without activating
  // the Enable viewport button.
  if ($("scene").hidden) document.activeElement?.blur();
  else $("scene").querySelector("canvas")?.focus({ preventScroll: true });
}

// Mirrors aurora-viewer ui/chat/console.rs and ui/chat/popout.rs. Keep the
// console outside the stream. Only a resident's name is an interactive target.
function createNearbyChat({ command, open, read, send, notice, showingWorld }) {
  let bubbleResidents = false,
    hideResidents = false;
  const hasBubbles = () =>
    Boolean(bubbleResidents && !$("scene").hidden && showingWorld?.());
  const bar = $("quickChat"),
    compose = $("chat-compose");
  const log = $("chat-entries"),
    overlay = $("nearbyConsole");
  const latest = $("chat-latest"),
    badge = $("chat-badge");
  const layer = $("windowLayer");
  const drafts = [bar.elements.message, compose.elements.message];
  const local = new Map(drafts.map((field) => [field, { nearby: true }]));
  const picker = createMentionPicker(command, drafts, (field) =>
    scope ? local.get(field) : null,
  );
  const volume = document.createElement("select");
  volume.id = "chatVolume";
  volume.setAttribute("aria-label", "Nearby chat volume");
  for (const [key, label] of [
    ["whisper", "Whisper"],
    ["say", "Say"],
    ["shout", "Shout"],
  ])
    volume.add(new Option(label, key));
  volume.value = "say";
  compose.prepend(volume);
  const nearby = $("imNearby");
  const summary = nearby.lastElementChild;
  const preview = node("small", "");
  preview.dir = "auto";
  summary.className = "imSummary";
  summary.replaceChildren(node("strong", "Nearby chat"), preview);
  const count = node("span", "");
  count.className = "imUnread";
  count.hidden = true;
  nearby.append(count);
  const indicators = node("div", "");
  indicators.id = "chatIndicators";
  indicators.hidden = true;
  const range = node("span", "");
  const typing = node("span", "");
  indicators.append(range, typing);
  compose.before(indicators);
  let earshot;
  volume.onchange = updateUnread;
  let scope = "",
    generation = 0,
    pending = false,
    timer,
    expiry,
    opened = false,
    pinned = true;
  let lines = [],
    received = [],
    history = createSentHistory(),
    signature = "",
    settings = "",
    dirty = true;
  let unread = 0,
    sending = false;
  const checked = (id, fallback = false) => $(id)?.checked ?? fallback;
  const mode = () => $("prefsChatBar")?.value || "always";
  const lifetime = () => Number($("prefsToastSeconds")?.value ?? 20);
  const limit = () => Number($("prefsConsoleLines")?.value ?? 40);
  const { group, card, timeline } = createChatView("prefsNearbyTime");
  const frame = $("window-chat");
  const transcript = createTranscript("chat", frame, log, drafts[1], () => {
    dirty = true;
    drawHistory();
    updateUnread();
  });
  let serial = 0;
  // Saved logs never enter live chat, the unread count or the world console.
  // A visible clock opens the worker's own transcript on demand only.
  let archive;
  const clock = node("button", "");
  clock.type = "button";
  clock.id = "chatHistory";
  clock.hidden = true;
  clock.className = "transcriptTool";
  clock.append($("floater-clock-filled").content.cloneNode(true));
  clock.setAttribute("aria-label", "Nearby chat history");
  clock.title = "Nearby chat history";
  clock.setAttribute("aria-pressed", "false");
  $("chatFilterToggle").before(clock);
  const archivePanel = node("div", "");
  archivePanel.className = "chatArchive";
  archivePanel.hidden = true;
  const closeArchive = node("button", "Back to live chat");
  closeArchive.type = "button";
  const archiveBody = node("div", "");
  archiveBody.className = "chatArchiveBody";
  archivePanel.append(closeArchive, archiveBody);
  $("chat-feed").append(archivePanel);
  function showArchive(show, sameLogin = true) {
    if (show === !!archive) return;
    if (show) {
      if (!scope || !opened || !command) return;
      if (!document.querySelector("#chat-feed .chatFilterBar").hidden)
        $("chatFilterToggle").click();
      if (!$("chatFindBar").hidden) $("chatEndFind").click();
      archive = createHistoryViewer(command, "", archiveBody);
      archiveBody.replaceChildren(archive.view);
    } else {
      archive.close(sameLogin);
      archive = null;
      archiveBody.replaceChildren();
    }
    archivePanel.hidden = !show;
    clock.setAttribute("aria-pressed", String(show));
    $("chatFilterToggle").hidden =
      $("chatSearch").hidden =
      log.parentElement.hidden =
      compose.hidden =
        show;
    if (show) closeArchive.focus({ preventScroll: true });
    else if (opened) {
      dirty = true;
      drawHistory();
      focus();
    }
    updateUnread();
  }
  clock.onclick = () => showArchive(!archive);
  closeArchive.onclick = () => showArchive(false);
  frame.addEventListener(
    "keydown",
    (e) => {
      if (!archive) return;
      if (e.key === "Escape") {
        e.preventDefault();
        showArchive(false);
      } else if ((e.ctrlKey || e.metaKey) && e.code === "KeyF") {
        e.preventDefault();
        archiveBody.querySelector('input[type="search"]')?.focus();
      }
    },
    true,
  );
  function reading() {
    return (
      opened &&
      !archive &&
      pinned &&
      !document.hidden &&
      frame.classList.contains("front") &&
      !transcript.filtered()
    );
  }
  function age(line) {
    return Math.max(0, Date.now() - line.time * 1000);
  }
  // Keep the newest complete messages within the wrapped line budget. Measure
  // only recent lines. The native card header is outside the text allowance.
  function drawOverlay() {
    hideResidents = hasBubbles();
    clearTimeout(expiry);
    overlay.hidden = true;
    overlay.replaceChildren();
    const ms = lifetime() * 1000,
      count = limit();
    if (!scope || opened || !ms || !count || document.hidden) return;
    // Match ui/chat/console.rs. With live native bubbles, suppress just
    // residents (including self) over the world, never in the chat window.
    const visible = hideResidents
      ? lines.filter((l) => l.kind !== "resident" && l.kind !== "own")
      : lines;
    const recent = visible.slice(-count).filter((l) => l.time && age(l) < ms);
    if (!recent.length) return;
    const classic = checked("prefsClassicLines");
    overlay.classList.toggle("classic", classic);
    const left = bar.offsetWidth
      ? bar.getBoundingClientRect().left - layer.getBoundingClientRect().left
      : 0;
    overlay.style.left =
      Math.max(0, Math.min(left, layer.clientWidth - (classic ? 560 : 470))) +
      "px";
    const cards = group(recent, classic).map((g) => card(g, classic, true));
    overlay.replaceChildren(...cards);
    overlay.hidden = false;
    const rows = Array.from(overlay.querySelectorAll("p"));
    const heights = rows.map((p) =>
      Math.max(
        1,
        Math.round(
          (classic ? p.parentNode : p).getBoundingClientRect().height /
            parseFloat(getComputedStyle(p).lineHeight),
        ),
      ),
    );
    let remaining = count,
      keep = rows.length;
    while (keep && heights[keep - 1] <= remaining) remaining -= heights[--keep];
    if (keep) {
      const visible = recent.slice(keep);
      overlay.replaceChildren(
        ...group(visible, classic).map((g) => card(g, classic, true)),
      );
    }
    let firstExpiry = ms;
    const fade = (el, duration) => {
      if (reduced()) return;
      el.animate([{ opacity: Math.min(1, duration / 3000) }, { opacity: 0 }], {
        duration: Math.min(duration, 3000),
        delay: Math.max(0, duration - 3000),
        fill: "forwards",
      });
    };
    for (const box of overlay.children) {
      const body = Array.from(box.querySelectorAll("p"));
      const durations = body.map((p) => Math.max(1, ms - age(p.dataset)));
      firstExpiry = Math.min(firstExpiry, ...durations);
      const longest = Math.max(...durations);
      fade(box, longest);
      body.forEach((el, i) => {
        if (durations[i] < longest) fade(el, durations[i]);
      });
    }
    if (overlay.childElementCount)
      expiry = setTimeout(drawOverlay, firstExpiry + 10);
  }
  function jump() {
    pinned = true;
    if (reading()) unread = 0;
    log.scrollTop = log.scrollHeight;
    updateUnread();
  }
  function updateUnread() {
    badge.hidden =
      !unread ||
      (opened &&
        !archive &&
        !transcript.filtered() &&
        frame.classList.contains("front"));
    badge.textContent = unread > 99 ? "99+" : String(unread);
    count.hidden = !unread;
    count.textContent = badge.textContent;
    const listeners = earshot?.[volume.value];
    const active = earshot?.typing;
    const heard = Number.isInteger(listeners) ? listeners + " in earshot" : "";
    const activity =
      active === 1
        ? "Someone is typing…"
        : active > 1
          ? active + " people are typing…"
          : "";
    indicators.hidden = !!archive || !(heard || activity);
    range.textContent = heard;
    typing.textContent = activity;
    // ui/chat/sidebar.rs prioritises nearby typing over a short preview.
    // Only the accepted, filtered live conversation can appear here.
    const row = transcript.filter(lines).findLast((l) => l.kind !== "system");
    const who = row?.kind === "own" ? "You" : row?.name;
    const text =
      row && /^\/me[ '’]/i.test(row.text)
        ? (who || "") + row.text.slice(3)
        : (who ? who + ": " : "") + (row?.text || "");
    const excerpt = text.replace(/\s+/g, " ").trim().slice(0, 100);
    preview.textContent =
      activity || [heard, excerpt].filter(Boolean).join(" · ");
    nearby.title = [
      "Nearby chat",
      heard,
      activity,
      unread ? unread + " unread" : "",
    ]
      .filter(Boolean)
      .join(" · ");
    nearby.setAttribute("aria-label", nearby.title);
    latest.hidden = pinned || !checked("prefsChatLatest", true);
    latest.querySelector("span").textContent = unread
      ? unread + " new"
      : "Jump to latest";
  }
  log.onscroll = () => {
    if (!opened) return;
    const atEnd = pinned;
    const before = unread;
    pinned = log.scrollHeight - log.clientHeight - log.scrollTop < 18;
    if (reading()) unread = 0;
    if (atEnd !== pinned || before !== unread) updateUnread();
  };
  latest.onclick = jump;
  function entered() {
    if (reading()) unread = 0;
    updateUnread();
  }
  frame.addEventListener("focusin", entered);
  frame.addEventListener("pointerdown", entered);
  function drawHistory() {
    if (!opened || !dirty || archive) return;
    const before = log.scrollTop;
    const visible = transcript.filter(lines);
    const items = timeline(visible, checked("prefsCompactChat"));
    log.replaceChildren(...items);
    if (pinned) jump();
    else log.scrollTop = before;
    transcript.update(visible);
    dirty = false;
  }
  function focus() {
    compose.elements.message.focus({ preventScroll: true });
  }
  function showBar() {
    bar.hidden =
      mode() === "conversations" ||
      (mode() === "typing" && !bar.contains(document.activeElement));
  }

  bar.onfocusout = () => queueMicrotask(showBar);
  for (const field of drafts) {
    field.onkeydown = (e) => {
      if (chatEditorKey(e, history, picker, submit)) return;
      if (e.isComposing || e.defaultPrevented) return;
      if (e.key === "Enter" && field.tagName === "TEXTAREA") {
        e.preventDefault();
        if (e.repeat || e.altKey) return;
        if (field.value.trim()) return submit();
      }
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (
        e.key === "Escape" ||
        (e.key === "Enter" &&
          !field.value &&
          (field === drafts[0]
            ? !checked("prefsChatKeepFocus", true)
            : checked("prefsChatEnterToggles")))
      ) {
        e.preventDefault();
        focusChatWorld();
      }
    };
    field.form.onsubmit = (e) => {
      e.preventDefault();
      submit();
    };
    async function submit(action) {
      const message = field.value,
        request = generation;
      if (!scope || !message.trim() || sending) return;
      sending = true;
      field.focus({ preventScroll: true });
      try {
        const text = chatInput(message, action, true, picker, field);
        // Only Nearby's floater has a volume menu. The world bar normally
        // speaks at Say. A bound shortcut overrides the menu for one line.
        const mode =
          action === "chatShout"
            ? "shout"
            : action === "chatWhisper"
              ? "whisper"
              : action === "chatOoc" || field === drafts[0]
                ? "say"
                : volume.value;
        const wire =
          mode === "say"
            ? text
            : "/" +
              mode +
              " " +
              text.replace(/^\s*\/(?:shout|whisper)\s*/i, "");
        await send(text, wire);
        if (request !== generation) return;
        history.record(field, message);
        if (field.value === message) {
          field.value = "";
          if (
            field === drafts[0] &&
            !checked("prefsChatKeepFocus", true) &&
            field === document.activeElement
          )
            focusChatWorld();
        }
        if (opened) jump();
        poll();
      } catch (error) {
        if (request === generation) notice(error.message);
      } finally {
        if (request === generation) sending = false;
      }
    }
  }
  document.addEventListener("keydown", (e) => {
    const letter = window.cypherChatLetter?.(e);
    if (
      !scope ||
      e.defaultPrevented ||
      e.isComposing ||
      e.repeat ||
      (!letter &&
        !(
          window.cypherChatKey?.(e) ??
          (!e.altKey && !e.metaKey && !e.ctrlKey && e.key === "Enter")
        )) ||
      (e.target !== document.body &&
        e.target !== $("scene").querySelector("canvas")) ||
      document.querySelector(
        "dialog[open],:popover-open,#sessionMenu[open],#cypherMenu[open]",
      )
    )
      return;
    e.preventDefault();
    if (
      opened ||
      mode() === "conversations" ||
      document.fullscreenElement ||
      $("scene").classList.contains("expanded")
    ) {
      open();
    } else {
      bar.hidden = false;
      drafts[0].focus({ preventScroll: true });
    }
    const field = document.activeElement;
    if (
      letter &&
      drafts.includes(field) &&
      field.value.length -
        (field.selectionEnd - field.selectionStart) +
        letter.length <=
        field.maxLength
    ) {
      field.setRangeText(
        letter,
        field.selectionStart,
        field.selectionEnd,
        "end",
      );
      field.dispatchEvent(new Event("input", { bubbles: true }));
    }
  });

  function refreshSettings() {
    showBar();
    const next = JSON.stringify([
      lifetime(),
      limit(),
      checked("prefsNearbyTime", true),
      checked("prefsClassicLines"),
      checked("prefsCompactChat"),
      $("prefsChatSize")?.value,
      window.cypherClock?.(new Date(0)),
      reduced(),
    ]);
    if (settings !== next) {
      settings = next;
      dirty = true;
      drawHistory();
      drawOverlay();
    }
  }
  function reset() {
    bubbleResidents = hideResidents = false;
    picker.close();
    for (const field of drafts) local.set(field, { nearby: true });
    volume.value = "say";
    ++generation;
    clearTimeout(timer);
    clearTimeout(expiry);
    scope = signature = "";
    pending = opened = sending = false;
    showArchive(false, false);
    clock.hidden = true;
    dirty = pinned = true;
    lines = [];
    received = [];
    earshot = undefined;
    window.cypherChatGuard?.reset();
    history = createSentHistory();
    unread = serial = 0;
    transcript.sync({});
    for (const field of drafts) field.value = "";
    log.replaceChildren();
    overlay.replaceChildren();
    overlay.hidden = true;
    updateUnread();
  }
  function receive(data) {
    picker.enable(data.mentions);
    bubbleResidents = !!data.bubble_residents;
    clock.hidden = !command || data.history_available !== true;
    const changed = JSON.stringify(earshot) !== JSON.stringify(data.earshot);
    earshot = data.earshot;
    const next = JSON.stringify([
      data.lines ?? data.messages ?? [],
      data.range_alpha,
      data.compact_automated,
      bubbleResidents,
    ]);
    if (signature === next) {
      if (changed) updateUnread();
      return;
    }
    const items = Array.isArray(data.lines)
      ? data.lines.map((l) => ({
          name: String(l.name ?? ""),
          volume: l.volume,
          text: String(l.text ?? ""),
          time: Number(l.time) || 0,
          kind: l.kind || "system",
          id: l.id,
          canIM: l.can_im === true,
          key: l.key,
          source: l.source,
          beyond: !!l.beyond,
          mentioned: !!l.mentioned,
          alpha: Math.min(1, Math.max(0, Number(data.range_alpha ?? 0.8))),
          small:
            !!data.compact_automated &&
            (l.kind === "object" || l.kind === "system"),
        }))
      : (data.messages || []).map((text) => ({
          kind: "system",
          text: String(text),
          time: 0,
        }));
    // Compare the raw worker snapshot before filtering. A previously
    // suppressed message must not reach history or count as another event.
    let overlap = Math.min(received.length, items.length);
    while (
      overlap &&
      !items.slice(0, overlap).every((l, i) => {
        const old = received[received.length - overlap + i];
        return (
          old.time === l.time &&
          old.name === l.name &&
          old.id === l.id &&
          old.volume === l.volume &&
          old.text === l.text &&
          old.kind === l.kind
        );
      })
    )
      overlap--;
    // A block can remove a row in the middle of a rolling snapshot. Match
    // exact line identities before counting again or invoking anti-spam.
    const previous = new Map();
    if (items.every((l) => l.key)) {
      overlap = 0;
      for (const old of received) {
        if (!previous.has(old.key)) previous.set(old.key, []);
        previous.get(old.key).push(old);
      }
    }
    const kept = received.slice(received.length - overlap);
    for (const line of items.slice(overlap)) {
      const old = previous.get(line.key)?.shift();
      if (old) {
        kept.push({ ...line, seq: old.seq, hidden: old.hidden });
        continue;
      }
      line.seq = ++serial;
      line.hidden =
        line.kind === "resident" &&
        window.cypherChatGuard?.allow(
          "chat",
          line.id,
          line.name,
          line.text,
          line.time,
        ) === false;
      if (
        !line.hidden &&
        !line.small &&
        signature &&
        !reading() &&
        line.kind !== "own"
      )
        unread++;
      kept.push(line);
    }
    received = kept;
    const restore = opened && !pinned ? transcript.anchor() : null;
    signature = next;
    lines = received.filter((line) => !line.hidden);
    dirty = true;
    updateUnread();
    drawHistory();
    restore?.();
    drawOverlay();
  }
  // Don't hold the host-state refresh loop behind a chat read. Ignore a late
  // reply if the user changed avatars or the worker was replaced.
  async function poll() {
    if (!scope || pending || document.hidden) return;
    clearTimeout(timer);
    const request = generation;
    pending = true;
    try {
      const data = await read();
      if (request === generation) receive(data);
    } catch (error) {
      if (request === generation) {
        earshot = undefined;
        updateUnread();
        if (opened) notice(error.message);
      }
    } finally {
      if (request === generation) {
        pending = false;
        timer = setTimeout(poll, opened ? 1500 : 3000);
      }
    }
  }
  function update(key, visible) {
    const changed = key !== scope;
    if (changed) {
      reset();
      scope = key;
    }
    if (!key) return;
    refreshSettings();
    if (hideResidents !== hasBubbles()) drawOverlay();
    const opening = visible && !opened;
    if (opened !== visible) {
      opened = visible;
      if (!visible) showArchive(false);
      if (opened) {
        drawHistory();
        if (pinned) jump();
      }
      drawOverlay();
      updateUnread();
    }
    if (changed || opening) poll();
  }
  document.addEventListener("visibilitychange", () => {
    drawOverlay();
    if (!document.hidden) {
      entered();
      poll();
    }
  });
  $("prefs").addEventListener("input", refreshSettings);
  document.addEventListener("cypher-social-settings", updateUnread);
  const resize = new ResizeObserver(() => {
    if (opened && pinned) jump();
    drawOverlay();
  });
  for (const source of [bar, layer, log, $("scene")]) resize.observe(source);
  return { reset, update, focus };
}

// Shared by the nearby history, world overlay and direct conversations.
// ui/chat/{view,bubbles}. Date boundaries use SLT, just like the
// viewer's "Today" and "Yesterday" separators in a live conversation.
const chatCalendar = new Intl.DateTimeFormat("en-US", {
  timeZone: "America/Los_Angeles",
  month: "long",
  day: "numeric",
  year: "numeric",
});
function chatDay(seconds) {
  const ms = seconds * 1000;
  return seconds && Number.isFinite(ms) && Math.abs(ms) <= 8640000000000000
    ? chatCalendar.format(ms)
    : "";
}
function chatDayText(date) {
  const now = Date.now();
  return date === chatCalendar.format(now)
    ? "Today"
    : date === chatCalendar.format(now - 86400000)
      ? "Yesterday"
      : date;
}
function createChatView(timePreference) {
  const time = new Intl.DateTimeFormat("en-US", {
    timeZone: "America/Los_Angeles",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  });
  const same = (a, b) =>
    a &&
    a.kind !== "system" &&
    a.kind === b.kind &&
    a.name === b.name &&
    a.moderator === b.moderator &&
    b.time >= a.time &&
    b.time - a.time < 421 &&
    chatDay(a.time) === chatDay(b.time) &&
    a.id === b.id &&
    a.source === b.source &&
    a.beyond === b.beyond &&
    a.volume === b.volume;
  function group(items, compact) {
    const groups = [];
    for (const line of items) {
      if (!compact && !line.small && same(groups.at(-1)?.at(-1), line))
        groups.at(-1).push(line);
      else groups.push([line]);
    }
    return groups;
  }
  function timeline(items, compact, previous = 0) {
    let day = chatDay(previous) || chatCalendar.format(Date.now());
    const rows = [];
    for (const lines of group(items, compact)) {
      const date = chatDay(lines[0].time);
      if (date && date !== day) {
        const marker = node("div", chatDayText(date));
        marker.className = "chatDay";
        rows.push(marker);
        day = date;
      }
      rows.push(card(lines, compact, false));
    }
    return rows;
  }
  function stamp(line) {
    if (!line.time || $(timePreference)?.checked === false) return;
    const date = new Date(line.time * 1000);
    if (!Number.isFinite(date.getTime())) return;
    const text =
      window.cypherClock?.(date)?.replace(/\s+SLT$/, "") || time.format(date);
    const el = node("time", text);
    el.dateTime = date.toISOString();
    el.title = window.cypherClock
      ? ($("prefsZone")?.value === "local"
          ? date.toLocaleDateString()
          : chatDay(line.time)) +
        " · " +
        window.cypherClock(date)
      : date.toLocaleString();
    return el;
  }
  function sender(line, className, text) {
    const profile = line.kind === "resident" && (line.id || line.profileId);
    const el = node(profile ? "button" : "span", text);
    el.className = className;
    el.dir = "auto";
    if (profile) {
      el.type = "button";
      el.title = "View profile for " + line.name;
      el.setAttribute("aria-label", el.title);
      el.setAttribute("aria-description", "Right-click for more actions.");
      el.onclick = () => openSender(line, "cypher-resident-profile");
      el.oncontextmenu = (e) => {
        const menu = chatActions(e, el);
        if (!menu) return;
        senderActions(line, menu.add);
        menu.show();
      };
    }
    return el;
  }
  function card(items, compact, consoleView) {
    const first = items[0];
    compact = compact || first.small;
    const box = node("section", "");
    box.className = "chatGroup" + (compact ? " compact" : "");
    box.dataset.kind = first.kind;
    if (first.beyond) {
      box.classList.add("chatDistant");
      box.style.setProperty("--range-alpha", String(first.alpha));
      box.title = "Beyond normal chat range";
    }
    if (first.small) box.classList.add("chatAutomated");
    const head = node("header", "");
    const clock = stamp(first);
    if (first.kind !== "system") {
      const picture = sender(
        first,
        "chatAvatar",
        first.kind === "object"
          ? ""
          : Array.from(first.name.trim())[0]?.toUpperCase() || "?",
      );
      if (first.kind === "object")
        picture.append($("nearby-cube").content.cloneNode(true));
      if (!compact) box.append(picture);
      else if (first.kind === "object") head.append(picture);
      head.append(sender(first, "chatName", first.name));
      if (first.moderator) {
        const mod = node("small", "MOD");
        mod.className = "moderator";
        mod.title = "Moderator";
        head.append(mod);
      }
      if (first.volume === "shout" || first.volume === "whisper") {
        const tag = node(
          "small",
          first.volume === "shout" ? "SHOUTS" : "WHISPERS",
        );
        tag.className = first.volume;
        head.append(tag);
      }
    }
    if (clock) compact ? head.prepend(clock) : head.append(clock);
    if (head.childNodes.length) box.append(head);
    for (const line of items) {
      const emote = /^\/me[ '’]/i.test(line.text) && line.kind !== "system";
      const msg = node(
        "p",
        emote ? (compact ? "" : line.name) + line.text.slice(3) : line.text,
      );
      msg.dir = "auto";
      if (emote) msg.className = "emote";
      if (line.mentioned) msg.classList.add("mentioned");
      if (consoleView) msg.dataset.time = line.time;
      if (line.seq !== undefined) msg.dataset.seq = line.seq;
      box.append(msg);
    }
    return box;
  }

  return { group, card, stamp, timeline };
}

// Mirror the native sender links in ui/chat.rs. No fallback by display
// name. Only messages with an already visible resident get actions.
function openSender(line, type, history = false) {
  document.dispatchEvent(
    new CustomEvent(type, {
      detail: { id: line.id || line.profileId, name: line.name, history },
    }),
  );
}
function senderActions(line, add) {
  if (line.kind !== "resident" || !(line.id || line.profileId)) return;
  add("Profile", () => openSender(line, "cypher-resident-profile"));
  if (line.id && line.canIM) add("IM", () => openSender(line, "cypher-im"));
  add("View history", () => openSender(line, "cypher-resident-profile", true));
  if (line.id)
    add("Details", () => openSender(line, "cypher-inspect-resident"));
}

// Keep each menu inside its originating row so a redraw, expiry or
// account change removes it immediately, even in the world overlay.
function chatActions(e, anchor, current = () => true) {
  const group = anchor.closest(".chatGroup");
  const menu = node("div", "");
  if (!group || !menu.showPopover) return;
  e.preventDefault();
  e.stopPropagation();
  menu.className = "chatActions";
  menu.popover = "auto";
  menu.setAttribute("role", "menu");
  function add(label, run) {
    const b = node("button", label);
    b.type = "button";
    b.setAttribute("role", "menuitem");
    b.onclick = () => {
      menu.hidePopover();
      if (anchor.getClientRects().length && current()) run();
    };
    menu.append(b);
    return b;
  }
  function show() {
    menu.ontoggle = () => {
      if (!menu.matches(":popover-open")) menu.remove();
    };
    menu.onkeydown = (event) => {
      if (!["ArrowDown", "ArrowUp"].includes(event.key)) return;
      event.preventDefault();
      const items = [...menu.querySelectorAll("button:enabled")];
      const i = items.indexOf(document.activeElement);
      const n = items.length;
      items[(i + n + (event.key === "ArrowDown" ? 1 : -1)) % n]?.focus();
    };
    group.append(menu);
    menu.showPopover();
    const bounds = menu.getBoundingClientRect();
    const source = anchor.getBoundingClientRect();
    const x = e.clientX || source.left;
    const y = e.clientY || source.bottom;
    menu.style.left =
      Math.max(4, Math.min(x, innerWidth - bounds.width - 4)) + "px";
    menu.style.top =
      Math.max(4, Math.min(y, innerHeight - bounds.height - 4)) + "px";
    menu.querySelector("button:enabled")?.focus({ preventScroll: true });
  }
  return { add, show };
}

// ui/chat/find.rs keeps an independent filter and find cursor per conversation.
// A filter omits rows. Find highlights both the sender and message without
// hiding context, starting at the newest hit only when the query changes.
function createTranscript(prefix, frame, log, compose, redraw) {
  const local = prefix === "chat";
  const clone = (id) => {
    const el = $(id).cloneNode(true);
    for (const part of [el, ...el.querySelectorAll("[id]")])
      part.id = part.id.replace(/^im/, prefix);
    return el;
  };
  const bar = local ? clone("imFindBar") : $("imFindBar"),
    search = local ? clone("imSearch") : $("imSearch"),
    toggle = node("button", ""),
    filterBar = node("div", ""),
    field = node("input", ""),
    clear = $("imEndFind").cloneNode(true);
  const main = local ? $("chat-feed") : $("imMain");
  if (local) {
    $("windowTitle-chat").after(toggle, search);
    main.prepend(bar);
  } else {
    search.before(bar, toggle);
  }
  const find = $(prefix + "Find"),
    count = $(prefix + "Matches"),
    back = $(prefix + "Earlier"),
    next = $(prefix + "Later"),
    close = $(prefix + "EndFind");
  filterBar.className = "chatFilterBar";
  field.type = "search";
  field.id = prefix + "FilterText";
  field.autocomplete = "off";
  field.placeholder = "Filter…";
  field.setAttribute("aria-label", "Filter the conversation");
  clear.removeAttribute("id");
  clear.title = "Close filter (Esc)";
  clear.setAttribute("aria-label", clear.title);
  filterBar.append(field, clear);
  let source;
  if (local) {
    source = node("select", "");
    source.setAttribute("aria-label", "Chat source");
    for (const [value, label] of [
      ["", "All"],
      ["people", "Residents"],
      ["object", "Objects"],
      ["system", "System"],
      ["whisper", "Whispers"],
      ["shout", "Shouts"],
      ["far", "Beyond range"],
    ])
      source.append(new Option(label, value));
    filterBar.prepend(source);
    source.onchange = () => {
      state.source = source.value;
      state.match = undefined;
      redraw();
    };
  }
  log.parentElement.before(filterBar);
  toggle.type = "button";
  toggle.id = prefix + "FilterToggle";
  toggle.title = "Filter the conversation";
  toggle.setAttribute("aria-label", toggle.title);
  // Tabler's filled filter distinguishes narrowing the list from finding text.
  const glyph = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  glyph.setAttribute("viewBox", "0 0 24 24");
  glyph.setAttribute("fill", "currentColor");
  glyph.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(glyph.namespaceURI, "path");
  path.setAttribute(
    "d",
    "M20 3h-16a1 1 0 0 0 -1 1v2.227l.008 .223a3 3 0 0 0 .772 1.795l4.22 4.641v8.114a1 1 0 0 0 1.316 .949l6 -2l.108 -.043a1 1 0 0 0 .576 -.906v-6.586l4.121 -4.12a3 3 0 0 0 .879 -2.123v-2.171a1 1 0 0 0 -1 -1z",
  );
  glyph.append(path);
  toggle.append(glyph);
  search.title = "Find in the conversation (Ctrl+F)";
  search.classList.add("transcriptTool");
  toggle.classList.add("transcriptTool");
  bar.classList.add("transcriptFind");
  back.title = "Previous match (Enter)";
  next.title = "Next match (Shift+Enter)";
  close.title = "Close the search (Esc)";
  let state,
    matches = [],
    current = -1;
  function sync(value) {
    state = value;
    matches = [];
    current = -1;
    search.disabled = toggle.disabled = !state;
    bar.hidden = !state?.finding;
    filterBar.hidden = !state?.filtering;
    if (!local) {
      $("description").hidden = !bar.hidden;
      search.hidden = !bar.hidden;
    }
    toggle.setAttribute("aria-pressed", String(!filterBar.hidden));
    search.setAttribute("aria-pressed", String(!bar.hidden));
    field.value = state?.filter || "";
    if (source) source.value = state?.source || "";
    find.value = state?.query || "";
    count.textContent = "";
    next.disabled = back.disabled = true;
  }
  function openFind(show) {
    if (!state) return;
    state.finding = show;
    if (!show) state.query = state.match = undefined;
    sync(state);
    redraw();
    (show ? find : compose).focus({ preventScroll: true });
    if (show) find.select();
  }
  function openFilter(show) {
    if (!state) return;
    state.filtering = show;
    if (!show) state.filter = state.source = "";
    sync(state);
    redraw();
    (show ? field : compose).focus({ preventScroll: true });
  }
  search.onclick = () => openFind(bar.hidden);
  toggle.onclick = () => openFilter(filterBar.hidden);
  close.onclick = () => openFind(false);
  clear.onclick = () => openFilter(false);
  const includes = (row, q) =>
    [row.name, row.text].some((text) => text?.toLowerCase().includes(q));
  function filtered() {
    return !!state?.filter?.trim() || !!state?.source;
  }
  function filter(rows) {
    const q = field.value.trim().toLowerCase();
    const kind = source?.value;
    const match = (row) =>
      !kind ||
      (kind === "people"
        ? ["resident", "own"].includes(row.kind)
        : kind === "far"
          ? row.beyond
          : row.kind === kind || row.volume === kind);
    return q || kind
      ? rows.filter((row) => match(row) && (!q || includes(row, q)))
      : rows;
  }
  function navigate(step = 0, scroll = false) {
    if (!state) return;
    matches[current]?.classList.remove("imMatch");
    const n = matches.length;
    if (n) {
      current = (current + step + n) % n;
      const p = matches[current];
      state.match = p.dataset.seq;
      p.classList.add("imMatch");
      if (scroll) p.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
    count.textContent = !find.value.trim()
      ? ""
      : n
        ? current + 1 + " / " + n
        : "No match";
    next.disabled = back.disabled = !n;
  }
  // ui/chat/thread.rs::message_menu and compose.rs. Keep actions attached
  // to the visible transcript. Replacing a log (including switching profiles)
  // removes its popover and the selected text with it.
  const retained = new WeakMap();
  log.addEventListener("contextmenu", (e) => {
    const msg = e.target.closest("p[data-seq]");
    if (!msg || !state || !log.contains(msg)) return;
    const line = retained.get(msg);
    if (!line) return;
    const active = state;
    const menu = chatActions(
      e,
      msg,
      () => state === active && log.contains(msg),
    );
    if (!menu) return;
    const selection = document.getSelection();
    const selected =
      selection &&
      !selection.isCollapsed &&
      log.contains(selection.anchorNode) &&
      log.contains(selection.focusNode)
        ? selection.toString()
        : "";
    const emote = /^\/me[ '’]/i.test(line.text) && line.kind !== "system";
    const text = emote ? line.name + line.text.slice(3) : line.text;
    const { add } = menu;
    const copy = add("Copy message", async () => {
      const d = new Date(line.time * 1000);
      const stamp =
        line.time && Number.isFinite(+d)
          ? "[" +
            (window.cypherClock?.(d)?.replace(/\s+SLT$/, "") ||
              d.toLocaleTimeString()) +
            "] "
          : "";
      const who =
        !line.name || emote || line.kind === "system" ? "" : line.name + ": ";
      try {
        await navigator.clipboard.writeText(selected || stamp + who + text);
      } catch {
        notice("Could not copy. Select the message and use Copy.");
      }
    });
    copy.disabled = !navigator.clipboard?.writeText;
    const quote = "> " + text.trim().replace(/\s+/g, " ") + " ";
    // Prepending text before a /channel or /whisper draft could turn
    // the next send into ordinary public chat. Keep command drafts intact.
    const hasCommand = () => /^\s*\//.test(compose.value);
    const canQuote = () =>
      !hasCommand() &&
      !compose.disabled &&
      !compose.readOnly &&
      (compose.maxLength < 0 ||
        compose.value.length + quote.length <= compose.maxLength);
    const reply = add("Quote", () => {
      if (!canQuote()) return;
      compose.setRangeText(quote, 0, 0, "preserve");
      compose.dispatchEvent(new Event("input", { bubbles: true }));
      compose.focus({ preventScroll: true });
      compose.setSelectionRange(compose.value.length, compose.value.length);
    });
    reply.disabled = !canQuote();
    if (reply.disabled && !compose.disabled)
      reply.title = hasCommand()
        ? "Finish the command before quoting."
        : "Quote would exceed the message limit.";
    senderActions(line, add);
    menu.show();
  });
  function update(rows) {
    const query = find.value.trim().toLowerCase();
    const targets = log.querySelectorAll("p[data-seq]");
    targets.forEach((msg, i) => retained.set(msg, rows[i]));
    matches = [];
    if (!rows.length && filtered()) {
      const empty = node("p", "No match");
      empty.className = "chatNoMatch";
      log.append(empty);
    }
    if (!state || !query) {
      navigate();
      return;
    }
    const needle = new RegExp(
      query.replace(/[.*+?^$()|[\]\\{}]/g, "\\$&"),
      "giu",
    );
    function highlight(el) {
      const text = el.textContent;
      const parts = [];
      let at = 0;
      for (const hit of text.matchAll(needle)) {
        parts.push(text.slice(at, hit.index), node("mark", hit[0]));
        at = hit.index + hit[0].length;
        if (parts.length === 32) break;
      }
      if (at) el.replaceChildren(...parts, text.slice(at));
    }
    log.querySelectorAll(".chatName").forEach(highlight);
    targets.forEach((p, index) => {
      if (!includes(rows[index], query)) return;
      matches.push(p);
      highlight(p);
    });
    current = matches.findIndex((p) => p.dataset.seq === state.match);
    const restart = state.match === undefined;
    if (current < 0) current = restart ? matches.length - 1 : 0;
    navigate(0, restart);
  }
  back.onclick = () => navigate(-1, true);
  next.onclick = () => navigate(1, true);
  field.oninput = () => {
    state.filter = field.value;
    state.match = undefined;
    redraw();
  };
  find.oninput = () => {
    state.query = find.value;
    state.match = undefined;
    redraw();
  };
  frame.addEventListener("keydown", (e) => {
    if (!state || e.isComposing || e.defaultPrevented || e.altKey) return;
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.code === "KeyF") {
      e.preventDefault();
      if (!e.repeat) openFind(true);
    } else if (
      e.key === "Escape" &&
      (bar.contains(e.target) || filterBar.contains(e.target))
    ) {
      e.preventDefault();
      if (bar.contains(e.target)) openFind(false);
      else openFilter(false);
    } else if (e.target === find && e.key === "Enter") {
      e.preventDefault();
      navigate(e.shiftKey ? 1 : -1, true);
    } else if (
      e.target === compose &&
      (e.key === "PageUp" || e.key === "PageDown")
    ) {
      e.preventDefault();
      log.scrollTop +=
        (e.key === "PageUp" ? -1 : 1) * Math.max(log.clientHeight - 24, 24);
    }
  });
  sync();
  // The worker returns a rolling window. Keeping a pixel offset alone
  // skips ahead whenever the worker retires old messages above the reader.
  function anchor() {
    const bounds = log.getBoundingClientRect();
    if (!bounds.height) return;
    const first = Array.from(log.querySelectorAll("p[data-seq]")).find(
      (p) => p.getBoundingClientRect().bottom > bounds.top,
    );
    if (!first) return;
    const top = first.getBoundingClientRect().top;
    return () => {
      const line = log.querySelector('p[data-seq="' + first.dataset.seq + '"]');
      if (!line) log.scrollTop = 0;
      else
        log.scrollTop +=
          ((line.getBoundingClientRect().top - top) * log.clientHeight) /
          bounds.height;
    };
  }
  return { sync, filter, filtered, update, anchor };
}
