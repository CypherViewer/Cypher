"""Private dashboard proxy for the viewer's public Second Life map layer.

Only the fixed public map endpoint is used. Never follow a redirect, accept
a URL, use worker credentials or open the viewer cache. The operator must
already have an authenticated session with the indicated worker.
"""

import asyncio
import time
from collections import OrderedDict

from aiohttp import (
    ClientError,
    ClientSession,
    ClientTimeout,
    DummyCookieJar,
    TCPConnector,
    web,
)

# Same public default as grids::map_server and ui::map_tiles::fetch.
BASE = "https://map.secondlife.com/"
LIMIT = 192 * 1024
CACHE_LIMIT = 512
_CLIENT = web.AppKey("public_map", ClientSession)
_SLOTS = web.AppKey("tile_slots", asyncio.Semaphore)
_cache: OrderedDict[tuple[int, int, int], tuple[float, bytes]] = OrderedDict()


async def lifecycle(app):
    """Reuse the four connections across the whole globe, without cookies."""
    app[_SLOTS] = asyncio.Semaphore(4)
    async with ClientSession(
        timeout=ClientTimeout(total=6),
        auto_decompress=False,
        cookie_jar=DummyCookieJar(),
        connector=TCPConnector(limit=4),
    ) as client:
        app[_CLIENT] = client
        yield


async def _read(client: ClientSession, x: int, y: int, level: int) -> bytes:
    async with client.get(
        f"{BASE}map-{level}-{x}-{y}-objects.jpg",
        allow_redirects=False,
        headers={"Accept": "image/jpeg", "Accept-Encoding": "identity"},
    ) as response:
        if response.status >= 500 or response.status in (408, 429):
            raise web.HTTPServiceUnavailable()
        if response.status != 200 or response.content_type != "image/jpeg":
            return b""
        if response.content_length is not None and response.content_length > LIMIT:
            return b""
        data = bytearray()
        async for chunk in response.content.iter_chunked(8192):
            if len(data) + len(chunk) > LIMIT:
                return b""
            data.extend(chunk)
        return bytes(data) if data.startswith(b"\xff\xd8\xff") else b""


async def tile(body, fleet, app):
    name = body.get("name")
    state = fleet.status.get(name) if isinstance(name, str) else None
    if (
        not state
        or state.get("phase") != "in_world"
        or not state.get("instance")
        or state.get("instance") != body.get("instance")
    ):
        raise web.HTTPForbidden()
    x, y = body.get("x"), body.get("y")
    if any(type(v) is not int or not 0 <= v <= 65535 for v in (x, y)):
        raise web.HTTPBadRequest()
    # ui/map_tiles.rs: the eight native levels use the southwest grid
    # corner of a 2**(level-1) square. Do not forward arbitrary URL parts.
    level = body.get("level", 1)
    if type(level) is not int or not 1 <= level <= 8:
        raise web.HTTPBadRequest()
    size = 1 << (level - 1)
    if x % size or y % size:
        raise web.HTTPBadRequest()
    key = level, x, y
    async with app[_SLOTS]:
        expiry, image = _cache.pop(key, (0, b""))
        if expiry <= time.monotonic():
            try:
                image = await _read(app[_CLIENT], x, y, level)
            except (ClientError, TimeoutError) as exc:
                raise web.HTTPServiceUnavailable() from exc
            expiry = time.monotonic() + (300 if image else 30)
        _cache[key] = (expiry, image)
        if len(_cache) > CACHE_LIMIT:
            _cache.popitem(last=False)
    if not image:
        return web.Response(status=204)
    return web.Response(
        body=image,
        content_type="image/jpeg",
        headers={"Cache-Control": "private, no-store"},
    )
