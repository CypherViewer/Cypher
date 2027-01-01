# MCP object property contract

This is the shared wire contract for object inspection, edits, local recordings and replay (#46, #47, #48). Version 1 covers the existing safe Build observations and names the first unavailable physics fields. The catalogue is maintained in `folderstorm-mcp-bridge/src/object_properties.rs`.

## Discovery and selective inspection

`build_property_catalogue({})` returns schema version 1 and the supported field paths, their value kinds, units, sources, face scope, documented edit ranges, wire quantization steps where known, enum values, limitations and existing edit command (if any). The discovery call does not inspect objects.

```json
{
  "schema_version": 1,
  "targets": [
    {
      "object_id": "00000000-0000-0000-0000-000000000001",
      "faces": [0, 1]
    }
  ],
  "fields": ["transform.position", "transform.rotation", "transform.scale", "face.color", "physics.mass"],
  "refresh": true
}
```

Call `build_object_inspect` with this shape, substituting a real permitted object UUID. A batch is limited to 16 distinct objects, 64 paths and 64 explicitly selected faces per prim. Omit face selection to sample the loaded faces; unknown faces and unavailable texture entries do not produce fabricated values. An unsupported field carries an explicit availability state. Values for a denied target are not returned.

`refresh: true` asks the simulator for object properties, with a 20-second bounded wait. Transform and texture-entry values remain viewer-cached. A read does not change the Build selection. Each returned snapshot has a revision compatible with the existing guarded edit path; a fresh permissions read is required where existing edit tools demand it. When the same object, field mask and face selection is read again, supply its earlier `since_revision` in the target. Changes compare field values, availability, source and frame; timestamps alone do not count. A missing, expired, incompatible or different-region revision returns a full current snapshot and a stale delta status. History is bounded per login and cleared when access ends.

## Semantics

- Object and root UUIDs identify prims. The parent UUID is resolved from the actual parent region and local key; a nil UUID means a world root and an unknown value means unresolved parent. Face indices are zero-based and local to the prim. Loaded member lists are not proof of complete server topology.
- Position and orientation refer to region space for world roots and parent space for attached or linked children. Rotation is a unit quaternion ordered `[x,y,z,w]`. Scale is the prim-local scale in metres, not a bounding box or the collision dimensions. UV rotation is radians, repeats and offsets use S,T, RGBA is 0–1.
- `sampled_at_unix_ms` is the local observation clock shared by the batch. It is not the time of an underlying simulator update. The schema sample wall clock is independent of packet receipt, simulator clocks and renderer acknowledgment. Select the separately defined timing, native received or rendered recording fields for those local observations; server solver internals remain unavailable. Wire quantization is catalogue metadata for received texture entries; it does not guarantee precision of local preview values. Cached viewer state may include a local preview; explicitly refreshed properties are received from the server.
- Availability is separate from value. Unknown, unsupported, pending, stale and permission-denied observations cannot become numeric zero. Source and freshness distinguish cached viewer state, server properties and derived values. Predicted positions and rotations use the explicitly labelled native viewer prediction. Rendered GPU measurements and script-reported values require separately established provenance.
- Object inspection uses the effective Move/Modify and ownership gate, its creator permission checks and texture classification. `permissions.effective` and `permissions.actions` describe simulator rights and action eligibility. Raw owner/base/next-owner permission masks are redacted for non-personally-owned objects. History is invalidated on observed root, ownership, grant or group-context changes. No protected texture, mesh or material UUID is emitted. New captures and exports must reuse the same filtered representation.
- Serialized snapshots preserve unknown field paths and additional metadata, including older schema versions. An unsupported version requested for a current live read is refused and clients should discover the current catalogue.

## Native Build control-to-MCP matrix

The matrix covers the integrated native Build adapters exposed through MCP. All edits use the applicable Build policy, current object and region, location and RLVa restrictions, guarded revisions and simulator readback or an explicit unconfirmed result. A supported command does not establish live-grid parity across every permission or simulator configuration. The `action_permissions` results describe current eligibility and the individual command must still validate its arguments.

| Native control / source | Integrated MCP actions and permission requirements | Observations and remaining limits |
|---|---|---|
| General: name and description (`build/ui/general.rs`, `build/edits.rs`) | `build_object_edit` with a permission-stamped revision and effective Modify | `object.name`, `object.description`. Refreshed properties when requested |
| General: owner/group, deed, sale, click action, search, permission masks | `build_object_edit` click action requires a received volume, effective Modify and fresh permission revision. Buy requires an existing sale. `build_object_next_owner_set` requires personal root ownership, effective Modify and fresh owner Transfer rights. Inventory permissions use their own guards | Base/owner/next-owner CMT, effective flags, action eligibility and numeric click action. Native sale listing, search, group assignment, group sharing, everyone Move/Copy and group deed use guarded General edits |
| Object: position, rotation, size and fixed pivots (`build/ui/object.rs`) | `build_object_transform` requires native Move for root movement and rotation. Child movement and resize require both native Move and Modify. Fixed pivot rotation preserves the specified anchor | `transform.*` including coordinate frames. Physical roots support direct movement and rotation. Physical child transforms, physical resize and linked-root resize are refused |
| Object: link/unlink, root and children | `build_object_link`, `build_object_unlink`, `build_object_edit` aliases require native linked Move plus Modify and nonphysical rezzed objects | `build_linkset_inspect` paginates loaded topology. A loaded member list is not authoritative server topology |
| Object: rez, duplicate, delete, return | `build_rez_primitive`, `build_rez_inventory`, `build_object_edit` duplicate/delete/return. Rez and duplicate require a buildable destination. Duplicate additionally requires native root Copy. Delete and return require personal ownership, root Move and an unoccupied, nonphysical rezzed root | Existing receipt and confirmation rules. Duplicate identifies observed candidate roots rather than assuming a returned ID |
| Object: standard parametric shape, taper, cuts, hollow, twist, shear, path and profile | `build_object_shape` uses native numeric controls on supported non-flexible parametric prims with effective Modify. Primitive rez supports all 13 native parametric Create-tool shapes (cube/box, prism, pyramid, tetrahedron, cylinder, half-cylinder, cone, half-cone, sphere, half-sphere, torus, tube, ring) | `geometry.*`, normalized native controls and verified packed shape. Standard native parametric base-type conversion is supported; native sculpt base conversion, stitching and orientation flags are supported with permission-aware texture selection; mesh and noncanonical editing remain restricted |
| Features: flex, light, projector, animated mesh and reflection probes | `build_object_feature` requires a received volume, fresh permission revision and effective Modify. Coupled flex/probe changes require confirmed root Modify. New projector texture requires effective Copy, Modify and Transfer on an inventory item | `feature.*`. Supported compound native transitions are confirmed together. Sculpt/mesh conversion for parametric reflection probes is refused |
| Physics: shape, friction, density, gravity multiplier, restitution, physical material, physical/phantom/temporary flags (`build/ui/features.rs`) | `build_object_physics` requires effective Modify and current revision. Per-link parameter writes also require fresh complete `physics.revision`. Flags only on root. Native material preset code supported | `physics.*` where capability response provides values. No mass or collision dimensions inferred. Unverified mesh shape changes and root shape None are refused. Collision visualization remains UI-only |
| Texture: color/opacity, glow, fullbright, UV transform, bump, shiny and mapping (`build/ui/texture`) | `build_object_surface` requires effective Modify on an eligible nonphysical rezzed prim. Selected faces or all faces. Replacement inventory textures require effective Copy, Modify and Transfer | `face.color`, `face.glow`, `face.fullbright`, `face.uv_*` and legacy bump/shiny/mapping. This path refuses PBR faces |
| Texture: legacy normal/specular maps, alpha modes, PBR materials and overrides | `build_object_material` requires effective Modify on a nonphysical rezzed prim and a current object revision that includes override state. Selected faces or all faces. Replacement inventory material/map items require effective Copy, Modify and Transfer. Supports native legacy patch/reset, PBR asset selection/override/reset | Permission-filtered legacy definitions, stored PBR override values, anonymous texture states and media presence. Effective protected base asset values and identities remain unavailable. Media settings use the guarded ObjectMedia capability. Independent occlusion remains outside the simulator material model |
| Contents (`build/ui/contents.rs`) | `object_contents_list`, put/rename/remove, take, script creation and script tools with fresh contents snapshot and applicable personal ownership, effective Modify and item rights | Contents are a separate permission-filtered snapshot. Passive capture can record only bounded aggregate counts, age and inventory serial from an existing verified listing. Protected asset IDs remain hidden |
| Arrangement: align, grid snap, transform handles and reversible batches (`build/edits.rs`, `build/ui/tools.rs`) | `build_objects_align`, `build_objects_snap_xy` require distinct current-region roots with native Move and fresh permission revisions. `build_batch_preview`, `build_batch_start`, `build_batch_status`, `build_batch_cancel`, `build_batch_restore_preview` reuse ordinary guarded operations and selected-value checks | Loaded-linkset bounds, grid transforms, per-step receipts and conflict-aware restoration. UI clipboard, visual transform handles and edit-history interface operations remain local. Asset-changing, material-preset and topology changes are excluded from reversible batches |
| Particles, media configuration and other specialist editors | No generic MCP editor for these fields | Unsupported mutation. Native particle, attached-sound, media-presence and texture-animation configuration and bound/pending LOD are observed without URLs or asset IDs |
| Physics solver forces, contacts, server-only collision response | No observed server solver data | Unsupported. #47 records available viewer observations and explicit probes without claiming server internals |

## Tests

The typed schema tests cover version round-tripping, unavailable fields and value/frame change detection. The specialist Build regression refuses unsupported arbitrary agent-owner transfer, particle, media, sound and mesh conversion writes before any command is sent. Viewer tests exercise selective reads against the demo fixture, permission denial and changes since revision. A recording fixture can serialize the same snapshot type without converting or inventing data. Recording and native Build adapters use this contract. New field definitions and adapters must update the matrix.

## Paginated loaded linksets (Build capability v5)

`build_linkset_inspect` accepts any permitted member UUID, `fields`, optional
`refresh`, `offset` (default 0) and `limit` (default 16). The first page returns
`linkset.root_id`, `topology_revision`, `loaded_prim_count`, `seated_avatar_count`
where permitted, and `next_offset`. Supply that revision on later pages. A change
to loaded membership, parentage, local keys or observed root authority returns
`stale`. Restart from the first page in that case.

```json
{"object_id":"00000000-0000-0000-0000-000000000001","fields":["object.parent_id","transform.region_position","geometry.kind","geometry.hollow","bounds.region_min"],"limit":8}
```

The root appears first, then loaded member UUIDs in stable order. The viewer
does not have authoritative server link numbers from this data. Seated avatars
are excluded from geometry. The revision guards topology, while property samples
and individual edit revisions are captured at the time each page is returned.
Loaded children may be incomplete or stale as the simulator delivers updates.

Schema v1 adds safe normalized parametric shape values, geometry kind (mesh,
sculpt or parametric), composed region and global coordinates, attachment
point, permission-filtered refreshed owner/creator/group UUIDs, and cached
motion channels. Shape parameters that cannot describe mesh or sculpt geometry
are explicitly unsupported. Composed poses require a resolved rezzed prim
parent chain. Bounds are estimated from the scale box and its orientation,
not exact mesh bounds or physics hulls. Motion is the last stored report with
no inferred timing or coordinate frame for ambiguous simulator fields.
Protected asset identifiers remain absent. Per-link collision shape and material
inspection uses the separate physics capability below; contents are returned
through the dedicated contents snapshot rather than the property mask.

## Native numeric shape editing (Build capability v6)

Read an exact prim with `build_object_get` and `permissions=true` to obtain
a guarded revision and `geometry_controls` (also `geometry.native_controls` in selective inspection) expressed in the native Build UI's
units. Standard non-flexible parametric box, cylinder, prism, sphere, torus,
tube and ring shapes are eligible when the existing effective Modify,
rezzed, region, RLVa and physical-state guards permit the edit. Use the
`action_permissions.shape` result and the command-specific validation.

```json
{"object_id":"00000000-0000-0000-0000-000000000001","revision":"rev-example","changes":{"cut":[0.15,0.9],"hollow":[25],"twist":[0,36],"slice":[0,0.75]},"client_request_id":"shape-trial-1"}
```

`build_object_shape` accepts native `cut` and `slice` pairs, `hollow`
percent, `hole` code (0, 16, 32 or 48), begin/end `twist` in degrees,
`top`, `shear`, `taper`, `skew`, `radius`, and `turns`. The
single-number controls use one-element arrays just as the browser's native
numeric editor does. The UI conversion determines which of path/profile
cut is shown as cut or slice and which shape-specific numeric limits apply.
The separate `geometry.*` inspection values retain their normalized
data units. The response describes the expected packed-then-decoded geometry
and computed face count; confirmation requires a later full object update
showing the packed shape.

A changed shape invalidates older edit revisions, including for face
operations. Reinspect the object and affected faces before editing textures
or materials. Server face remapping is not inferred, and the offline
simulator fixture verifies shape readback without emulating server texture
remapping. The `base_type` option changes among box, cylinder, prism, sphere, torus, tube and ring via the native editor conversion. Use it alone and reinspect the remapped topology before numeric or face edits. Flexible, mesh and noncanonical shape editing remain restricted. Native sculpt base conversion uses the standard default map and can subsequently patch stitching code, mirror, invert and a full-permission sculpt texture inventory item. Both native packed shape and sculpt block must be observed. The sculpt texture identity remains hidden.

## Per-link physics inspection

Request `build_object_inspect` or `build_linkset_inspect` with
`refresh=true` and selected fields such as `physics.shape`,
`physics.density`, `physics.friction`, `physics.restitution`,
`physics.gravity_multiplier` and `physics.data_age`. One native
GetObjectPhysicsData capability request covers the permitted prims in a
page. The reply is associated with exact object UUID, observed root,
region and local ID, independent of the native Build selection. It is
ignored when it no longer matches the target. Shape-only reports do
not produce zero or assumed material values, and malformed numeric
fields are unknown. Without a refresh, retained reports are labelled
cached and values older than 120 seconds are stale.

`physics.linkset_physical`, `physics.linkset_phantom` and
`physics.linkset_temporary` read the root's current flags for a child.
`physics.material_code` describes the prim's existing material preset.
`physics.mass_kg` is explicitly unsupported because the capability does
not report mass. Geometry-derived mass, inertia, collision contacts and exact
server solver state remain unsupported. Guarded per-link parameter and root flag mutation is
described below. Recording samples retained capability reports and does not
infer a fresh value for every sample. The native panel uses the same
optional-field parser so a shape-only response preserves its existing settings.

### Guarded physics writes

`build_object_physics` accepts one of three operations at a current object
revision: `params` (shape, density, friction, restitution, gravity multiplier),
root `flags` (physical, phantom, temporary), or a native `material_code` (0–6).
For parameter patches, refresh `physics.revision` together with the desired
physics fields using `build_object_inspect`. The token is issued only for a fresh,
complete per-link capability response. A shape-only report cannot authorize an
ExtraPhysics message that would guess other material parameters. Root shape None
and unverified mesh prim-shape changes are refused. Parameter edits preserve all
unrequested values and the current root flags, even when a child's flag copy is
stale. Full simulator readback must match the expected complete parameter set.
Root flags and material codes require a subsequent full object update. Enabling
physics may change simulator motion. Refresh the materials after a preset change.

### Reversible Build batches

`build_batch_preview` takes up to 16 ordered steps using ordinary
`build_object_transform`, `build_object_surface` or `build_object_physics`
arguments and current object revisions. It validates each action, captures
selected before-values and current link relationships, and returns a five-minute
plan with normalized requests. Asset-changing, material-preset and topology
changes are excluded because their previous state may not be safely restorable.
Use one patch per operation and target (one per face for surface edits).

`build_batch_start` takes the plan ID and a request ID. Steps run sequentially
through the ordinary Build permission and receipt path, with fresh revisions and
a check that the selected before-values and link topology still match. Poll
`build_batch_status` for individual operation IDs, observed values, and refused or
unconfirmed steps. A failure stops the remaining steps; the simulator does not
provide atomic transactions. `build_batch_cancel` cancels unsent steps and
preserves the report of already sent operations.

`build_batch_restore_preview` creates a fresh reverse-order plan for observed
steps. Optionally select step indices. If a selected field no longer matches its
observed post-edit value, or link topology changed, restoration is refused. The
restore uses the same bounded, verified path and preserves unrelated channels.
Tolerance is 0.01 m for position, 0.1 degrees for rotation, texture-entry wire
quantization for colors/glow and the native physics/transform readback tolerances.

### Physical root movement

`build_object_transform` permits direct root position and rotation changes on a
physical linkset with current native Move rights, a fresh revision and ordinary
region and location checks. It emits one native transform without a local
preview, physics toggle or stand command. Resize and child edits of physical
linksets remain excluded. The result reports `physical_motion.momentum` as
`unknown` because actual simulator momentum is not guaranteed by the command.
Confirm the observed pose and seat separately before starting a trial.
`navigation_control` sit, stand and unsit now wait up to ten seconds for the
actual simulator parent transition. A successful response contains the observed
seat prim and linkset root, when seated. `navigation_status` exposes
`pending_seat` and `last_seat`; timeout, cancellation and region or permission
changes leave an explicit unconfirmed outcome. Do not resubmit a request until
its actual outcome has been observed.

### Surface selections and PBR overrides

Both `build_object_surface` and `build_object_material` accept exactly one
selector: `face`, a distinct `faces` array, or `all_faces: true`. A successful
legacy surface patch preserves every unselected face and unrequested channel.
Legacy bump and shininess codes and planar mapping are editable; face inspection
also includes media and legacy material presence without URLs or asset IDs.

For PBR, use `build_object_material` with exactly one of `material_item`,
`overrides`, or `reset_overrides: true`. Scalar overrides set linear colour,
metallic, roughness, alpha mode/cutoff and double-sided state. Null inherits the
base scalar. The four texture slots accept full-permission inventory texture
items, null to inherit, or `"remove"`; transforms patch scale, offset and rotation
with null resetting a slot's transform. Stored override values and anonymous slot
states are reported as `face.pbr_override`. A base material whose values are not
available to the inspection layer remains inherited rather than guessed. The
same native material serializer is used for capability requests and revisions
include the current override state. Writes require readback of all selected
faces. Independent occlusion is unavailable in the Second Life material model.

### Terrain diagnostics

Select `spatial.terrain_probes` to read five vertically evaluated points at the
rotated prim scale-box bottom (four corners and center). Points use the composed
region pose and global coordinates in metres. Each point reports availability,
signed height clearance, interpolated received terrain normal and slope, and water
clearance when the region water level is known. The field shares inspection and
recording permission checks, including location restrictions. Unloaded regions,
unreceived patches and incomplete borders produce explicit unknown values. This
is a terrain-height observation, independent of physics collision geometry.


### Native volume features

`build_object_feature` requires a fresh revision from `build_object_get`
with `permissions=true` and effective Modify rights on the prim. Set `kind`
and a nonempty `changes` object. For light, patch `enabled`, linear `color`
(RGB), `intensity`, `radius`, or `falloff`. Flexible prims expose
`softness`, `gravity`, `tension`, `air_friction`, `wind_sensitivity` and
`user_force`. Projectors expose `enabled`, a full-permission `texture_item`,
`fov`, `focus` and `ambiance`. The projector's asset identity is never returned.
Reflection probes expose `enabled`, `ambiance`, `clip_distance`, `shape`, and
`mode` (static, dynamic, mirror_environment, mirror_everything). The legacy
`dynamic` boolean is also accepted. Mirrors require a box and do not permit
ambiance or clip-distance changes. The animated mesh flag can be set explicitly
on an unattached volume root. Native compound enable and disable use the same root physics/phantom flags,
path shape and click-action changes as the Build editor. Enabling a probe
converts a parametric volume to a box or sphere, sets phantom, and makes all
resulting faces transparent. Every coupled state must be observed before success.
Sculpt and mesh conversion is refused when a parametric shape is required.
The shared catalogue exposes typed `feature.*` observations with unavailable
fields when the simulator has not reported the relevant parameter. A mutation
uses the native packed extra-parameter block and requires a subsequent full
object report matching the expected block. No other feature is altered.

### Native general click action

`build_object_edit` with `action: "click_action"` and a `value` of `touch`,
`sit`, `buy`, `pay`, `open`, `zoom`, `none`, or `ignore` applies the native
per-prim click action. The target must be a received volume with a fresh
permission revision and effective Modify rights. Buy requires an existing sale.
The result waits for a subsequent full simulator update. Read the numeric
native action code via `object.click_action` or `build_object_get.click_action`.
### Native duplicate

`build_object_edit` with `action: "duplicate"` and `offset: [x, y, z]`
requests a native root/linkset duplicate in region metres. The original needs
native Copy rights and a current permission revision. The destination must be
on the current buildable parcel and within normal reach and RLVa limits.
The simulator does not return an authoritative new root ID for this command;
use the reported candidate roots and `object_rez_identify` to associate the
observed duplicate with its operation. Never repeat an unconfirmed duplicate.
### Fixed pivot rotation

`build_object_transform` accepts `pivot_local: [x, y, z]` with an explicit
quaternion `rotation`. The pivot is in object-local metres from the prim origin;
its world point stays fixed as the center moves to compensate for rotation.
For children the computation and native update use the parent-local frame;
for roots they use region coordinates and move the whole linkset. Explicit
position and scale cannot accompany this operation. Both resulting position and
rotation must be observed in the simulator before the change is confirmed.

### Native selection alignment and grid snap

`build_objects_align` takes an explicit `targets` list of two to sixteen root
objects, each with a fresh permission revision, `axis: "x"|"y"|"z"`,
`direction: "min"|"max"`, and boolean `force`. It applies the native Align
algorithm to the loaded linkset bounds; forced alignment joins the selected
edge and nonforced alignment packs the boxes without overlap. `build_objects_snap_xy`
takes one to sixteen explicit roots and `grid_resolution` in metres. It uses
the native XY grid calculation while preserving Z, scale and rotation. Both
use one native transform packet for roots in the current region. The result
reports the resulting positions and waits for every root to be observed.

### Native legacy face materials

`build_object_material` accepts `legacy` for a per-face Blinn-Phong material
patch, or `reset_legacy: true` to remove it and restore inherited format.
A `legacy` patch supports normal/specular inventory textures (null removes the
map), independent UV scale/offset/rotation, normalized specular colour,
byte glossiness/environment, `alpha_mode` opaque/blend/mask/emissive and byte
alpha cutoff. The selected face's current received definition is required to
preserve untouched channels; a new legacy material starts with the native
texture-format alpha mode. New map items must have full effective creator
permissions. No raw map IDs appear in inspection or recording fields.
A guarded request targets one explicit face selection up to the region's
RenderMaterials transaction limit; split larger sets into explicit selections.
The result waits for received texture entries and material definitions with
matching wire values. Missing cached definitions remain unavailable, including
when sampling historical fields.


`spatial.minimum_terrain_clearance` is a calculated, read-only numeric field
in metres derived from all five terrain scale-box probes. It is available
for inspection, recording, numerical summaries and triggers, with the same
location restrictions as `spatial.terrain_probes`. Any missing probe makes
the minimum unknown.

### Native General property editing

Use `build_object_edit` with an exact owned or eligible group root revision.
`sale` takes `{"type":"none|original|copy|contents","price":0}`;
the native sale type, owner rights, price and eligible click-action transition
are checked. `include_in_search`, `group_share`, `everyone_move` and
`everyone_copy` accept booleans. `group` accepts a group UUID (nil removes
assignment), and `deed_to_group` requires the already assigned group,
membership, native deed power, owner Transfer and group Move. The operation
awaits simulator readback. A resident-to-resident ownership transfer uses
the native sale or inventory transfer protocol; the General editor does
not grant arbitrary administrative ownership changes.

### Native media face settings

Call `build_object_get` with `media:true` on an eligible rezzed prim to
read each face's settings and a separate media revision. Current and home
URL strings and whitelist entries are redacted; presence and counts are
reported. Use `build_object_edit` with `action:"media"` and a value
containing `media_revision`, `face`, and either `changes` or
`remove:true`. Settings accept the native ObjectMedia keys: home/current
URL (HTTP(S), about:blank, or empty), interaction and control masks,
dimensions, controls, autoplay, looping, scale, zoom, first-click
interaction, alternative-image and whitelist options. Unselected face
entries and unrequested keys are preserved from the current received
ObjectMedia data. The viewer acknowledges the update and independently
reads the capability again before confirming the change. Revision and
topology changes invalidate an edit.
