# Cypher quick-start

Cypher Viewer v0.1.0 is the initial release of the automation-first Second Life MCP client. It provides a native viewer, a local MCP server and an offline LSL compiler.

## Install or upgrade on Windows

1. Download `Cypher-Setup.exe` from [Cypher releases](https://github.com/CypherViewer/Cypher/releases) and run it. The default installation is `%LOCALAPPDATA%\Programs\Cypher`.
2. Start Cypher from the Start menu. The shortcut enables MCP access for that session. Alternatively launch the viewer from the MCP server as shown below.
3. Restart Codex or open a new session so it picks up the installed local server, named `cypher`. If automatic registration was unavailable, use the fallback below.

To upgrade, close the running viewer and run the new installer using the same installation directory. Settings, saved accounts, credentials, caches and logs are stored separately from the program. Cypher has its own profile, independent of Aurora Viewer. The installer retains the previous program installation as a backup when replacing it. Signed updates are available through Preferences › Language and updates. See [Updates](UPDATES.md) for details.

### Register Codex manually if needed

In PowerShell, run this from the Windows account that installed Cypher and then start a new Codex session.

```powershell
$cypherMcp = Join-Path $env:LOCALAPPDATA 'Programs\Cypher\cypher-mcp.exe'
codex mcp add cypher -- $cypherMcp
codex mcp list
```

The installer registers `cypher` automatically when it finds the Codex CLI. It preserves existing MCP servers and accepts an existing matching registration. If the name `cypher` already points to another command, it leaves that entry intact. Inspect it with `codex mcp get cypher` and resolve the conflict before registering the installed sidecar. If Codex is unavailable, installation continues with a warning.

The installation also contains `codex-mcp.toml` and `mcp.json` for manual configuration. Merge the relevant server entry into the MCP client's configuration, preserving existing servers. For a custom installation folder, substitute its actual path. These guides are installed in the `docs` folder, where they are also available offline.

## Try it without logging in

Ask your agent:

> Use Cypher MCP to launch the offline demo. Wait for the viewer to become available, check its status, report the location and take a world snapshot. Close the demo when finished.

The agent should call `viewer_launch` with `{"demo": true}`, poll `viewer_list`, then use `viewer_status`, `world_location`, `camera_snapshot` and `viewer_shutdown`. The demo provides simulated inventory, terrain, objects and other test data; no grid login is needed. The built-in demo is also useful for verifying local viewer interactions and building workflows.

A direct executable fallback is available from PowerShell:

```powershell
$env:AURORA_DEMO = '1'
& (Join-Path $env:LOCALAPPDATA 'Programs\Cypher\cypher-viewer.exe') --mcp-api --title "Test Cypher quick-start"
Remove-Item Env:AURORA_DEMO
```

## Connect to Second Life

For the first use, sign in through Cypher's normal login screen and save your account details if you want future automated sessions. Credentials are handled by the viewer. With an existing saved account, `viewer_launch` with `{"login_saved": true}` requests login using the selected remembered account. MFA or a missing remembered password may need your attention. A launch without that option opens the normal login screen.

An example after login:

> Find my inventory items named "lamp", tell me where I am, and take a picture of the world.

This uses `viewer_status`, `inventory_search` with `{"query":"lamp","limit":20}`, `world_location` with `{}`, and `camera_snapshot` with `{"max_edge":1024}`.

## Work with scripts

The installed Tailslide compiler is available to the MCP server even if the viewer is closed. Ask:

> Write a small LSL script which says hello when touched, then compile it offline using Cypher's LSL compiler and report the results.

See [Tailslide help](TAILSLIDE.md) for the exact tool arguments, CLI commands and limits. In-world script deployment and runtime verification use the viewer’s MCP script tools in a real session.

## Check a connection independently

```powershell
$cypherMcp = Join-Path $env:LOCALAPPDATA 'Programs\Cypher\cypher-mcp.exe'
& $cypherMcp --diagnose
```

A running viewer with MCP access should be found automatically. If it is unavailable, start Cypher with `--mcp-api` or enable Local assistant access in Preferences › Privacy. For several viewers, choose the intended profile with `viewer_select`. See [MCP help](MCP.md) for details, examples, capability groups and troubleshooting.

Report reproducible problems using [GitHub Issues](https://github.com/CypherViewer/Cypher/issues/new/choose).
