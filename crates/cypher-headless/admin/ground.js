"use strict";

// Preferences collects these controls together with its other .prefRow
// settings, including restore defaults, search, cancel and undo.
function createGround(command, notice) {
  const controls = document.getElementById("groundActions");
  const labels = {
    none: "Nothing",
    walk: "Walk here",
    run: "Run here",
    teleport: "Teleport here",
    sit: "Sit here",
  };
  function row(id, name, description) {
    const line = document.createElement("label"),
      title = document.createElement("span"),
      detail = document.createElement("small"),
      select = document.createElement("select");
    line.className = "prefRow";
    title.textContent = name;
    detail.textContent = description;
    title.append(detail);
    select.id = id;
    select.setAttribute("aria-label", name);
    for (const [key, value] of Object.entries(labels))
      select.add(new Option(value, key));
    line.append(title, select);
    controls.append(line);
    return select;
  }
  const single = row(
    "prefsGroundClick",
    "Single click on ground",
    "Use an unmodified click on visible terrain in the native viewport.",
  );
  const double = row(
    "prefsGroundDoubleClick",
    "Double-click override on this device",
    "Applies to the second click on the same spot. Escape stops walking.",
  );
  let key = "",
    region = "",
    generation = 0,
    request = 0,
    first = null,
    timer = null,
    walking = false,
    teleporting = false;
  const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  function resetPair() {
    clearTimeout(timer);
    timer = null;
    first = null;
  }
  async function teleport(input, n, epoch) {
    if (teleporting) return;
    teleporting = true;
    try {
      const data = await command("ground", { action: "destination", input });
      if (epoch !== generation || n !== request || document.hidden) return;
      if (
        !data.target ||
        !data.region ||
        !Array.isArray(data.position) ||
        data.position.length !== 3 ||
        !data.position.every(Number.isFinite)
      )
        throw Error("Destination unavailable.");
      const point =
        data.region + " (" + data.position.map(Math.round).join(", ") + ")";
      if (
        !(window.cypherConfirmTeleport ?? window.confirm)(
          "Teleport to " + point + "?",
        ) ||
        epoch !== generation ||
        n !== request
      )
        return;
      const { ticket } = await command("ground", {
        action: "teleport",
        input,
        target: data.target,
        enabled: true,
      });
      if (!ticket) throw Error("Teleport unconfirmed.");
      for (let i = 0; i < 60; i++) {
        await delay(800);
        if (epoch !== generation) return;
        const reply = await command("ground", {
          action: "status",
          target: ticket,
        });
        if (epoch !== generation) return;
        if (reply.pending) continue;
        notice(
          reply.confirmed === true ? "Teleport complete." : "Teleport failed.",
        );
        return;
      }
      throw Error("No teleport confirmation received.");
    } catch (e) {
      if (epoch === generation && n === request) notice(e.message);
    } finally {
      if (epoch === generation) teleporting = false;
    }
  }
  // The same viewer that issued the short-lived nameplate selection
  // steers its avatar. Never pass a directory ID or a position as a leader.
  let following = null;
  function endFollow(target) {
    if (!target) return;
    if (following === target) following = null;
    command("ground", { action: "end_follow", target }).catch(() => {});
  }
  document.addEventListener("cypher-follow-close", (e) => {
    if (following === e.detail) endFollow(e.detail);
  });
  window.cypherAvatarTravel = async (action, resident) => {
    const { target, recovery } = resident.travel ?? {};
    if (
      !key ||
      !target ||
      resident.self ||
      teleporting ||
      !["go_to_avatar", "follow"].includes(action)
    )
      return;
    const epoch = generation,
      follow = action === "follow";
    const who = resident.name || "this resident";
    if (
      !confirm(
        follow
          ? "Follow " +
              who +
              "? " +
              (recovery ? "Teleport if stuck is on. " : "") +
              "Closing the Follow window stops movement."
          : "Go to " + who + "?",
      )
    )
      return;
    resetPair();
    const n = ++request;
    try {
      const reply = await command("ground", {
        action,
        target,
        input: { recovery: !!recovery },
        enabled: true,
      });
      if (epoch !== generation || n !== request) {
        if (reply.follow) endFollow(reply.follow);
        return;
      }
      if (!reply.active) throw Error("Movement unavailable.");
      walking = !follow;
      if (follow && reply.follow) {
        following = reply.follow;
        document.dispatchEvent(
          new CustomEvent("cypher-follow", { detail: reply.follow }),
        );
      }
    } catch (e) {
      if (epoch === generation && n === request) notice(e.message);
    }
  };
  function stop() {
    resetPair();
    request++;
    if (key && following) {
      endFollow(following);
      return true;
    }
    if (!key || !walking) return false;
    walking = false;
    const epoch = generation;
    command("ground", { action: "stop" }).catch((e) => {
      if (generation === epoch) notice(e.message);
    });
    return true;
  }
  function valid(point) {
    return (
      key &&
      !document.hidden &&
      point?.site !== null &&
      [point?.x, point?.y].every((v) => Number.isFinite(v) && v >= 0 && v <= 1)
    );
  }
  function action(name, point) {
    if (name === "stop") return stop();
    if (
      !valid(point) ||
      !Object.hasOwn(labels, name) ||
      name === "none" ||
      teleporting
    )
      return false;
    resetPair();
    const epoch = generation,
      n = ++request;
    const input = { x: point.x, y: point.y };
    if (point.site !== undefined) input.site = point.site;
    if (name === "teleport") {
      void teleport(input, n, epoch);
      return true;
    }
    walking = true;
    command("ground", { action: name, input })
      .then((result) => {
        if (epoch !== generation || n !== request) return;
        walking = result.active === true;
        if (!walking) notice("Movement unavailable.");
      })
      .catch((e) => {
        if (epoch === generation && n === request) notice(e.message);
      });
    return true;
  }

  // Native autopilot::DoubleClickDetector uses a 4 px box and 500 ms on
  // Linux. Delay a single action only if the second click can override it.
  window.cypherGroundClick = (point) => {
    if (!valid(point) || teleporting) {
      resetPair();
      return false;
    }
    const second =
      double.value === "host"
        ? { Nothing: "none", Walk: "walk", Run: "run", Teleport: "teleport" }[
            window.cypherHostSetting?.("double_click")
          ] || "none"
        : double.value;
    if (second === "none") return action(single.value, point);
    const canvas = document.querySelector("#scene canvas");
    const width = point.width || canvas?.clientWidth || innerWidth;
    const height =
      point.height ||
      (canvas?.width ? (width * canvas.height) / canvas.width : innerHeight);
    const at = performance.now();
    const pair =
      first &&
      at - first.at <= 500 &&
      Math.abs(first.x - point.x) * width <= 2 &&
      Math.abs(first.y - point.y) * height <= 2;
    resetPair();
    if (pair) return action(second, point);
    first = { x: point.x, y: point.y, at };
    timer = setTimeout(() => {
      resetPair();
      if (single.value !== "none") action(single.value, point);
    }, 500);
    return true;
  };
  window.cypherGroundAction = action;
  document.addEventListener(
    "pointerdown",
    (e) => {
      if (
        !e.target.closest?.("#scene canvas") ||
        e.button !== 0 ||
        e.shiftKey ||
        e.ctrlKey ||
        e.altKey ||
        e.metaKey
      )
        resetPair();
    },
    true,
  );
  document.addEventListener(
    "keydown",
    (e) => {
      resetPair();
      if (e.code === "Escape" && e.target.closest?.("#scene canvas")) stop();
    },
    true,
  );
  document.addEventListener("visibilitychange", resetPair);
  document.addEventListener("cypher-input-settings", resetPair);
  window.addEventListener("blur", resetPair);
  single.addEventListener("change", resetPair);
  double.addEventListener("change", resetPair);
  return {
    update(scope, current) {
      const next = current?.status?.desktop ? scope : "";
      const place = current?.status?.region || "";
      if (next !== key || place !== region) {
        if (next !== key) following = null;
        resetPair();
        generation++;
        request++;
        walking = teleporting = false;
        key = next;
        region = place;
      }
    },
  };
}
