"""One reversible MCP surface change on the first offline plaza panel."""

from math import dist
from uuid import UUID, uuid4

# demo.rs::prim and alpha_panels. Never choose objects from discovery.
_PANEL = str(UUID(int=(0xA0E0 << 112) | 120))


def check_face(tool, status, instance, session):
    def verify():
        state = status()
        if (
            not __debug__
            or not instance
            or state.get("instance") != instance
            or state.get("desktop") is not True
            or state.get("demo") is not True
        ):
            raise RuntimeError("Requires the original isolated desktop demo.")
        current = tool("viewer_status")
        if (
            not session
            or current.get("session") != "demo"
            or current.get("viewer_session") != session
        ):
            raise RuntimeError("Refusing to change a different viewer session.")

    def read():
        verify()
        row = tool("build_object_get", object_id=_PANEL, permissions=True)
        assert row["object_id"] == row["root_id"] == _PANEL and row["prim_ids"] == [
            _PANEL
        ]
        assert row["revision"] and row["owner"]["modify"] and row["may_move"]
        assert not row["physical"] and "attachment_point" not in row
        assert dist(row["scale"], [0.06, 1.8, 1.8]) < 0.001
        assert row["face_count"] == len(row["faces"]) == 6
        assert [face["face"] for face in row["faces"]] == list(range(6))
        assert not row["faces"][0]["pbr_material"]
        return row

    def matches(actual, expected):
        # Both RGBA and glow are quantized to eight bits in the simulator.
        return (
            actual["fullbright"] is expected["fullbright"]
            and abs(actual["glow"] - expected["glow"]) <= 0.5 / 255 + 1e-6
            and all(
                abs(a - b) <= 0.5 / 255 + 1e-6
                for a, b in zip(actual["color"], expected["color"], strict=True)
            )
        )

    def edit(row, values):
        verify()
        result = tool(
            "build_object_surface",
            object_id=_PANEL,
            revision=row["revision"],
            face=0,
            client_request_id=str(uuid4()),
            color=values["color"],
            glow=values["glow"],
            fullbright=values["fullbright"],
        )
        assert result.get("done") is True, "Simulator did not confirm the panel change"

    initial = read()
    original = initial["faces"][0]
    patch = {
        "color": [31 / 255, 143 / 255, 85 / 255, 0.63],
        "glow": 0.1,
        "fullbright": not original["fullbright"],
    }
    try:
        edit(initial, patch)
        changed = read()
        assert matches(changed["faces"][0], patch)
        assert all(
            matches(now, was)
            for now, was in zip(changed["faces"][1:], initial["faces"][1:], strict=True)
        )
    finally:
        # A timeout is not a reason to resend. Restore only a verified
        # test change with a new revision from this same offline session.
        latest = read()
        if matches(latest["faces"][0], patch):
            edit(latest, original)
    restored = read()
    assert all(
        matches(now, was)
        for now, was in zip(restored["faces"], initial["faces"], strict=True)
    )
    print(
        "PASS hosted MCP face tint, opacity, Fullbright and glow, untouched neighbours and restoration"
    )
