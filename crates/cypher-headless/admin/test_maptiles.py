"""Offline checks for map access and tile caching."""

import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

import maptiles
from aiohttp import web


class MapTiles(unittest.IsolatedAsyncioTestCase):
    async def test_private_and_bounded(self):
        app = web.Application()
        lifespan = maptiles.lifecycle(app)
        await anext(lifespan)

        # Python 3.11 does not identify an async generator's built-in
        # aclose as a coroutine function in IsolatedAsyncioTestCase.
        async def cleanup():
            await lifespan.aclose()
            self.assertTrue(app[maptiles._CLIENT].closed)

        self.addAsyncCleanup(cleanup)
        client = app[maptiles._CLIENT]
        maptiles._cache.clear()
        fleet = SimpleNamespace(
            status={"demo": {"instance": "current", "phase": "in_world"}}
        )
        payload = {"name": "demo", "instance": "current", "x": 12, "y": 35}
        with patch.object(
            maptiles, "_read", new=AsyncMock(return_value=b"image")
        ) as read:
            for invalid in (
                {"name": "unknown"},
                {"instance": "old"},
                {"name": []},
                {"instance": None},
            ):
                with self.assertRaises(web.HTTPForbidden):
                    await maptiles.tile(payload | invalid, fleet, app)
            for invalid in (
                {"level": 0},
                {"level": 9},
                {"level": False},
                {"level": "2"},
                {"level": 8},  # misaligned coordinates
                {"x": -1},
                {"y": 65536},
                {"x": True},
                {"x": "http://example.invalid"},
            ):
                with self.assertRaises(web.HTTPBadRequest):
                    await maptiles.tile(payload | invalid, fleet, app)
            read.assert_not_called()
            for _ in range(2):
                response = await maptiles.tile(payload, fleet, app)
                self.assertEqual(response.body, b"image")
                self.assertEqual(response.content_type, "image/jpeg")
            read.assert_awaited_once_with(client, 12, 35, 1)
            coarse = payload | {"x": 1024, "y": 1152}
            await maptiles.tile(coarse, fleet, app)
            for _ in range(2):
                await maptiles.tile(coarse | {"level": 8}, fleet, app)
            read.assert_awaited_with(client, 1024, 1152, 8)
            self.assertEqual(read.await_count, 3)
            read.side_effect = [TimeoutError(), b"retried"]
            with self.assertRaises(web.HTTPServiceUnavailable):
                await maptiles.tile(payload | {"x": 13}, fleet, app)
            response = await maptiles.tile(payload | {"x": 13}, fleet, app)
            self.assertEqual(response.body, b"retried")
            fleet.status["demo"]["phase"] = "offline"
            with self.assertRaises(web.HTTPForbidden):
                await maptiles.tile(payload, fleet, app)


if __name__ == "__main__":
    unittest.main()
