"""Decode private desktopdemo audio in memory, without devices or file output.

Launch the isolated demo with AURORA_DEMO_WIND=5,-1,fly for a non-silent
procedural source. No sound settings are changed by this test.
"""

import base64
import json
import math
import struct
import time

import desktop_smoke as d


def check():
    demo = d.status()
    if demo.get("demo") is not True or demo.get("desktop") is not True:
        raise RuntimeError("Refusing to run outside the isolated desktop demo.")
    instance = demo["instance"]
    if not instance:
        raise RuntimeError("No active desktop demo.")

    def audio(action, **fields):
        raw = d.request(
            "control.sock",
            {"op": "audio", "args": {"instance": instance, "action": action, **fields}},
        )
        result = json.loads(raw).get("result")
        if not isinstance(result, dict):
            raise TypeError("Desktop demo audio request failed.")
        return result

    if not audio("state").get("available"):
        raise RuntimeError("The demo playback mixer is unavailable.")
    cursor = 0
    frames = nonzero = peak = clipped = 0
    left = right = 0
    for _ in range(16):
        packet = audio("pull", offset=cursor)
        if packet.get("muted"):
            raise RuntimeError("Desktop demo is muted. Leaving its settings unchanged.")
        count = packet["frames"]
        offset = packet["offset"]
        encoded = packet["pcm"]
        if not (
            type(count) is int
            and 0 <= count <= 6400
            and count % 640 == 0
            and type(offset) is int
            and offset >= 1
            and isinstance(encoded, str)
            and len(encoded) <= 34136
        ):
            raise RuntimeError("Invalid PCM packet boundaries.")
        if not cursor and (count or encoded):
            raise RuntimeError("Unexpected audio on the initial cursor request.")
        if cursor and count and (offset <= cursor or count > (offset - cursor) * 640):
            raise RuntimeError("Duplicate or out-of-order PCM frames.")
        cursor = offset
        frames += count
        if encoded:
            payload = base64.b64decode(encoded, validate=True)
            if len(payload) != 4 * count:
                raise RuntimeError("Malformed PCM16LE stereo packet.")
            for a, b in struct.iter_unpack("<hh", payload):
                left += a * a
                right += b * b
                level = max(abs(a), abs(b))
                peak = max(peak, level)
                nonzero += level > 0
                clipped += level >= 32767
        time.sleep(0.1)
    if frames < 16000:
        raise RuntimeError("Too few frames from the private desktop demo mixer.")
    if nonzero < 640:
        raise RuntimeError(
            "PCM clock advanced without sustained signal. Launch demo with AURORA_DEMO_WIND=5,-1,fly."
        )
    if d.status().get("instance") != instance:
        raise RuntimeError("Desktop demo changed during the test.")
    rms = [round(math.sqrt(power / frames) / 32768, 6) for power in (left, right)]
    print(
        "PASS desktop demo 32 kHz PCM16LE stereo",
        frames,
        "frames",
        nonzero,
        "nonzero",
        "peak",
        peak,
        "clipped",
        clipped,
        "rms",
        rms,
    )


if __name__ == "__main__":
    check()
