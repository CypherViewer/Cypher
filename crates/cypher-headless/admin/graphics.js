"use strict";
// The portable monitor runs on browser GPU APIs. No native Vulkan handles,
// desktop shaders or texture caches are transferred to the browser.
const graphics = (() => {
  const levels = {
    low: { name: "Economy", scale: 1, objects: 96, delay: 1200 },
    medium: { name: "Balanced", scale: 1.5, objects: 192, delay: 700 },
    high: { name: "High", scale: 2, objects: 384, delay: 450 },
  };
  const cores = navigator.hardwareConcurrency || 4;
  let recommended =
      cores < 4 || (navigator.deviceMemory || 8) < 4 ? "low" : "medium",
    slow = 0;
  let availability = "Checking graphics support…";
  const adapter =
    navigator.gpu?.requestAdapter().catch(() => null) || Promise.resolve(null);
  const option = (id) => document.getElementById(id);
  const engine = localStorage.getItem("cypher-backend") || "auto";
  // Keep the original key as the host choice. Older clients shared it
  // with the browser preview, which cannot display a Full HD stream.
  const hostQuality = "cypher-quality";
  const previewQuality = "cypher-preview-quality";
  const quality = option("quality");
  const onHost = () => option("renderMode").value === "native";
  function loadQuality() {
    const native = onHost();
    const hd = quality.querySelector('[value="fullhd"]');
    if (hd) hd.hidden = hd.disabled = !native;
    const host = localStorage.getItem(hostQuality);
    const choice = native
      ? host
      : (localStorage.getItem(previewQuality) ?? host);
    quality.value = !native && choice === "fullhd" ? "high" : choice || "auto";
    if (!quality.value) quality.value = "auto";
  }
  quality.onchange = () => {
    if (!onHost() && quality.value === "fullhd") quality.value = "high";
    localStorage.setItem(
      onHost() ? hostQuality : previewQuality,
      quality.value,
    );
    describe();
  };
  function resetQuality() {
    const keys = [hostQuality, previewQuality];
    const previous = keys.map((key) => localStorage.getItem(key));
    for (const key of keys) localStorage.removeItem(key);
    loadQuality();
    describe();
    return () => {
      keys.forEach((key, i) => {
        if (previous[i] == null) localStorage.removeItem(key);
        else localStorage.setItem(key, previous[i]);
      });
      loadQuality();
      describe();
    };
  }
  for (const id of ["backend", "materials", "keys", "renderMode"]) {
    const input = option(id);
    const stored = localStorage.getItem("cypher-" + id);
    if (input.type === "checkbox") input.checked = stored !== "off";
    else if (stored && [...input.options].some((item) => item.value === stored))
      input.value = stored;
    input.onchange = () => {
      localStorage.setItem(
        "cypher-" + id,
        input.type === "checkbox"
          ? input.checked
            ? "on"
            : "off"
          : input.value,
      );
      if (id === "renderMode") loadQuality();
      describe();
    };
  }
  const mode = option("renderMode").value;
  loadQuality();
  function settings() {
    const choice = option("quality").value;
    return levels[choice === "fullhd" ? "high" : choice] || levels[recommended];
  }
  let streamSize = "";
  function reportStream(width, height) {
    const size = width && height ? width + " × " + height : "";
    if (streamSize === size) return;
    streamSize = size;
    if (onHost() && quality.value === "auto") describe();
  }
  function describe() {
    const native = onHost();
    for (const id of ["backend", "materials"])
      option(id).closest("label").hidden = native;
    if (native) {
      const dims = {
        low: "640 × 360",
        medium: "960 × 540",
        high: "1280 × 720",
        fullhd: "1920 × 1080",
        auto: "Recommended",
      };
      option("recommend").textContent =
        quality.value === "auto"
          ? (streamSize ? "Recommended · " + streamSize + " · " : "") +
            "Adjusts to the screen and playback speed, up to High."
          : "Host rendering · " +
            dims[quality.value] +
            " landscape. Phone layouts use a square frame.";
      option("gpuInfo").textContent =
        "Aurora on the host GPU. Video decoding runs here. Change rendering location to reload the page on Done.";
      return;
    }
    const p = settings();
    option("recommend").textContent =
      "Recommended for this device · " +
      levels[recommended].name +
      " · " +
      cores +
      " logical CPUs. Current budget · " +
      p.objects +
      " shapes, " +
      p.scale +
      "× resolution, " +
      p.delay +
      " ms refresh.";
    option("gpuInfo").textContent = availability;
  }
  function sample(ms) {
    if (ms > 70) slow++;
    else slow = Math.max(0, slow - 1);
    if (slow >= 4 && recommended !== "low") {
      recommended = recommended === "high" ? "medium" : "low";
      slow = 0;
      describe();
    }
  }
  adapter.then((a) => {
    if (
      a &&
      !a.info?.isFallbackAdapter &&
      cores >= 8 &&
      (navigator.deviceMemory || 8) >= 8 &&
      a.limits.maxTextureDimension2D >= 8192
    )
      recommended = "high";
    availability = a
      ? "WebGPU available · maximum texture dimension " +
        a.limits.maxTextureDimension2D
      : "WebGL 2 compatibility mode";
    describe();
  });
  async function create(canvas, camera, fallback) {
    const a = engine === "gl" ? null : await adapter;
    if (a) {
      try {
        const gpu = await webRenderer(a, canvas, camera, settings);
        availability =
          "WebGPU active · " +
          a.limits.maxTextureDimension2D +
          " px texture limit";
        describe();
        return gpu;
      } catch {
        availability = "WebGPU unavailable · WebGL 2 active";
      }
    } else availability = "WebGL 2 active";
    describe();
    return fallback();
  }
  describe();
  return { create, settings, engine, sample, mode, resetQuality, reportStream };
})();

async function webRenderer(adapter, canvas, camera, settings) {
  const gpu = await adapter.requestDevice();
  const format = navigator.gpu.getPreferredCanvasFormat();
  const module = gpu.createShaderModule({
    code: `
 struct Camera { eye:vec4f, front:vec4f, right:vec4f, up:vec4f };
 @group(0) @binding(0) var<uniform> cam:Camera;
 struct Output { @builtin(position) pos:vec4f, @location(0) tint:vec3f };
 @vertex fn vertex(@location(0) point:vec3f,@location(1) color:vec3f)->Output {
   let p=point-cam.eye.xyz;
   let z=dot(p,cam.front.xyz);
   var out:Output;
   out.pos=vec4f(dot(p,cam.right.xyz)*1.8/cam.eye.w,dot(p,cam.up.xyz)*1.8,z*1.0005-.1,z);
   out.tint=color*clamp(1.1-z*.006,.32,1.);
   return out;
 }
 @fragment fn pixel(input:Output)->@location(0) vec4f { return vec4f(input.tint,cam.front.w); }`,
  });
  const vertex = {
    module,
    entryPoint: "vertex",
    buffers: [
      {
        arrayStride: 24,
        attributes: [
          { shaderLocation: 0, offset: 0, format: "float32x3" },
          { shaderLocation: 1, offset: 12, format: "float32x3" },
        ],
      },
    ],
  };
  const blend = {
    color: { srcFactor: "src-alpha", dstFactor: "one-minus-src-alpha" },
    alpha: { srcFactor: "one", dstFactor: "zero" },
  };
  const binding = gpu.createBindGroupLayout({
    entries: [
      {
        binding: 0,
        visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT,
        buffer: { type: "uniform" },
      },
    ],
  });
  const layout = gpu.createPipelineLayout({ bindGroupLayouts: [binding] });
  const passes = await Promise.all(
    ["triangle-list", "line-list", "triangle-list"].map(async (topology, i) => {
      const pipeline = await gpu.createRenderPipelineAsync({
        layout,
        vertex,
        fragment: { module, entryPoint: "pixel", targets: [{ format, blend }] },
        primitive: { topology },
        depthStencil: {
          format: "depth24plus",
          depthWriteEnabled: i === 0,
          depthCompare: "less-equal",
        },
      });
      const buffer = gpu.createBuffer({
        size: 64,
        usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
      });
      const group = gpu.createBindGroup({
        layout: binding,
        entries: [{ binding: 0, resource: { buffer } }],
      });
      return { pipeline, buffer, group };
    }),
  );
  const ctx = canvas.getContext("webgpu");
  if (!ctx) throw Error("WebGPU unavailable");
  ctx.configure({ device: gpu, format, alphaMode: "opaque" });
  let vertices,
    depth,
    counts,
    lost = false;
  gpu.lost.then(() => {
    lost = true;
  });
  function draw() {
    if (lost)
      throw Error(
        "Graphics device disconnected. Reload or choose WebGL 2 in Preferences.",
      );
    const dpr = Math.min(devicePixelRatio, settings().scale);
    const dimension = (v) =>
      Math.max(
        1,
        Math.min(gpu.limits.maxTextureDimension2D, Math.round(v * dpr)),
      );
    const w = dimension(canvas.clientWidth),
      h = dimension(canvas.clientHeight);
    if (!depth || w !== canvas.width || h !== canvas.height) {
      depth?.destroy();
      canvas.width = w;
      canvas.height = h;
      depth = gpu.createTexture({
        size: [w, h],
        format: "depth24plus",
        usage: GPUTextureUsage.RENDER_ATTACHMENT,
      });
    }
    const encoder = gpu.createCommandEncoder();
    const pass = encoder.beginRenderPass({
      colorAttachments: [
        {
          view: ctx.getCurrentTexture().createView(),
          clearValue: [0.025, 0.067, 0.046, 1],
          loadOp: "clear",
          storeOp: "store",
        },
      ],
      depthStencilAttachment: {
        view: depth.createView(),
        depthLoadOp: "clear",
        depthClearValue: 1,
        depthStoreOp: "discard",
      },
    });
    if (counts) {
      const { f, r, u, eye } = camera();
      pass.setVertexBuffer(0, vertices);
      let offset = 0;
      passes.forEach(({ pipeline, buffer, group }, i) => {
        const n = [counts.solid, counts.edges, counts.faces][i];
        gpu.queue.writeBuffer(
          buffer,
          0,
          new Float32Array([
            ...eye,
            w / h,
            ...f,
            [1, 0.65, 0.19][i],
            ...r,
            0,
            ...u,
            0,
          ]),
        );
        pass.setPipeline(pipeline);
        pass.setBindGroup(0, group);
        pass.draw(n, 1, offset);
        offset += n;
      });
    }
    pass.end();
    gpu.queue.submit([encoder.finish()]);
  }
  return {
    draw,
    update(m) {
      counts = m;
      if (!m) {
        vertices?.destroy();
        vertices = null;
        depth?.destroy();
        depth = null;
        return;
      }
      if (!vertices || vertices.size < m.vertices.byteLength) {
        vertices?.destroy();
        vertices = gpu.createBuffer({
          size: m.vertices.byteLength,
          usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
        });
      }
      gpu.queue.writeBuffer(vertices, 0, m.vertices);
      draw();
    },
  };
}
