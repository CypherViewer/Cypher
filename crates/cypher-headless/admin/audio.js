"use strict";

// Hosted audio has two scopes. The native viewer owns its mixer settings.
// Only a click in this page opens a Web Audio output and pulls samples.
// Do not persist a playback grant or follow the user into a different login.
function createViewerAudio(command, notice) {
  let scope = "",
    visible = false,
    config = null,
    available = false;
  let request = 0,
    clock = 0,
    context = null,
    timer,
    busy = false,
    problem = "";
  const controls = [],
    outputs = [],
    modes = [
      ["Mute", "Never"],
      ["NewSession", "New conversation"],
      ["EveryMessage", "Every message"],
      ["NotFocused", "When the conversation is not in the foreground"],
    ];
  const panel = $("soundTools"),
    quick = element("section", "avPane soundPane");
  panel.replaceChildren(quick);
  function element(tag, cls, text) {
    const el = document.createElement(tag);
    if (cls) el.className = cls;
    if (text != null) el.textContent = text;
    return el;
  }
  function input(type, label, key) {
    const el = element("input");
    el.type = type;
    el.dataset.audio = key;
    el.setAttribute("aria-label", label);
    el.title = label;
    return el;
  }
  function row(mount, label) {
    const line = element("div", "prefRow soundRow");
    line.append(element("span", "", label));
    mount.append(line);
    return line;
  }
  function playback(mount) {
    const line = row(mount, "This browser");
    const status = element("small"),
      button = element("button");
    button.type = "button";
    button.onclick = () => (context ? stop() : start());
    line.firstChild.append(status);
    line.append(button);
    outputs.push({ status, button });
  }
  function tick(mount, key, label, cue = false) {
    const box = input("checkbox", label, key);
    box.setAttribute("role", "switch");
    const line = row(mount, label);
    line.append(box);
    box.onchange = () => change(key, box.checked);
    controls.push((s) => {
      box.checked = !!(cue
        ? s?.cues?.find((c) => "cue." + c.key === key)?.on
        : s?.[key]);
      box.disabled = !s || busy || (cue && !s.ui_sounds);
    });
  }
  function choice(mount, key, label, options) {
    const select = element("select");
    select.setAttribute("aria-label", label);
    select.dataset.audio = key;
    for (const [value, name] of options) select.append(new Option(name, value));
    row(mount, label).append(select);
    select.onchange = () => change(key, select.value);
    controls.push((s) => {
      select.value = s?.[key] || "";
      select.disabled = !s || busy;
    });
  }
  function volumes(mount) {
    // ui/options/pages/sound.rs::volumes and ui/widgets/volume.rs.
    // The thumb follows the optional cubic scale. The readout and native
    // mixer always use the linear gain. The master has no enable checkbox.
    ["Main", "Interface", "Ambient", "Sounds"].forEach((label, i) => {
      const line = row(mount, label);
      line.classList.add("soundChannel");
      const slider = input("range", label + " volume", "volume." + i);
      slider.min = "0";
      slider.max = "1000";
      slider.step = "1";
      const readout = element("output");
      const mute = input("checkbox", "Unmute " + label, "muted." + i);
      mute.setAttribute("role", "switch");
      const enable = input("checkbox", "Enable " + label, "enabled." + i);
      const gain = () =>
        Math.pow(
          Number(slider.value) / 1000,
          config?.perceptual_volume ? 3 : 1,
        );
      const display = (v) => {
        readout.textContent = Math.round(v * 100) + " %";
        slider.setAttribute("aria-valuetext", readout.textContent);
      };
      slider.oninput = () => display(gain());
      slider.onchange = () => change("volume." + i, gain());
      mute.onchange = () => change("muted." + i, !mute.checked);
      enable.onchange = () => change("enabled." + i, enable.checked);
      line.append(slider, readout, mute);
      if (i) line.append(enable);
      controls.push((s) => {
        const v = s?.volume[i] || 0;
        display(v);
        slider.value = Math.round(
          1000 * (s?.perceptual_volume ? Math.cbrt(v) : v),
        );
        enable.checked = !!s?.enabled[i];
        mute.checked = !!s && !s.muted[i];
        slider.disabled =
          !s || busy || !mute.checked || (i !== 0 && !enable.checked);
        mute.disabled = enable.disabled = !s || busy;
      });
    });
  }
  playback(quick);
  const channels = element("div", "soundChannels");
  quick.append(channels);
  volumes(channels);
  const link = element("button", "", "Sound preferences");
  link.type = "button";
  link.onclick = () => {
    $("settings").click();
    document.querySelector('[data-pref-page="sound"]').click();
  };
  quick.append(link);
  playback($("prefsSoundDelivery"));
  volumes($("prefsSoundMix"));
  tick($("prefsSoundMix"), "perceptual_volume", "Perceptual volume sliders");
  const effects = $("prefsSoundEffects");
  tick(effects, "collision_sounds", "Collision sounds");
  tick(effects, "gesture_sounds", "Gesture sounds");
  choice(effects, "media_sounds_ear", "Hear sounds from", [
    ["Camera", "Camera"],
    ["Avatar", "Avatar"],
  ]);
  tick(effects, "auto_unmute_ambient", "Unmute ambient sounds after teleport");
  tick(effects, "auto_unmute_sounds", "Unmute sound effects after teleport");
  const doppler = input("range", "Doppler effect", "doppler");
  doppler.min = "0";
  doppler.max = "2";
  doppler.step = ".05";
  const amount = element("output");
  const range = element("span", "prefRange");
  range.append(doppler, amount);
  row(effects, "Doppler effect").append(range);
  doppler.oninput = () => {
    amount.textContent = Number(doppler.value).toFixed(2);
  };
  doppler.onchange = () => change("doppler", Number(doppler.value));
  controls.push((s) => {
    doppler.value = s?.doppler ?? 1;
    doppler.disabled = !s || busy;
    doppler.oninput();
  });
  tick(effects, "sound_occlusion", "Muffle sounds behind obstacles");
  tick(effects, "sound_hrtf", "Binaural sound for headphones");
  tick(effects, "sound_reverb", "Environmental reverb");
  const ui = $("prefsSoundUi");
  tick(ui, "ui_sounds", "Interface sounds");
  for (const [key, label] of [
    ["im_mode", "Private messages"],
    ["group_mode", "Group messages"],
    ["conf_mode", "Conferences"],
  ])
    choice(ui, key, label, modes);
  let cuesReady = false;
  function render() {
    if (!cuesReady && config?.cues) {
      for (const cue of config.cues)
        tick(ui, "cue." + cue.key, cue.label, true);
      cuesReady = true;
    }
    for (const refresh of controls) refresh(config);
    const muted = config && (config.muted[0] || config.volume[0] <= 0);
    for (const { status, button } of outputs) {
      status.textContent =
        problem ||
        (!scope
          ? "Connect a hosted avatar."
          : !config
            ? "Loading…"
            : !available
              ? "Audio unavailable"
              : muted
                ? "Main volume muted"
                : context
                  ? "Playing · Stereo"
                  : "Playback off");
      button.textContent = context ? "Stop audio" : "Play audio";
      button.disabled =
        !context && (!scope || busy || !config || !available || muted);
      button.classList.toggle("avPrimary", !context);
    }
    const icon = $("viewerAudio");
    icon.classList.toggle("hasAudio", !!context);
    icon.title = context ? "Sound · Playing" : "Sound";
  }
  function apply(data) {
    const s = data?.settings;
    if (
      !s ||
      !["enabled", "muted", "volume"].every(
        (k) => Array.isArray(s[k]) && s[k].length === 4,
      )
    )
      throw Error();
    config = s;
    available = !!data.available;
    if (!available || s.muted[0] || s.volume[0] <= 0) stop();
    problem = "";
  }
  async function sync(changes) {
    if (!scope || busy) return;
    const generation = ++request;
    busy = true;
    render();
    try {
      const data = await command(
        "audio",
        changes ? { action: "changes", changes } : { action: "state" },
      );
      if (request !== generation) return;
      apply(data);
    } catch {
      if (request !== generation) return;
      problem = changes ? "Change not saved" : "Audio settings unavailable";
      if (changes) notice(problem);
    } finally {
      if (request === generation) {
        busy = false;
        render();
      }
    }
  }
  function change(key, value) {
    if (!config || busy) return;
    if ((key === "muted.0" && value) || (key === "volume.0" && value === 0))
      stop();
    sync({ [key]: value });
  }

  function stop(reason = "") {
    clock++;
    clearTimeout(timer);
    const old = context;
    context = null;
    if (old) {
      old.onstatechange = null;
      old.close().catch(() => {});
    }
    problem = reason;
    render();
  }

  async function start() {
    if (context || !scope || !available || !config || busy || document.hidden)
      return;
    const token = ++clock;
    try {
      const output = (context = new AudioContext({
        latencyHint: "interactive",
      }));
      problem = "";
      render();
      await output.resume();
      if (token !== clock) return;
      if (output.state !== "running") throw Error();
      output.onstatechange = () => {
        if (token === clock && output.state !== "running")
          stop("Playback paused");
      };
      let offset = 0,
        next = 0;
      const pull = async () => {
        if (token !== clock) return;
        const before = performance.now();
        try {
          const packet = await command("audio", { action: "pull", offset });
          if (token !== clock) return;
          if (packet.muted) {
            stop("Main volume muted");
            sync();
            return;
          }
          const n = packet.frames;
          if (
            !Number.isSafeInteger(packet.offset) ||
            packet.offset < 0 ||
            !Number.isInteger(n) ||
            n < 0 ||
            n > 6400 ||
            typeof packet.pcm !== "string" ||
            packet.pcm.length > 34136
          )
            throw Error();
          offset = packet.offset;
          if (n) {
            const now = output.currentTime;
            // Leave one pull plus jitter in hand. After suspension or a
            // late packet restart at the live edge, never replay a backlog.
            if (next < now + 0.015 || next > now + 0.48) next = now + 0.14;
            if (packet.pcm) {
              const bytes = atob(packet.pcm);
              if (bytes.length !== n * 4) throw Error();
              const buffer = output.createBuffer(2, n, 32000);
              for (let ch = 0; ch < 2; ch++) {
                const dst = buffer.getChannelData(ch);
                for (let i = 0, j = 2 * ch; i < n; i++, j += 4) {
                  const v =
                    bytes.charCodeAt(j) | (bytes.charCodeAt(j + 1) << 8);
                  dst[i] = ((v << 16) >> 16) / 32768;
                }
              }
              const source = output.createBufferSource();
              source.buffer = buffer;
              source.connect(output.destination);
              source.start(next);
            }
            next += n / 32000;
          }
          timer = setTimeout(
            pull,
            Math.max(15, 100 - (performance.now() - before)),
          );
        } catch {
          if (token === clock)
            stop("Playback stopped. Reconnect to try again.");
        }
      };
      pull();
    } catch {
      if (token === clock) stop("Browser audio unavailable");
    }
  }

  function update(active, key, current) {
    const next = key && current?.status?.desktop ? key : "";
    const shown =
      active instanceof Set
        ? active.has("sound") || active.has("prefs")
        : active === "sound" || active === "prefs";
    const opening = shown && !visible;
    visible = shown;
    if (scope !== next) {
      request++;
      busy = false;
      scope = next;
      config = null;
      available = false;
      stop();
      if (shown && scope) sync();
    } else if (opening && scope) sync();
  }
  function background() {
    if (document.hidden && context) stop();
  }
  document.addEventListener("visibilitychange", background);
  window.addEventListener("pagehide", () => stop());
  render();
  return { update };
}
