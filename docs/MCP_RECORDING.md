# MCP local recording sessions

The recording foundation uses the versioned [object property contract](MCP_PROPERTY_SCHEMA.md) and the same live object authorization checks as Build inspection. It records local observations without moving, selecting or modifying the object. The viewer samples independently of active MCP requests.

## Lifecycle

All calls identify the current `viewer_session` from `viewer_status`. A recording belongs to that session and its profile. The MCP capability group `recording` version 1 advertises the available operations.

1. `recording_capabilities` discovers limits and supported track/cadence types.
2. `recording_create` accepts an idempotent client request ID and configuration. The viewer allocates a fresh recording ID and opens a local writer asynchronously.
3. `recording_start` starts sampling immediately or after `start_delay_ms`, using the monotonic recording clock. Repeating start while scheduled/running is safe.
4. `recording_update` changes one track cadence, records a configuration revision, and schedules the new rate from the update instant. A full writer queue refuses the update before changing it.
5. `recording_status` and `recording_list` report actual state and counts. No polling is required to drive the capture.
6. `recording_stop` ends sampling immediately and lets the background writer drain. Repeated stop leaves the same terminal reason and time. Duration expiry, read permission revocation, access shutdown and login changes also stop the recording.
7. `recording_delete` deletes only a finalized recording from the same viewer session. Deletion is asynchronous and idempotent within the session; an active recording must be stopped first.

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

The first implementation uses versioned JSONL journals and a companion offset index. SQLite was considered, but a line journal allows append-only writes without a new database dependency, simple bounds, and recovery up to the last complete indexed event. The local interval helper seeks to a preceding keyframe, applies deltas, and reconstructs bounded selected intervals. No storage-query/export MCP API is exposed until access filtering is implemented in #62 and #63.

Files are kept under the current profile's `mcp-recordings/<viewer_session>/<recording_id>/` directory. Each session has `manifest.json`, `journal.jsonl`, `index.jsonl` and a terminal marker when finalized. The manifest records the wall anchor; events carry monotonic elapsed microseconds, a sequence, configuration revision and actual viewer sample time. Missing terminal markers identify interrupted journals during exclusive local recovery. The writer never touches another viewer session. The frame thread does not perform journal writes, compression or deletion.

The initial limits are four recordings per viewer session, eight tracks per recording, 16 fields and eight explicitly selected faces per track, 1–20 Hz or intervals of 50–10,000 ms, aggregate 80 Hz per recording, a shared eight-sample frame budget, a 64-event writer queue, and 128 MiB of journal/index data per recording. Durations are bounded at 30 minutes, even for manually stopped sessions. Frame-budget and queue drops are explicit, with written counts and bytes exposed separately. A dropped delta does not advance the stored baseline.

Field permission checks run at each sample. A lost or refused object produces an availability record without protected values, clears the track's keyframe baseline, and the next authorized observation starts a fresh keyframe. Subsequent query/export must reauthorize old data as well. Only safe schema fields are persisted, never protected asset identities or credentials.

This is the initial object-property recording path. Camera and statistics tracks, distinct received/rendered timing sources, rolling retention, automatic cross-restart discovery and historical query permissions are subsequent integration work under #47 and #43. Capture cancellation is available through `recording_stop`; the viewport activity indicator integration is tracked by #39.
