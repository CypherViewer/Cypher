"use strict";

// The native app owns the track and camera (ui/director.rs). Use one frame
// source for stills, the film and the previews. Nothing outside the viewport
// canvas is captured and no image data, local paths or files go to the host.
function createDirector(command, notice, monitor) {
  const get = (id) => document.getElementById(id);
  const director = get("directorTools"),
    photo = get("photoTools"),
    scene = get("scene");
  const capture = document.querySelector("[data-camera=capture]");
  const feed = scene.querySelector("canvas");
  const frameReady = () =>
    !!scope &&
    !scene.hidden &&
    !capture.disabled &&
    document.visibilityState === "visible";
  const sec = (n) => Math.max(0, Number(n) || 0);
  const clock = (n) =>
    Math.floor(sec(n) / 60) +
    ":" +
    String(Math.floor(sec(n) % 60)).padStart(2, "0") +
    "." +
    Math.floor((sec(n) * 10) % 10);
  const buttons = (pairs, attr) =>
    pairs
      .map(
        ([key, label]) =>
          `<button type="button" data-${attr}="${key}">${label}</button>`,
      )
      .join("");
  const actions = (pairs) => buttons(pairs, "film");
  const cb = (key, label) =>
    `<label><input type="checkbox" data-edit="${key}"> ${label}</label>`;
  const range = (key, label, min, max, step, unit) =>
    `<label class="filmRange"><span>${label}</span><input type="range" data-edit="${key}" min="${min}" max="${max}" step="${step}"><output data-unit="${unit}"></output></label>`;
  const tools = (names) =>
    buttons(
      names.map((s) => [s.toLowerCase(), s]),
      "tool",
    );
  let scope = "",
    view,
    opened = false,
    wantDirector = false,
    wantPhoto = false,
    revision = 0,
    pending = 0,
    nextUpdate = 0,
    recording,
    filmURL;
  const timeline = document.createElement("section");
  timeline.id = "directorTimeline";
  timeline.hidden = true;
  timeline.setAttribute("aria-label", "Director timeline");
  timeline.innerHTML = `
    ${actions([
      ["rewind", "Rewind"],
      ["play", "Play"],
    ])}
    ${cb("loop", "Loop")}
    ${actions([["add", "Keyframe"]])}
    <div id="filmTrack"><div id="filmKeys"></div><input type="range" aria-label="Playhead" min="0" max="12" step="0.01" id="filmScrub"></div>
    <output id="filmTime"></output>`;
  document.body.append(timeline);

  director.innerHTML = `
    <div class="filmTabs">${buttons(
      [
        ["track", "Track"],
        ["camera", "Camera"],
        ["look", "Look"],
        ["output", "Output"],
      ],
      "film-tab",
    )}</div>
    <p id="directorStatus" role="status"></p>
    <div class="filmPage" data-tab-film="track">
      <div class="filmRow">${actions([
        ["undo", "Undo"],
        ["redo", "Redo"],
        ["clear", "Clear the track"],
      ])}</div>
      <h3>Keyframe</h3>
      <p id="filmEmpty">Select a keyframe on the timeline to edit it.</p>
      <div id="filmKey">
        <label>Selected<select id="filmIndex"></select></label>
        <label>Time (s)<input type="number" data-edit="time" step="0.1" min="0" max="3600"></label>
        <div class="filmRow">${actions([
          ["goto", "Go to"],
          ["update", "Update"],
          ["remove", "Delete"],
        ])}</div>
        <label>Transition<select data-edit="ease"><option value="linear">Linear</option><option value="in">Ease in</option><option value="out">Ease out</option><option value="in_out">Ease in and out</option></select></label>
        ${cb("rest", "Stop at this keyframe")}
      </div>
      <h3>Path</h3>
      <label>Interpolation<select data-edit="smooth"><option value="true">Curve</option><option value="false">Straight lines</option></select></label>
      ${cb("ends", "Smooth start and end")}
      <label>Duration (s)<input type="number" data-edit="duration" step="0.1" min="0.1" max="3600"></label>
      <div class="filmRow">${actions([["even", "Even speed"]])}</div>
      <h3>Playback</h3>
      ${range("delay", "Start delay", 0, 10, 0.1, "s")}${range("shake", "Hand-held camera", 0, 100, 1, "%")}
    </div>
    <div class="filmPage" data-tab-film="camera" hidden>
      <h3>Camera</h3>
      ${range("lens", "Viewing angle", 10, 170, 1, "°")}${range("roll", "Roll", -180, 180, 1, "°")}
      <div class="filmRow">${actions([["level", "Level the view"]])}${tools(["Camera"])}</div>
      <h3>Path by hand</h3>
      <p>Fly the camera, then stop to turn your path into keyframes. The path is added after the end of the track.</p>
      <div class="filmRow">${actions([
        ["take_path", "Record my path"],
        ["cancel_path", "Cancel"],
      ])}</div>
    </div>
    <div class="filmPage" data-tab-film="look" hidden>
      <h3>Lens</h3>
      ${cb("dof", "Depth of field")}
      ${range("aperture", "Aperture", 1, 22, 0.1, "")}${range("focus", "Focus distance", 0.3, 100, 0.1, "m")}
      ${cb("blur", "Motion blur")}${range("shutter", "Shutter", 1, 720, 1, "°")}
      <h3>Environment</h3>
      <div class="filmRow">${tools(["Environment", "Lighting", "Weather"])}</div>
    </div>
    <div class="filmPage" data-tab-film="output" hidden>
      <h3>Recording</h3>
      <p id="filmInfo">Films the 3D view without the interface or audio. Tracks play to the end. With Loop enabled or no track, press Stop to finish.</p>
      <label>Format<select id="filmFormat"></select></label>
      <label>Frame rate<select id="filmFps"><option>24</option><option selected>30</option><option>60</option></select></label>
      <label>Quality<select id="filmQuality"><option value="3">Light</option><option value="8" selected>Good</option><option value="16">Best</option></select></label>
      <p>Local recording stops at 3 minutes or 128 MiB.</p>
      <p id="filmReport" role="status"></p>
      <div id="filmReview" hidden>
        <video controls playsinline muted></video>
        <div class="filmRow"><a class="filmSave" id="filmSave" download>Save film</a><button type="button" id="filmDiscard">Discard</button></div>
      </div>
    </div>
    <div class="filmRow" id="filmFooter"><button type="button" class="primary" id="filmRecord">Record</button><output id="filmClock"></output></div>`;
  const all = (root) => Array.from(root.querySelectorAll("[data-edit]"));
  const edits = [...all(director), ...all(timeline)];
  const mainButtons = [
    ...director.querySelectorAll("[data-film]"),
    ...timeline.querySelectorAll("[data-film]"),
  ];
  const scrub = get("filmScrub"),
    keys = get("filmKeys"),
    choice = get("filmIndex");
  const status = get("directorStatus"),
    report = get("filmReport");
  let keySignature = null,
    scrubbing = false,
    lastScrub = 0,
    gesture;
  function tab(name) {
    for (const b of director.querySelectorAll("[data-film-tab]"))
      b.setAttribute("aria-pressed", String(b.dataset.filmTab === name));
    for (const panel of director.querySelectorAll("[data-tab-film]"))
      panel.hidden = panel.dataset.tabFilm !== name;
  }
  tab("track");

  function drawKeys() {
    const items = view.keys;
    const signature = items.map((k) => k.time).join();
    const span = Math.max(12, view.duration);
    if (signature !== keySignature) {
      keySignature = signature;
      scrub.max = span;
      choice.replaceChildren();
      keys.replaceChildren();
      items.forEach((item, i) => {
        const name = "Keyframe " + (i + 1) + " at " + clock(item.time);
        choice.add(new Option(name, i));
        const marker = document.createElement("button");
        marker.type = "button";
        marker.title = name;
        marker.setAttribute("aria-label", name);
        marker.style.left = (100 * item.time) / span + "%";
        marker.onpointerdown = (e) => {
          if (e.button !== 0) return;
          marker.setPointerCapture(e.pointerId);
          gesture = { x: e.clientX };
        };
        marker.onpointermove = (e) => {
          if (!gesture || !marker.hasPointerCapture(e.pointerId)) return;
          const bounds = keys.getBoundingClientRect();
          if (Math.abs(gesture.x - e.clientX) > 3) {
            const time = Math.min(
              3600,
              Math.max(0, ((e.clientX - bounds.left) / bounds.width) * span),
            );
            gesture.time = time;
            marker.style.left = Math.min(100, (100 * time) / span) + "%";
            get("filmTime").textContent = clock(time);
          }
        };
        marker.onpointerup = () => {
          if (gesture?.time !== undefined) {
            keySignature = "";
            send("time", gesture.time, i);
          }
          gesture = null;
        };
        marker.onpointercancel = () => {
          gesture = null;
          keySignature = "";
          paint();
        };
        marker.onclick = () => send("select", undefined, i);
        marker.ondblclick = () => send("goto", undefined, i);
        keys.append(marker);
      });
    }
    choice.selectedIndex = view.selected ?? -1;
    for (const [i, b] of [...keys.children].entries()) {
      b.classList.toggle("active", i === view.selected);
      b.disabled = view.playing || view.taking;
    }
  }

  function drawOutput(input) {
    if (input.type === "range") {
      const out = input.nextElementSibling;
      out.textContent =
        (input.dataset.edit === "aperture" ? "f/" : "") +
        input.value +
        out.dataset.unit;
    }
  }

  function paint() {
    const enabled = opened && !!view;
    timeline.hidden = !enabled;
    const playing = view?.playing,
      taking = view?.taking,
      busy = playing || taking;
    const selected = view?.keys[view.selected];
    const n = view?.keys.length || 0;
    get("filmKey").hidden = !enabled || !selected;
    get("filmEmpty").hidden = enabled && !!selected;
    choice.disabled = busy;
    scrub.disabled = !n || busy;
    if (enabled) {
      status.textContent = playing
        ? view.countdown
          ? "Starts in " + Math.ceil(view.countdown) + " s"
          : "Playing · Esc stops"
        : taking
          ? "Recording your path · Esc cancels"
          : "";
      if (!scrubbing && !gesture) {
        drawKeys();
        scrub.value = view.time;
        get("filmTime").textContent =
          clock(view.time) + " / " + clock(view.duration);
      }
    }
    for (const input of edits) {
      const key = input.dataset.edit;
      const value =
        key === "dof"
          ? view?.aperture != null
          : key === "blur"
            ? view?.shutter != null
            : key === "shake"
              ? view?.shake * 100
              : ["time", "ease", "rest"].includes(key)
                ? selected?.[key]
                : view?.[key];
      input.disabled =
        !enabled ||
        busy ||
        (key === "duration" && n < 2) ||
        (["time", "ease"].includes(key) && !view?.selected) ||
        (["aperture", "focus"].includes(key) && view?.aperture == null) ||
        (key === "shutter" && view?.shutter == null);
      if (
        document.activeElement !== input &&
        value != null &&
        (enabled || key === "blur" || key === "dof")
      ) {
        if (input.type === "checkbox") input.checked = !!value;
        else input.value = String(value);
      }
      drawOutput(input);
    }
    for (const b of mainButtons) {
      const id = b.dataset.film;
      if (id === "play") b.textContent = playing ? "Stop" : "Play";
      if (id === "take_path")
        b.textContent = taking ? "Stop and make keyframes" : "Record my path";
      if (id === "cancel_path") b.hidden = !taking;
      const allowed = {
        undo: view?.can_undo,
        redo: view?.can_redo,
        clear: n > 0,
        even: n > 1,
        play: n > 1,
        rewind: n > 0,
        add: n < 200,
        take_path: n < 200,
      };
      b.disabled =
        !enabled ||
        (playing
          ? id !== "play"
          : taking
            ? !["take_path", "cancel_path"].includes(id)
            : allowed[id] === false);
    }
    filmControls();
  }

  // Serialize edits in the viewer's order. Stale responses never overwrite a
  // new login; polling never queues behind pending commands.
  let queue = Promise.resolve();
  function send(action, value, index) {
    const id = revision;
    pending++;
    queue = queue
      .then(async () => {
        if (id !== revision || !opened) return;
        const result = await command("director", { action, value, index });
        if (id !== revision) return;
        if (!result?.open || !Array.isArray(result.keys))
          throw Error("Director is unavailable for this session.");
        const ended = view?.playing && !result.playing;
        const count = view?.keys.length || 0;
        view = result;
        if (action === "play") nextUpdate = performance.now() + 150;
        if (ended && recording?.withTrack) finishFilm(false);
        if (action === "finish_path" && view.keys.length === count)
          notice("The path was too short. Record a little longer.");
        paint();
      })
      .catch((error) => {
        if (id !== revision) return;
        if (action === "open" || action === "state") {
          failed = true;
          opened = false;
          view = null;
          status.textContent =
            error.message + " Close and reopen Director to retry.";
          finishFilm(false);
          paint();
        } else {
          notice(error.message);
          if (action === "play" && recording?.withTrack) finishFilm(false);
        }
      })
      .finally(() => {
        pending--;
      });
    return queue;
  }
  function stop() {
    if (recording) finishFilm(false);
    if (view?.playing || view?.taking) send("stop");
  }
  function clearTrack() {
    const dialog = document.createElement("dialog");
    dialog.className = "glass";
    dialog.setAttribute("aria-label", "Clear the track?");
    dialog.innerHTML =
      '<p>Clear the track? Undo brings the keyframes back.</p><button type="button">Cancel</button> <button class="primary">Clear</button>';
    const id = revision;
    dialog.querySelector("button").onclick = () => dialog.close();
    dialog.querySelector(".primary").onclick = () => {
      if (id === revision) send("clear");
      dialog.close();
    };
    dialog.onclose = () => dialog.remove();
    document.body.append(dialog);
    dialog.showModal();
  }
  choice.onchange = () => send("select", undefined, choice.selectedIndex);
  for (const b of mainButtons)
    b.onclick = () => {
      const name = b.dataset.film;
      if (name === "level") return send("roll", 0);
      if (name === "clear") return clearTrack();
      if (name === "cancel_path" || (name === "play" && view?.playing))
        return stop();
      if (name === "take_path" && view?.taking) return send("finish_path");
      send(name, undefined, view?.selected ?? undefined);
    };
  for (const input of edits) {
    input.oninput = () => drawOutput(input);
    input.onchange = () => {
      const key = input.dataset.edit;
      if (input.type === "number" && !Number.isFinite(input.valueAsNumber))
        return;
      let value =
        input.type === "checkbox"
          ? input.checked
          : key === "smooth"
            ? input.value === "true"
            : key === "ease"
              ? input.value
              : input.valueAsNumber;
      if (key === "shake") value /= 100;
      send(key, value, view?.selected ?? undefined);
    };
  }
  scrub.oninput = () => {
    if (!view) return;
    scrubbing = true;
    get("filmTime").textContent = clock(scrub.value);
    if (performance.now() - lastScrub >= 100 && !pending) {
      lastScrub = performance.now();
      send("scrub", scrub.valueAsNumber);
    }
  };
  scrub.onchange = () => {
    if (!scrubbing) return;
    send("scrub", scrub.valueAsNumber);
    send("release");
    scrubbing = false;
  };
  scrub.onpointercancel = scrub.onblur = scrub.onchange;
  director.addEventListener("click", (e) => {
    const name = e.target.closest("[data-film-tab]")?.dataset.filmTab;
    if (name) tab(name);
  });
  document.addEventListener(
    "keydown",
    (e) => {
      if (
        !wantDirector ||
        e.defaultPrevented ||
        document.querySelector("dialog[open]")
      )
        return;
      if (e.key === "Escape" && (recording || view?.playing || view?.taking)) {
        stop();
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      if (!director.contains(e.target) && !timeline.contains(e.target)) return;
      if (e.target.closest("input,select")) return;
      const id = e.ctrlKey
        ? { KeyZ: "undo", KeyY: "redo" }[e.code]
        : e.key === "Delete"
          ? "remove"
          : null;
      if (id) {
        mainButtons.find((b) => b.dataset.film === id)?.click();
        e.preventDefault();
      }
    },
    true,
  );

  // Keep frames at the current stream size throughout a clip, even while
  // rotating a phone or changing quality. Drawing explicitly also handles
  // the preview renderer, whose WebGL buffer is discarded after each frame.
  const format = get("filmFormat"),
    record = get("filmRecord"),
    review = get("filmReview");
  const video = review.querySelector("video"),
    save = get("filmSave");
  if (
    typeof MediaRecorder === "function" &&
    HTMLCanvasElement.prototype.captureStream
  ) {
    for (const [type, name] of [
      ["video/webm;codecs=vp9", "WebM (VP9)"],
      ["video/webm;codecs=vp8", "WebM (VP8)"],
      ["video/mp4;codecs=avc1.42E01E", "MP4 (H.264)"],
    ])
      if (MediaRecorder.isTypeSupported(type))
        format.add(new Option(name, type));
  }
  if (!format.length)
    get("filmInfo").textContent = "This browser cannot record the viewport.";
  function filmControls() {
    const busy = !!recording;
    for (const input of [format, get("filmFps"), get("filmQuality")])
      input.disabled = busy || !format.length;
    record.textContent = busy ? "Stop the recording" : "Record";
    record.disabled = busy
      ? recording.finishing
      : !frameReady() ||
        (native && !view) ||
        !format.length ||
        !!filmURL ||
        !!view?.playing ||
        !!view?.taking;
  }
  function discard() {
    if (filmURL) URL.revokeObjectURL(filmURL);
    filmURL = null;
    video.pause();
    video.removeAttribute("src");
    video.load();
    save.removeAttribute("href");
    review.hidden = true;
    report.textContent = "";
    filmControls();
  }
  get("filmDiscard").onclick = discard;

  function finishFilm(stopTrack = true) {
    const clip = recording;
    if (!clip || clip.finishing) return;
    clip.finishing = true;
    clearInterval(clip.timer);
    if (clip.recorder.state !== "inactive") clip.recorder.stop();
    for (const track of clip.recorder.stream.getTracks()) track.stop();
    if (stopTrack && clip.withTrack && opened) send("stop");
    filmControls();
  }

  record.onclick = () => {
    if (recording) return finishFilm();
    const source = monitor.captureFrame();
    if (!source || !frameReady()) return notice("Wait for the first frame.");
    tab("output");
    const fps = Number(get("filmFps").value),
      type = format.value;
    const surface = document.createElement("canvas");
    surface.width = source.width;
    surface.height = source.height;
    const ctx = surface.getContext("2d", { alpha: false });
    let stream;
    try {
      stream = surface.captureStream(fps);
      const recorder = new MediaRecorder(stream, {
        mimeType: type,
        videoBitsPerSecond: Number(get("filmQuality").value) * 1000000,
      });
      const clip = {
        recorder,
        start: performance.now(),
        scope,
        withTrack: view?.keys.length >= 2,
      };
      recording = clip;
      const chunks = [];
      let bytes = 0;
      const draw = () => {
        const frame = frameReady() && monitor.captureFrame();
        const elapsed = (performance.now() - clip.start) / 1000;
        get("filmClock").textContent = clock(elapsed);
        if (
          clip.scope !== scope ||
          !frame ||
          elapsed >= 180 ||
          bytes >= 128 * 1024 * 1024
        )
          return finishFilm();
        const zoom = Math.max(
          surface.width / frame.width,
          surface.height / frame.height,
        );
        const w = frame.width * zoom,
          h = frame.height * zoom;
        ctx.drawImage(
          frame,
          (surface.width - w) / 2,
          (surface.height - h) / 2,
          w,
          h,
        );
      };
      recorder.ondataavailable = (e) => {
        if (e.data.size && recording === clip && clip.scope === scope) {
          chunks.push(e.data);
          bytes += e.data.size;
        }
      };
      recorder.onerror = () => {
        clip.failed = true;
        finishFilm();
      };
      recorder.onstop = () => {
        if (clip !== recording) return;
        finishFilm();
        recording = null;
        get("filmClock").textContent = "";
        if (!clip.failed && bytes && scope === clip.scope) {
          const blob = new Blob(chunks, { type: recorder.mimeType || type });
          filmURL = URL.createObjectURL(blob);
          video.src = save.href = filmURL;
          save.download =
            "Cypher." + (type.startsWith("video/mp4") ? "mp4" : "webm");
          review.hidden = false;
          report.textContent =
            (blob.size / 1048576).toFixed(2) +
            " MiB · Save or discard before recording again.";
        } else
          report.textContent =
            "The browser recorded no frames. Try a different format or check hardware acceleration.";
        filmControls();
      };
      recorder.start(500);
      clip.timer = setInterval(draw, 1000 / fps);
      draw();
      if (clip.withTrack && !clip.finishing) {
        send("rewind");
        send("play");
      }
      filmControls();
    } catch (e) {
      for (const t of stream?.getTracks() || []) t.stop();
      recording = null;
      filmControls();
      report.textContent = e.message;
    }
  };

  // ui/snapshot.rs proportions and guides. Always crop the clean source;
  // composition guides are painted on the small preview only. Resolution
  // stays within the actual streamed pixels instead of enlarging them.
  photo.innerHTML = `
    <div id="photoFrame"><canvas id="photoPreview"></canvas><p id="photoWait">Waiting for the viewport.</p></div>
    <div class="filmRow"><output id="photoSize"></output><button id="photoCapture" class="primary" type="button">Save to disk</button></div>
    <h3>Format</h3>
    <div class="filmRow">${buttons(
      ["Window", "16:9", "3:2", "4:3", "1:1", "4:5", "9:16"].map((a) => [a, a]),
      "aspect",
    )}</div>
    <label>Guide<select id="photoGuide"><option>No guide</option><option>Rule of thirds</option><option>Golden ratio</option><option>Diagonals</option><option>Center</option></select></label>
    <label>Resolution<select id="photoResolution"><option value="window">Window</option><option value="custom">Custom</option></select></label>
    <label id="photoSide" hidden>Long side (px)<input type="number" min="1" id="photoLong" value="960"></label>
    <h3>Destination</h3>
    <label>Disk<select id="photoType"><option value="png">PNG</option><option value="jpeg">JPEG</option></select></label>
    <label id="photoQualityRow" hidden>Quality<input type="range" min="1" max="100" value="90" id="photoQuality"></label>
    <h3>Camera</h3>
    <div class="filmRow">${tools(["Camera", "Lighting", "Environment", "Director"])}</div>`;
  const preview = get("photoPreview"),
    guide = get("photoGuide"),
    resolution = get("photoResolution"),
    long = get("photoLong");
  let aspect = "Window";
  function formatPhoto(value) {
    aspect = value;
    for (const b of photo.querySelectorAll("[data-aspect]"))
      b.setAttribute("aria-pressed", String(b.dataset.aspect === aspect));
  }
  formatPhoto(aspect);
  for (const b of photo.querySelectorAll("[data-aspect]"))
    b.onclick = () => {
      formatPhoto(b.dataset.aspect);
      previewPhoto();
    };
  for (const root of [photo, director]) {
    for (const b of root.querySelectorAll("[data-tool]"))
      b.onclick = () => window.cypherOpenTool(b.dataset.tool);
  }
  function drawPhoto(src, dest, small) {
    const [a, b] = aspect.split(":").map(Number);
    const ratio = aspect === "Window" ? src.width / src.height : a / b;
    const w = Math.min(src.width, Math.round(src.height * ratio)),
      h = Math.min(src.height, Math.round(src.width / ratio));
    long.max = Math.max(w, h);
    const size =
      resolution.value === "custom"
        ? Math.min(1, Math.max(1, long.valueAsNumber || 1) / Math.max(w, h))
        : 1;
    const width = Math.max(1, Math.round(w * size)),
      height = Math.max(1, Math.round(h * size));
    const scale = small ? Math.min(1, 700 / width, 390 / height) : 1;
    const x = Math.max(1, Math.round(width * scale)),
      y = Math.max(1, Math.round(height * scale));
    if (dest.width !== x) dest.width = x;
    if (dest.height !== y) dest.height = y;
    const ctx = dest.getContext("2d", { alpha: false });
    ctx.drawImage(
      src,
      (src.width - w) / 2,
      (src.height - h) / 2,
      w,
      h,
      0,
      0,
      x,
      y,
    );
    if (!small) return;
    get("photoSize").textContent = width + " × " + height + " px";
    const mode = guide.selectedIndex;
    if (!mode) return;
    ctx.beginPath();
    const line = (u, v, r, s) => {
      ctx.moveTo(u * x, v * y);
      ctx.lineTo(r * x, s * y);
    };
    if (mode === 3) {
      line(0, 0, 1, 1);
      line(0, 1, 1, 0);
    } else
      for (const f of mode === 4
        ? [0.5]
        : mode === 1
          ? [1 / 3, 2 / 3]
          : [0.382, 0.618]) {
        line(0, f, 1, f);
        line(f, 0, f, 1);
      }
    const palette = getComputedStyle(dest);
    ctx.lineWidth = Math.min(3, Math.max(1, Math.min(x, y) / 65));
    ctx.strokeStyle = palette.getPropertyValue("--ink");
    ctx.stroke();
    ctx.lineWidth = 1;
    ctx.strokeStyle = palette.getPropertyValue("--text");
    ctx.stroke();
  }
  function previewPhoto() {
    if (!wantPhoto) return;
    const src = frameReady() && monitor.captureFrame();
    preview.hidden = get("photoCapture").disabled = !src;
    get("photoWait").hidden = !!src;
    if (src) drawPhoto(src, preview, true);
    else get("photoSize").textContent = "";
  }
  resolution.onchange = () => {
    get("photoSide").hidden = resolution.value !== "custom";
    previewPhoto();
  };
  get("photoType").onchange = () =>
    (get("photoQualityRow").hidden = get("photoType").value !== "jpeg");
  guide.onchange = long.oninput = previewPhoto;

  function snapshot() {
    const src = frameReady() && monitor.captureFrame();
    if (!src)
      return notice("Enable the viewport and wait for the first frame.");
    const id = scope,
      out = document.createElement("canvas"),
      type = get("photoType").value;
    drawPhoto(src, out, false);
    out.toBlob(
      (blob) => {
        if (id !== scope) return;
        if (!blob) return notice("Unable to save the photo.");
        const a = document.createElement("a");
        a.href = URL.createObjectURL(blob);
        a.download = "Cypher." + (type === "jpeg" ? "jpg" : "png");
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 30000);
      },
      "image/" + type,
      Number(get("photoQuality").value) / 100,
    );
  }
  get("photoCapture").onclick = snapshot;
  document.addEventListener("cypher-save-photo", snapshot);

  let timer,
    native = false,
    previousAvailable = false,
    failed = false,
    lastPreview = 0;
  function release(sendClose) {
    revision++;
    if (opened && sendClose)
      command("director", { action: "close" }).catch(() => {});
    opened = false;
    view = null;
    gesture = null;
    keySignature = null;
    keys.replaceChildren();
    choice.replaceChildren();
    scrubbing = false;
    finishFilm(false);
    timeline.hidden = true;
    video.pause();
    paint();
  }
  function refresh() {
    const now = performance.now();
    const available = frameReady();
    if (wantPhoto && now - lastPreview >= 200) {
      previewPhoto();
      lastPreview = now;
    }
    if (!wantDirector) return;
    if (!available) {
      if (previousAvailable) release(true);
      status.textContent = "Enable the viewport and wait for the first frame.";
    } else if (!native) {
      status.textContent = "Native camera tracks require the desktop renderer.";
    } else if (!opened && !failed) {
      opened = true;
      status.textContent = "Opening Director…";
      nextUpdate = now + 1000;
      send("open");
    } else if (opened && !pending && now >= nextUpdate) {
      nextUpdate = now + (view?.playing || view?.taking ? 250 : 1250);
      send("state");
    }
    previousAvailable = available;
    if (!timeline.hidden) {
      const top = get("bottomBar").getBoundingClientRect().top;
      timeline.style.bottom = (top > 0 ? innerHeight - top + 8 : 56) + "px";
    }
    filmControls();
  }
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
      release(true);
      previousAvailable = false;
    } else if (scope) refresh();
  });
  window.addEventListener("pagehide", () => {
    release(false);
    discard();
  });
  function update(active, session, profile) {
    const changed = scope !== session;
    const next = !!session && active.has("director");
    const photoVisible = !!session && active.has("photo");
    const supported =
      !!profile?.status?.desktop &&
      !!profile?.status?.camera_input &&
      feed.classList.contains("native");
    if (changed || wantDirector !== next || native !== supported) {
      release(!changed);
      failed = false;
      previousAvailable = false;
    }
    if (changed) {
      recording = null;
      discard();
      preview.width = 1;
      get("filmClock").textContent = "";
    }
    scope = session;
    native = supported;
    wantDirector = next;
    wantPhoto = photoVisible;
    if (wantDirector || wantPhoto) {
      timer ??= setInterval(refresh, 100);
      refresh();
    } else {
      clearInterval(timer);
      timer = undefined;
    }
  }
  return { update };
}
