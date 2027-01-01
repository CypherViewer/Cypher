# MCP local recording sessions

The recording foundation uses the versioned [object property contract](MCP_PROPERTY_SCHEMA.md) and the same live object authorization checks as Build inspection. It records local observations without moving, selecting or modifying the object. The viewer samples independently of active MCP requests.

## Lifecycle

All calls identify the current `viewer_session` from `viewer_status`. A new recording belongs to that session and its profile. `recording_capabilities` advertises supported operations and negotiated versions, including scoped recovery of eligible prior-session recordings.

1. `recording_capabilities` discovers limits and supported track/cadence types.
2. `recording_create` accepts an idempotent client request ID and configuration. The viewer allocates a fresh recording ID and opens a local writer asynchronously.
3. `recording_start` starts sampling immediately or after `start_delay_ms`, using the monotonic recording clock. Repeating start while scheduled/running is safe.
4. `recording_update` changes one track cadence, records a configuration revision, and schedules the new rate from the update instant. A full writer queue refuses the update before changing it.
5. `recording_status` and `recording_list` report actual state and counts. No polling is required to drive the capture.
6. `recording_stop` ends sampling immediately and lets the background writer drain. Repeated stop leaves the same terminal reason and time. Duration expiry, read permission revocation, access shutdown and login changes also stop the recording.
7. `recording_delete` deletes finalized current-session recordings or eligible recovered recordings in the same locked account/grid profile. Deletion is asynchronous and idempotent; an active recording must be stopped first.

Example `recording_create` arguments, replacing the UUID and viewer session with the exact permitted object and current MCP login:

```json
{
  "viewer_session": "vs-00000000000000000000000000000000",
  "client_request_id": "vehicle-study-1",
  "config": {
    "duration_ms": 30000,
    "start_delay_ms": 1000,
    "tracks": [
      {"track_id": "pose", "object_id": "00000000-0000-0000-0000-000000000001", "fields": ["transform.position", "transform.rotation"], "cadence": {"mode": "hz", "hz": 10}},
      {"track_id": "state", "object_id": "00000000-0000-0000-0000-000000000001", "fields": ["flags.physical", "transform.scale"], "cadence": {"mode": "interval", "milliseconds": 500}}
    ]
  }
}
```

`on_change` cadence uses `min_interval_ms`. Unchanged values are counted separately; the viewer never synthesizes missed simulator updates. The schema allows explicit face indices when capturing face fields, avoiding unbounded full-linkset face expansion. Capture revision strings identify recorded observation sequences; edits use fresh interactive Build revisions.

## Storage and limits

The first implementation uses versioned JSONL journals and a companion offset index. SQLite was considered, but a line journal allows append-only writes without a new database dependency, simple bounds, and recovery up to the last complete indexed event. The local interval helper seeks to a preceding keyframe, applies deltas, and reconstructs bounded selected intervals. Committed query and explicitly authorized portable export use the same indexed reconstruction path.

Files are kept under the current locked profile, grid/account digest and viewer-session recording directory. A linear recording has `manifest.json`, `journal.jsonl`, `index.jsonl` and a terminal marker when finalized. Optional rolling retention stores the journal and index in independently reconstructible segments instead. The manifest records the wall anchor; events carry monotonic elapsed microseconds, a sequence, configuration revision and actual viewer sample time. Missing terminal markers identify interrupted journals during exclusive local recovery. The writer never touches another viewer session. The frame thread does not perform journal writes, compression or deletion.

The initial limits are four recordings per viewer session, eight tracks per recording, 16 fields and eight explicitly selected faces per track, 1–20 Hz or intervals of 50–10,000 ms, aggregate 80 Hz per recording, a shared eight-sample frame budget, a 64-event writer queue, and 128 MiB of journal/index data per recording. Durations are bounded at 30 minutes, even for manually stopped sessions. Frame-budget and queue drops are explicit, with written counts and bytes exposed separately. A dropped delta does not advance the stored baseline.

Field permission checks run at each sample. A lost or refused object produces an availability record without protected values, clears the track's keyframe baseline, and the next authorized observation starts a fresh keyframe. Subsequent query/export must reauthorize old data as well. Only safe schema fields are persisted, never protected asset identities or credentials.

The recorder supports object-property and camera tracks, latest received simulator statistics, typed diagnostic events, triggered rolling history references, and reauthorized committed queries. Optional rolling retention and native received-update and rendered-frame cadences are described below. The scoped restart recovery described below is separate from active capture. Use `recording_stop` to cancel.

## Motion observations for linked prims

Use `build_linkset_inspect` to discover the permitted loaded root and child
UUIDs, and select up to eight tracks. Configure each track with the shared
property paths and an independent cadence. A root track can include
`object.prim_ids` to observe changes to its loaded membership. A child track
continues to use its UUID when the parent changes, provided it remains
permitted and loaded.

For example, record the root at 10 Hz and a selected child at 5 Hz:

```json
{"tracks":[{"track_id":"root","object_id":"00000000-0000-0000-0000-000000000001","fields":["object.prim_ids","transform.region_position","motion.velocity","motion.report_age"],"cadence":{"mode":"hz","hz":10}},{"track_id":"child","object_id":"00000000-0000-0000-0000-000000000002","fields":["object.root_id","object.parent_id","motion.reported_position","motion.predicted_position","motion.prediction_offset","motion.full_update_serial"],"cadence":{"mode":"hz","hz":5}}],"duration_ms":30000}
```

`motion.reported_position` and `motion.reported_rotation` are the stored base
pose before native prediction and smoothing. The viewer separately tags
`motion.predicted_position` and `motion.predicted_rotation` as predicted
observations, sampled from its native draw-pose calculation on the same frame
clock. These are not direct GPU frame captures. The prediction offset and
linear/angular speed are calculated values.

`motion.full_update_serial` counts full object updates. Terse updates do not
increment it. `motion.report_age` measures elapsed time on the object's region
simulation clock since its stamped motion report, and is unavailable without
a valid clock stamp. It measures the simulator-clock age of the stored motion report. For original accepted native report events and acknowledged rendered primary frames, use the separate `every_received_update` and `every_rendered_frame` cadences below. Their timestamps retain local event provenance, with queue, permission and unavailable-frame gaps exposed.

Stored and predicted local poses use the same explicit parent/region frame
labels as the shared schema. A native unlink can change the frame from parent
to region, and that frame transition is preserved in a recorded delta. A
missing or refused track still produces explicit availability records. The
recorder skips unnecessary face and linkset expansion when those properties
were not requested.

Tracks explicitly select object UUIDs; dynamic expansion from a changing linkset is not automatic. Native packet timing, observed motion analysis, region-coordinate discontinuities and render-model observations are documented below. Live region crossing remains a separate validation case.

### Local arrival and simulator timing

Select `timing.update_kind`, `timing.update_age`, `timing.arrival_interval`
and `timing.queue_delay` alongside the motion fields. These distinguish the
last object report's full/terse classification, its local monotonic age,
the interval between two network-stamped reports and the delay before the
viewer applied the report. A synthetic or unstamped update leaves these
observations unavailable. Sampling may skip intermediate reports.

Select `timing.sim_stats_age`, `timing.sim_fps`, `timing.physics_fps`,
`timing.time_dilation`, `timing.sim_frame_time`, `timing.script_time`,
`timing.physics_time`, `timing.main_agents`, `timing.child_agents`,
`timing.total_objects`, `timing.active_objects`, `timing.active_scripts` or
`timing.sim_spare_time` to correlate the last simulator statistics message.
These load fields are received simulator totals and spare frame time. The existing network path publishes these
statistics for the agent's main region only. The target must be in that
same region and the message must have a local receipt timestamp.
Statistics older than three seconds have stale availability; their age
remains available. Missing individual statistics are unknown. No
simulator timestamp, individual script execution time, or packet loss
is inferred from an object-update gap.

Native accepted full/terse event capture is available separately from periodic tracks. Packet sequence and kind, viewer frame/CPU timing, asynchronously harvested native GPU timings, session transport counters and authorized current-main-region ping are documented below. Simulator load statistics still require a fresh report for the target’s current main region; unrelated simulator statistics and exact solver-internal timing are unavailable.

## Query committed recording windows (recording capability v2)

Use `recording_query` with the exact current `viewer_session`, recording ID
and track ID. Choose inclusive start/end microseconds relative to recording
start, a page size from 1 to 16 (default 8), and optionally a unique subset
of the track's recorded field names:

```json
{"viewer_session":"vs-example","recording_id":"rec-example","track_id":"root","start_us":500000,"end_us":1500000,"limit":8,"fields":["motion.velocity","motion.report_age"]}
```

The viewer reads the committed journal index on a background worker and
reconstructs full samples from preceding keyframes and changes. It preserves
actual times, sequence numbers, source/frame labels, configuration revision,
missed intervals and explicit unavailable observations. A query may run
during recording or after finalization; live queries see the index prefix
available to the worker. The page is capped at one MiB and 16 samples, with
one in-flight worker per viewer. A truncated page returns
`next_after_sequence`; supply that cursor with the same interval and filters
on the next call. `last_sequence` also allows subsequent live lookups.

Each reply requires current access to the same simulator-backed object and
selected fields, checked before reading and immediately before delivering.
Lost object access, privacy restrictions or revoked Read permission refuse
the query. Removed or inaccessible targets and sensitive fields without
current authorization are not retrieved. Authorized queries support bounded summaries, percentile and original-point bucket results, triggered pre/post windows and explicit evicted-history coverage. Selected portable archive pages can be reopened without a grid connection; prior-session raw property recovery separately requires the same locked profile/account/grid and current target authorization.

### Timeline annotations (recording capability v3)

While a recording is running, use `recording_mark` to add an annotation at
the current elapsed time, or give `elapsed_us` to describe an earlier event
during this recording. The stored marker retains both the referenced and
actual submission times, origin, text, tags, severity and optional
exclusion reason. The request ID makes retries idempotent. A recording
holds at most 256 local markers.

```json
{"viewer_session":"vs-example","recording_id":"rec-example","client_request_id":"impact-1","elapsed_us":7500000,"text":"External impact before rebound","tags":["impact"],"severity":"warning","exclusion_reason":"External collision"}
```

Use `recording_events` during capture or after finalization in the same login
to list marker annotations by inclusive elapsed interval, exact tag,
severity and sequence cursor. The result distinguishes accepted and
committed annotations; the writer also reports markers_written. Exclusion
notes annotate the evidence and do not erase or filter out raw motion.
Completed recordings may be queried for markers; annotation submission ends when the writer finalizes. Exclusions remain explicit evidence annotations; callers can supply matching explicit summary exclusion windows. Opt-in controls, owner-only typed script diagnostics, synchronized camera metadata and triggered rolling history are described below. Markers are submitted through the MCP command; a dedicated native marker-entry editor is unavailable.

### Viewport activity and cancellation

A scheduled or running recording keeps the native viewport's green MCP
activity indicator visible while the viewer samples autonomously. A created
recording that has not started remains idle. Click **Click here to cancel**
to stop active and scheduled recordings with reason `user_cancelled` and
refuse a pending recording query. Committed samples and marker annotations
are retained and the writer finalizes in the background. The current login,
MCP access settings, stopped recording IDs and retrieval/delete functions
remain available through the same connection.

## Recorder work budgets and counters

The frame thread attempts at most eight samples and stops starting further
observations once its recorder sampling window reaches a provisional
2,000 microseconds. It always allows the first due observation; a single
observation cannot be preempted by this soft limit. Recording sessions and
simultaneously due tracks rotate priority. Status distinguishes sample-slot
drops, CPU-budget drops, writer-queue drops and missed scheduled intervals.
The journal continues to preserve bounded samples instead of inventing
observations for missed deadlines.

`recording_status.track_rates` reports requested maximum, attempted, queued and committed Hz over the observed recording duration. On-change cadence is a ceiling. A zero elapsed duration has unavailable rates.
`recording_status.tracks` reports snapshot work and peak extraction time,
scheduled lateness and attempted samples. `sampling_work` reports actual
due-frame recorder-loop time per recording. Storage reports peak queue
occupancy and enqueue-to-index-write total/peak latency, which measures
local writer delay rather than final disk synchronization. These are
viewer-side monotonic durations, not simulator clock or GPU measurements.

`timing.update_serial` increases for accepted network-stamped full/terse
object reports, independently of sampling. A track distinguishes observed
distinct report images, repeated observations and observations without a
network stamp. Its received-reports-between-samples counter uses serial
changes only for the same region/local object identity with a known prior
stamp. It does not claim that all intermediate report values were captured.

For overhead measurements use the exact same isolated demo build, window
size, graphics preset, FPS limit and scene. Capture at least a 30-second
baseline with recording idle and another equivalent interval with a known
motion-only track configuration. Use Cypher's existing `AURORA_PROFILE=1`
logging and save the recording status counters, actual settings, hardware
and repeated run timings. Repeat with more tracks and compare achieved
rates, missed intervals, work duration, queue peaks and frame timing. Repeat with one and two camera views, using the camera schedule, busy/gap/drop counters, readback and encode completion timestamps, and the native frame time and asynchronous GPU result fields below. Measure process memory externally in the isolated test environment. The camera preserves the configured resolution and quality and omits work under pressure, with explicit busy, timeout, restricted or unavailable results. It does not silently rescale images or synthesize missing frames. Timing is local and does not expose simulator solver internals.

## Opt-in local control events (recording capability v4)

Set `config.capture_controls=true` when creating a recording. Cypher records
changes to its semantic local movement request and the movement/control
flags prepared for AgentUpdate, plus outright script-grabbed flags, pad and
joystick angular rates in milliradians/second, effective focus, seated and
mouselook state, autopilot and MCP-held input. Raw keyboard/pointer events,
typing, chat text or identity are not recorded. The recorded flag mask
excludes away/animation-finish status; the input is an observed local
movement state, not an individual physical key or an assertion that an
AgentUpdate was transmitted or a script executed.

Digital changes are eligible for immediate capture. Analog-only changes
are coalesced within 50 milliseconds, while unchanged input is periodically
reported after one second when the viewer continues to prepare controls.
Each session retains at most 8,192 accepted control events; status exposes
coalesced analog observations, capacity drops, queue drops and committed
event counts.

Retrieve controls through the existing `recording_events` call with
`kind:"controls"`, optional inclusive time window and its own sequence
cursor. The default kind is markers, as before. Tag and severity filters
apply only to markers. Control events align to the same local monotonic
recording clock as object samples without modifying world objects or
running a helper script.

Actual packet transmission and verification of script execution remain
separate from the prepared control observations.

## Opt-in typed script diagnostics

The `recording_script_diagnostics` capability permits a recording to opt in
with `config.script_diagnostics`, an array of at most eight distinct prim
UUIDs already selected in its property tracks. Omit the field for passive
capture. The viewer requires each selected prim to be currently received,
personally owned and modifiable under the normal object and privacy rules.
Ownership is checked when creating, starting, ingesting and retrieving data.
A change to ownership or privacy can prevent subsequent retrieval of events.

An authorized helper script can send an owner-only diagnostic with a fixed
prefix and JSON object, for example this payload passed to `llOwnerSay`:

```text
CYPHER_DIAG_V1 {"version":1,"link_number":1,"source_sequence":1,"source_clock_us":100000,"metric":"tick_interval","unit":"microseconds","value":50000}
```

The source object UUID comes from the simulator message envelope. The link
number (0–256), positive source sequence and source elapsed clock are reported
by the script. One message represents one metric and must be at most 512
UTF-8 bytes, with exactly the documented fields. Supported metrics are:

| Metric | Unit | Value |
|---|---|---|
| `tick_interval` | `microseconds` | Positive scalar |
| `ray_count` | `count` | Nonnegative integer |
| `suspension_travel` | `metres` | Scalar |
| `wheel_load` | `newtons` | Nonnegative scalar |
| `throttle`, `brake` | `normalized` | Scalar 0–1 |
| `steering` | `normalized` | Scalar -1 to 1 |
| `force_command` | `newtons` | Vector `[x,y,z]` |
| `mode_code` | `code` | Nonnegative integer |

Messages from other residents, nonselected objects, ordinary chat, debug
errors, invalid fields or units and arbitrary text are excluded from the
recording diagnostic journal. The existing Script Debug tool remains a
separate viewer feature. No script is created or modified by opting in.

Use `recording_events` with `kind:"script_diagnostics"`, an optional inclusive
time range and its own `after_sequence` cursor. The page exposes committed
or queued typed events and no arbitrary chat text or object names. Each event
has a separate viewer receipt `elapsed_us` on the recording's monotonic clock,
so it can be compared with prepared local controls and recorded object state.
The source clock stays explicitly script-reported. Clock offset and drift are
unknown, and source sequence gaps, nonmonotonic sequences and clock regression
are identified without inventing missing values. A script-reported force
command is evidence of its report and cannot establish simulator solver forces.

At most 4,096 events are retained per recording. The intake scans at most 32
owner-feed lines per recording per frame, and status reports feed-line loss,
feed resets, malformed input, queue and capacity drops, and unprocessed feed
lines at stop. A lost feed line may have been unrelated to selected diagnostics.
Source gaps remain a separate per-stream indication. No diagnostic payload
enters the object-property sample representation.

### Compare finalized trials

`recording_compare` accepts two explicit recording/track selectors, each with an
anchor of kind `elapsed` (`elapsed_us`), `marker` or `control` (committed event
`sequence`). Choose a scalar non-face `field` captured in both tracks, signed
`start_offset_us`, `step_us`, `points` (up to 128), `max_distance_us`, nonnegative
`tolerance` and required `minimum_coverage` from 0 to 1 (exclusive zero).

The worker seeks both finalized, currently authorized journals. For each point it
reports the nearest original sample's elapsed time, sequence, provenance, frame,
units, and alignment error. No extrapolation or unavailable-to-zero coercion is
used. Candidate minus baseline deltas are compared only with compatible source,
units and coordinate frame. Coverage, distinct samples, requested cadence,
configuration revision, missing points, truncation and tolerance violations are
included. A truncated or under-covered comparison returns `inconclusive`.
Manual marker exclusions preserve original data and are not automatically removed
from comparisons. Choose the desired interval explicitly when excluding data.

### Portable export

`recording_export` accepts the same window, track, explicit field subset and page
cursor as `recording_query`, with `format` set to `archive`, `jsonl` or `csv`.
Only typed numeric, vector and boolean values are eligible. The result contains
a versioned manifest, selected fields and cadence, marker sequence/timing and
severity metadata, sample rows and a SHA-256 of the exact UTF-8 payload. Object
and session identities, text, nested metadata, asset IDs and marker text are not
included. JSONL has a manifest line followed by samples; CSV uses one row per
field and face. Request further pages with `next_after_sequence`. Archive JSON
can be reopened locally without the original viewer session or grid connection.

For an archive export, `include_events: true` opts into two independent
anonymous event pages, with `control_after_sequence` and
`script_after_sequence` starting at zero. The pages each contain up to 16
committed original events in the requested time range, and return a next
cursor if truncated. The control page retains local requested/prepared/captured
flags, movement rates, focus and state. The script page includes only typed
diagnostics for the selected exported track's owned prim. It preserves the
viewer receipt time, reported source clock and sequence, metric and units,
link number and discontinuity indicators. The source enum distinguishes
prepared AgentUpdate observations and script-reported measurements.

An export checks current script diagnostic ownership both at preparation and
when the worker delivers the result. The archived event rows contain no object
UUIDs, names or arbitrary message text. Reopening validates both typed pages,
sequence ordering, time windows, cursors, bounds and metric values. The events
remain historical data only. Omit `include_events` for the existing archive
format, and use a smaller sample or event window when the full archive exceeds
512 KiB. JSONL and CSV retain their existing property-sample formats.

Portable archive pages can carry committed camera images and their resolved pose/timing metadata where authorized. A page selects one track; request additional track pages separately. Reopened pages omit protected live object/asset identities. `recording_video_export` optionally produces bounded MP4 or WebM from committed color frames using a compatible existing locally configured FFmpeg. It does not install or download an encoder. The archive retains original JPEG and PNG frames, requested/readback/completion timing and missing or held-pose metadata; baked video is a separate derived output.

### Independent synchronized camera track

Optionally add `camera` to a recording configuration. It requires continuous
Camera access set to Allow and current Read access. Recording capability v10 accepts `hz` from 1 to 60 for a single view, `width`
and `height` (128 to 512 pixels), and `fov_degrees` (5 to 120). The `view` is
one of:

- `{"mode":"fixed","position":[x,y,z],"focus":[x,y,z]}` in the current region.
- `{"mode":"tracked","object_id":"...","camera_offset":[x,y,z],"focus_offset":[x,y,z],"inherit_rotation":true,"horizon_lock":true}`.
- `avatar_tracked` uses `avatar_id`, `camera_offset`, `focus_offset`, `inherit_rotation` and `horizon_lock`. The user's avatar follows the current native local agent pose; another avatar must be currently loaded, visible under the existing resident and RLVa restrictions, in the same region and within capture reach. No coarse map location is used.
- `fixed_global` uses double-precision grid coordinates for `position` and `focus`.
- `fixed_pose` uses a region position and a unit `[x,y,z,w]` quaternion.
- `mounted` uses an authorized `object_id`, `camera_offset`, unit `rotation_offset`, `inherit_rotation`, and `horizon_lock`. The mounting rotation is composed after the inherited object rotation.
- `orbit` uses an authorized `object_id`, `radius`, `height`, `period_ms`, `initial_angle_degrees`, and region-aligned `focus_offset`.
- `keyframed` uses two to 32 `{at_ms, position, rotation}` entries beginning at zero, with increasing elapsed milliseconds. Position interpolates linearly and rotation by quaternion slerp; the final pose holds. The local quaternion convention is +X forward and +Z up.

An object-tracked camera requires an authorized target included in the recording tracks. Avatar tracking uses the separately checked loaded avatar and does not require an object track for that avatar.
Offsets use the stored composed region transform when rotation inheritance is
selected; otherwise they are region-aligned. The focus offset is independent of
the camera offset. Horizon lock uses region Z, otherwise the tracked rotation
sets up. Region-local fixed and keyframed cameras stop capturing their original
coordinates if the viewer crosses regions. A global pose is converted to the
current region frame. Target-dependent tracks report missing or restricted
poses and resume on an authorized reacquisition. The default target-loss
policy is `target_loss: {"mode":"gap"}`. For a currently authorized target whose fresh camera
pose is temporarily unavailable, choose `target_loss: {"mode":"hold_last_pose","max_age_ms":2000}` (1–5000 ms).
The previous pose must remain in the current region and within the camera
reach limit. Frame metadata includes `held_from_us`, the original elapsed time
of the last resolved pose. An absent or restricted target invalidates the
saved pose and produces a gap; no capture or access proceeds without current
authorization. Each camera view keeps its own last valid pose. Both eye and focus remain within 64 m of the avatar. RLVa camera
or location restrictions prevent capture and retrieval.

Optionally include `secondary_view` with a separate camera mode and `secondary_hz` for its independent requested rate. In this form `hz` is the primary view's rate, each rate is 1–60 Hz and the sum must be at most 60 Hz. For example `hz:30, secondary_hz:15` requests a 30 FPS primary capture and a 15 FPS secondary capture. Legacy `secondary_view` with `hz:2` and omitted `secondary_hz` retains its interleaved 1 Hz per view behavior.
The existing secondary renderer supplies one independent color view per actual viewer frame; 30+30 Hz therefore requires an actual 60 Hz viewer and sufficient GPU/encoder/storage capacity,
without changing the primary camera or the native secondary-camera window. Its
independent color target uses the native second-view rendering path and
asynchronous GPU readback. Each
committed frame has a stable one-based `view_index`; filter `recording_camera_frames`
by that index. Cameras preserve each view's region anchor and target authorization.
`near_clip_m` controls the actual independent reverse-Z projection (0.02–2 m, default 0.05 m; far clip is infinite). The native secondary renderer applies ordinary scene occlusion; no independent depth of field, HUD or UI is drawn. Optional `tracking_smoothing_ms` sets the exponential time constant for target views (50–5000 ms). Smoothing is reset across target loss, authorization changes or region changes. The returned pose contains the actual resolved camera position, focus, up, FOV and near clip. Avatar target identity is present only in permission-checked live-session metadata; portable camera pages omit it.

JPEG quality is configurable with `jpeg_quality` from 40 to 90 (default 75). The
viewer prioritizes that user window and other active capture work. A bounded pipeline permits eight issued frames in flight per recording, up to sixteen outstanding native readbacks, and two dedicated encoding workers with eight total jobs. Recording duration (up to 30 minutes), the 128 MiB journal disk budget or configured rolling retention bound long captures; there is no 120-frame snapshot count limit. Committed image payloads remain cached within the journal's retained-byte bound plus the bounded writer queue, and are shared with video export rather than copied on the frame thread. Busy, unavailable, restricted and timeout outcomes are reported. The status includes attempted, missed, queued drops, images and achieved observed Hz per view; an overloaded renderer skips overdue slots and never synthesizes camera captures. Normal stop or duration completion drains already issued frames within five seconds, while permission revocation/cancel releases the pipeline immediately. The track records scheduled and requested elapsed times, resolved pose,
readback and encoding completion times and target full-update serial. It does not
claim exact simulator or GPU timestamps. `recording_camera_frames` lists committed
metadata with a cursor; give `sequence` to retrieve the JPEG and requested diagnostic PNGs. HUD, UI and depth-of-field passes remain unavailable.

Recording v9 supports optional `passes` containing `color`, `depth`, `normals` and/or `object_id`. For diagnostic captures use a bounded 128×128 view. The independent renderer draws the native alpha-tested geometry raster with the same resolved camera pose, separately from temporally jittered color rendering. The geometry includes the available terrain and ordinary selected-view volume surfaces; water, particles, sky, HUD, UI, material normal maps, interaction-only alpha overlays and non-geometric post effects do not supply diagnostic samples. Surface coverage for transparency follows the native visible-pick geometry rule. Samples are geometric raster observations, not simulator collision or solver data. Pixels are encoded as lossless RGBA8 PNG:

- `view_depth_f32_le_rgba8_metres` stores the little-endian IEEE-754 camera-axis positive depth in metres across RGBA bytes; all-zero bytes mark missing depth. Native layer depth bias is retained.
- `view_geometric_normal_rgb8_alpha_valid` stores the camera-space geometric normal from same-draw-record neighboring depth samples. RGB maps [-1,1] to [0,255]; alpha 255 means valid. Boundaries or missing neighbors are explicit zero-alpha gaps.
- `recording_local_ordinal_r8_alpha_valid` requires `object_ids` with up to eight explicitly recorded, currently authorized rigid prim targets. Red channel is the one-based ordinal within that list; alpha 255 means a matching rendered record. Other geometry returns zero. No scene record index, UUID, resident identity, asset identity or texture coordinates appear in the images or portable archive.

A diagnostic request pairs the raw native raster and ordinary color readbacks from the same frame on the recording's elapsed clock, then encodes asynchronously. If color is omitted, only the requested diagnostics are committed. The combined encoded payload is capped at 220 KiB. Missing work is reported as a gap without synthesizing pixels. Query and export reauthorize every selected ordinal target; portable pages include only bounded PNGs and anonymous encoding metadata.

### Timed baked camera video

`recording_video_export` requires the current viewer session, finalized recording ID, `view_index`, `start_us`, `end_us` and `format` (`mp4` or `webm`). The worker selects original committed color JPEG frames over the requested retained interval (at most 60 seconds), checks matching dimensions, and maps them using their original requested elapsed timestamps. An absent frame or time beyond the expected image period is represented by explicit black rather than inventing a captured image. The response describes every source/gap segment, source frame count, original and baked pixel dimensions, and the baked 1 ms timebase. Consecutive original per-view slots preserve actual requested timestamps despite scheduling jitter, while an overdue or missing slot creates a black interval when there is no fresh captured image. A true 30 Hz capture yields approximately 30 distinct encoded source frames per second; the selected native source timestamps determine variable-rate output, without inventing simulator or camera observations. Odd source dimensions gain one black edge pixel on the right or bottom to satisfy the chroma-subsampled encoder without resampling the original image. The video is base64 with SHA-256 and bounded to 4 MiB, with a compatible existing FFmpeg encoder selected from the configured Director path, PATH or installed pack. No arbitrary paths or commands are accepted, and the private temporary directory is cleaned after encoding. Camera and target access are rechecked before delivery. When no suitable encoder exists, the response explicitly reports unavailable. The archive remains the source for lossless diagnostics and original camera metadata.


### Repeatable scenario trials

`recording_scenario` accepts `validate`, `dry_run`, `start`, `status`, `cancel`,
and `report` for a version 1 plan in the exact isolated viewer session. A plan
names a fixture, demo or explicitly isolated live mode, root target, region,
initial position/rotation and their tolerances, speed/settle/timeout bounds,
seat identity, recording capture configuration, and up to four total trials
including repetitions. Each trial may contain reversible native Build `setup`
patches on explicitly named recorded targets, timed held controls, bounded
waits, observable threshold waits, markers and numeric metric assertions.
Up to three `build` steps per trial can apply the same guarded patches while
recording, using `patches` and a bounded `timeout_ms`. A measured build step
records its native batch receipt before advancing.
Set Build, Read, Navigation and optionally Camera permissions to Allow as used.
Setup resolves fresh revisions, uses the guarded batch pipeline and verifies
initial pose after setup. On trial end or cancellation, held controls release
and only confirmed setup and recorded Build changes are eligible for conflict-aware
restoration in reverse batch order.
A conflict leaves the observed newer state and an inconclusive partial report.
Reports include trial evidence IDs, achieved step timings, configuration,
observed metrics, assertion outcomes and cleanup details. The raw captures
remain available through the normal recording tools.

### Reopen a portable page

In a clean isolated viewer session, call `recording_archive` with `action: open`,
the exact archive JSON `payload` returned by `recording_export`, its `sha256`,
and the new `viewer_session`. The viewer validates size, digest, schema,
monotonic sample sequence, elapsed time, anonymous marker timing, face selectors
and the typed privacy-filtered observation values. The response contains an
in-memory `archive_id` and the validated historical page; `get` retrieves it and
`close` releases it. The page contains no link to live object or asset identities.
Original camera views replay independently against the same elapsed timeline;
missing or unauthorized frames remain absent, and legacy camera pages use view 1.

The importer accepts at most four open pages, 16 observations per page and a
512 KiB payload. No filesystem path or network resource is opened.


### Triggered capture windows

`recording_triggers` arms up to eight rules on a created or running recording.
Each has up to four predicates selecting a recorded track, exact field and optional
face. Conditions are numeric `above`/`below` with hysteresis, numeric `change`,
and `missing`; combine with `all` or `any`. Record
`spatial.minimum_terrain_clearance` to use the minimum signed clearance across
the five scale-box terrain probes in a numeric threshold. The scalar is unknown
when any of the five terrain observations is missing; it is diagnostic
geometry, not measured collision contact. Specify `debounce_us`, `cooldown_us`,
`max_age_us`, `pre_us` and `post_us` explicitly. Pre/post and freshness are limited
to 60 seconds. Status returns the original elapsed-time window, available history
boundary, post-window elapsed coverage and marker queue status. Trigger markers are
committed to the normal journal. Query each relevant track for the returned interval,
retaining gaps and actual marker/sample commit status. Overlapping windows reference
the same bounded recording and do not duplicate observations. The frame-side ring
holds up to 5,000 queued sample references and the eviction boundary per track, so differently phased tracks can establish coverage across an exact 60-second window; original values remain in the existing
bounded journal. `disarm` disables new triggers without erasing committed evidence.


### Portable camera pages

An archive export may explicitly include `include_camera: metadata` or
`include_camera: images`, with current Camera Allow and Read access. The
viewer rechecks camera target authorization before delivery. Up to four
committed frames are included from the requested elapsed window, stripped
of target and region identities. The original frame sequence, request,
readback and completion times, anonymous pose, optional original held-pose
elapsed time, dimensions and explicit availability are preserved. `camera_after_sequence` independently pages
camera frames. Encoded images are limited to 256 KiB per page and the total
archive to 512 KiB; `has_image` remains true if the image itself does not fit.
Reopening validates dimensions, JPEG bytes and frame ordering locally. No
current scene or live object is bound to imported camera data.

The `spatial.terrain_probes` recording field captures signed terrain clearances at
five rotated scale-box bottom points, including the world-space origins and
available terrain normals. Missing terrain remains unknown. Sampling reuses
received heightmap data without issuing simulator requests; it is subject to the
same frame and recording budgets as other fields.


### Historical diagnostic images and vectors

Replay can display the closest committed camera JPEG for each selected run
within the requested maximum sample gap. Current Camera/Read and target access
are checked throughout. A bounded background decode feeds the local UI texture;
when the selected image changes, goes missing, or loses authorization, its
previous image disappears. The primary camera remains free for inspection.
Record root `motion.velocity` and `motion.acceleration` to display historical
vectors and `spatial.terrain_probes` to display the received terrain observations,
signed clearance and normals. Missing ground observations display the probe
origin only. Child velocity without known region frame is not drawn as a world
vector. Paths retain the region and hierarchy discontinuities.


### Offline fixture evaluation and vehicle metrics

`recording_scenario` with `action: fixture_report` evaluates a version 1
fixture made of sorted elapsed-time samples (position and velocity arrays,
explicit null for missing values), named marker times, normalized horizontal
heading, maximum sample gap, stopping speed threshold and assertions. It does
not start a live trial or issue controls. The result distinguishes pass,
fail and inconclusive, including missing or gapped observations. Vehicle
metrics include path distance, lateral drift, peak speed, impact speed at an
explicit `impact` marker, subsequent rebound height, observed stopping distance
from `brake`, and elapsed recovery from `impact` to `recovery`. These are
observed or explicitly annotated events; they do not infer collision forces.
The live runner uses bounded observed native pose samples and the same metric
logic. Place event markers in the appropriate trial steps; preserve the recording
for original sample comparison and timing evidence.

### Replay a portable archive locally

Open a validated portable page with `recording_archive`, then use
`recording_replay` with `action: "open_archive"`, up to four `archives` selectors,
`local_origin: [x,y,z]`, `start_offset_us`, `duration_us`, `max_gap_us`, and
`stream: "stored"`, `"predicted"`, `"received"`, or `"rendered"`. Each selector has `archive_id` and an
optional `anchor_us` or `marker_sequence`. The original anchor pose is mapped
to the explicitly selected current-region point, within 64 metres of the avatar.
Subsequent observed displacements and rotations render as an anonymous local
ghost. The archive does not restore a live object, its region identity or its
parent hierarchy; consequently trails are omitted when continuity cannot be
established. Received replay requires native received-update provenance. Root poses use the
original region-frame received values. For linked children, record
`motion.composed_received_position` and `motion.composed_received_rotation`
with `every_received_update` cadence. The viewer composes the raw local offset
and rotation with the loaded parent hierarchy at application time, preserving
the original raw fields separately if selected. These composed observations
are labelled calculated, and can be replayed in anonymous archives without
disclosing live parent identities. Unresolved parent chains remain gaps;
the parent basis is the viewer's observed state at application, which may
precede the child packet's receipt.
Rendered replay requires a presented native primary-frame acknowledgement and
recorded rendered model pose. Both streams preserve the respective recorded event
times and step through those observations. Missing samples remain gaps. The same play, pause, seek and step
controls apply. Original authorized JPEG frames remain synchronized at their
archived timestamps when Camera access is available. Closing an archive also
closes any replay using it.

### Numerical recording summaries

Use `recording_query` with `summary: {"field":"motion.angular_speed", "buckets":16}`
to calculate exact scalar statistics over the selected committed time window.
For a face property also specify `face`; optional `source` and `freshness` filter
observations without converting them into another source. The response contains
counts, mean, p05/p50/p95, and original timestamp/sequence for each minimum and
maximum. Each time bucket retains first, last and extrema, with empty buckets
representing gaps. Coverage reports observed, missed-schedule, unavailable,
filtered and excluded counts. Live queries use a committed journal prefix.

Use `exclude: [{"start_us":500000,"end_us":750000,"reason":"external impact"}]`
inside the summary to omit an explicitly identified interval. Raw samples and
markers are unchanged and remain queryable. The summary supports at most 64
buckets and 16 exclusion intervals per query; it streams the bounded journal
on the asynchronous query worker rather than allocating full capture snapshots.

Each trigger window retains separate pre/post coverage for every configured
track, including first/last original sample times and sequence numbers,
queued and available snapshot counts, and missed schedule intervals. An absent
track has explicit zero coverage. `prehistory_complete` says that every track's
reference ring reached the entire requested pre-window; per-track coverage
still reports missing samples. `post_complete` marks the elapsed end boundary,
while sample counters describe what actually entered the journal queue. Query
committed rows for evidence. Overlapping windows share sample references and
retain independent coverage, even after the rolling reference ring wraps.

A rule may specify `burst: {"track_id":"root","cadence":{"mode":"hz","hz":20},"duration_us":500000}`
within its post-window to temporarily increase a configured track's fixed rate.
Admission validates the highest possible overlapping rates against the 80 Hz
aggregate cap. Overlapping bursts use the fastest admitted cadence and restore
the pre-burst cadence when the last window expires. The recorder journals each
actual cadence transition with its original elapsed time and configuration
revision. Existing burst windows finish when disarming; normal edits to an
actively overridden track wait for automatic restoration. `recording_triggers`
reports the active baseline rates and any refused or unqueued burst transition.
### Historical local control context

For a finalized local recording that opted into control capture, historical
replay shows the last committed local control observation at or before its
cursor, within the requested maximum gap. The status exposes the original
sequence, elapsed time and requested/prepared/captured flags. The overlay
identifies these as local controls at their original observation time.
An older or unavailable observation is omitted. Archive replay does not infer
control data from motion, and replay never emits inputs or simulator commands.


### Configured diagnostic rays and sampled sweeps

A track selecting `spatial.configured_probes` may define up to five `probes`
at its own cadence (maximum 5 Hz, at most ten sampled rays per observation).
Each `probe_id` is a stable local identifier. `frame` is `prim_local` or
`global`, `origin_mm` is three integer millimetre coordinates, `direction`
is a nonzero three-integer vector normalized by the viewer, and `range_mm`
is from 1 to 64,000. Origins must be within 64 m of the selected subject.
Select `terrain`, `water` and/or `viewer_geometry` in `sources`.
`viewer_geometry` requires 1–4 distinct UUIDs of other explicitly recorded
track targets. The viewer excludes every member of the subject's own
linkset even when separately selected. `sweep_radius_mm` (0–500) opts into
five parallel rays, a center and four offset rays. This is a sampled
clearance estimate, not a continuous swept volume or simulator collision.

```json
{"track_id":"chassis","object_id":"00000000-0000-0000-0000-000000000001","fields":["transform.region_position","spatial.configured_probes"],"cadence":{"mode":"hz","hz":5},"probes":[{"probe_id":"belly","frame":"prim_local","origin_mm":[0,0,-300],"direction":[0,0,-1],"range_mm":4000,"sweep_radius_mm":100,"sources":["terrain","water","viewer_geometry"],"targets":["00000000-0000-0000-0000-000000000002"]}]}
```

Record the selected surface as another track in the same configuration. The
field contains every sampled ray origin and normalized global direction,
range, source results, and hit positions, distances and normals when known.
Vertical terrain rays use received bilinear heights; nonvertical terrain
rays sample at most every 0.25 m and refine a sign change. A `no_sampled_crossing`
is not proof that a tangent or narrow crossing was absent. Incomplete terrain
or a water ray crossing an unresolved region remains unknown. Water is a
received horizontal plane. Selected prim intersections use the viewer's
current native triangle picker, including the geometry's actual LOD and
stand-in status, independent of texture alpha. Hidden, unloaded or unsupported
geometry returns unknown. Relative speed, where available, uses received
same-region root velocities; it is not a contact velocity. Material code is
the reported prim preset, with no texture, mesh or material UUIDs exposed.
The selected source object and all configured surface targets must remain
currently authorized for historical query. The nested observation is not a
portable numeric export field. No server physics hull, solver contact, force,
or impulse is inferred from these rays.

Optional configured sources use a 2 ms soft observation budget after motion extraction. Later rays retain their original positions and directions but report `probe_cpu_budget` when work is shed. A native triangle query already executing cannot be preempted.

Local replay displays the recorded configured ray origins, ranges and available
surface hit positions/normals on the historical pose. Unknown surfaces yield
no hit marker. Current access to configured surface targets is checked during
replay, including after loading; their loss closes the affected historical view.


### Restart discovery and recovered property queries

New recordings are stored below the current locked viewer profile and a
one-way digest of the grid and account UUID, with a separate subdirectory
for each viewer login session. Earlier unscoped recording directories are
not automatically associated with a later login. `recording_list` launches
a bounded background recovery scan for the current profile/grid/account
and returns `recovery.pending`, `recovery.failed`, `recovery.truncated` and
historical recording descriptors. No local paths, account hashes or raw
manifest contents are returned. Current-session recordings remain in the
existing `recordings` list. A writer's native file lock is held through
terminal flush; still-draining prior writers are excluded from recovery.
An interrupted but quiescent prior session is identifiable even when its
terminal marker is missing.

Use the recovered recording ID and one listed `track_id` with the current
`viewer_session` and ordinary `recording_query`. Current object and field
permissions are checked at submission and again at delivery. Recovered
journals support the committed property interval and numeric summary, not
new capture, or implicit camera or diagnostic event reopening. Status is
historical, repeated stop is idempotent, and restart is refused. Explicit
`recording_delete` is asynchronous and validated against the exact prior
account/session directory and writer lease. Other accounts, profiles and
active-session journals do not participate.

### Environment and parcel context

Select the following fields in the same object track to correlate environmental
changes with motion and probes:

- `environment.wind_velocity` is the native interpolation of the received
  regional wind lattice at the prim's region position, in m/s.
  `environment.wind_age` records local monotonic seconds since the last
  network-stamped Wind layer. An unreceived lattice is unknown, and an observed
  zero wind remains a real zero measurement. No server wind timestamp is inferred.
- `environment.parcel_local_id` and `environment.parcel_flags` use currently
  known received parcel bitmaps covering the prim. Unresolved parcels are
  unknown; there are no extra land requests or owner identifiers in these fields.
- `environment.viewer_sun_direction` and `environment.viewer_moon_direction`
  are the actual shown local sky directions for the main viewer when its main
  region matches the recorded target. Personal lighting and transitions may
  affect them. They do not describe separate environments evaluated for each
  remote object or parcel.

These fields preserve their source and availability through the existing
keyframe, delta, query and replay paths. Location restrictions are respected.

### Every received object update

A track with `"cadence":{"mode":"every_received_update"}` is driven by the
native application of network-stamped full and terse object reports rather
than a periodic viewer timer. It can capture more than one update applied in
the same native frame, and creates no synthetic samples when no report is
received. Up to four native event tracks (received or rendered) can coexist with periodic tracks in a recording. Configured spatial rays and temporary rate bursts require periodic
cadence.

The event's `source_event` contains the real local receipt offset (signed
microseconds from the recording start), application time, per-object report
serial and full/terse classification. The observation time is the native
application instant. A receipt may precede the recording start if its
application was queued. Reported pose, velocity and acceleration use the
decoded report before local optimistic edits or prediction can change it.
Other requested fields retain their original source and freshness rules.

The native and periodic tracks share the existing eight-sample, 2 ms soft
frame budget and bounded writer queue. Event-specific due and drop counters
include selected reports the recorder cannot admit, including a busy bridge.
When the target is unresolved the recorder does not retain its report
identity or raw metadata; a revoked permission terminates capture. The
indexed journal and portable archive/JSONL retain the event's provenance;
event pages exported to CSV include a source-event column. This is viewer
receipt/application timing, without server timestamps or raw network packets.

### Every acknowledged native primary frame

Use `"cadence":{"mode":"every_rendered_frame"}` with object fields such as
`motion.rendered_position`, `motion.rendered_rotation` and
`motion.rendered_scale`. The recorder samples permitted object properties
and the actual eligible rigid draw models immediately before the normal
primary window render submission. It associates those models with the
renderer packet index and commits them only after receiving that packet's
native backend result. Multiple independently acknowledged packets are kept
separately. Offscreen snapshot/film jobs and hardware-generated duplicate
presents are not new primary frame observations.

`source_event` carries each real submission, backend acknowledgment and
main-thread receipt time in microseconds on the recording clock, the packet
index and the native presented, unshown and window-refused flags. This
measures local CPU handoff and acknowledgment, not GPU completion or display
scanout. Model fields use the actual selected rigid face draw records and
valid rigid mover placement, with translation in the object's region axes.
They do not prove that pixels of the object were visible. Unsupported,
unloaded, rigged, attached, flexible, hidden, inconsistent or unshown
geometry has unknown rendered model values. Other captured fields retain
their own source labels.

Native rendered and received tracks share the periodic recorder's frame
work budget, local writer queue and source authorization checks. Staging
holds at most eight pending packet observations and rechecks the target
before writing. Status exposes native submission/ack counts, staged sample
counts, pending observations, queue notification losses and missing results.
Stopping or replacing a renderer closes the pending samples explicitly.
No additional GPU mapping, screenshots or render waits are required.

### Physically bounded rolling retention

Set `rolling_retention_ms` on the recording configuration to keep a rolling
window of evidence. The value must be between 1,000 ms and `duration_ms`,
inclusive. Omitting it retains the original bounded journal. The recording
duration still limits capture.

The writer partitions a rolling journal into independently reconstructible
segments, promotes the first retained sample for each track to a keyframe
when necessary, and removes complete expired segments. The exact logical
cutoff is `retained_start_us`; physical segment deletion follows the same
cutoff at segment boundaries. Concurrent readers can briefly defer physical
rotation, and the hard journal byte ceiling remains enforced.

Query, summary, event, camera and comparison responses expose the retained
cutoff. Data before it is no longer available, and queries spanning that
interval explicitly identify evicted history. Sequence identifiers and
original observation timestamps remain unchanged. Storage status reports
retained bytes and cumulative evicted events. A repeated request for an
evicted marker returns its original sequence and an eviction indication.
Trigger windows may reference prehistory that has since expired, so consult
their retained coverage before treating a window as complete. Exports and
restart recovery respect the cutoff and omit evicted evidence.

### Native timing, transport, and correction fields

`timing.packet_sequence` and `timing.packet_kind` identify the UDP packet
which carried a selected object's report. Received-event provenance includes
its optional sequence. Cached notices identify the cache notice rather than
the original cached payload. Sequence counters are scoped to simulator
circuits; unrelated messages consume sequence numbers and a gap between
object reports alone cannot establish packet loss or script timing. Receipt
is the local session datagram handler time, application is the native world
update, and no server clock timestamp is inferred.

`motion.correction_position`, `motion.correction_rotation` and
`motion.correction_smoothed` describe the difference from the prior predicted
local pose to the decoded report and the native correction path's smoothing
activation. They are unknown on first reports and coordinate frame changes.
Use `motion.predicted_*`, `motion.reported_*`, and the acknowledged
`motion.rendered_*` fields to distinguish prediction, report and rigid model
observations. A 0.5-second query can correlate them by local elapsed time.

`timing.viewer_frame_serial`, `timing.viewer_frame_time`,
`timing.viewer_frame_age`, `timing.viewer_fps`, `timing.viewer_work_time`,
`timing.viewer_cpu_encode_time` and `timing.viewer_gpu_latest_time` carry the
last native frame measurement. The work time is wall time excluding the
limiter and can include pacing waits; GPU time uses the existing asynchronous renderer timestamp result for a
native primary packet; `timing.viewer_gpu_frame_index` identifies that
packet exactly, and `timing.viewer_gpu_result_age` is its local harvest age.
The frame serial makes repeated samples distinguishable from newer metrics.
A frame older than three seconds has stale measurements. Unavailable GPU
timing is unknown.

The `timing.session_*` fields describe the active session's aggregate
network counters and queue pressure across simulators. Cumulative counters
are rebased to the first measured frame of the current login. Throughput
and confirmed loss ratios use differences over the real consecutive-frame
interval, reported in `timing.session_rate_interval`. Confirmed losses may
have been declared after their original datagram interval; provisional
sequence gaps and late arrivals have separate counters. Offline demo network
metrics are unknown. `timing.main_ping` and its age are available only for
a matching current main region and an actual round trip, and stale after
ten seconds. Main-region handoffs have their own serial and local age.
Simulator FPS, dilation, script and physics timing remain independently
sourced from matching received simulator statistics. No raw packet payload,
circuit address, private traffic or inferred server clock is exposed.

### Derived motion analysis of committed observations

The existing `recording_query` summary supports `motion_metric` on a recorded
vector or quaternion field. For example:

```json
{"viewer_session":"vs-example","recording_id":"rec-example","track_id":"root","start_us":1000000,"end_us":1500000,"summary":{"field":"transform.region_position","motion_metric":"path_distance","max_gap_us":200000}}
```

`component_x`, `component_y`, `component_z` and `magnitude` summarize a
three-component observation, such as reported velocity. `displacement` is
the straight-line distance from the first observed position of the current
continuous segment, and `path_distance` accumulates the chords between its
observed positions. Neither is a claim about an unobserved trajectory.
`curvature` uses the circumcircle through three nondegenerate consecutive
positions (Menger curvature, 1/m). `relative_speed` uses the change in a
child's parent-local `transform.position` over the actual observation
interval. `angular_speed` uses the shortest quaternion arc over that
interval, treating opposite quaternion signs as the same rotation.

`jerk` uses differences of `motion.acceleration`, and
`angular_acceleration` uses differences of `motion.angular_velocity`. These
report-based derivatives require recorded `timing.update_serial`,
`timing.update_age` and `object.parent_id`. Native received-event provenance
supplies the exact receipt offset; periodic capture uses the recorded
update age to recover the local receipt time and skips repeated reports.
A native event sequence gap resets the derivative. Periodic derivatives
estimate the average change over the observed reports, regardless of
unobserved intermediate reports. They are not simulator solver quantities.

Record `object.parent_id` alongside parent-relative or raw/predicted local
pose fields to separate reparenting. Temporal metrics reset across missing,
excluded, filtered, stale, or incompatible coordinate samples, missed
intervals, or gaps above `max_gap_us` (1,000–5,000,000, default 500,000).
A missing native received-report serial also resets a temporal analysis; raw received pose estimates use receipt time. Region-coordinate motion resets on a region change; global-coordinate
motion can continue across a matching permitted UUID when observations remain
continuous. A segment begins at a known zero distance, and a derivative
without enough compatible observations is unavailable. Every returned
extremum and bucket point carries the original elapsed time, sequence,
`window_start_us` and `measurement_interval_us` of its supporting evidence.
The summary includes explicit discontinuity and repeated-report counts,
retained history information, and original observation coverage.

For two separately authorized targets, `recording_compare` accepts the
recorded `transform.region_position`, `transform.global_position` or
`motion.rendered_position` field. Set both anchors to the same elapsed
instant in the same recording for relative motion. Its rows include the
original nearest observations and alignment errors, the candidate-minus-
baseline `delta_vector`, and the vector's length as `delta` (tolerance in
metres). Region-frame positions in different regions are incompatible;
resolved global positions can compare across regions. No interpolated
observations are inserted. Existing scalar comparison remains unchanged.

The property catalogue also exposes stored texture animation parameters,
particle configuration, attached-sound request state, media presence,
bound and pending native geometry LOD, and direct known seated-avatar
counts. These describe received configuration or existing viewer state;
they do not claim audible playback, particle visibility, precise LOD
pixel visibility or authoritative occupancy. Protected textures, sounds,
particle target identities and media URLs are never returned. Select
`contents.item_count`, `contents.script_count`, `contents.snapshot_age` and
`contents.inventory_serial` only on an owner-permitted prim with an existing
`object_contents_list` snapshot. The existing 10,000-item listing cap and
120-second freshness limit apply. A changed inventory serial invalidates
the metadata and passive capture does not issue any contents or asset
requests. Actual simulator center of mass and inertia are explicitly
unsupported, alongside measured mass and solver contacts.


A trial may also anchor to an observed path distance:
`{"kind":"path_distance","start_us":0,"end_us":5000000,"distance_m":3.0,"max_gap_us":250000}`.
Record `transform.region_position` in both tracks. The worker searches at most
4,096 committed observations per anchor and uses the first original observation
that reaches the requested accumulated distance from the first sample in the
specified interval. The report includes observed distance, original elapsed
anchor and search bounds. Missing samples, excessive gaps, expired history and
region transitions before the crossing invalidate the anchor. The aligned trial
grid then uses the existing nearest-observation policy.


### Background simulated control and rendering mode

`navigation_control` with `action: "automation_mode"` and either or both `background_inputs` and `foreground_rendering` sets temporary per-login options. Authorized MCP simulated input works independently of foreground focus by default. The background input setting can explicitly disable this behavior for the current login; foreground rendering defaults to false. Use `navigation_status` to inspect the resulting `automation_mode`, `focused`, `background_input_available` and held-input state. Background input uses the same native movement levels, script-captured clicks, viewport coordinates and mouselook deltas as ordinary MCP controls. It does not send operating-system keys, move the system pointer or capture the unfocused desktop cursor. Secure or locked desktops detected by the viewer, minimize, loss of world state, manual viewer input, cancellation and permission revocation release held controls. A focus change releases a spanning pointer gesture; a separately authorized background press is admitted only in an available viewport. The green automation Cancel control releases active input and restores foreground pacing. The next authorized input request uses the default focus-independent behavior; new logins restore defaults. Access revocation stops input and restores ordinary pacing. The render option removes the background frame cap for that login while preserving the configured foreground/CLI cap, other viewer peer throttling, power/thermal throttling and intentional minimized gaming mode. It does not promise frame throughput the GPU cannot sustain.

For continuous driving, renew overlapping finite holds before their deadline. Combining `forward` and `turn_left` in one lease keeps both native levels present. Use a lookahead target on a continuous route, keep throttle held during turns, reduce the command rate only as needed, and release all levels on stop. Record actual control and motion timing to distinguish vehicle behavior from input timing.
