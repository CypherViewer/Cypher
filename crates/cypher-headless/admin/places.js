"use strict";

// ui/places/aurora.rs, ui/land and ui/region. The viewer owns all locations,
// permissions and action targets. No persisted browser copy of visited places.
function createPlaces(command, notice) {
  // Inlined from assets/tabler-icons to keep the controller usable offline.
  const glyphs = {
    "copy-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-copy" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M20.926 7.074a3.67 3.67 0 0 1 1.074 2.593v8.666a3.667 3.667 0 0 1 -3.667 3.667h-8.666a3.667 3.667 0 0 1 -3.667 -3.667v-8.666q 0 -.053 .005 -.102a3.66 3.66 0 0 1 3.662 -3.565h8.666c.973 0 1.905 .386 2.593 1.074" /> <path d="M17.374 3.514a1 1 0 1 1 -1.748 .972c-.221 -.398 -.342 -.486 -.626 -.486h-10c-.548 0 -1 .452 -1 1v9.998c0 .36 .194 .692 .507 .87a1 1 0 1 1 -.99 1.738a3 3 0 0 1 -1.517 -2.606v-10c0 -1.652 1.348 -3 3 -3h10c1.094 0 1.828 .533 2.374 1.514" /> </svg>',
    "briefcase-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-briefcase" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M22 13.478v4.522a3 3 0 0 1 -3 3h-14a3 3 0 0 1 -3 -3v-4.522l.553 .277a20.999 20.999 0 0 0 18.897 -.002l.55 -.275zm-8 -11.478a3 3 0 0 1 3 3v1h2a3 3 0 0 1 3 3v2.242l-1.447 .724a19.002 19.002 0 0 1 -16.726 .186l-.647 -.32l-1.18 -.59v-2.242a3 3 0 0 1 3 -3h2v-1a3 3 0 0 1 3 -3h4zm-2 8a1 1 0 0 0 -1 1a1 1 0 1 0 2 .01c0 -.562 -.448 -1.01 -1 -1.01zm2 -6h-4a1 1 0 0 0 -1 1v1h6v-1a1 1 0 0 0 -1 -1z" /> </svg>',
    dots: '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-dots" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M4 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M18 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> </svg>',
    "map-pin":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-map-pin" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M18.364 4.636a9 9 0 0 1 .203 12.519l-.203 .21l-4.243 4.242a3 3 0 0 1 -4.097 .135l-.144 -.135l-4.244 -4.243a9 9 0 0 1 12.728 -12.728zm-6.364 3.364a3 3 0 1 0 0 6a3 3 0 0 0 0 -6" /> </svg>',
    route:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-route" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M3 19a2 2 0 1 0 4 0a2 2 0 0 0 -4 0" /> <path d="M19 7a2 2 0 1 0 0 -4a2 2 0 0 0 0 4" /> <path d="M11 19h5.5a3.5 3.5 0 0 0 0 -7h-8a3.5 3.5 0 0 1 0 -7h4.5" /> </svg>',
    history:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-history" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 8l0 4l2 2" /> <path d="M3.05 11a9 9 0 1 1 .5 4m-.5 5v-5h5" /> </svg>',
    home: '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-home" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12.707 2.293l9 9c.63 .63 .184 1.707 -.707 1.707h-1v6a3 3 0 0 1 -3 3h-1v-7a3 3 0 0 0 -2.824 -2.995l-.176 -.005h-2a3 3 0 0 0 -3 3v7h-1a3 3 0 0 1 -3 -3v-6h-1c-.89 0 -1.337 -1.077 -.707 -1.707l9 -9a1 1 0 0 1 1.414 0m.293 11.707a1 1 0 0 1 1 1v7h-4v-7a1 1 0 0 1 .883 -.993l.117 -.007z" /> </svg>',
    map: '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-map" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M3 7l6 -3l6 3l6 -3v13l-6 3l-6 -3l-6 3v-13" /> <path d="M9 4v13" /> <path d="M15 7v13" /> </svg>',
    star: '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-star" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M8.243 7.34l-6.38 .925l-.113 .023a1 1 0 0 0 -.44 1.684l4.622 4.499l-1.09 6.355l-.013 .11a1 1 0 0 0 1.464 .944l5.706 -3l5.693 3l.1 .046a1 1 0 0 0 1.352 -1.1l-1.091 -6.355l4.624 -4.5l.078 -.085a1 1 0 0 0 -.633 -1.62l-6.38 -.926l-2.852 -5.78a1 1 0 0 0 -1.794 0l-2.853 5.78z" /> </svg>',
    refresh:
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-refresh" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M20 11a8.1 8.1 0 0 0 -15.5 -2m-.5 -4v4h4" /> <path d="M4 13a8.1 8.1 0 0 0 15.5 2m.5 4v-4h-4" /> </svg>',
    "chevron-left":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-chevron-left" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M15 6l-6 6l6 6" /> </svg>',
    "chevron-right":
      '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-chevron-right" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M9 6l6 6l-6 6" /> </svg>',
  };
  const node = (tag, cls = "", text = "") => {
    const e = document.createElement(tag);
    e.className = cls;
    e.textContent = text;
    return e;
  };
  function icon(id) {
    const span = node("span", "plIcon");
    span.setAttribute("aria-hidden", "true");
    span.innerHTML = glyphs[id];
    return span;
  }
  function button(label, run, symbol = "", compact = false) {
    const b = node("button", "", compact ? "" : label);
    b.type = "button";
    if (compact) {
      b.title = label;
      b.setAttribute("aria-label", label);
    }
    if (symbol) b.prepend(icon(symbol));
    b.onclick = run;
    return b;
  }
  const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const coords = (p) => p?.map((x) => Math.round(x)).join(", ") || "";
  const position = (place) =>
    [place?.region, coords(place?.position)].filter(Boolean).join(" • ");
  const validPoint = (p) =>
    Array.isArray(p) && p.length === 3 && p.every(Number.isFinite);
  // The status and selected point are local metres. In a neighbouring
  // region use its grid origin only for ordinary 256 m cells.
  function distance(point) {
    if (
      !point?.region ||
      !status?.region ||
      !validPoint(point.position) ||
      !validPoint(status.position)
    )
      return "";
    const diff = point.position.map((x, i) => x - status.position[i]);
    if (point.region !== status.region) {
      if (
        ![point, status].every(
          (p) =>
            Array.isArray(p.grid) &&
            p.grid.length === 2 &&
            p.grid.every(Number.isInteger) &&
            p.position.slice(0, 2).every((v) => v >= 0 && v < 256),
        )
      )
        return "";
      for (const i of [0, 1]) diff[i] += (point.grid[i] - status.grid[i]) * 256;
    }
    const metres = Math.hypot(...diff);
    if (!Number.isFinite(metres)) return "";
    return metres >= 1000
      ? (metres / 1000).toLocaleString(undefined, {
          maximumFractionDigits: 2,
        }) + " km away"
      : Math.round(metres) + " m away";
  }
  const date = (s) => (s > 0 ? new Date(s * 1000).toLocaleDateString() : "");
  const stamp = (s) => {
    if (!s) return "";
    const d = new Date(s * 1000);
    return (
      window.cypherClock?.(d) ??
      d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })
    );
  };
  const blank = (text) => node("div", "plEmpty", text);
  let scope = "",
    region = "",
    status,
    job,
    epoch = 0;
  const panes = [];
  function openMap(location) {
    if (!location?.region)
      return notice("This location could not be resolved.");
    document.dispatchEvent(
      new CustomEvent("cypher-map-position", { detail: location }),
    );
  }
  // Never retry a mutation on a timeout or a new worker. Only read its receipt.
  async function perform(action, target, question) {
    const home = action === "set_home",
      owner = epoch;
    if (!scope || job || !target) return;
    if (
      home
        ? !window.confirm(question)
        : !(window.cypherConfirmTeleport ?? window.confirm)(question)
    )
      return;
    if (owner !== epoch) return;
    job = home ? "Setting home…" : "Teleporting…";
    panes.forEach((p) => p.busy());
    try {
      const { ticket } = await command("places", {
        action,
        target,
        enabled: true,
      });
      if (!ticket) throw Error("The simulator has not confirmed this request.");
      const deadline = performance.now() + 46000;
      while (performance.now() < deadline) {
        await delay(600);
        if (owner !== epoch) return;
        const reply = await command("places", {
          action: "status",
          target: ticket,
        });
        if (owner !== epoch) return;
        if (reply.pending) continue;
        if (reply.confirmed !== true)
          throw Error(
            home
              ? "The simulator declined the home change."
              : "Teleport failed.",
          );
        notice(home ? "Home position set." : "Teleport complete.");
        return;
      }
      throw Error("The simulator has not confirmed this request.");
    } catch (e) {
      if (owner === epoch) notice(e.message);
    } finally {
      if (owner === epoch) {
        job = null;
        for (const p of panes) if (p.open) p.load();
      }
    }
  }
  function mount(id, key, render) {
    const root = document.getElementById(id);
    root.classList.add("plWindow");
    let serial = 0,
      timer;
    const p = {
      root,
      key,
      open: false,
      data: null,
      busy() {},
      tick() {},
      reset() {},
      query() {
        return { action: key };
      },
      loading() {},
      clear() {
        serial++;
        clearTimeout(timer);
        p.data = null;
        p.open = false;
        p.reset();
      },
      async load(wait = 0, attempt = 0) {
        clearTimeout(timer);
        const n = ++serial;
        if (!scope || !p.open) return;
        p.data = null;
        p.loading();
        if (wait) {
          timer = setTimeout(() => p.load(), wait);
          return;
        }
        try {
          const data = await command("places", p.query());
          if (n !== serial || !p.open) return;
          p.data = data;
          render();
          p.busy();
          if (data.loading && attempt < 5)
            timer = setTimeout(() => p.load(0, attempt + 1), 1400);
        } catch (e) {
          if (n !== serial || !p.open) return;
          p.error(e.message);
        }
      },
    };
    panes.push(p);
    return p;
  }
  // ui::places::history_zone_menu. The browser's Local zone belongs
  // to the connecting client, independent of the daemon's system clock.
  let historyZone = "America/Los_Angeles";
  function catalogue(history) {
    const p = mount(
      history ? "placeHistory" : "places",
      history ? "history" : "places",
      draw,
    );
    const tabs = node("div", "plTabs"),
      tools = node("div", "plTools"),
      search = node("input"),
      sort = node("select"),
      zone = node("select"),
      popup = node("div", "plPopup"),
      body = node("div", "plBody"),
      list = node("div", "plList"),
      detail = node("div", "plDetail"),
      footer = node("div", "plFooter"),
      count = node("span"),
      here = node("div", "plHere");
    let tab,
      offset = 0,
      index = -1,
      resolve = 0,
      landing = 0,
      typed = "",
      typedAt = 0;
    const back = button("Previous page", () => page(-1), "chevron-left", true);
    const next = button("Next page", () => page(1), "chevron-right", true);
    const older = button(
      "Back",
      () => travel(p.data?.navigation?.back),
      "chevron-left",
      true,
    );
    const newer = button(
      "Forward",
      () => travel(p.data?.navigation?.forward),
      "chevron-right",
      true,
    );
    function nav() {
      for (const [item, key] of [
        [older, "back"],
        [newer, "forward"],
      ]) {
        const entry = p.data?.navigation?.[key];
        item.hidden = tab !== "session";
        item.disabled = !!job || !entry?.target;
        item.title =
          item.getAttribute("aria-label") +
          (entry?.name ? " · " + entry.name : "");
      }
    }
    const categories = history
      ? [
          ["history", "All visits", "history"],
          ["session", "This session", "route"],
        ]
      : [
          ["favorites", "Favorites", "star"],
          ["landmarks", "Landmarks", "map-pin"],
          ["history", "History", "history"],
        ];
    for (const [name, label, glyph] of categories) {
      const b = button(label, () => choose(name), glyph);
      b.dataset.page = name;
      tabs.append(b);
    }
    search.type = "search";
    search.maxLength = 120;
    search.placeholder = history ? "Filter history" : "Search places";
    search.setAttribute("aria-label", search.placeholder);
    search.oninput = () => {
      landing = offset = 0;
      p.load(200);
    };
    search.onkeydown = (e) => {
      if (
        e.defaultPrevented ||
        e.isComposing ||
        e.ctrlKey ||
        e.altKey ||
        e.metaKey
      )
        return;
      if (e.key === "Escape" && search.value) {
        search.value = "";
        landing = offset = 0;
        p.load();
      } else if (["ArrowDown", "ArrowUp", "Enter"].includes(e.key)) {
        if (!e.repeat && p.data?.rows.length)
          select(
            e.key === "ArrowUp" ? p.data.rows.length - 1 : Math.max(0, index),
            true,
          );
      } else return;
      e.preventDefault();
      e.stopPropagation();
    };
    zone.setAttribute("aria-label", "History time zone");
    zone.append(
      new Option("SLT", "America/Los_Angeles"),
      new Option("UTC", "UTC"),
      new Option("Local time", ""),
    );
    let dayFormat, timeFormat;
    p.updateZone = () => {
      zone.value = historyZone;
      const timeZone = historyZone || undefined;
      dayFormat = new Intl.DateTimeFormat(undefined, { timeZone });
      timeFormat = new Intl.DateTimeFormat(undefined, {
        timeZone,
        hour: "numeric",
        minute: "2-digit",
      });
      if (p.open && p.data && sort.hidden) draw(index);
    };
    p.updateZone();
    zone.onchange = () => {
      historyZone = zone.value;
      for (const pane of panes) pane.updateZone?.();
    };
    const visitDay = (s) =>
      s > 0 && Number.isFinite(new Date(1000 * s).getTime())
        ? dayFormat.format(1000 * s)
        : "";
    const visitTime = (s) => (visitDay(s) ? timeFormat.format(1000 * s) : "");
    sort.setAttribute("aria-label", "Sort places");
    sort.onchange = () => {
      offset = 0;
      p.load();
    };
    list.tabIndex = 0;
    list.setAttribute("role", "listbox");
    list.setAttribute("aria-label", history ? "Visits" : "Places");
    tools.append(
      search,
      sort,
      zone,
      button("Refresh", () => p.load(), "refresh", true),
    );
    body.append(tabs, list, detail);
    popup.setAttribute("role", "menu");
    popup.hidden = true;
    footer.append(older, newer, count, back, next);
    p.root.append(tools, body, footer, here, popup);
    function choose(name) {
      if (!categories.some(([kind]) => kind === name)) return;
      tab = name;
      landing = offset = 0;
      for (const b of tabs.children)
        b.setAttribute("aria-pressed", b.dataset.page === tab);
      sort.hidden = tab === "history" || tab === "session";
      zone.hidden = !sort.hidden;
      nav();
      sort.replaceChildren(
        ...[
          [tab === "favorites" ? "Favorites order" : "Last visited", ""],
          ["Name", "name"],
          ["Date created", "date"],
          ...(tab === "favorites" ? [["Last visited", "visited"]] : []),
        ].map(([label, value]) => new Option(label, value)),
      );
      p.load();
    }
    function page(delta, destination = 0) {
      if (!p.data || !p.data.limit) return;
      const { limit, count: total } = p.data;
      const to = Math.max(
        0,
        Math.min(
          offset + delta * limit,
          Math.floor((total - 1) / limit) * limit,
        ),
      );
      if (to === offset)
        return select(Math.min(destination, p.data.rows.length - 1));
      offset = to;
      landing = destination;
      p.load();
    }
    p.query = () => ({
      action: tab,
      offset,
      query: search.value.trim(),
      category: sort.value,
    });
    function clear(message) {
      dismiss();
      nav();
      resolve++;
      index = -1;
      typed = "";
      list.replaceChildren(...(message ? [blank(message)] : []));
      list.removeAttribute("aria-activedescendant");
      detail.replaceChildren();
      detail.hidden = true;
      count.textContent = "";
      back.hidden = next.hidden = true;
    }
    p.loading = () => clear("Loading…");
    p.error = clear;
    p.tick = () => {
      here.textContent = status?.region ? "Here   " + position(status) : "";
      const range = detail.querySelector(".plDistance");
      if (range) range.textContent = distance(p.data?.rows?.[index]?.location);
    };
    p.reset = () => {
      clear("");
      search.value = "";
      here.textContent = "";
      choose(history ? "history" : "landmarks");
    };
    p.reset();
    if (!history)
      document.addEventListener("cypher-places-tab", (e) => {
        if (!scope) return;
        search.value = "";
        choose(e.detail);
      });
    function travel(row) {
      if (row && !row.current)
        perform(
          "teleport",
          row.target,
          "Teleport to " + (row.name || row.region) + "?",
        );
    }
    async function locate(row, b, action = "map") {
      if (!p.open || !scope || p.data?.rows[index] !== row) return;
      if (action === "map" && row.location?.region)
        return openMap(row.location);
      if (!row.target) return;
      const n = ++resolve;
      if (b) {
        b.disabled = true;
        b.textContent = "Locating…";
      }
      try {
        for (let i = 0; i < 30 && n === resolve; i++) {
          const data = await command("places", {
            action: "map",
            target: row.target,
          });
          if (n !== resolve) return;
          if (!data.pending) {
            const place = data.location;
            if (
              !place?.region ||
              !Array.isArray(place.position) ||
              place.position.length !== 3 ||
              !place.position.every(Number.isFinite)
            )
              throw Error("This location could not be resolved.");
            row.location = place;
            const entry = list.querySelector("[aria-selected=true]");
            if (entry) entry.title = tooltip(row);
            if (action === "details") return;
            if (action === "position") {
              try {
                await navigator.clipboard.writeText(
                  "<" +
                    place.position.map((v) => Number(v.toFixed(3))).join(", ") +
                    ">",
                );
                if (n === resolve) notice("Position copied.");
              } catch {
                if (n === resolve)
                  notice("Clipboard unavailable in this browser.");
              }
            } else if (action === "copy") {
              // Only the viewer constructs links. A persisted history
              // URL or a string in a landmark note is never copied.
              if (
                !/^(?:https?:\/\/maps\.secondlife\.com\/secondlife\/|hop:\/\/)/.test(
                  place.slurl || "",
                )
              )
                throw Error("No SLURL available.");
              try {
                await navigator.clipboard.writeText(place.slurl);
                if (n === resolve) notice("SLURL copied.");
              } catch {
                if (n === resolve)
                  notice("Clipboard unavailable in this browser.");
              }
            } else if (action === "waypoint") {
              const { region, grid, position } = place;
              document.dispatchEvent(
                new CustomEvent("cypher-waypoint", {
                  detail: { region, grid, position, label: row.name },
                }),
              );
              document.dispatchEvent(new Event("cypher-show-path"));
            } else openMap(place);
            return;
          }
          await delay(600);
        }
        if (n === resolve) notice("No location received. Try again.");
      } catch (e) {
        if (n === resolve) notice(e.message);
      } finally {
        if (n === resolve) preview(row);
      }
    }
    function dismiss() {
      popup.hidden = true;
      popup.replaceChildren();
      detail
        .querySelector("[aria-haspopup=menu]")
        ?.setAttribute("aria-expanded", "false");
    }
    document.addEventListener(
      "pointerdown",
      (e) => {
        if (
          !popup.hidden &&
          !popup.contains(e.target) &&
          !detail.querySelector("[aria-haspopup=menu]")?.contains(e.target)
        )
          dismiss();
      },
      true,
    );
    popup.onfocusout = (e) => {
      if (!popup.contains(e.relatedTarget)) dismiss();
    };
    popup.onkeydown = (e) => {
      const options = [...popup.querySelectorAll("button:enabled")];
      const at = options.indexOf(document.activeElement);
      if (e.key === "Escape") {
        dismiss();
        list.focus();
      } else if (e.key === "Home") options[0]?.focus();
      else if (e.key === "End") options.at(-1)?.focus();
      else if (e.key === "ArrowUp" || e.key === "ArrowDown")
        options[
          (at + (e.key === "ArrowUp" ? -1 : 1) + options.length) %
            options.length
        ]?.focus();
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    function menu(row, e) {
      if (row !== p.data?.rows[index] || !p.open) return;
      dismiss();
      const add = (text, glyph, action, disabled = false) => {
        const b = button(
          text,
          () => {
            dismiss();
            list.focus({ preventScroll: true });
            if (row === p.data?.rows[index] && p.open) action();
          },
          glyph,
        );
        b.setAttribute("role", "menuitem");
        b.disabled = disabled;
        popup.append(b);
      };
      add(
        "Teleport",
        "route",
        () => travel(row),
        !!job || !row.target || !!row.current,
      );
      add(
        "Show on Map",
        "map",
        () => locate(row),
        !row.location?.region && !row.target,
      );
      add(
        "Copy SLURL",
        "copy-filled",
        () => locate(row, null, "copy"),
        !row.target,
      );
      add(
        "Copy position",
        "copy-filled",
        () => locate(row, null, "position"),
        !row.target,
      );
      add(
        "Add waypoint",
        "map-pin",
        () => locate(row, null, "waypoint"),
        !row.target,
      );
      if (row.original && row.target && !sort.hidden)
        add("Show in Inventory", "briefcase-filled", () =>
          document.dispatchEvent(
            new CustomEvent("cypher-inventory-landmark", {
              detail: { token: row.target },
            }),
          ),
        );
      const anchor = detail.querySelector("[aria-haspopup=menu]");
      anchor?.setAttribute("aria-expanded", "true");
      const r = p.root.getBoundingClientRect();
      const source = anchor?.getBoundingClientRect() || r;
      const x = e?.clientX ?? source.right,
        y = e?.clientY ?? source.bottom;
      popup.hidden = false;
      const place = (v, extent, side) =>
        Math.max(4, Math.min(v, extent - side - 4)) + "px";
      popup.style.left = place(
        ((x - r.left) * p.root.clientWidth) / r.width,
        p.root.clientWidth,
        popup.offsetWidth,
      );
      popup.style.top = place(
        ((y - r.top) * p.root.clientHeight) / r.height,
        p.root.clientHeight,
        popup.offsetHeight,
      );
      const first = popup.querySelector("button:enabled");
      if (first) first.focus({ preventScroll: true });
      else dismiss();
    }
    function tooltip(row) {
      return [
        row.name,
        position(row.location) || row.region,
        row.folder,
        row.note,
      ]
        .filter(Boolean)
        .join("\n");
    }
    function preview(row) {
      dismiss();
      detail.replaceChildren(node("strong", "", row.name || row.region));
      detail.hidden = false;
      const lines = [
        position(row.location) || row.region,
        row.folder,
        row.note,
        row.created ? "Created " + date(row.created) : "",
        row.rating ? rating(row.rating) : "",
        row.last
          ? "Visited " +
            (sort.hidden
              ? visitDay(row.last) + " " + visitTime(row.last)
              : date(row.last) + " " + stamp(row.last))
          : "",
      ].filter(Boolean);
      const notes = node("div", "plNotes");
      const range = node("div", "plDistance", distance(row.location));
      if (!row.location?.region && row.target) {
        const lookup = button(
          "Locate",
          () => locate(row, lookup, "details"),
          "map-pin",
        );
        lookup.className = "plLocate";
        lookup.title = "Resolve region and coordinates";
        notes.append(lookup);
      }
      for (const line of lines) notes.append(node("div", "", line));
      notes.append(range);
      const actions = node("div", "plActions");
      const tp = button(
        row.current ? "Current location" : "Teleport",
        () => travel(row),
        "route",
      );
      tp.className = "plGo";
      tp.disabled = !!job || !!row.current || !row.target;
      const show = button("Map", () => locate(row, show), "map");
      show.disabled = !row.target && !row.location?.region;
      const more = button(
        "Place actions",
        () => (popup.hidden ? menu(row) : dismiss()),
        "dots",
        true,
      );
      more.onmousedown = (e) => {
        if (!popup.hidden) e.preventDefault();
      };
      more.setAttribute("aria-haspopup", "menu");
      more.setAttribute("aria-expanded", "false");
      // The native Places preview keeps this shortcut next to Map and More.
      const copy = button(
        "Copy SLURL",
        () => locate(row, null, "copy"),
        "copy-filled",
        true,
      );
      copy.disabled = !row.target;
      actions.append(tp, show, copy, more);
      detail.append(notes, actions);
    }
    function select(i, focus = false) {
      const row = p.data?.rows?.[i];
      if (!row) return;
      resolve++;
      index = i;
      const item = document.getElementById(p.key + "-entry-" + i);
      list
        .querySelector("[aria-selected=true]")
        ?.setAttribute("aria-selected", false);
      list.setAttribute("aria-activedescendant", item.id);
      item.setAttribute("aria-selected", true);
      if (focus) list.focus({ preventScroll: true });
      item.scrollIntoView({ block: "nearest" });
      preview(row);
    }
    p.busy = () => {
      nav();
      if (index >= 0 && p.data) preview(p.data.rows[index]);
      if (job) count.textContent = job;
    };
    function draw(selected = landing) {
      landing = 0;
      const { rows, count: total, limit, loading } = p.data;
      if (offset && offset >= total) {
        offset = Math.max(0, Math.floor((total - 1) / limit) * limit);
        return p.load();
      }
      if (!rows.length)
        list.replaceChildren(
          blank(
            loading
              ? "Fetching landmarks…"
              : search.value
                ? "No matches"
                : tab === "favorites"
                  ? "No favorites"
                  : sort.hidden
                    ? "No visits"
                    : "No landmarks",
          ),
        );
      else list.replaceChildren();
      let previous = "";
      rows.forEach((row, i) => {
        const day = sort.hidden ? visitDay(row.last) : "";
        if (day && day !== previous) {
          previous = day;
          list.append(
            node(
              "div",
              "plDay",
              day === visitDay(Date.now() / 1000) ? "Today" : day,
            ),
          );
        }
        const b = node("div", "plEntry");
        b.setAttribute("role", "option");
        b.setAttribute("aria-selected", "false");
        b.id = p.key + "-entry-" + i;
        const title = node("div", "plTitle");
        title.append(
          node("strong", "", row.name || row.region || "Untitled"),
          node(
            "small",
            "",
            sort.hidden
              ? coords(row.location?.position)
              : row.region || row.folder || "",
          ),
        );
        b.append(
          icon(sort.hidden ? "history" : row.favorite ? "star" : "map-pin"),
          title,
        );
        if (row.current || row.last)
          b.append(
            node(
              "small",
              "",
              row.current
                ? "Here"
                : sort.hidden
                  ? visitTime(row.last)
                  : date(row.last),
            ),
          );
        b.title = tooltip(row);
        b.onclick = () => select(i, true);
        b.ondblclick = (e) => {
          if (
            e.button === 0 &&
            !e.altKey &&
            !e.ctrlKey &&
            !e.metaKey &&
            !e.shiftKey &&
            p.open &&
            p.data?.rows[index] === row
          )
            travel(row);
        };
        b.oncontextmenu = (e) => {
          e.preventDefault();
          e.stopPropagation();
          select(i, true);
          menu(row, e);
        };
        list.append(b);
      });
      count.textContent =
        total > limit
          ? offset + 1 + "–" + Math.min(offset + limit, total) + " / " + total
          : total + (total === 1 ? " result" : " results");
      back.hidden = next.hidden = total <= limit;
      back.disabled = !offset;
      next.disabled = offset + limit >= total;
      list.scrollTop = 0;
      if (rows.length) select(Math.max(0, Math.min(rows.length - 1, selected)));
    }
    p.root.addEventListener("keydown", (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        e.stopPropagation();
        search.select();
        search.focus();
      }
    });
    list.onkeydown = (e) => {
      if (!p.data?.rows.length || e.defaultPrevented || e.isComposing) return;
      const end = p.data.rows.length - 1;
      if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10"))
        menu(p.data.rows[index]);
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c") {
        if (!e.repeat) void locate(p.data.rows[index], null, "copy");
      } else if (
        e.altKey &&
        tab === "session" &&
        ["ArrowLeft", "ArrowRight"].includes(e.key)
      ) {
        if (!e.repeat) (e.key === "ArrowLeft" ? older : newer).click();
      } else if ((e.ctrlKey || e.metaKey) && e.key === "Home") page(-Infinity);
      else if ((e.ctrlKey || e.metaKey) && e.key === "End")
        page(Infinity, Infinity);
      else if (e.altKey || e.ctrlKey || e.metaKey) return;
      else if (e.key === "Enter") {
        if (!e.repeat && !e.shiftKey) travel(p.data.rows[index]);
      } else if (e.key === "ArrowDown") {
        if (index === end && !next.disabled) page(1);
        else select(Math.min(end, index + 1));
      } else if (e.key === "ArrowUp") {
        if (index === 0 && !back.disabled) page(-1, Infinity);
        else select(Math.max(0, index - 1));
      } else if (e.key === "PageDown") page(1, next.disabled ? end : index);
      else if (e.key === "PageUp") page(-1, back.disabled ? 0 : index);
      else if (e.key === "Home") select(0);
      else if (e.key === "End") select(end);
      else if (e.key.length === 1 && e.key !== " ") {
        const t = performance.now(),
          c = e.key.toLowerCase();
        typed = t - typedAt > 850 || c === typed ? c : typed + c;
        typedAt = t;
        const rows = p.data.rows;
        const start = index + (typed.length === 1 ? 1 : 0);
        for (let j = 0; j < rows.length; j++) {
          const i = (j + start) % rows.length;
          if (
            (rows[i].name || rows[i].region || "")
              .toLowerCase()
              .startsWith(typed)
          ) {
            select(i);
            break;
          }
        }
      } else return;
      e.preventDefault();
      e.stopPropagation();
    };
  }

  function landSections(d) {
    const a = d.allow,
      o = d.objects;
    const access = (all, group) =>
      all ? "Everyone" : group ? "Group only" : "Owner";
    return {
      General: [
        ["Name", d.name],
        ["Description", d.description],
        ["Region", d.region.name],
        ["Area", d.area + " m²"],
        [
          "Ownership",
          d.public
            ? "Public land"
            : d.owner
              ? "You"
              : d.group
                ? "Group"
                : "Resident",
        ],
        ["Claimed", date(d.claim)],
        ["Sale", d.sale ? "L$" + d.price : "Not for sale"],
        ["Landing", ["Blocked", "Landing point", "Anywhere"][d.landing]],
        ["Landing point", d.landing === 1 ? coords(d.point) : ""],
      ],
      Objects: [
        ["Parcel land impact", o.used + " / " + o.capacity],
        ["Available", Math.max(0, o.capacity - o.used)],
        ["Parcel bonus", o.bonus + "×"],
        ["Owned by parcel owner", o.owner_prims],
        ["Set to group", o.group_prims],
        ["Owned by others", o.other],
        ["Auto return", o.return ? o.return + " min" : "Off"],
        ["Region land impact", o.region_used + " / " + o.region_capacity],
      ],
      Options: [
        ["Build", access(a.objects, a.group_objects)],
        ["Object entry", access(a.entry, a.group_entry)],
        ["Run scripts", access(a.scripts, a.group_scripts)],
        ["Fly", a.fly],
        ["Create landmarks", a.landmarks],
        ["Edit terrain", a.terraform],
        ["Damage", a.damage],
        ["Push objects", a.push],
        ["Show in search", a.listed],
        ["See avatars from outside", a.visibility],
      ],
      Media: [["Parcel media", o.media ? "Configured" : "None"]],
      Sound: [
        ["Music stream", o.music ? "Configured" : "None"],
        ["Voice chat", a.voice],
        ["Restrict sounds to parcel", a.local_sound],
      ],
      Access: [
        ["Group access", a.group_access],
        ["Access list", a.access_list],
        ["Ban list", a.ban_list],
        ["Passes", a.passes],
      ],
    };
  }
  const rating = (value) =>
    ({ 13: "General", 21: "Moderate", 42: "Adult" })[value] || "Unknown";
  function regionSections(r) {
    const a = r.allow;
    return {
      Region: [
        ["Name", r.name],
        ["Rating", rating(r.rating)],
        ["Type", r.product],
        ["Size", r.size.join(" × ") + " m"],
        ["Water height", r.water + " m"],
        ["Billing factor", r.billable],
        [
          "Your role",
          r.owner ? "Owner" : r.manager ? "Estate manager" : "Resident",
        ],
      ],
      Options: [
        ["Flying", a.fly],
        ["Damage", a.damage],
        ["Terraforming", a.terraform],
        ["Land resale", a.resell],
        ["Join / subdivide land", a.parcel],
        ["Direct teleport", a.direct],
        ["Scripts", a.scripts],
        ["Voice", a.voice],
        ["Parcel search", a.search],
        ["Push objects", a.push],
      ],
    };
  }
  function info(land) {
    const p = mount(
      land ? "aboutLand" : "regionInfo",
      land ? "land" : "region",
      draw,
    );
    const header = node("div", "plTools"),
      title = node("strong"),
      meta = node("small"),
      tabs = node("div", "plTabs"),
      content = node("div", "plSheet"),
      group = node("div", "plGroup"),
      actions = node("div", "plActions");
    let active = "",
      ask = false;
    const map = button(
      "Map",
      () => openMap((p.data.region || p.data).location),
      "map",
    );
    const home = button("Set Home to Here", () => setHome(), "home");
    function setHome() {
      ask = false;
      const d = p.data;
      if (!d?.home) return notice("You cannot set home here.");
      perform(
        "set_home",
        d.home,
        "Set your home position to " +
          (d.name || "this parcel") +
          " at " +
          position(d.region.location) +
          "?",
      );
    }
    if (land)
      document.addEventListener("cypher-set-home", () => {
        if (!scope || job) return;
        ask = true;
        if (p.open) p.load();
      });
    header.append(
      icon(land ? "map-pin" : "map"),
      title,
      meta,
      button("Refresh", () => p.load(), "refresh", true),
    );
    group.append(tabs, content);
    actions.append(map);
    if (land) actions.append(home);
    p.root.append(header, group, actions);
    function clear(message) {
      title.textContent = "";
      meta.textContent = "";
      tabs.replaceChildren();
      content.replaceChildren(...(message ? [blank(message)] : []));
      map.disabled = home.disabled = true;
    }
    p.loading = () => clear("Loading…");
    p.error = (message) => {
      ask = false;
      clear(message);
    };
    p.reset = () => {
      active = "";
      ask = false;
      clear("");
    };
    p.busy = () => {
      home.disabled = !!job || !p.data?.home;
      home.title = !p.data?.home
        ? "Home cannot be set here."
        : "Set home at your current position";
    };
    function draw() {
      const d = p.data,
        r = d.region || d;
      title.textContent = d.name || r.name;
      meta.textContent = rating(r.rating);
      map.disabled = !r.location;
      const groups = land ? landSections(d) : regionSections(r);
      function view(name) {
        active = name;
        for (const b of tabs.children)
          b.setAttribute("aria-pressed", b.textContent === name);
        const fields = node("dl");
        for (const [label, value] of groups[name]) {
          if (value == null || value === "") continue;
          const desc = node(
            "dd",
            "",
            typeof value === "boolean" ? (value ? "Yes" : "No") : value,
          );
          if (typeof value === "boolean")
            desc.className = value ? "plYes" : "plNo";
          fields.append(node("dt", "", label), desc);
        }
        content.replaceChildren(node("h3", "", name), fields);
        content.scrollTop = 0;
      }
      for (const key of Object.keys(groups))
        tabs.append(button(key, () => view(key)));
      view(active || Object.keys(groups)[0]);
      if (ask) setHome();
    }
  }
  catalogue(false);
  catalogue(true);
  info(true);
  info(false);
  return {
    update(active, session, current) {
      if (scope !== session) {
        epoch++;
        job = null;
        scope = session;
        historyZone = "America/Los_Angeles";
        for (const p of panes) {
          p.clear();
          p.updateZone?.();
        }
      }
      status = current?.status;
      const moved = region !== status?.region;
      region = status?.region;
      for (const p of panes) {
        if (!session || !active.has(p.key)) {
          if (p.open) p.clear();
          continue;
        }
        if (!p.open || (moved && (p.key === "land" || p.key === "region"))) {
          p.open = true;
          p.load();
        }
        p.tick();
      }
    },
  };
}
