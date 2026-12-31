# Cypher quick-start

Run Cypher Viewer on your PC, open a persistent avatar hosted elsewhere, or do both. Local AI tools are optional.

## Install or upgrade on Windows

1. Run `Cypher-Setup.exe` from [Cypher releases](https://github.com/CypherViewer/Cypher/releases). Setup installs per user in `%LOCALAPPDATA%\Programs\Cypher`. Component selection requires a setup build with the **Choose Cypher components** screen.
2. Select the components below and choose **Install**. For a remote connection alone, clear the Viewer checkbox and select **Cypher Connect**.
3. Use **Cypher Viewer** or **Cypher Connect** in the Start menu. If you registered MCP, restart Codex or open a new session to pick up the `cypher` server.

| Choice | Behaviour |
|---|---|
| Cypher Viewer | Runs the desktop viewer locally. Without the AI tools, the shortcut respects the viewer's saved Local assistant setting. |
| Include local AI tools | Adds the Cypher MCP server and offline compilers for LSL and SLua. The Viewer shortcut enables local MCP access for that session. |
| Register Cypher with Codex | Asks the Codex CLI to register the local server. Leave this clear for a different MCP client or a manually managed configuration. |
| Cypher Connect | Saves an Internet shortcut to your existing Cypher Web dashboard. The default browser handles sign-in. This choice alone keeps an existing desktop installation unchanged. |

Connect accepts a root HTTPS address such as `https://cypher.home.arpa:8443/`. Keep credentials, pairing links, query strings and paths out of this field. You need an existing reachable host with a trusted HTTPS certificate. The shortcut requires no Python runtime. Set up the persistent host separately on Debian using the host guide in the source distribution (`crates/cypher-headless/README.md`). Opening a remote dashboard leaves local MCP connected to the local viewer.

Close the running viewer before upgrading. Setup keeps the previous installation as a backup and preserves an existing Connect shortcut when upgrading Viewer alone. Clearing **Include local AI tools** during a Viewer upgrade removes the tools from the new installation, leaving any Codex entries and saved viewer permissions unchanged. Check **Preferences > Privacy** if you want to turn off Local assistant access. Settings, saved accounts, credentials, caches and logs live in Cypher's own profile, independent of Aurora Viewer. See [Updates](UPDATES.md) for signed updates.

### Register Codex manually if needed

In PowerShell, run this from the Windows account that installed Cypher and then start a new Codex session.

```powershell
$cypherMcp = Join-Path $env:LOCALAPPDATA 'Programs\Cypher\cypher-mcp.exe'
codex mcp add cypher -- $cypherMcp
codex mcp list
```

If registration is selected, setup registers `cypher` when it finds the Codex CLI. It preserves existing MCP servers and accepts an existing matching registration. If the name `cypher` already points to another command, it leaves that entry intact. Inspect it with `codex mcp get cypher` and resolve the conflict before registering the installed sidecar. If Codex is unavailable, installation continues with a warning.

The AI tools installation also contains `codex-mcp.toml` and `mcp.json` for manual configuration. Merge the relevant server entry into the MCP client's configuration, preserving existing servers. For a custom installation folder, substitute its actual path. These guides are installed in the `docs` folder, where they are also available offline.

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

For Second Life Lua, use [`lua_compile`](MCP.md#compile-lua-for-second-life) to check SLua offline. Preview and save an existing SLua script with `language` set to `slua`.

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
