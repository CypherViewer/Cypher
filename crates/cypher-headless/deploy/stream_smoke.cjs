// Exercise the shipped stream code without starting a viewer or a browser.
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs"),
  path = require("node:path"),
  vm = require("node:vm");
const test = require("node:test");
const source = fs.readFileSync(
  path.join(__dirname, "../admin/stream.js"),
  "utf8",
);
function harness(extra = {}) {
  const scope = { ...extra };
  vm.runInNewContext(source, scope);
  return scope;
}

test("automatic quality follows the fitted picture, device density and Data Saver", () => {
  const policy = harness().recommendedStream();
  for (const [square, pixels, density, saver, expected] of [
    [false, 360, 1, false, "low"],
    [false, 540, 1, false, "medium"],
    [false, 810, 1, false, "high"],
    [false, 1080, 2, false, "high"],
    [true, 410, 1, false, "low"],
    [true, 410, 3, false, "medium"],
    [true, 730, 1, false, "high"],
    [false, 1080, 2, true, "low"],
  ]) {
    assert.equal(policy.choose(square, pixels, density, saver, 0), expected);
  }
});

test("one slow burst is ignored, sustained slow playback steps down, recovery waits", () => {
  const policy = harness().recommendedStream();
  let t = 0;
  function frames(n, ms) {
    for (let i = 0; i < n; i++) policy.painted((t += ms));
  }
  const quality = (limit = 0) => policy.choose(false, 850, 1, false, limit);
  assert.equal(quality(), "high");
  policy.painted(t);
  frames(10, 250);
  assert.equal(quality(), "high");
  frames(50, 50);
  assert.equal(quality(), "high");
  frames(20, 250);
  assert.equal(quality(), "medium");
  frames(500, 50);
  assert.equal(quality(), "medium");
  frames(200, 50);
  assert.equal(quality(), "high");
  assert.equal(quality(5), "high");
  frames(60, 200);
  assert.equal(quality(5), "high");
  frames(24, 500);
  assert.equal(quality(5), "low");
  assert.equal(policy.choose(true, 650, 1, false, 5), "medium");
});

test("explicit quality stays fixed and a late frame cannot cross rotation or stop", async () => {
  let resize,
    rect = { width: 1440, height: 960 },
    nextFrame;
  const requested = [],
    pending = [],
    painted = [],
    report = [];
  const controls = { quality: { value: "fullhd" }, prefsFps: { value: "0" } };
  const canvas = {
    classList: { add() {} },
    getBoundingClientRect: () => rect,
    getContext: () => ({
      clearRect() {},
      drawImage() {
        painted.push(1);
      },
    }),
  };
  const ctx = harness({
    window: { devicePixelRatio: 1 },
    navigator: { connection: { saveData: true } },
    document: { getElementById: (id) => controls[id] },
    sessionStorage: {},
    performance,
    fetch: (_, opts) => {
      requested.push(JSON.parse(opts.body));
      return new Promise((resolve) => pending.push(resolve));
    },
    ResizeObserver: class {
      constructor(fn) {
        resize = fn;
      }
      observe() {}
    },
    AbortController,
    AbortSignal,
    Blob,
    matchMedia: () => ({ matches: false }),
    graphics: { reportStream: (...dims) => report.push(dims) },
    createImageBitmap: async () => ({ width: 1024, height: 1024, close() {} }),
    setTimeout(fn) {
      nextFrame = fn;
      return 1;
    },
    clearTimeout() {
      nextFrame = undefined;
    },
  });
  const capture = {};
  const stream = ctx.hostStream(canvas, () => ({}), { dataset: {} }, capture);
  async function reply() {
    pending.shift()({
      ok: true,
      status: 200,
      headers: { get: (key) => (key === "Content-Type" ? "image/jpeg" : "[]") },
      arrayBuffer: async () => new ArrayBuffer(32),
    });
    await new Promise((resolve) => setImmediate(resolve));
  }
  stream.start("demo/instance");
  assert.equal(requested[0].quality, "fullhd");
  assert.equal(requested[0].displayHeight, 810);
  rect = { width: 390, height: 844 };
  resize([{ contentRect: rect }]);
  await reply();
  assert.equal(painted.length, 0);
  nextFrame();
  assert.equal(requested[1].square, true);
  assert.equal(requested[1].displayHeight, 390);
  assert.equal(requested[1].quality, "fullhd");
  await reply();
  assert.equal(painted.length, 1);
  assert.deepEqual(report.at(-1), [1024, 1024]);
  controls.quality.value = "auto";
  nextFrame();
  assert.equal(requested[2].quality, "low");
  stream.stop();
  await reply();
  assert.equal(painted.length, 1);
  assert.equal(capture.disabled, true);
  assert.equal(stream.view(), null);
  assert.equal(nextFrame, undefined);
});
