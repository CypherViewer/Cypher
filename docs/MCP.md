# Cypher MCP help

Cypher uses a local stdio MCP server (`cypher-mcp`) that discovers the authenticated native viewer bridge on loopback. The server's `tools/list` method is the authoritative source for the installed version's tool descriptions and JSON schemas. Agent clients normally read those schemas automatically.

See the [quick-start](QUICKSTART.md) for installation, Codex setup and basic usage, and [Tailslide help](TAILSLIDE.md) for offline LSL compilation.

## Choose a connection

Use separate names for each MCP connection. Opening Cypher Web in a browser leaves the selected MCP target unchanged.

### Windows viewer on this computer

Install **Cypher Viewer** with **Include local AI tools**, then open it from the Start menu. If setup did not register `cypher` and the name is unused, run the following in PowerShell.

```powershell
$sidecar = Join-Path $env:LOCALAPPDATA 'Programs\Cypher\cypher-mcp.exe'
codex mcp add cypher -- $sidecar
& $sidecar --diagnose
```

### Persistent desktop profile over SSH

Enable this only for a trusted operator. The hosted viewer starts with autonomous assistant permissions. Calls can change inventory, world objects and uploaded assets. File paths refer to the host. Keep its viewer bridge private.

On Debian, use the service account and the source tree matching the installed worker. The example assumes the worker, desktop dependencies and dashboard are already installed. Replace `main` consistently for another profile.

```sh
cargo build --locked -p aurora-viewer -p folderstorm-mcp --features cypher-host
python3 scripts/prepare-luau.py
installer=crates/cypher-headless/deploy/install_components.py
python3 "$installer" --bin-dir target/debug --profile main --desktop --assistant --luau-dir target/luau
```

Review the preview. If it calls for `--update-shared`, review the other profiles first and add that flag to the install command. The restart logs out the avatar. Check Cypher Web afterwards and sign back in if automatic login is off.

```sh
python3 "$installer" --bin-dir target/debug --profile main --desktop --assistant --luau-dir target/luau --apply &&
systemctl --user daemon-reload &&
~/.local/bin/cypher-restart-viewer main
```

On the client computer, replace `cypher-host` with an SSH alias for the service account. Verify it works without a password prompt first. Register the connection under an unused name.

```powershell
ssh -T -o BatchMode=yes cypher-host true
if ($LASTEXITCODE -ne 0) { throw 'Check your SSH configuration before continuing.' }
codex mcp add cypher-host-main -- ssh -T -o BatchMode=yes cypher-host '~/.local/bin/cypher-host-mcp' main
codex mcp list
```

For other MCP clients, use `ssh` as the stdio command with the same arguments. The supervisor owns login and shutdown. Hosted access is unavailable while RLVa is enabled. To remove the profile's opt-in, run `python3 crates/cypher-headless/deploy/install_components.py --profile main --disable-assistant --apply` on Debian and repeat the reload and restart steps.

### Check the target before making changes

Start a new client session. Ask it to call `viewer_list {}` and `viewer_status {}` on the intended connection. Check the character when Read access permits, the login state and the matching `viewer_session`. Repeat after a reconnect. If the avatar is unexpected, stop and check the selected connection.

| Connection | Distinguishing tools |
| --- | --- |
| Local `cypher` | `viewer_launch`, `viewer_select` and `lsl_compile` |
| Hosted `cypher-host-main` | `viewer_routes` and `viewer_window_open` for one profile. A visible browser on that profile can collect window requests for ten seconds. |
| Basic `cypher-headless main mcp` | Only `status`, `folders`, `chat`, `walk` and `stop`. Use `status` to check the session. |

## Capability groups

| Area | Representative MCP tools |
| --- | --- |
| Viewer lifecycle and routing | `viewer_launch`, `viewer_status`, `viewer_list`, `viewer_select`, `viewer_shutdown` |
| Native display | `viewer_windows`, `viewer_window_open`, `viewer_preferences_get`, `viewer_preferences_set` |
| Persistent host | `viewer_routes` in hosted mode |
| Inventory | `inventory_search`, `inventory_list_folder`, `inventory_get_many`, `inventory_create_item`, `inventory_create_folder`, `inventory_rename`, `inventory_move`, `inventory_copy`, `inventory_link`, `inventory_trash`, `inventory_restore` |
| Batch work and operation receipts | `inventory_preview_batch_rename`, `inventory_preview_batch_move`, `inventory_execute_plan`, `assistant_operation_status`, `assistant_operation_cancel` |
| Appearance | `outfits_list`, `outfit_wear`, `items_wear`, `items_take_off`, `worn_items`, `wait_for_bake` |
| Camera, poses and gestures | `camera_get`, `camera_preset`, `camera_shot`, `camera_snapshot`, `camera_reset`, `pose_start`, `pose_update`, `pose_save`, `gesture_play` |
| World and navigation | `world_location`, `world_parcel`, `world_nearby_objects`, `world_nearby_avatars`, `navigation_move_to`, `navigation_flying_set`, `navigation_teleport`, `navigation_status`, `navigation_stop` |
| Build | `build_rez_primitive`, `build_rez_inventory`, `object_rez_identify`, `build_object_get`, `build_property_catalogue`, `build_object_inspect`, `build_object_edit`, `build_object_link`, `build_object_unlink`, `build_object_transform`, `build_object_shape`, `build_object_surface`, `build_object_material`, `object_take`, `object_take_copy` |
| Recording | `recording_capabilities`, `recording_create`, `recording_start`, `recording_update`, `recording_status`, `recording_query`, `recording_mark`, `recording_events`, `recording_stop`, `recording_list`, `recording_delete` ([recording guide](MCP_RECORDING.md)) |
| Contents and next-owner permissions | `object_contents_list`, `object_contents_put`, `object_contents_rename`, `object_contents_remove`, `inventory_permissions_get`, `inventory_next_owner_set`, `build_object_next_owner_set` |
| Notecards and scripts | `inventory_content_get`, `inventory_update_notecard`, `inventory_save_compile_script`, `object_script_create`, `object_script_get`, `object_script_preview`, `object_script_save_compile`, `object_script_status`, `object_script_set_running`, `object_script_reset` |
| Offline script compilers | `lua_compile`, `lsl_compile` |
| In-world script testing | `script_debug_poll`, `object_touch`, `object_dialog_list`, `object_dialog_reply`, `object_channel_send`, `script_test_begin`, `script_test_status`, `script_test_stop` |
| Uploads | `inventory_upload_preview`, `inventory_upload_execute`, `inventory_upload_status`, `inventory_upload_cancel`, `inventory_upload_mesh_preview`, `inventory_upload_mesh_review`, `inventory_snapshot_upload` |
| Session host | `host_characters`, `host_activate`, `host_background_mode`, `host_open_login`, `host_monitor`, `host_restart`, `host_logout`, `host_stop_managing` |

The `host_*` tools require the desktop session host. The Debian connector targets a single hosted viewer and excludes `host_*`, `viewer_launch`, `viewer_shutdown`, `viewer_dispatch`, `viewer_select` and `lsl_compile`. Use Cypher Web for the live viewport.

Nearby avatar observations include `display_name` and `username` when resolved
and permitted in People > Nearby. Pending or restricted identities are null.
The numbered labels still follow distance order on each call. Avatar IDs,
friend status and positions are omitted; RLV `@shownearby` refuses the list.

## Example tool calls

These examples use the MCP tool name followed by its JSON arguments. In a client such as Codex, describe the task to the agent, or use the client's tool interface.

| Tool | Arguments |
| --- | --- |
| `viewer_launch` | `{"demo":true}` |
| `viewer_list` | `{}` |
| `viewer_status` | `{}` |
| `inventory_search` | `{"query":"lamp","limit":20}` |
| `inventory_list_folder` | `{}` |
| `world_location` | `{}` |
| `camera_preset` | `{"preset":"full_body"}` |
| `camera_snapshot` | `{"max_edge":1024,"format":"png"}` |
| `camera_reset` | `{}` |
| `viewer_shutdown` | `{}` |

### Sit on a specific object and stand up safely

Use `viewer_status` to verify the login and navigation capability v3. Select a loaded seat by UUID, in the current region and within 64 m. Use a fresh `client_request_id` for each action. Substitute actual IDs for the placeholders below.

1. Call `navigation_control` with `{"action":"sit","object_id":"<seat UUID>","client_request_id":"sit-01"}`.
2. Poll `navigation_status` until `sitting` is true and the target matches `seat_object_id` or `seat_root_id`. The simulator chooses the seat. A submitted request alone does not confirm the avatar sat down.
3. Call `navigation_control` with `{"action":"unsit","object_id":"<confirmed seat UUID>","client_request_id":"stand-01"}`. Poll until `sitting` is false.

A targeted `stand` accepts the same guard. A plain `stand` keeps its original untargeted behavior. The viewer checks the confirmed seat or its linkset root immediately before sending the simulator's untargeted stand command. A sibling prim, pending sit, unresolved seat or ground sit cannot satisfy this guard. A simulator-side change after dispatch can still race with the command.

### Compile Lua for Second Life

Use `lua_compile` on the desktop or hosted MCP connection. It compiles SLua source with the standalone Luau compiler. For example, pass `{"source":"local n: number = 42\nreturn n"}` with a JSON newline escape. A successful result includes `compiled` and `artifact_bytes`. Diagnostics use one-based line and column numbers. No code runs, uploads or persists. Grid APIs and simulator acceptance still require a grid compile. The offline source limit is 256 KiB.

To create a new SLua script directly inside an owned object in an SLua-enabled region, call `object_contents_list`, then `object_script_create` with its fresh snapshot, a unique name, `language: "slua"` and a new `client_request_id`. The script is created stopped. Read its returned task item using `object_script_get`, preview the source, and call `object_script_save_compile` with `running: true` when ready. Confirm execution with `object_script_status` or `script_debug_poll`. If creation is unconfirmed, inspect the contents and its receipt before doing anything else.

For an existing SLua item, use a full, current read and close its editor before saving. Copy and Modify permissions and the viewer's usual restrictions apply.

| Operation | Inventory | Inside a prim |
|---|---|---|
| Read | `inventory_content_get` | `object_contents_list`, then `object_script_get` |
| Review | `inventory_content_preview` | `object_script_preview` |
| Save and compile | `inventory_save_compile_script` | `object_script_save_compile` |

Check for `language: "slua"` and `editable: true` on the read. For both preview and save, pass `item_id`, the latest `snapshot_hash`, the complete `text` (up to 65,536 UTF-8 bytes) and `"language":"slua"`. The optional `compiler` must be `"luau"`. Also pass `object_id` for a prim. Supply a fresh `client_request_id` for each save. For an object script, choose `running` deliberately. The default is stopped and recompiling resets script state. The Experience association is preserved.

Check `source_saved`, `compile_checked`, `compiled` and `errors` separately. A failed compile can still have replaced the source. Read again after an uncertain outcome. LSL defaults to Mono and uses `lsl_compile` for offline checks. These tools preserve the existing source language.

### Build, deploy and test an object

1. Call `world_location` and `world_parcel` to find the avatar and suitable build land. Use explicit region coordinates and a fresh `client_request_id` with `build_rez_primitive`. The following is an example shape and coordinate format; choose a real permitted position close to the avatar.

   ```json
   {"shape":"cube","position":[128,128,25],"rotation":[0,0,0,1],"scale":[1,1,1],"client_request_id":"build-lamp-01"}
   ```

2. Inspect the operation result and candidate object IDs, verify which object was created, and record the selection with `object_rez_identify`. Read `build_object_get` for a current revision before making transform, surface or material changes.
3. Compile the LSL source locally with `lsl_compile`. For a new script in an object use `object_script_create` with the target's fresh contents snapshot; existing inventory scripts can be copied with `object_contents_put`. Read `object_script_get`, then pass the current snapshot/hash and source to `object_script_preview` and `object_script_save_compile` using the live tool schema. Verify both source-save and compile results. A successful source save alone does not prove compilation succeeded.
4. Verify running state with `object_script_status`. Use `script_debug_poll` to establish an output cursor, then exercise the object with `object_touch` or `object_channel_send`. Use `script_test_begin` and `script_test_status` for repeatable in-world tests. A `camera_snapshot` or `build_object_get` can verify the final visible result.

### Link or unlink groups of prims

Use these tools for rezzed objects you own and can move and modify. They
require both Read and Build permissions. Check `viewer_status` for
`capabilities.building` version 3 or later. The sidecar can list a tool
even when the selected viewer is older.

1. Find each prim's UUID with `world_nearby_objects`. Inspect its `root_id`
   and `prim_ids` using `build_object_get` with `permissions:true`. Repeat
   this read for **every UUID named in the change**, including the root
   when specified. Each prim needs its own revision from the same login,
   valid for 120 seconds.
2. Choose one of the calls below. Replace the placeholder IDs and revisions
   with the values from those reads and supply a new `client_request_id`.
3. Read the affected objects again to verify the resulting roots and
   membership. Refresh revisions before another edit. If the result is
   uncertain, check `assistant_operation_status` and inspect the scene
   before deciding what remains to be done.

**Join groups with `build_object_link`.** The destination `object_id`
stays the root. Each entry in `children` is a different independent root.
It can be a standalone prim or an existing linkset. The combined linkset
can contain up to 256 prims including the destination root. Region limits
can be lower.

```json
{"object_id":"ROOT","revision":"R1","children":[{"object_id":"ROOT_B","revision":"B1"},{"object_id":"ROOT_C","revision":"C1"}],"client_request_id":"join-01"}
```

**Detach prims with `build_object_unlink`.** Choose exactly one scope.

| Scope | Arguments |
| --- | --- |
| One child | `{"object_id":"CHILD","revision":"C2","client_request_id":"detach-01"}` |
| Selected children of the named root | `{"object_id":"ROOT","revision":"R2","children":[{"object_id":"CHILD_B","revision":"B2"},{"object_id":"CHILD_C","revision":"C2"}],"client_request_id":"detach-02"}` |
| Dissolve the entire linkset | `{"object_id":"ROOT","revision":"R2","all":true,"client_request_id":"dissolve-01"}` |

Never combine `children` with `all`, repeat a prim, or include the root
in its own children. A root alone cannot authorize a full unlink.

`build_object_edit` accepts the same arguments with `"action":"link"`
or `"action":"unlink"`. Use the named tools for new integrations.
Building version 2 supports only the original edit forms for linking
up to 15 standalone children to a standalone root or unlinking one child.

The repository includes two checks under `crates/cypher-headless/deploy`.
Run `python mcp_link_smoke.py <path-to-cypher-mcp>` to check the installed
catalogue without contacting a viewer. To exercise the commands, launch a
fresh default plaza with `AURORA_DEMO=1`, a private `CYPHER_MCP_DISCOVERY`
directory, `--mcp-api` and a dedicated profile. Run
`python mcp_link_demo_smoke.py <path-to-cypher-mcp> --pid <demo-pid> --discovery <directory>`.
It checks the pinned demo login, combines six panels into several linksets,
separates selected prims, then checks every original transform.

### Delete a rezzed object

Use one unoccupied, personally owned, movable, nonphysical root per request.
Read the root with `build_object_get` and `"permissions":true`, then submit
the fresh revision and a unique request ID.

```json
{"object_id":"ROOT","revision":"R1","action":"delete","client_request_id":"delete-01"}
```

Send these arguments to `build_object_edit`. Review the confirmation
in interactive mode. It sends the complete linkset to Trash, whereas
`object_take` returns it to an ordinary inventory folder. The command
returns `trash_folder_id`. A done result confirms disappearance of
the observed root and children from the regional scene. Independently
inspect the destination inventory to verify the item arrived. If the
result is pending or unconfirmed, consult `assistant_operation_status`
with the original request ID and inspect Trash before considering another
operation. The same request ID is safe to query or resubmit for its receipt.
Child-only requests, stale revisions and targets outside the allowed scope
are refused. Multiple roots and permanent purging are outside this command.

### Give inventory to another avatar

Resolve the recipient with `avatar_resolve` first and verify the account
name. Use `inventory_offer` with the exact recipient and item or folder UUIDs
plus a unique `client_request_id`. Copyable gifts retain their normal behavior.
If the inventory includes transferable no-copy originals, the default offer
is refused with a warning identifying its recipient. After confirming the
possible permanent loss of those originals, submit a new request with
`"allow_no_copy":true`. Interactive mode displays the loss warning and
asks the resident before the send. Cancelling this confirmation leaves
their inventory unchanged. In autonomous mode the explicit flag is the
caller's confirmation.

Folders must be fully loaded, ordinary personal folders with all entries
eligible to give. Links, worn and protected entries, Trash, non-transferable
items, and folders exceeding the native offer size limit are refused.
Eligible mixed Copy and no-copy folders may be gifted to one resident.

A queued result only reports local dispatch. Match the transaction ID
in the recipient's `inventory_offers_list` with the kept entry in their
inventory and check the sender for removed originals. Consult
`assistant_operation_status` with the original request ID after an uncertain
response. The receipt remains unconfirmed while the offer is queued and
retains its transaction_id if the initial response was lost. An original
undergoing reconciliation is reported as
`checking_original`. Neither state proves recipient delivery. Do not
automatically retry; reconcile the original and recipient inventory first.

### Recover from failures

- Use returned object and inventory UUIDs, because names can be duplicated. Read fresh revisions and snapshots before changes that require them.
- For operations requiring a `client_request_id`, generate a new ID per intended operation. After an ambiguous result, consult the relevant status tool with the original ID rather than submitting the operation again. Rez, take, paid uploads and public actions have real effects.
- If the viewer logs out or changes accounts, bound calls return `session_changed`. Call `viewer_status` again and inspect the new session before continuing. If several local viewers are running, call `viewer_list` then use `viewer_select` with one `pid`, `profile` or `viewer_session` from its results.
- On an `unsupported` result, check the installed viewer and sidecar versions. Keep the executables from the same release together.

## Multiple local viewers

To open a specific saved account on the selected grid, call
`viewer_launch` with `{"login_saved":true,"account":"Example Resident"}`.
Use the exact saved username. The viewer handles credentials and any MFA
challenge. Check the returned viewer with `viewer_list` and `viewer_status`.

Several viewers can share the profile `main`. Select one by its
`viewer_session` for interactive calls. Use `viewer_dispatch` for concurrent
calls to separate logins. Each call stays bound to its target and the
interactive selection stays in place. After a login changes, check the
new session and refresh object revisions before submitting any changes.

## Debug the MCP transport

`cypher-mcp --help` shows its supported command-line arguments. `--diagnose` tests discovery and the running viewer. `--profile main`, `--viewer-pid <pid>` and `--discovery <directory>` allow explicit selection when troubleshooting. Do not use profile and PID selectors together.

The discovery folder defaults to the Cypher settings folder (Windows `%APPDATA%\Cypher\CypherViewer\config`). `CYPHER_MCP_DISCOVERY` explicitly selects a separate discovery directory. Both the viewer and server must use the same override. The viewer writes per-process `cypher-mcp-<pid>.json` files with connection authentication data; keep these local and private.

A minimal PowerShell protocol smoke test lists the available tools without connecting to the grid or starting a viewer:

```powershell
$cypherMcp = Join-Path $env:LOCALAPPDATA 'Programs\Cypher\cypher-mcp.exe'
@(
    '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"Cypher smoke test","version":"1"}}}'
    '{"jsonrpc":"2.0","method":"notifications/initialized"}'
    '{"jsonrpc":"2.0","id":2,"method":"tools/list"}'
) | & $cypherMcp
```

## Limits

- Native object, inventory and asset permission checks, land permissions and grid restrictions apply. MCP execution itself does not use an interactive per-call approval prompt. Paid uploads require an available configured allowance.
- Inventory trash and restore are supported. Permanent inventory deletion, purge and emptying Trash are excluded from MCP. Removing an item's contents from an object can be permanent.
- The offline demo and local compiler are useful development tools. Simulation does not prove a script works in the grid's runtime. Validate products in-world under the relevant permissions, events and regional conditions.
- MCP currently focuses on the tools listed above. Features not exposed by a native MCP tool, full headless operation, and viewing another running avatar's live session remain areas for future development.

For versioned property discovery, selective batch reads and changes since a revision, see [MCP object property contract](MCP_PROPERTY_SCHEMA.md).

### Effective Build permissions

`build_object_get` reports `effective_rights` (simulator-provided per-agent root flags) and `action_permissions` (permission-level eligibility plus a reason). A personally owned no-mod object may be inspected. A non-owned object may be inspected and moved or have its surface edited only when the simulator grants the relevant effective permission, including delegated and group editing rights. Root translation/rotation can use Move without Modify; child transforms and scale require the native linked or stretch permissions. Name, description, surface and material changes require Modify. Link operations require effective linked-edit rights and fresh confirmed matching ownership across the named roots. Physical and worn editing have separate restrictions.

The action report is a permission-level check; the operation planner still validates its target, parameters, parcel, required revision, inventory/asset permissions and other restrictions before sending. Owner/base/next-owner masks are returned only for confirmed personal ownership of the selected prim. Contents, delete, take and permissions management retain their stricter personal-ownership rules. Move/Modify or Copy/Transfer flags do not authorize export or reveal protected asset identities. Revocation is rechecked at send and invalidates the affected revision.

For asynchronous, session-bound recordings, see [MCP local recording sessions](MCP_RECORDING.md).

### MCP activity and cancellation

Accepted automation draws a green perimeter gradient and a top-centre **MCP automation active** banner. Idle connections, viewer status and routine diagnostic polls do not keep the indicator visible. Long-running calls, script tests, scheduled and active recording sessions and held controls remain visible, including after an early operation receipt. Prepared recordings that have not started leave the viewport clear.

Select **Click here to cancel** to cancel the current automation generation. Queued requests from that generation are invalidated before they can reach the viewer. Assistant-owned movement and script runs stop, active recordings finalize with their data preserved, camera work and other waiting calls (including recording queries) are refused, and the viewer attempts the native cancellation of an in-flight teleport. Previously committed grid changes may still settle and their receipts remain available. The MCP listener stays connected; a genuinely new operation can be submitted after cancellation. Manual camera, movement and other ordinary input remain available.


### Held movement and mouselook input

Navigation capability version 5 adds ordinary viewport pointer and LSL button capture to bounded in-world control. A
`navigation_control` action of `held_input` replaces the complete set of
automation-owned controls for 100 to 5000 milliseconds. Supply a new
`client_request_id` when renewing or replacing a lease.

```json
{"action":"held_input","keys":["forward","turn_left"],"duration_ms":1200,"client_request_id":"drive-1"}
```

Keys are `forward`, `back`, `turn_left`, `turn_right`, `strafe_left`,
`strafe_right`, `up`, `down`, `brake` and `mouse_left`. An empty list
releases the automation controls. For ordered inputs, use `input_sequence` with a
`steps` array of up to 32 `{ "keys": [...], "duration_ms": ... }` holds (30 s total).
`mouse_right` uses the native context menu and camera orbit drag in ordinary
view, or held zoom in mouselook. LSL has separate normal and mouselook left
button controls.
Empty steps are timed release intervals; missed steps expire rather than being
replayed after a delayed frame. Cancellation releases the entire sequence.
The status also exposes `last_release_reason` to distinguish timer expiry,
explicit release, physical input, focus loss and restricted camera or pointer.
Use `navigation_status.held_input` to
inspect the active lease and remaining milliseconds.

Controls follow the viewer's movement paths, including seated control
capture and native permissions. Brake is available where the ordinary
avatar brake is supported. Vehicle braking depends on the vehicle's
own captured controls. Mouse left works in ordinary viewport and mouselook
mode. In ordinary mode, `pointer_move` sets framebuffer pixel coordinates from
the upper-left corner; `navigation_status.pointer` reports the current pixel,
viewport dimensions and whether viewer UI covers the pointer. Viewer panels
retain priority. A held left click follows normal HUD/world picking, or sends
`CONTROL_LBUTTON` when a script captures it exclusively. Mouselook uses the
native `CONTROL_ML_LBUTTON` capture or world-touch path. `fire` taps the
currently captured script button once, in either mode. `navigation_status.script_buttons`
reports script capture and exclusive ownership for both modes. `mouse_delta` applies a
relative mouselook motion of up to 500 pixels in either axis. Positive
dx moves right, positive dy moves down, with the viewer's sensitivity.

```json
{"action":"mouse_delta","dx":50,"dy":-12,"client_request_id":"aim-1"}
```

The viewport Cancel control, manual movement or mouse buttons, loss of
focus, login change, access revocation, and lease expiry release held
inputs. An idle, empty nearby chat bar may retain focus during explicit MCP
movement. Physical typing, text composition, other focused text fields,
modal dialogs, menus and web/media input retain priority. No operating-system
keyboard or mouse events are generated.
On Windows, input eligibility also checks the native foreground window and
minimized state. The status reports this effective focus even if the window
event has not arrived yet. Analog movement axis values remain outside this
semantic digital input interface.

## Multi-call automation activity

Cypher highlights accepted MCP work and keeps the highlight visible for eight
seconds between ordinary calls. An idle connection or health probe by itself
does not activate it. For a known multi-tool task, call
`assistant_activity({"action":"begin"})` once before the first viewer action,
retain the returned `activity_id`, and call
`assistant_activity({"action":"finish","activity_id":"..."})` after the final
result. The highlight then clears immediately when outstanding native work
settles. Each connector and viewer login has an independent activity. A clean
connector disconnect ends its own activity, and an unclean disconnect is bounded
by the eight-second implicit window or the 120-second explicit idle expiry.
Viewport Cancel invalidates current queued activity and releases native work;
it does not disconnect the MCP listener. A stale finish cannot clear a newer
activity or another connector's session.
