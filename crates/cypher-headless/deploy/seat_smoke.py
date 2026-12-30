"""Exercise the pinned demo viewer's targeted seat controls over MCP."""

import time
from uuid import UUID, uuid4

# demo.rs::prim and alpha_panels, default offline plaza only.
_SEAT, _OTHER = (str(UUID(int=(0xA0E0 << 112) | i)) for i in (120, 121))


def check_seat(tool):
    """Requires a caller already bound to one isolated demo login."""
    session = tool("viewer_status").get("viewer_session")

    def verify():
        current = tool("viewer_status")
        if (
            not __debug__
            or not session
            or current.get("session") != "demo"
            or current.get("viewer_session") != session
            or current.get("capabilities", {}).get("navigation", 0) < 3
        ):
            raise RuntimeError("Requires the original demo login with navigation v3.")

    def observe():
        verify()
        state = tool("navigation_status")
        if state["active"] or state["native_movement"] or state["teleporting"]:
            raise RuntimeError("Refusing to interrupt movement in the demo.")
        return state["sitting"], state["seat_object_id"], state["seat_root_id"]

    def control(action, target, deny=False):
        verify()
        result = tool(
            "navigation_control",
            action=action,
            object_id=target,
            client_request_id=str(uuid4()),
            deny=deny,
        )
        if not deny:
            assert result["submitted"] is True, "Seat control was not submitted"

    def wait_for(expected):
        deadline = time.monotonic() + 8
        while observe() != expected:
            if time.monotonic() >= deadline:
                raise RuntimeError("Timed out waiting for the demo seat to change.")
            time.sleep(0.2)

    standing = (False, None, None)
    seated = (True, _SEAT, _SEAT)
    if observe() != standing:
        raise RuntimeError("Refusing to release a pre-existing seat.")
    control("sit", _SEAT)
    wait_for(seated)
    try:
        control("stand", _OTHER, deny=True)
    finally:
        # Never release a different seat or a different session, even on error.
        if observe() != seated:
            raise RuntimeError("The seat changed after a mismatched stand.")
        control("unsit", _SEAT)
    wait_for(standing)
    print("PASS demo sit, confirmed seat and root, mismatched stand refused, unsit")
