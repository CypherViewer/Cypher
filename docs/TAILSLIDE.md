# Offline LSL compiler (Tailslide)

Cypher includes [Tailslide](https://github.com/secondlife/tailslide), the open-source LSL compiler from Second Life, pinned to upstream commit [`f950e066863f215c2d22c66fc9498b12d4387b7f`](https://github.com/secondlife/tailslide/commit/f950e066863f215c2d22c66fc9498b12d4387b7f). The upstream project identifies this build as 0.1dev and distributes it under MIT with additional third-party notices.

The installed MCP server can compile LSL locally without starting the viewer, entering demo mode or logging in. There is no grid upload fee for a local compile.

## Compile using MCP

Call `lsl_compile` with `source` containing raw LSL and optional `target` (`mono`, the default, or `lso`). Results report whether compilation succeeded, diagnostics and artifact metadata.

For example:

```json
{
  "source": "default { touch_start(integer count) { llOwnerSay(\"Hello from Cypher\"); } }",
  "target": "mono"
}
```

Ask an agent to fix diagnostics and recompile until the result succeeds. The compiler can analyze source before LSL is placed in inventory or an object. For a complete product, follow the [Cypher MCP deployment and testing workflow](MCP.md#build-deploy-and-test-an-object).

## Compile from the command line

On Windows, Tailslide is installed beside `cypher-mcp.exe`. You may also run its own help directly.

```powershell
$tailslide = Join-Path $env:LOCALAPPDATA 'Programs\Cypher\tailslide.exe'
& $tailslide --help
& $tailslide --lint .\script.lsl
& $tailslide --lint --mono-compile .\script.il .\script.lsl
& $tailslide --lint --lso-compile .\script.lso .\script.lsl
```

`--lint` reports static issues. `--mono-compile` produces Mono intermediate language (`.il`), while `--lso-compile` produces LSO bytecode. Compiler diagnostics may reference source positions. These generated files are local development artifacts.

## What compilation verifies

Tailslide parses LSL and checks the compiler's syntax and semantic rules. Its local Mono output is intermediate language rather than a final managed assembly. The bundled compiler does not provide an offline Second Life simulator runtime. Real compilation and execution in-world are still needed to validate the current grid compiler, permissions, events, messaging, persistence and interactions with other objects or avatars.

Tailslide's CLI help and source repository describe its own supported options. Cypher's [MCP help](MCP.md) covers deploying, compiling on the grid and testing running scripts.
