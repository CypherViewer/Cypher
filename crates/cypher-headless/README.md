# Cypher headless worker for Linux

A profile runs one network client, either the lightweight worker or a hosted Linux viewer. A worker starts idle and stays
available without an SSH connection. A standalone worker returns to idle after restart.
The optional administration service restores opted-in sessions. No password or MFA token is saved by the worker.
The desktop session host uses a separate process model. It cannot yet attach
to these workers or show their 3D view.

## Build and install

Use the Rust version in the repository's rust-toolchain.toml, a C/C++ build
toolchain, and Python 3 for the interactive helper and smoke tests. From the
repository root on Debian, run the following as the intended service user.

```sh
cargo build --locked -p cypher-headless
cargo test --locked --workspace --lib worker::
python3 crates/cypher-headless/deploy/smoke.py target/debug/cypher-headless
mkdir -p .scratch/worker-install
cp target/debug/cypher-headless crates/cypher-headless/deploy/* .scratch/worker-install/
loginctl enable-linger "$USER"
sh .scratch/worker-install/install.sh
```

For the optional GPU viewport, use a Vulkan driver and a user with render
device access. Install the distribution's Python GI bindings, GStreamer
introspection and plugins for appsrc, videoconvert and JPEG. NVIDIA H.264
also requires the nvh264enc and h264parse plugins. Check with gst-inspect-1.0.
Before running install.sh above, build and stage the additional executable.

```sh
cargo build --locked -p cypher-headless --features native-render
cp target/debug/cypher-viewport .scratch/worker-install/
```

The dashboard lists accounts by avatar or saved login name and generates an internal ID for new accounts. Existing service IDs, credential files and account data remain in place; saved names are recovered from the encrypted credential store. Enabling a viewport on a connected lightweight account promotes that account to the full hosted renderer and MCP sidecar, using the shared installed binaries. The supervisor requests the dedicated `cypher-promote@.service` handoff, preserving the dashboard read-only home sandbox, and resumes the same saved account after the old worker exits. Closing a viewport leaves the full viewer warm to avoid repeated login interruptions. Promotion requires host capacity and an installed desktop and MCP component; each account retains separate runtime, state and cache directories.

The dashboard installer supplies cypher-viewport@.service. Its private
socket accepts frame requests for the matching profile. Only this
on-demand process needs access to the GPU.

Installation enables and starts cypher@main.service. On upgrades, restart
the service manually after logout to load the new executable. The systemd
user service has private devices, a private temporary directory, no display
environment and a private control socket. Processes with the same Unix user
can operate every profile and read its chat. Use a dedicated account for
multi-user deployments. Never publish the Unix socket over TCP.

## Local or remote

The [portable connection preview](portable/README.md) includes a launcher
for the installed desktop viewer or a remote HTTPS dashboard, plus an optional
private Docker gateway. The worker remains a native Linux service. Tailscale
is optional. A host without a configured Tailscale owner uses browser pairing.

## Persistent sessions and remote administration

Install the worker first. On Debian 13 the optional dashboard also needs
Python 3.11 or newer, python3-venv, user systemd with systemd-creds --user,
and a private HTTPS reverse proxy. Choose an unused HTTPS port. The example
uses Tailscale Serve on a tailnet with HTTPS enabled. Substitute the exact
origin printed by Serve, with no path. Do not expose the backend publicly.

```sh
tailscale serve --bg --https=8453 http://127.0.0.1:8794
sh crates/cypher-headless/admin/install-admin.sh https://HOST.TAILNET.ts.net:8453
systemctl --user is-active cypher-admin cypher@main
loginctl show-user "$USER" -p Linger
```

The dashboard binds to IPv4 loopback. The configured HTTPS origin is
checked on browser writes. A changed origin requires rerunning the installer.
To enable **Continue with Tailscale**, bind one operator identity. On their
personal, untagged Tailscale device, the following sends the digest of the
current login over SSH. Use the account that should control every avatar.
Omit this step for recovery-code-only deployments.

```sh
tailscale status --json | python3 -c 'import json,sys,hashlib; s=json.load(sys.stdin); assert not s["Self"].get("Tags"); login=s["User"][str(s["Self"]["UserID"])]["LoginName"].strip().lower(); assert login; print(hashlib.sha256(login.encode()).hexdigest())' | ssh USER@HOST 'umask 077; read -r owner && test "${#owner}" = 64 && echo "$owner" > ~/.local/state/cypher-admin/tailscale-owner'
```

Serve supplies the requesting user's login header. Only the configured
operator can use it. The dashboard checks the reverse loopback TCP socket
belongs to root at sign-in, using an unprivileged systemd-run helper and
/proc/net/tcp. This expects Debian 13, root-run tailscaled and a dedicated
loopback proxy. Keep other local reverse proxies away from this port.
Identity-bound tabs must keep presenting the same Serve identity. Tagged
devices and shared devices without the authorised login need a recovery
code. Remove tailscale-owner to disable identity-based access.

For recovery or a device without a personal Tailscale identity, generate
a single-use code in a private terminal.

```sh
ssh USER@HOST ~/.local/bin/cypher-code
```

Enter it under Use a recovery code within ten minutes. Generating another
code invalidates the first. Paired tabs have full administration rights for
up to 12 hours, or until sign-out or a dashboard restart. Keep codes,
session tokens, grid passwords and MFA codes private. Browser sign-out
leaves the avatar online.

After browser sign-in the desktop Cypher animation leads to the account
carousel. Opening an active card shows its controls. Manage accounts also
shows the host metrics. Adding an account starts an empty worker. Preferences
can reduce animation. The initial gallery uses the viewer's gradient and
portrait placeholder. Under Card preview choose a desktop portrait and a
last-place image to display them locally for the life of this page. Neither
image is uploaded. The renderer-free service cannot generate a live picture.

Select an idle account, enter a signed-out avatar's username and password,
then select Save and connect. The grid starts at the last location.
If challenged, submit a fresh MFA code with the saved login. Only In world
confirms arrival. The supervisor uses per-profile user-encrypted credentials
in ~/.local/state/cypher-admin. They contain the username, login hash and
any reusable MFA approval (up to 30 days). They are equivalent to login
secrets. The same Unix account and root can access them. The supervisor
does not persist the original password or a one-time MFA code.

With auto-login on, the supervisor starts missing workers and resumes
saved sessions after process or host restarts. Keep user lingering enabled.
Network loss and generic login failures use staggered backoff with six
retries by default. Rejected credentials, fresh MFA challenges, conflicting sessions,
viewer notices and grid-initiated disconnects pause automatic login. Check
the reason before reconnecting manually. Use **Log out avatar** before switching to a separate viewer outside Cypher Web. This disables auto-login across restarts.
Use **Forget account** after logout to delete the saved login.

The UI estimates spare capacity from system-wide CPU load and available
RAM. This is an uncalibrated guide, with no fixed account cap. Full-viewer promotion checks CPU headroom and at least 2 GiB of available RAM beyond the configured reserve. Each worker
keeps its own nearby chat and direct IM history in memory (50 entries
each). Select a sender to address a direct reply. Delivery is not guaranteed
by a queued acknowledgement. The folders command returns a login snapshot.
The web inventory loads current folder contents through the inventory API.
Manual movement uses timed inputs. Pathing checks nearby object bounds before
renewing its walking input.

### Viewport and Preferences

Open an online account and choose Enable viewport. Until then, the world
area shows Cypher rain. Tools stay in the web shell and can be collapsed.
A lightweight worker is replaced with the full viewer while its saved account reconnects. Disabling the viewport releases the stream and keeps the full viewer online.

Click the world to focus keyboard controls. WASD and arrow keys move relative
to the camera. Combine directions to move diagonally. E or Page Up jumps,
C or Page Down crouches, Space brakes and Escape stops and resets the
camera. Activate Mouselook to aim from first person. Preferences > Shortcuts
supports two bindings per action including
camera movement, chat and viewer windows. The optional Move
tray provides buttons for touch screens. On the hosted desktop, use the native
Walk/Run/Fly selector in Move to change mode. Tap forward, back or a strafe
direction twice less than 250 ms apart and hold the second press to run.
Releasing it leaves the selected mode unchanged. Walking and crouching renew while
held. Each request expires within 700 ms. Drag to orbit or use the camera
window. Saving the current view as a card preview keeps a still for this page.

On the hosted desktop, press and hold your avatar or your own nameplate to
look around. Dragging past the click threshold cancels the plate action.
Start walking while holding to steer. In **Preferences > Camera**, **Return
when moving** brings the view back to your avatar after a free focus. **Click
my avatar: keep camera** controls whether the initial press moves the view.
The viewer uses the same preferences for a body hit and a nameplate hit.
Right drag normally orbits. A stationary right click opens the context menu. Alt-click focuses on the
drawn surface. Object view keeps the focus tool active without holding
Alt. Alt-drag turns and zooms, Ctrl+Alt-drag orbits, and
Ctrl+Alt+Shift-drag pans. A middle drag pans and the wheel zooms. On touch
screens, use two fingers to pan and pinch. Alt with left/right arrows
orbits. Alt with up/down zooms. Ctrl+Alt with up/down changes elevation.
Ctrl+Alt+Shift with arrows pans. R and T roll. M toggles Mouselook.
Escape resets the camera. Mouselook requests pointer lock for continuous
turning. With lock unavailable it follows the pointer inside the focused
viewport. Browser or OS shortcuts can intercept Alt keys. Save a camera
position to keep the avatar-relative focus, orientation, roll and distance
on this device. **Camera Controls > Camera Position** opens the native
editor for camera and focus offsets, distance and viewer presets. Viewer
presets belong to this profile, and may also include lens, lighting or
anchoring settings. The host camera is shared across tabs controlling it.

**Preferences > Layout > UI scale** changes the floating windows and the
hosted world's text, tooltips and nameplates. The browser sends the fitted
image height in CSS pixels, excluding black bars. The viewer accounts for
display density and the requested frame resolution. A change from Medium to
High therefore increases detail while keeping labels at the same apparent
size. Streamed plates start at seven eighths of the normal plate size. The
viewer measures and picks the smaller rectangle directly. Changing the
desktop profile's scale also affects other browsers viewing that profile.
The local preview has its own browser scale. UI scale ranges from 75% to
200%. On small phones, reducing frame resolution can improve performance
without shrinking the controls. A change to scale leaves the lens and
camera distance alone.

Right-click a nearby object for contextual actions. Layout preferences select
the list or pie menu. Touch and sit use separate, temporary targets eligible
within 10 m. The worker checks the target again before sending a request.
On the desktop host, the viewer resolves depth, visible geometry, linkset,
face and surface before selecting an object. The click menu uses the
rendered target even when the object is missing from the preview. A Touch
or Sit target expires after 30 seconds or first use. Moving or relinking
an object can invalidate it earlier. Reopen the menu in that case. Touch
requires an eligible action and a usable touch surface. Buy, pay and media
actions cannot be turned into touches. The lightweight worker uses
approximate bounds and only offers Touch on eligible nearby roots.
A queued request does not guarantee a script response.

Hold the left mouse button over a touchable object to hold the control.
Drag an eligible movable physical object to grab it. Release the button
to let go. The desktop releases a lost hold after 1.7 seconds. Inspect
shows the picked face and available object details. Open and Edit use
the same selection. The worker checks permissions again before a change.

Right-click a resident for Profile, IM, conversation history and further
actions under More. Focus and Zoom keep the resident selected as they
move. Go To and Follow ask for confirmation. Follow opens the viewer's
own distance and recovery controls. To stop, close that window, press
Escape in the viewport or start walking. A missing browser ends Follow
after 12 seconds. A saved Pathing route has a different lifetime.

Right-click loaded terrain to choose Walk, Run, Sit or Teleport. Camera
movement after the click leaves the destination in place. The viewer
checks the original ray, region and ground height again when you use the
menu. Select again after 30 seconds or when the scene changes. Teleport
always requires a separate confirmation. The double-click setting in
Preferences can be overridden on this device.

With the lightweight worker, the host option uses the Linux Vulkan
backend of aurora-render. The private
renderer builds a scene from the existing agent and streams finished frames
via authenticated HTTPS. The browser uses WebCodecs for H.264 with a JPEG
fallback. No viewer UI, grid credentials, raw meshes, textures or cache paths
are sent with the frames. The renderer shuts down after 35 idle seconds.
A cold shader cache can delay the first frame. High quality requests a
1280 x 720 desktop stream, higher mesh and texture detail and dynamic shadows.
Mobile uses square frames. This is a subset of the desktop scene. Classic
terrain layers, prim faces, mesh and texture assets load progressively.
Avatars use neutral base meshes. Live outfits, attachments, rigged animation,
full material and environment rendering, and the full desktop draw distance
are still missing.

### Hosting the full desktop viewer on Debian

For a GPU-backed profile install the desktop build and runtime dependencies
in docs/LINUX.md, Xvfb, xauth and the encoding dependencies above. Verify the
GPU driver supports Vulkan under X11. Build and install as the service user.

```sh
cargo build --locked -p aurora-viewer --features cypher-host
install -m 700 target/debug/aurora-viewer ~/.local/bin/cypher-desktop
install -m 700 crates/cypher-headless/deploy/cypher-start-desktop crates/cypher-headless/deploy/cypher-restart-viewer ~/.local/bin/
mkdir -p ~/.config/systemd/user/cypher@main.service.d
install -m 600 crates/cypher-headless/deploy/desktop.conf ~/.config/systemd/user/cypher@main.service.d/desktop.conf
systemctl --user daemon-reload
```

With the current admin service installed, run
`~/.local/bin/cypher-restart-viewer main` to hand off the session. The
dashboard stays available. A lock tells it the viewer is restarting so an
intentional logout does not disable automatic login. The lock is released
when the script ends. The first Vulkan pipeline build can take several
minutes. To switch back, move the instance's desktop.conf outside the
drop-in directory, reload systemd and repeat the handoff. Never run both
workers for one avatar.

The drop-in gives the viewer GPU access, private state and cache directories
and an authenticated X11 display with TCP disabled. The same viewer owns
the network, simulation, asset streamer, avatar and world rendering. The
browser asks for world-only captures through the authenticated gateway.
The encoder exits when idle. The viewer stays running while the profile is
active, so budget for desktop RAM and GPU use even when no browser is open.
In **Rendering**, choose the resolution, preview backend and delivery rate.
The gateway sends short streams of individually decodable H.264 or JPEG
frames. Each includes the corresponding camera and the connection is
checked for a matching session throughout delivery. Rates up to 60 FPS
are ceilings. Direct capture is the default. **Buffer host frames** uses
the viewer's asynchronous film capture queue. Try it if the GPU has
headroom, and disable it if the camera feels delayed. Motion, focus and
audio requests can run while inventory or a floating window refreshes.
Use the sound control for playback of the viewer mix. This path has no
microphone input, voice transmission or audio recording.

Graphics changes the running viewer using its own graphics presets, GPU
recommendation and a restricted list of settings. Camera exposes native
preset, smoothing and field of view. These changes apply to this profile
and are saved in its own viewer settings. The initial desktop cap is 30 FPS.
Streaming selects square or 16:9 as the viewport changes, up to 768 square
or 1280 by 720 on High. Recommended starts from the visible picture size,
honors Data Saver, steps down after sustained slow playback and waits at
least thirty seconds before trying a higher tier. These changes affect
video only. Select Economy, Balanced or High for a fixed tier.
Select Full HD for 1920 by 1080 or 1024 square.
This is opt-in because each frame costs more render time and bandwidth.
RLVa-enabled viewers reject remote control and capture.

For a local geometry preview select This device in Preferences. Automatic
mode tries WebGPU and falls back to WebGL 2. This mode draws terrain, up to
384 nearby root bounds and first-face surface hints. Device recommendations
use logical CPUs, reported memory where available, adapter limits and
scene processing time. Changing backend reloads the page.

### World tools

The web client uses independent floating windows. Drag their titles,
resize from an edge or corner, and right-click a title to configure
the controls. Preferences follows the desktop category order. Disabled
categories have no browser implementation yet. Web presets and shortcuts
are local to this browser. They do not replace the host viewer's settings.

Open the Cypher icon for the searchable main menu. Experiences is under
Me. World holds Search, Area Search and World Map. Inventory is under
Contents. The default glass dock follows the desktop skin. Unavailable
commands stay disabled on desktop and are omitted on narrow screens.
Use Session for Pathing, account options and sign out. Use Preferences
for Layout (list or pie menus), keyboard input and rendering options.
Right-click the dock to customise the toolbar. Quick Preferences adjusts
frequently used viewer settings. The World menu includes Hover Tips,
Ban Lines and My Land. Advanced > Rendering Types lets you toggle several
layers in one visit and restore them with Show All. World Filters applies
the viewer's built-in effects to the world. Local files stay on the host.

The desktop service draws a number of windows directly with its own
widgets, including Camera Position, My Land, Beacons, Personal Lighting,
Environment, Weather, Sound Explorer, Avatar Render Settings, Asset
Blacklist, Region Tracker, Bumps, Group Titles, Omnifilter, Hover Height,
Now Playing and Recently Played. Each is an independent floating window,
separate from the world stream. A profile change clears its input and
display state. Region and parcel links open the browser map.

Appearance, Favorite Wearables, Gestures, Animation Override and Animation
Explorer use the active viewer's inventory and avatar. Check the item and
avatar before applying a change. Review outfit contents before replacing
an outfit. Temporary attachments are listed separately. A temporary item
can be difficult to recover, so this view has no Detach action for it.
Group and resident information uses the
current viewer's contact, radar and membership data. Pending notifications
can require a response while the viewport is closed.

World Map supports tiles, local coordinates, SLURLs, markers, bookmarks and
confirmed teleport. Pathing saves named waypoint sets on this device per
profile. Add points manually, from the map, from the world menu, or at the
current location. Drag the 3D diagram to orbit, scroll to zoom, and select
a point to edit it. Unknown relative region locations use a schematic
layout. Previewing or editing a set never starts travel. Teleport checks the
selected destination again through the map before asking the worker to travel.

To walk a set, stand still on the ground and choose **Start…** in Pathing.
Check the route and confirm **Start walking**. The worker follows a snapshot
of 1–32 waypoints, once, in order. Start with a waypoint in the current
region or an adjoining one. Include each region along the way. A shared
corner alone is insufficient. The browser looks up each other region on
the map and shows the names before departure. The worker checks names,
locations and account access before moving. Crossings are on foot and
never trigger an automatic teleport.

A walk aims for each X/Y position within one metre, ignoring waypoint
height. The worker tries short detours around nearby solid root objects.
These bounds can overestimate a mesh or miss a child prim, a fence or
terrain. They cannot predict parcel access. Add waypoints through doors
and around complex obstacles, or use a separate confirmed teleport for
disconnected regions.

The walk continues if you close the viewport, Pathing or the browser.
Reopen Pathing on the same profile to see progress or choose **Stop**.
Manual movement, script control, an unexpected region change or loss of
the session interrupts the walk. The worker also stops after 1.5 seconds
without progress, a 10-second region handoff timeout or 10 minutes in
total. Reconnecting never starts a new walk.

Search covers places, people, events, land, groups and classifieds. Area
Search inspects up to 256 nearby root objects. Experiences shows personal
lists. When available, inventory folder and item rows include
the favorite mark and items include the creation timestamp. Unknown metadata
stays blank. Right-click a regular item and choose **Properties** to inspect
its description, ownership, listed permissions and sale terms. Links and
calling cards have no item properties here. Use Find Similar to search by
name, type or folder. Advanced search also matches descriptions. A desktop
host can preview text from eligible personal original notecards and
scripts with full permissions. These previews are read-only. The host
rechecks permissions and removes asset identifiers from preview text.
**Preferences > Inventory** saves the layout, sorting and display options
in this browser for the selected profile.

Use **New folder** in a personal collection, or select an eligible folder
or item and press **F2** to rename it. Names allow up to 63 printable ASCII
characters except the vertical bar. The worker checks the current parent
chain and confirms your ownership and Modify permission for items.
Special collections, links and calling cards are excluded. Changes affect
the grid. If a reply is unconfirmed, refresh the folder and check before
retrying. Closing the page cannot retract a submitted request.

**Avatars > Names** formats names in People. **Chat** includes input focus,
emotes, out-of-character text and unread behaviour. **Protections** can
filter bursts of messages from identified residents in Nearby and IM.
Filtering is local to this browser and off by default. Session blocks
clear when the page reloads or the profile changes.

Use Globe to switch between the local map and a spherical view. The map stitches public imagery across the visible area
and uses the desktop star catalogue. Hosted desktop sessions supply the
sun and moon directions. On Agni, Map layers also offers Sectors. The
installer uses a staged `admin/sectors.json` if supplied, otherwise it runs
`~/.local/bin/cypher-desktop --export-map-atlas` when installed. Export
again after an atlas update. The desktop reader derives borders, label
boxes and a lookup grid from ATLAS Agni 1.0 by Veyrn Ashrynthal
(Persistence Lab), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Mini-Map shows local terrain and anonymous nearby markers.
People uses the hosted viewer's radar and friends list. Nearby messages
include sender and receipt time. Closing the history restores the fading
overlay. Nearby chat accepts signed channel prefixes such as /5 or /-42
and volume prefixes /whisper and /shout. An overflowing channel or //
is rejected. The web client rejects channel commands entered in a direct message
and keeps the draft available for correction. Conversations groups direct messages by resident. Ctrl+F in a chat window
finds matching messages by sender or content within the retained history.

Use the offline Edge fixtures under deploy for development. Each takes
`--edge` and uses Playwright with simulated data. Run browser_smoke.py,
controller_smoke.py, globe_light_smoke.py, sectors_smoke.py, preferences_smoke.py,
pathing_smoke.py and chat_smoke.py. Also run toolbar_smoke.py, avatar_smoke.py,
build_smoke.py, social_smoke.py, places_smoke.py, ground_smoke.py,
notifications_smoke.py, audio_smoke.py and director_smoke.py. Pass `/path/to/sectors.json` to sectors_smoke.py
to verify all 417 native acceptance cases and the 394 sector anchors. On Debian,
run desktop_smoke.py and route_smoke.py against the dedicated desktopdemo
service with AURORA_DEMO=1. Both refuse a live profile. The route check
moves the demo avatar and verifies arrival, cancellation and manual control.
The desktop check measures plate sizes across different image resolutions,
checks hover and clicks, changes Alt modifiers during a drag and verifies
the resulting camera rays. Run scale_smoke.py using its stdio peer to
exercise the actual Layout slider, encoded frame and nameplate menu.
Run `desktop_smoke.py --follow` with AURORA_DEMO_CROWD=1,moving and
AURORA_DEMO_POS=132,129 to check nameplate focus, zoom and the native
Follow window against a moving demo resident.
Run `node --test deploy/stream_smoke.cjs` locally for video sizing, slow
playback, recovery, rotation and late-frame checks.
Run `python deploy/window_smoke.py --edge` for the browser window claim tests.
Use contact_smoke.py on a separate demo launch with
AURORA_DEMO_ACTIONS=probe-sphere-ready to test the original face, hover,
mouse hold and release. To exercise audio_demo_smoke.py, run the
isolated demo with AURORA_DEMO_WIND=5,-1,fly. Use panel_smoke.py with its
stdio peer on that same demo instance to test both browser panel painters.
Never point these fixtures at a live profile.

After sign-in, Save host settings applies to all profiles. The label,
automatic retry limit, reserved RAM and CPU, and estimated RAM per avatar
persist in the supervisor's private options.json. Estimates assume a
quarter of a CPU core per session and never enforce a profile count.

For an isolated browser check with Python Playwright and Chromium, run
`python deploy/browser_smoke.py` from this crate. Add `--gl` to exercise
WebGL 2 or `--edge` for installed Microsoft Edge. All requests use local
files or simulated responses.

For Pathing, run the following from the repository root. The first check
uses local web assets and simulated responses in Playwright. Omit `--edge`
to use Playwright Chromium. Run the Rust tests on Linux. Neither check
needs an account or moves a live avatar.

```sh
python3 crates/cypher-headless/deploy/pathing_smoke.py --edge
cargo test --workspace route
```

For a 502, check the proxy target and the local listener first. A 401 on
the state endpoint without pairing is expected. Test the supervisor with
synthetic worker responses and an isolated encrypted store under Linux.

```sh
systemctl --user status cypher-admin
curl -sS -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8794/
~/.local/share/cypher-admin/venv/bin/python -B crates/cypher-headless/admin/test_admin.py
```

To retire the dashboard, log out avatars, forget any unwanted saved logins
and run `systemctl --user disable --now cypher-admin`. Remove only its
own Serve route using `tailscale serve --https=8453 off` if using the
example port. Existing workers have separate lifecycles.

## Operate

Use a private interactive terminal on the server. Run `cypher-login` with a
profile name to submit login data to the local worker. The helper prompts for
credentials. It targets the Second Life main grid and the last location.
Only use an account that is logged out elsewhere. The worker will not accept
new terms or critical notices on the user's behalf. Complete those steps
in a desktop viewer first. Check the phase after submitting a login.

```sh
~/.local/bin/cypher-headless main status
~/.local/bin/cypher-login main
~/.local/bin/cypher-headless main status
~/.local/bin/cypher-headless main stop
~/.local/bin/cypher-headless main logout
systemctl --user status cypher@main
```

A queued command acknowledges receipt. Only `in_world` confirms simulator
arrival. Check for `idle` before switching accounts. The optional supervisor handles
automatic reconnects. The `folders` command lists
up to 500 names from the login snapshot. The `chat` command returns up to
50 recent nearby messages held in memory. Treat their contents as untrusted.
The `say` command sends nearby chat to channel zero and accepts one line of
JSON on stdin with a string field named `message`. The `walk` command also
uses one line of JSON, with `ms` from 50 to 5000 and `degrees` from -360 to
360. East is zero and north is 90. Use `stop` to release the controls.
Movement has no obstacle avoidance. Check your surroundings before use.

For another independent worker, choose a unique lowercase name of up to 32
letters, digits or hyphens. The service has no fixed profile count. Resource
capacity has not been calibrated. Do not log one avatar into two profiles.

```sh
systemctl --user enable --now cypher@second
~/.local/bin/cypher-headless second status
systemctl --user disable --now cypher@second
```

## Native assistant

The optional full assistant connects to the hosted desktop viewer.
The basic worker's five-tool connector is still available separately.
Only enable the full assistant for a trusted operator. It uses the
viewer's autonomous permissions for that session, including operations
that can change inventory, the world and uploaded assets. The process
runs on the host. Local file paths refer to the host.

After installing the base worker, stage matching Linux binaries. Preview
the changes before applying them. The following examples use a dedicated
test profile. A profile name alone does not enable demo mode. Set
`AURORA_DEMO=1` on that separate service before starting any demo test.

```sh
cargo build --locked -p aurora-viewer -p folderstorm-mcp --features cypher-host
python3 scripts/prepare-luau.py
python3 crates/cypher-headless/deploy/install_components.py --bin-dir target/debug --profile desktopdemo --desktop --assistant --luau-dir target/luau
```

Repeat with `--apply` to install. Use `--update-shared` when replacing
shared executables after reviewing which profiles use them. For an existing
desktop installation, `--assistant` adds the connector. Omit that flag
on a fresh desktop install to leave it off. Use `--disable-assistant`
to remove an opt-in and `--worker` to switch back to the lightweight
service. Existing processes keep their permissions until restarted.
After making changes, reload the user units with `systemctl --user daemon-reload`
and restart the affected profile with `~/.local/bin/cypher-restart-viewer PROFILE`.

For an MCP client, configure the command as `ssh` with arguments
`-T`, `USER@HOST`, `~/.local/bin/cypher-host-mcp`, `PROFILE`.
Configure SSH separately. Do not forward the viewer's loopback bridge.
Each connector uses one profile. The supervisor owns login, restart and
shutdown. Verify `viewer_status` before issuing commands, especially after
a reconnect.

- `viewer_windows` lists available window names. `viewer_window_open`
  with `{"window":"settings"}` requests the native Preferences panel.
  A visible browser controlling this profile can collect it for ten seconds.
  A queued result does not guarantee that a browser was connected.
- `viewer_preferences_get` lists current values and defaults. To edit,
  supply one section and the observed values of exactly the keys to change.
  For example, when movement reset is currently off, use
  `{"section":"camera","expected":{"reset_on_movement":false},"changes":{"reset_on_movement":true}}`
  with `viewer_preferences_set`. A mismatch requires a fresh read.
- [`lua_compile`](../../docs/MCP.md#compile-lua-for-second-life) uses the standalone compiler installed with `--luau-dir`. Offline compilation works without executing the script. The viewer can also save existing SLua items in inventory and objects.
- [`navigation_control`](../../docs/MCP.md#sit-on-a-specific-object-and-stand-up-safely) supports sitting on a specific object and standing only when its UUID matches the confirmed seat or its root.
- `viewer_routes` lists the names and point counts of explicitly saved
  host copies. Pass `name` for one route. This never starts a walk.
  Host copies belong to the signed-in avatar and profile. Saving a copy
  or importing one is separate from the existing local Pathing library.

### Browser windows and MCP actions

Use the full assistant above. `viewer_windows` lists names and reports the
display type. `viewer_window_open` accepts one name from the first column.
On a hosted viewer, `queued` means one visible browser on the same profile
and login has ten seconds to claim the request. A second request can return
`busy`. The desktop returns `requested`. Neither result confirms rendering
or grants access to widget contents, clicks or keystrokes.

**Opening checklist.** All 22 names have a desktop handler, a hosted mapping
and a browser mount. This is a source check. In the table, **Native** means
Cypher draws the window body with egui. **Web** means browser controls use
the hosted viewer. The last column lists separate MCP calls, subject to
session permissions. **Open only** means the user operates that feature in
the window. Partial coverage is described explicitly.

| MCP window | Browser title and key | Body | MCP actions and limits |
|---|---|---|---|
| `inventory` | Viewer Inventory · `nativeInventory` | Native | `inventory_list_folder`, `inventory_search`, `inventory_item` and `inventory_permissions_get` inspect items. `inventory_move` and `items_wear` act independently of the browser selection. |
| `settings` | Viewer Preferences · `nativePreferences` | Native | `viewer_preferences_get` and `viewer_preferences_set` cover selected keys in camera, graphics, layout, names, build and water. Read back after editing. |
| `world_map` | World Map · `map` | Web | `world_location` and `inventory_landmark` locate destinations. `navigation_teleport` moves the avatar to known coordinates. No map tile or marker control. |
| `minimap` | Mini-Map · `minimap` | Web | `world_nearby_avatars` and `world_nearby_objects` report observations. Zoom and orientation stay in the browser. |
| `search` | Search · `search` | Web | `avatar_resolve` accepts an exact cached account name or resident ID. No directory search. |
| `area_search` | Area Search · `area` | Web | `world_nearby_objects` lists loaded linksets. `build_object_get` inspects a prim you own and may modify. No full-region scan. |
| `people` | People · `people` | Web | `world_nearby_avatars` gives viewer-visible display names and usernames when resolved and permitted, with numbered observations. `navigation_message` can send an IM to a separately known ID. No friends list. |
| `camera_position` | Camera Position · `cameraPosition` | Native | `camera_get`, `camera_shot`, `camera_preset` and `camera_reset` read and set the camera. |
| `owned_land` | My Land · `ownedLand` | Native | `world_parcel` describes the current parcel only. No holdings list. |
| `region_tracker` | Region Tracker · `regionTracker` | Native | Open only. No tracked region list or edits. |
| `beacons` | Beacons · `beacons` | Native | Open only. |
| `personal_lighting` | Personal Lighting · `lighting` | Native | Open only. |
| `environment` | Environment · `environment` | Native | Open only. Graphics and water preferences do not select a sky or day cycle. |
| `sound_explorer` | Sound Explorer · `soundExplorer` | Native | `world_audio_sources` lists recent sound activity without asset IDs or playback controls. |
| `group_titles` | Group titles · `groupTitles` | Native | Open only. |
| `omnifilter` | Omnifilter rules editor · `omniFilter` | Native | Open only. |
| `asset_blacklist` | Asset Blacklist · `assetBlacklist` | Native | Open only. |
| `avatar_render_settings` | Avatar Render Settings · `avatarRender` | Native | Open only. Global graphics preferences cannot set per-resident overrides. |
| `bumps` | Bumps, pushes & hits · `bumps` | Native | Open only. Health changes in `navigation_events` do not identify collisions. |
| `stream_title` | Now playing · `streamTitle` | Native | Open only. `world_media_sources` reports configured media, without the current title. |
| `stream_title_history` | Recently played · `streamHistory` | Native | Open only. |
| `director` | Director · `director` | Web | `camera_shot` and `camera_snapshot` frame and capture stills. No timeline, playback or recording control. |

**Verification and priorities**

1. Check delivery first. Compare [the window list](../folderstorm-mcp-bridge/src/protocol/preferences.rs)
   with [both dispatch paths](../aurora-viewer/src/app/assistant_windows.rs)
   and [browser claims](admin/app.js). Run [assistant demo](deploy/assistant_demo_smoke.py)
   and [browser claims](deploy/window_smoke.py) against isolated fixtures.
   Verify each visible title after claiming. A claim can succeed before a
   panel fails to draw. [Panel smoke](deploy/panel_smoke.py) needs its
   native demo peer to check actual egui output.
2. Check actions separately against the [tool registry](../folderstorm-mcp-bridge/src/protocol.rs),
   [tool schemas](../folderstorm-mcp-bridge/src/protocol) and
   [hosted filter](../folderstorm-mcp/src/jsonrpc.rs). Read back the result
   or poll the operation. Prioritize read access for directory search, land
   holdings and tracking before adding edits. Preserve anonymity and
   inventory permissions.
3. Reconcile [hosted bodies](../aurora-viewer/src/app/host_panels.rs)
   with [browser panels](admin/panels.js). Four additional native bodies
   have no direct MCP opener. `cameraControls` shares the viewer camera,
   `follow` needs an active target and lease,
   `hoverHeight` depends on avatar support, and `weather` opens through
   Environment. Keep their prerequisites when adding named requests.

### Camera parity checks (#15)

On a disposable desktop demo, open Camera Controls from the viewer menu
or choose Native in the Camera title bar. Web returns to the browser tools.
Run `deploy/browser_smoke.py` and `deploy/panel_smoke.py` for browser input
and panel handoff. With the demo peer, include both `cameraControls` and
`cameraPosition` in the panel smoke run. Compare these steps on the desktop
and on the hosted viewport with matching camera preferences.

- Hover a touchable prim and a nameplate. Move over a window, switch focus,
  and return to the same pixel. Only fresh feedback should appear. Alt,
  Ctrl and Shift drags should show the camera tool cursor.
- Drag your avatar and your own nameplate with keep-camera on and off.
  Hold both buttons to walk. Release either first, then repeat with blur.
  Walking should stop on release. Test while seated with and without a
  scripted sit camera and confirm the seat retains its native controls.
- Use Object view to focus a surface, then focus and zoom a selection.
  Delete the target before acting and check the stale pick is refused.
- Compare wheel, Ctrl+wheel, Shift+wheel, touch pinch and held mouselook
  zoom. Release or cancel the touch, then check that motion stops.
- Try the orbit and pan sticks, roll and zoom in full and compact layouts,
  including classic and free-camera modes when available. Close the panel
  during a hold. Input expires after 250 ms without renewal.
- Open Position from the full camera body. Change offsets, save a view and
  recall it. Narrow, widen and reset the field of view, then reset camera
  angles and check the rear offsets in Position. Check a locked preset
  on desktop. RLVa-enabled hosts reject remote control and capture.

Browser mouselook entered from a translated panel starts without pointer
lock because the reply arrives after the original gesture. Use the viewport
mouselook button to request continuous pointer lock.

## SSH and MCP

From a machine with ordinary SSH access, substitute your own SSH destination.

```sh
ssh USER@HOST '~/.local/bin/cypher-headless main status'
ssh -t USER@HOST '~/.local/bin/cypher-login main'
ssh -T USER@HOST '~/.local/bin/cypher-headless main mcp'
```

For MCP stdio use command `ssh` with arguments `-T`, `USER@HOST`,
`~/.local/bin/cypher-headless`, `main`, `mcp`. Configure SSH authentication
outside the MCP client. Each client is fixed to one profile. Tools are
`status`, `folders`, `chat`, `walk` and `stop`. Login, logout and chat
sending are excluded from the MCP tool set. Only connect trusted clients
that may move the avatar and read nearby messages.

## Stop

Log out, then run `systemctl --user disable --now cypher@main`. Repeat for
other enabled profiles. Lingering affects every service of this Unix user.
Only disable it if none of those services need to run after logout.
