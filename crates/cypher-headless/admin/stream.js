"use strict";
// The GPU remains with the host, including texture
// decoding and avatar data. Only a finished image crosses the HTTPS link.
// The network can split a header or coalesce several pictures. Keep at
// most one picture plus the current transport chunk, and await each
// decoder before replacing the camera used by world picking.
async function readFrames(body, draw) {
  const reader = body.getReader(),
    text = new TextDecoder();
  let chunk = new Uint8Array(),
    at = 0;
  async function read(count, boundary = false) {
    const data = new Uint8Array(count);
    for (let written = 0; written < count;) {
      if (at === chunk.length) {
        const next = await reader.read();
        if (next.done) {
          if (!written && boundary) return null;
          throw Error("Incomplete viewport frame.");
        }
        chunk = next.value;
        at = 0;
      }
      const size = Math.min(count - written, chunk.length - at);
      data.set(chunk.subarray(at, at + size), written);
      written += size;
      at += size;
    }
    return data;
  }
  try {
    for (;;) {
      const prefix = await read(7, true);
      if (!prefix) return;
      const header = new DataView(prefix.buffer),
        size = header.getUint32(0),
        metadata = header.getUint16(4),
        tag = prefix[6];
      if (
        size < 15 ||
        size > 5000000 ||
        !metadata ||
        metadata > 512 ||
        (tag !== 72 && tag !== 74)
      )
        throw Error("Invalid viewport frame.");
      const camera = JSON.parse(text.decode(await read(metadata)));
      if (
        !Array.isArray(camera) ||
        camera.length !== 4 ||
        !camera.every(
          (row) =>
            Array.isArray(row) &&
            row.length === 3 &&
            row.every(Number.isFinite),
        )
      )
        throw Error("Invalid camera frame.");
      if (!(await draw(await read(size), tag === 72, camera))) return;
    }
  } finally {
    await reader.cancel().catch(() => {});
    reader.releaseLock();
  }
}
// Only the browser knows the fitted area, network cost and actual decoder
// throughput. Never change the viewer's graphics settings to adapt its video.
function recommendedStream() {
  const tiers = ["low", "medium", "high"];
  let shape,
    level,
    ceiling,
    target,
    since,
    frames = 0,
    slow = 0,
    fast = 0,
    allowRaise = 0;
  function choose(square, height, density, saveData, limit) {
    const pixels = height * Math.min(1.5, Math.max(1, density || 1));
    // Midpoints of the three supported output heights for each aspect.
    const desired = saveData
      ? 0
      : square
        ? pixels < 560
          ? 0
          : pixels < 704
            ? 1
            : 2
        : pixels < 450
          ? 0
          : pixels < 630
            ? 1
            : 2;
    if (shape !== square || ceiling !== desired || target !== limit) {
      shape = square;
      level = ceiling = desired;
      target = limit;
      frames = slow = fast = allowRaise = 0;
      since = undefined;
    }
    return tiers[level];
  }
  function painted(now) {
    if (since === undefined) {
      since = now;
      return;
    }
    frames++;
    const span = now - since;
    if (span < 2500) return;
    const rate = (frames * 1000) / span;
    frames = 0;
    since = now;
    // A cold start or one delayed burst shouldn't lower the resolution. Give
    // a less expensive tier thirty seconds before probing for a recovery.
    slow = rate < Math.min(11, 0.7 * (target || 30)) ? slow + 1 : 0;
    fast = rate >= Math.min(19, 0.9 * (target || 30)) ? fast + 1 : 0;
    if (slow >= 2 && level > 0) {
      level--;
      allowRaise = now + 30000;
    } else if (fast >= 3 && level < ceiling && now >= allowRaise) {
      level++;
      allowRaise = now + 30000;
    } else return;
    frames = slow = fast = 0;
    since = undefined;
  }
  return { choose, painted };
}

function hostStream(
  canvas,
  readCamera,
  label,
  capture,
  canStream = () => false,
) {
  const context = canvas.getContext("2d", { alpha: false });
  canvas.classList.add("native");
  let counter = 0,
    timer,
    request,
    sequence = 0,
    h264 = typeof VideoDecoder === "function";
  // The host offers square and 16:9. Their fitted areas are equal
  // at 4:3. Re-evaluate after rotation or fullscreen without detaching.
  let square = matchMedia("(max-aspect-ratio: 4/3)").matches;
  new ResizeObserver(([{ contentRect: rect }]) => {
    if (rect.width && rect.height) square = 3 * rect.width <= 4 * rect.height;
  }).observe(canvas);
  let decoder, pendingView, displayedView, auto, lastChoice;
  function stop() {
    counter++;
    pendingView = displayedView = null;
    clearTimeout(timer);
    request?.abort();
    request = null;
    if (decoder && decoder.state !== "closed") decoder.close();
    decoder = undefined;
    context.clearRect(0, 0, canvas.width, canvas.height);
    capture.disabled = true;
    graphics.reportStream();
  }
  function paint(frame, id, format) {
    try {
      if (id !== counter) return;
      const w = frame.displayWidth || frame.width,
        h = frame.displayHeight || frame.height;
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      context.drawImage(frame, 0, 0, w, h);
      displayedView = pendingView;
      graphics.reportStream(w, h);
      if (lastChoice === "auto") auto.painted(performance.now());
      capture.disabled = false;
      label.dataset.painted = "true";
      label.textContent = "Cypher · " + format + " · " + w + " × " + h;
    } finally {
      frame.close();
    }
  }
  function start(scope) {
    stop();
    const id = counter,
      [name, instance] = scope.split("/");
    delete label.dataset.painted;
    auto = recommendedStream();
    let failures = 0,
      bursts = typeof ReadableStream === "function";
    async function decode(buffer, encoded, camera) {
      if (id !== counter) return;
      pendingView = camera;
      if (encoded) {
        if (!h264) return;
        try {
          if (!decoder) {
            decoder = new VideoDecoder({
              output: (img) => paint(img, id, "H.264"),
              error: () => {
                h264 = false;
              },
            });
            decoder.configure({
              codec: "avc1.640028",
              optimizeForLatency: true,
            });
          }
          decoder.decode(
            new EncodedVideoChunk({
              type: "key",
              timestamp: sequence++ * 50000,
              data: buffer,
            }),
          );
          await decoder.flush();
        } catch {
          h264 = false;
        }
      } else {
        h264 = false;
        paint(
          await createImageBitmap(new Blob([buffer], { type: "image/jpeg" })),
          id,
          "JPEG",
        );
      }
    }
    function height() {
      const rect = canvas.getBoundingClientRect();
      return Math.round(
        Math.min(rect.height, rect.width * (square ? 1 : 9 / 16)),
      );
    }
    async function frame() {
      if (id !== counter || document.hidden) return;
      const startTime = performance.now();
      const choice = document.getElementById("quality").value;
      if (choice !== lastChoice) {
        auto = recommendedStream();
        lastChoice = choice;
      }
      const limit = Number(document.getElementById("prefsFps")?.value);
      const displayHeight = height(),
        requestedSquare = square;
      const quality =
        choice === "auto"
          ? auto.choose(
              square,
              displayHeight,
              window.devicePixelRatio,
              navigator.connection?.saveData,
              limit,
            )
          : choice;
      const fps = limit > 0 ? limit : choice === "low" ? 12 : 30;
      let delay = 1000 / fps;
      try {
        // The same 540p picture can fill a laptop or a small phone.
        // Report the fitted image, excluding letterboxing and device DPR.
        request = new AbortController();
        const response = await fetch("/api/frame", {
          method: "POST",
          cache: "no-store",
          headers: {
            "Content-Type": "application/json",
            Authorization: "Bearer " + sessionStorage.cypher,
          },
          body: JSON.stringify({
            name,
            instance,
            ...readCamera(),
            h264,
            square,
            displayHeight: Math.max(1, Math.min(16384, displayHeight)),
            quality,
            ...(bursts && canStream()
              ? {
                  streamFps: fps,
                  buffered:
                    document.getElementById("prefsBufferedVideo")?.checked ===
                    true,
                }
              : {}),
          }),
          signal: AbortSignal.any([request.signal, AbortSignal.timeout(10000)]),
        });
        if (id !== counter) return;
        if (response.status === 202) {
          if (!label.dataset.painted) label.textContent = "Starting viewport…";
          delay = 700;
          return;
        }
        if (!response.ok)
          throw Error(
            "Host renderer unavailable. Choose This device in Preferences for the preview.",
          );
        const type = response.headers.get("Content-Type");
        if (type?.startsWith("application/x-cypher-frames")) {
          try {
            await readFrames(response.body, async (buffer, encoded, camera) => {
              if (
                id !== counter ||
                document.hidden ||
                choice !== document.getElementById("quality").value ||
                requestedSquare !== square ||
                limit !== Number(document.getElementById("prefsFps")?.value) ||
                displayHeight !== height() ||
                (encoded && !h264)
              )
                return false;
              await decode(buffer, encoded, camera);
              return id === counter && (!encoded || h264);
            });
          } catch (e) {
            if (id !== counter) return;
            bursts = false;
            delay = 0;
          }
        } else {
          const buffer = await response.arrayBuffer();
          if (
            id !== counter ||
            requestedSquare !== square ||
            displayHeight !== height() ||
            choice !== document.getElementById("quality").value
          )
            return;
          await decode(
            buffer,
            type?.startsWith("video/h264"),
            JSON.parse(response.headers.get("X-Cypher-Camera")),
          );
        }
        failures = 0;
      } catch (e) {
        if (id !== counter) return;
        label.textContent = e.message;
        capture.disabled = true;
        delay = Math.min(8000, 1000 * 2 ** failures++);
      } finally {
        if (id === counter)
          timer = setTimeout(
            frame,
            Math.max(0, delay - (performance.now() - startTime)),
          );
      }
    }
    label.textContent = "Starting viewport…";
    frame();
  }
  return { start, stop, view: () => displayedView };
}
