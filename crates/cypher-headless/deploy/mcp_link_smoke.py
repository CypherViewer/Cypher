"""Check a built cypher-mcp catalogue offline. No tools are called."""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def fields(obj, **expected):
    for key, value in expected.items():
        require(obj.get(key) == value, f"Expected {key} = {value!r}")


def catalogue(executable):
    hello = {
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "Cypher link smoke test", "version": "1"},
    }
    methods = [("initialize", hello), ("tools/list", {})]
    requests = "".join(
        json.dumps({"jsonrpc": "2.0", "id": i, "method": name, "params": params}) + "\n"
        for i, (name, params) in enumerate(methods, 1)
    )
    # Even a busy development machine should appear to have no viewers.
    with tempfile.TemporaryDirectory() as empty:
        run = subprocess.run(
            [str(executable.resolve(strict=True)), "--discovery", empty],
            input=requests,
            check=False,
            capture_output=True,
            encoding="utf-8",
            timeout=15,
        )
    require(run.returncode == 0, f"cypher-mcp exited with status {run.returncode}")
    lines = run.stdout.splitlines()
    require(len(lines) == 2, "Expected two JSON-RPC replies")
    results = []
    for i, line in enumerate(lines, 1):
        reply = json.loads(line)
        fields(reply, jsonrpc="2.0", id=i)
        require("error" not in reply, f"Failed {methods[i - 1][0]}")
        results.append(reply["result"])
    return results


def check(executable):
    initialized, listing = catalogue(executable)
    require("tools" in initialized["capabilities"], "No tools capability")
    tools = {t["name"]: t for t in listing["tools"]}
    require(len(tools) == len(listing["tools"]), "Duplicate tool names")
    read = "build_object_get"
    link = "build_object_link"
    unlink = "build_object_unlink"
    edit = "build_object_edit"
    missing = sorted({read, link, unlink, edit} - tools.keys())
    require(not missing, "Missing MCP tools: " + ", ".join(missing))
    for token in (link, unlink, edit, "permissions=true", "all=true"):
        require(token in initialized["instructions"], f"Missing hint {token}")
    fields(tools[read]["annotations"], readOnlyHint=True)
    fields(tools[read]["inputSchema"]["properties"]["permissions"], type="boolean")

    for name, extra in [(link, {"children"}), (unlink, set()), (edit, {"action"})]:
        fields(tools[name]["annotations"], readOnlyHint=False, destructiveHint=True)
        schema = tools[name]["inputSchema"]
        fields(schema, type="object", additionalProperties=False)
        props = schema["properties"]
        ids = {"object_id", "revision", "client_request_id"}
        require(set(schema["required"]) == ids | extra, f"{name} required fields")
        for key in ids:
            fields(props[key], type="string")
        revision = props["revision"]
        require("permissions=true" in revision["description"], f"{name} revision")

        group = props["children"]
        fields(group, type="array", minItems=1, maxItems=255, uniqueItems=True)
        child = group["items"]
        fields(child, type="object", additionalProperties=False)
        pair = {"object_id", "revision"}
        require(set(child["required"]) == pair, f"{name} child identity")
        fields(child["properties"], revision=revision)
        fields(child["properties"]["object_id"], type="string")
        if name == link:
            require("all" not in props, "Link must not accept all")
        else:
            fields(props["all"], type="boolean", enum=[True])
            forbidden = set(schema["not"]["required"])
            require(forbidden == {"children", "all"}, f"{name} mixed selectors")
    actions = tools[edit]["inputSchema"]["properties"]["action"]["enum"]
    require({"link", "unlink"}.issubset(actions), "Legacy edit actions missing")
    print("PASS offline MCP link, unlink and compatible edit schemas")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path, help="Path to cypher-mcp(.exe)")
    try:
        check(parser.parse_args().executable)
    except (
        ValueError,
        KeyError,
        TypeError,
        AttributeError,
        OSError,
        subprocess.TimeoutExpired,
    ) as error:
        parser.exit(1, f"FAIL {error}\n")
