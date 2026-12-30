"""Exercise lua_compile in a real stdio sidecar with no viewer or script execution."""

import json
import subprocess
import sys
from pathlib import Path


def smoke(exe):
    def call(i, args):
        return {
            "jsonrpc": "2.0",
            "id": i,
            "method": "tools/call",
            "params": {"name": "lua_compile", "arguments": args},
        }

    messages = [
        {"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}},
        call(
            2,
            {
                "source": 'local a: number = 41\nerror("must never execute")\nreturn a + 1'
            },
        ),
        call(3, {"source": "local a = 1\nlocal bad = )"}),
        call(4, {"source": "return 1", "path": "untrusted"}),
        call(5, {"source": "return 1\0"}),
    ]
    wire = "".join(json.dumps(row) + "\n" for row in messages)
    result = subprocess.run(
        [str(exe)],
        input=wire,
        timeout=35,
        capture_output=True,
        text=True,
        encoding="utf8",
        check=True,
    )
    tools, valid, invalid, path, nul = [
        json.loads(row)["result"] for row in result.stdout.splitlines()
    ]
    assert "lua_compile" in {entry["name"] for entry in tools["tools"]}
    assert not valid["isError"], valid["content"][0]["text"].partition(":")[0]
    info = valid["structuredContent"]
    assert info["compiled"] and info["artifact_bytes"] > 0 and not info["errors"]
    assert not info["runtime_tested"] and not info["grid_verified"]
    report = invalid["structuredContent"]
    assert not report["compiled"] and report["errors"] and not report["artifact_bytes"]
    assert "(2," in report["diagnostics"][0]
    assert path["isError"] and nul["isError"]
    print(
        "PASS offline Luau compilation, typed source, syntax error on line 2, rejected path and NUL,",
        len(tools["tools"]),
        "tools",
    )


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions.")
    smoke(Path(sys.argv[1]).resolve(strict=True))
