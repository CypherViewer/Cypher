"""One on-demand, Unix-socket-only Aurora renderer per attached profile."""

import asyncio
import json
import os
import re
import sys
import time
from pathlib import Path

import gi

gi.require_version("Gst", "1.0")
from gi.repository import Gst


class Encoder:
    def __init__(self, w, h, h264):
        if h264:
            # Intra-only frames let different clients join without sharing
            # decoder history. Give the larger frames a comparable pixel budget.
            bitrate = 14500 if w == 1920 else 8000 if w == 1024 else 6500
            codec = f"video/x-raw,format=NV12 ! nvh264enc bitrate={bitrate} gop-size=1 zerolatency=true ! h264parse config-interval=-1 ! video/x-h264,stream-format=byte-stream,alignment=au"
        else:
            codec = "video/x-raw,format=I420 ! jpegenc quality=82"
        self.pipe = Gst.parse_launch(
            f"appsrc name=src is-live=true format=time caps=video/x-raw,format=RGBA,width={w},height={h},framerate=20/1 ! videoconvert ! {codec} ! appsink name=sink sync=false max-buffers=1 drop=true"
        )
        self.src = self.pipe.get_by_name("src")
        self.sink = self.pipe.get_by_name("sink")
        self.index = 0
        self.pipe.set_state(Gst.State.PLAYING)

    def encode(self, data):
        buf = Gst.Buffer.new_wrapped(data)
        buf.pts = self.index * (Gst.SECOND // 20)
        buf.duration = Gst.SECOND // 20
        self.index += 1
        if self.src.emit("push-buffer", buf) != Gst.FlowReturn.OK:
            raise RuntimeError("frame rejected")
        sample = self.sink.emit("try-pull-sample", Gst.SECOND * 2)
        if not sample:
            raise RuntimeError("encoder timeout")
        packet = sample.get_buffer()
        return packet.extract_dup(0, packet.get_size())

    def close(self):
        self.pipe.set_state(Gst.State.NULL)


class View:
    def __init__(self, profile):
        self.profile = profile
        self.lock = asyncio.Lock()
        self.last = time.monotonic()
        self.proc = None
        self.identity = None
        self.encoder = None
        self.kind = None
        self.nvfailed = False

    async def close(self):
        if self.encoder:
            self.encoder.close()
            self.encoder = None
        if self.proc and self.proc.returncode is None:
            self.proc.stdin.close()
            try:
                await asyncio.wait_for(self.proc.wait(), 3)
            except TimeoutError:
                self.proc.kill()
                await self.proc.wait()
        self.proc = None
        self.identity = None

    async def frame(self, cmd):
        w, h = cmd["size"]
        if (w, h) not in (
            (640, 360),
            (960, 540),
            (1280, 720),
            (1920, 1080),
            (1024, 1024),
            (480, 480),
            (640, 640),
            (768, 768),
        ):
            raise ValueError("size")
        desktop = (
            Path(os.environ["XDG_RUNTIME_DIR"])
            / f"cypher-{self.profile}"
            / "desktop.sock"
        )
        hosted = desktop.is_socket()
        prefix = b""
        identity = cmd["instance"], w, h, hosted
        if hosted:
            if self.identity != identity:
                await self.close()
                self.identity = identity
            reader, writer = await asyncio.wait_for(
                asyncio.open_unix_connection(desktop), 2
            )
            try:
                writer.write(json.dumps(cmd).encode() + b"\n")
                await writer.drain()
                camera = await asyncio.wait_for(reader.readline(), 7)
                if not camera or len(camera) > 512:
                    return b"B"
                prefix = b"C" + camera
                data = await asyncio.wait_for(reader.readexactly(w * h * 4), 7)
            finally:
                writer.close()
                await writer.wait_closed()
        else:
            if (
                self.identity != identity
                or not self.proc
                or self.proc.returncode is not None
            ):
                await self.close()
                exe = Path.home() / ".local/bin/cypher-viewport"
                self.proc = await asyncio.create_subprocess_exec(
                    str(exe),
                    str(w),
                    str(h),
                    stdin=asyncio.subprocess.PIPE,
                    stdout=asyncio.subprocess.PIPE,
                )
                self.identity = identity
            payload = {k: cmd[k] for k in ("instance", "yaw", "pitch", "distance")}
            payload["name"] = self.profile
            self.proc.stdin.write(json.dumps(payload).encode() + b"\n")
            await self.proc.stdin.drain()
            data = await asyncio.wait_for(self.proc.stdout.readexactly(w * h * 4), 270)
        h264 = (
            cmd.get("h264")
            and not self.nvfailed
            and bool(Gst.ElementFactory.find("nvh264enc"))
        )
        if not self.encoder or self.kind != h264:
            if self.encoder:
                self.encoder.close()
            self.encoder = Encoder(w, h, h264)
            self.kind = h264
        try:
            return (
                prefix
                + (b"H" if h264 else b"J")
                + await asyncio.to_thread(self.encoder.encode, data)
            )
        except RuntimeError:
            if not h264:
                raise
            self.encoder.close()
            self.kind = False
            self.nvfailed = True
            self.encoder = Encoder(w, h, False)
            return prefix + b"J" + await asyncio.to_thread(self.encoder.encode, data)

    async def process(self, reader, writer):
        try:
            cmd = json.loads(await asyncio.wait_for(reader.readline(), 2))
            if self.lock.locked():
                writer.write(b"B")
            else:
                async with self.lock:
                    self.last = time.monotonic()
                    try:
                        writer.write(await self.frame(cmd))
                    except (
                        asyncio.IncompleteReadError,
                        TimeoutError,
                        RuntimeError,
                        OSError,
                        ValueError,
                        KeyError,
                    ) as e:
                        print(
                            "Viewport request failed", type(e).__name__, file=sys.stderr
                        )
                        await self.close()
                        writer.write(b"E")
                    finally:
                        self.last = time.monotonic()
            await writer.drain()
        except (OSError, ValueError, TimeoutError):
            pass
        finally:
            writer.close()


async def main():
    name = sys.argv[1]
    if not re.fullmatch("[a-z0-9-]{1,32}", name):
        raise ValueError("profile")
    path = (
        Path(os.environ["XDG_RUNTIME_DIR"])
        / ("cypher-viewport-" + name)
        / "frames.sock"
    )
    view = View(name)
    server = await asyncio.start_unix_server(view.process, path=path, limit=2048)
    async with server:
        while True:
            await asyncio.sleep(3)
            if not view.lock.locked() and time.monotonic() - view.last > 35:
                break
    await view.close()


if __name__ == "__main__":
    Gst.init(None)
    asyncio.run(main())
