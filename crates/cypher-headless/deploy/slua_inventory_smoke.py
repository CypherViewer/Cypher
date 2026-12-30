"""Test SLua saves against the private AURORA_DEMO_SCRIPTS=mcp-lua item."""

import time
from uuid import UUID, uuid4


def check_inventory(tool):
    session = tool("viewer_status").get("viewer_session")
    item = str(UUID(int=8102))

    def verify():
        current = tool("viewer_status")
        if (
            not __debug__
            or not session
            or current.get("session") != "demo"
            or current.get("viewer_session") != session
            or current.get("capabilities", {}).get("content", 0) < 2
        ):
            raise RuntimeError("Expected one pinned offline viewer with content v2.")

    def read():
        verify()
        return tool("inventory_content_get", item_id=item)

    def save(snapshot, text):
        verify()
        args = {
            "item_id": item,
            "text": text,
            "snapshot_hash": snapshot["snapshot_hash"],
            "language": "slua",
            "compiler": "luau",
        }
        preview = tool("inventory_content_preview", **args)
        assert preview["compiler"] == "luau" and preview["language"] == "slua"
        verify()
        receipt = tool(
            "inventory_save_compile_script", **args, client_request_id=str(uuid4())
        )
        assert receipt["source_saved"] and receipt["compile_checked"]
        assert receipt["compiler"] == "luau" and receipt["language"] == "slua"
        return receipt

    # The viewer initializes this fixture at frame 280. No writes before it
    # confirms both the language and the exact synthetic source.
    deadline = time.monotonic() + 40
    while True:
        try:
            original = read()
        except (RuntimeError, SystemExit) as exc:
            # The hosted and desktop harnesses format missing-item errors
            # differently. Retry only this read of the synthetic fixture.
            if (
                str(exc)
                not in {
                    "Failed inventory_content_get not_found",
                    "FAIL inventory_content_get (not_found)",
                }
                or time.monotonic() >= deadline
            ):
                raise
            time.sleep(1)
            continue
        if original.get("language") == "slua":
            break
        if time.monotonic() >= deadline:
            raise RuntimeError("Start the demo with AURORA_DEMO_SCRIPTS=mcp-lua")
        time.sleep(1)
    assert original["editable"] and original["compiler"] == "luau"
    text = original["text"]
    assert text.startswith("-- A Lua script: saved for the Luau VM")
    verify()
    tool(
        "inventory_content_preview",
        item_id=item,
        text=text,
        language="lsl",
        snapshot_hash=original["snapshot_hash"],
        deny=True,
    )
    bad = "local n: number = 42\nlocal oops = )"
    failed = save(original, bad)
    try:
        assert not failed["compiled"] and failed["errors"][0]["line"] == 2
    finally:
        verify()
        restored = save(failed, text)
        assert restored["compiled"] and not restored["errors"]
    assert read()["text"] == text
    print(
        "PASS inventory SLua preview, wrong language rejected, saved syntax error on line 2, recompile and restore"
    )
