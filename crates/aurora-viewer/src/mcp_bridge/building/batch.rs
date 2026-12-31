//! Revision-guarded reversible Build batches. Every applied step is still
//! submitted through the ordinary Build command and receipt path.
use super::*;
use std::sync::mpsc::{Receiver, TryRecvError};

const MAX_PLANS: usize = 8;
const MAX_STEPS: usize = 16;
const TTL: Duration = Duration::from_secs(300);

#[derive(Clone)]
struct Step {
    tool: String,
    arguments: Value,
    before: Value,
    normalized: Value,
    after: Option<Value>,
    topology: Vec<(Uuid, u32)>,
    root: Uuid,
    parent: u32,
    status: &'static str,
    result: Option<Value>,
    request_id: Option<String>,
}

struct ActiveStep {
    request_id: String,
    receiver: Receiver<Result<Value, ToolError>>,
}

struct Plan {
    id: String,
    steps: Vec<Step>,
    created: Instant,
    phase: &'static str,
    next: usize,
    active: Option<ActiveStep>,
    cancel_requested: bool,
}

#[derive(Default)]
pub(crate) struct Batches {
    plans: VecDeque<Plan>,
}

fn target(objects: &Objects, cx: &Ctx, arguments: &Value) -> Result<Target, ToolError> {
    let world = world(cx)?;
    let args = arguments.as_object().ok_or_else(|| invalid("expected step arguments"))?;
    objects.build_prim(&cx.objects, world, uuid(args, "object_id")?)
}

fn topology(world: &World, t: &Target) -> Vec<(Uuid, u32)> {
    crate::build::family(world, t.root_idx)
        .into_iter()
        .filter_map(|idx| world.objects.get(idx).map(|o| (o.full_id, o.parent_id)))
        .collect()
}

fn selected(world: &World, objects: &Objects, t: &Target, tool: &str, args: &Value, now: Instant) -> Result<Value, ToolError> {
    let object = world.objects.get(t.idx).ok_or_else(|| stale("missing target"))?;
    let mut before = Map::new();
    let copy = |out: &mut Map<String, Value>, key: &str, value: Value| {
        if args.get(key).is_some() {
            out.insert(key.into(), value);
        }
    };
    match tool {
        TRANSFORM => {
            copy(&mut before, "position", vec3(object.position));
            copy(&mut before, "rotation", quat(object.rotation));
            copy(&mut before, "scale", vec3(object.scale));
        }
        SURFACE => {
            let face = args["face"]
                .as_u64()
                .filter(|face| *face < face_count(world, t.idx) as u64)
                .ok_or_else(|| invalid("one current face required"))? as usize;
            let face_value = object
                .te
                .as_ref()
                .and_then(|entry| entry.faces.get(face))
                .ok_or_else(|| stale("face unavailable"))?;
            before.insert("face".into(), json!(face));
            for (key, value) in [
                ("color", json!(face_value.color)),
                ("glow", json!(face_value.glow)),
                ("fullbright", json!(face_value.fullbright())),
                ("bump", json!(face_value.bump())),
                ("shininess", json!(face_value.shiny())),
                ("planar", json!(face_value.planar())),
                ("uv_scale", json!([face_value.scale_s, face_value.scale_t])),
                ("uv_offset", json!([face_value.offset_s, face_value.offset_t])),
                ("uv_rotation", json!(face_value.rotation)),
            ] {
                copy(&mut before, key, value);
            }
        }
        PHYSICS => {
            if let Some(patch) = args["params"].as_object() {
                let (_, params) = objects
                    .physics_baseline(t, now)
                    .ok_or_else(|| err(ErrorCode::NotReady, "refresh complete physics baseline"))?;
                let all = json!({"shape":match params.shape_type{0=>"prim",1=>"none",_=>"convex_hull"},"density":params.density,"friction":params.friction,"restitution":params.restitution,"gravity_multiplier":params.gravity_multiplier});
                before.insert(
                    "params".into(),
                    Value::Object(patch.keys().map(|key| (key.clone(), all[key].clone())).collect()),
                );
            } else if let Some(patch) = args["flags"].as_object() {
                let flags = world.objects.get(t.root_idx).ok_or_else(|| stale("missing root"))?.update_flags;
                let all = json!({"physical":flags&FLAGS_USE_PHYSICS!=0,"phantom":flags&FLAGS_PHANTOM!=0,"temporary":flags&FLAGS_TEMPORARY_ON_REZ!=0});
                before.insert(
                    "flags".into(),
                    Value::Object(patch.keys().map(|key| (key.clone(), all[key].clone())).collect()),
                );
            } else {
                return Err(invalid("only reversible physics parameters or root flags are supported"));
            }
        }
        _ => return Err(invalid("unsupported reversible Build step")),
    }
    Ok(Value::Object(before))
}

fn same(a: &Value, b: &Value, key: &str) -> bool {
    if key == "rotation" {
        let read = |value: &Value| {
            let array: [f32; 4] = serde_json::from_value(value.clone()).ok()?;
            Some(Quat::from_array(array))
        };
        return read(a)
            .zip(read(b))
            .is_some_and(|(a, b)| a.angle_between(b).abs().to_degrees() <= 0.1);
    }
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(key, a)| b.get(key).is_some_and(|b| same(a, b, key))),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b, key)),
        (Value::Number(a), Value::Number(b)) => a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| {
            let tolerance = match key {
                "position" | "density" => 0.01,
                "color" | "glow" => 1.5 / 255.0,
                "uv_rotation" => 0.002,
                "face" => 0.0,
                _ => 0.001,
            };
            (a - b).abs() <= tolerance
        }),
        _ => a == b,
    }
}

impl Step {
    fn observe(&self, objects: &Objects, cx: &Ctx, now: Instant) -> Result<Value, ToolError> {
        let world = world(cx)?;
        let target = target(objects, cx, &self.arguments)?;
        let object = world.objects.get(target.idx).ok_or_else(|| stale("missing target"))?;
        if target.root != self.root || object.parent_id != self.parent || topology(world, &target) != self.topology {
            return Err(stale("linkset topology changed"));
        }
        selected(world, objects, &target, &self.tool, &self.arguments, now)
    }

    fn fresh_arguments(
        &self,
        building: &mut Building,
        objects: &Objects,
        cx: &Ctx,
        now: Instant,
        restore: bool,
    ) -> Result<Value, ToolError> {
        let world = world(cx)?;
        let target = target(objects, cx, &self.arguments)?;
        let observed = self.observe(objects, cx, now)?;
        let expected = if restore {
            self.after
                .as_ref()
                .ok_or_else(|| invalid("step has no confirmed reversible outcome"))?
        } else {
            &self.before
        };
        if !same(expected, &observed, "") {
            return Err(stale("selected fields changed since the preview"));
        }
        let read = building.read(objects, &cx.objects, world, &target, now, false)?;
        let mut arguments = if restore { self.before.clone() } else { self.arguments.clone() };
        arguments["object_id"] = json!(target.object);
        arguments["revision"] = read["revision"].clone();
        if self.tool == PHYSICS && arguments.get("params").is_some() {
            let (tag, _) = objects
                .physics_baseline(&target, now)
                .ok_or_else(|| err(ErrorCode::NotReady, "refresh physics before restoring"))?;
            arguments["physics_revision"] = json!(format!("phys-{tag}"));
        }
        Ok(arguments)
    }
}

impl Plan {
    fn answer(&self) -> Value {
        json!({"plan_id":self.id,"phase":self.phase,"next_step":self.next,"cancel_requested":self.cancel_requested,"atomic":false,
            "steps":self.steps.iter().enumerate().map(|(index,step)|json!({"index":index,"tool":step.tool,"object_id":step.arguments["object_id"],"before":step.before,"normalized":step.normalized,
                "requested":step.arguments.as_object().map(|args|args.iter().filter(|(key,_)|!matches!(key.as_str(),"revision"|"physics_revision")).map(|(key,value)|(key.clone(),value.clone())).collect::<Map<_,_>>()),
                "observed_after":step.after,"status":step.status,"receipt":step.result,"client_request_id":step.request_id})).collect::<Vec<_>>()})
    }
}

impl Batches {
    pub(crate) fn busy(&self) -> bool {
        self.plans.iter().any(|plan| plan.phase == "running")
    }
    fn insert(&mut self, steps: Vec<Step>, now: Instant) -> Result<Value, ToolError> {
        if self.plans.len() >= MAX_PLANS {
            if let Some(index) = self.plans.iter().position(|plan| plan.phase != "running") {
                self.plans.remove(index);
            } else {
                return Err(err(ErrorCode::Busy, "batch plan limit"));
            }
        }
        let id = receipts::new_operation_id()
            .map_err(|_| err(ErrorCode::Internal, "cannot allocate batch plan"))?
            .replacen("op-", "batch-", 1);
        let plan = Plan {
            id,
            steps,
            created: now,
            phase: "previewed",
            next: 0,
            active: None,
            cancel_requested: false,
        };
        let answer = plan.answer();
        self.plans.push_back(plan);
        Ok(answer)
    }

    /// Scenario setup obtains revisions from precisely the selected current native prims.
    pub(crate) fn scenario_preview(
        &mut self,
        building: &mut Building,
        objects: &Objects,
        cx: &Ctx,
        patches: &[folderstorm_mcp_bridge::scenario::BuildPatch],
        now: Instant,
    ) -> Result<Value, ToolError> {
        let world = world(cx)?;
        let mut steps = Vec::with_capacity(patches.len());
        for patch in patches {
            let target = target(objects, cx, &patch.arguments)?;
            let mut arguments = patch.arguments.clone();
            arguments["revision"] = building.read(objects, &cx.objects, world, &target, now, false)?["revision"].clone();
            if patch.tool == PHYSICS && arguments.get("params").is_some() {
                let (tag, _) = objects
                    .physics_baseline(&target, now)
                    .ok_or_else(|| err(ErrorCode::NotReady, "refresh complete physics before scenario setup"))?;
                arguments["physics_revision"] = json!(format!("phys-{tag}"));
            }
            steps.push(json!({"tool":patch.tool,"arguments":arguments}));
        }
        self.preview(building, objects, cx, &json!({"steps":steps}), now)
    }

    pub(crate) fn preview(
        &mut self,
        building: &Building,
        objects: &Objects,
        cx: &Ctx,
        args: &Value,
        now: Instant,
    ) -> Result<Value, ToolError> {
        let args = known(args, &["steps"])?;
        let inputs = args["steps"]
            .as_array()
            .filter(|steps| !steps.is_empty() && steps.len() <= MAX_STEPS)
            .ok_or_else(|| invalid("one to sixteen steps required"))?;
        let world = world(cx)?;
        let mut steps = Vec::<Step>::new();
        for input in inputs {
            let input = known(input, &["tool", "arguments"])?;
            let tool = text(input, "tool")?;
            let arguments = input
                .get("arguments")
                .filter(|args| args.is_object())
                .ok_or_else(|| invalid("missing step arguments"))?
                .clone();
            if !matches!(tool, TRANSFORM | SURFACE | PHYSICS)
                || arguments.get("texture_item").is_some()
                || arguments.get("material_code").is_some()
            {
                return Err(invalid(
                    "only reversible transforms, numeric single-face surface edits and guarded physics edits are supported",
                ));
            }
            let target = target(objects, cx, &arguments)?;
            let object = world.objects.get(target.idx).ok_or_else(|| stale("missing target"))?;
            let (pending, _) = Pending::detached(tool, arguments.clone(), false, None);
            let planned = building.plan(&pending, objects, cx, now, false).map_err(|mut error| {
                error.message = format!("Build batch step {} ({tool}): {}", steps.len(), error.message);
                error
            })?;
            if !matches!(&planned.work, Work::Build(_)) {
                return Err(invalid("step must be a native Build edit"));
            }
            let before = selected(world, objects, &target, tool, &arguments, now)?;
            if steps.iter().any(|prior| {
                prior.arguments["object_id"] == arguments["object_id"]
                    && prior.tool == tool
                    && (tool != SURFACE || prior.arguments["face"] == arguments["face"])
            }) {
                return Err(invalid("combine patches of the same target and operation into one step"));
            }
            steps.push(Step {
                tool: tool.into(),
                arguments,
                before,
                normalized: planned.reply,
                after: None,
                topology: topology(world, &target),
                root: target.root,
                parent: object.parent_id,
                status: "previewed",
                result: None,
                request_id: None,
            });
        }
        self.insert(steps, now)
    }

    pub(crate) fn restore(
        &mut self,
        building: &mut Building,
        objects: &Objects,
        cx: &Ctx,
        args: &Value,
        now: Instant,
    ) -> Result<Value, ToolError> {
        let args = known(args, &["plan_id", "indices"])?;
        let id = text(args, "plan_id")?;
        let plan = self
            .plans
            .iter()
            .find(|plan| plan.id == id)
            .ok_or_else(|| err(ErrorCode::NotFound, "batch plan not found"))?;
        if plan.phase == "running" {
            return Err(err(ErrorCode::Busy, "wait for the batch to finish"));
        }
        let selection: Option<Vec<usize>> = args
            .get("indices")
            .map(|value| serde_json::from_value(value.clone()).map_err(|_| invalid("expected step indices")))
            .transpose()?;
        if selection.as_ref().is_some_and(|indices| {
            indices.is_empty()
                || indices.iter().any(|index| *index >= plan.steps.len())
                || indices.iter().collect::<HashSet<_>>().len() != indices.len()
        }) {
            return Err(invalid("invalid restore selection"));
        }
        let mut steps = Vec::new();
        for (index, step) in plan.steps.iter().enumerate().rev() {
            if step.status != "observed" {
                if selection.as_ref().is_some_and(|indices| indices.contains(&index)) {
                    return Err(invalid("selected step has no confirmed result"));
                }
                continue;
            }
            if selection.as_ref().is_some_and(|indices| !indices.contains(&index)) {
                continue;
            }
            let arguments = step.fresh_arguments(building, objects, cx, now, true)?;
            let mut reversed = step.clone();
            reversed.arguments = arguments;
            reversed.before = step.after.clone().ok_or_else(|| invalid("missing observed state"))?;
            reversed.after = None;
            reversed.status = "previewed";
            reversed.result = None;
            reversed.request_id = None;
            let (pending, _) = Pending::detached(&reversed.tool, reversed.arguments.clone(), false, None);
            let planned = building.plan(&pending, objects, cx, now, false)?;
            if !matches!(&planned.work, Work::Build(_)) {
                return Err(invalid("restore step must be a native Build edit"));
            }
            reversed.normalized = planned.reply;
            steps.push(reversed);
        }
        if steps.is_empty() {
            return Err(invalid("no confirmed steps to restore"));
        }
        self.insert(steps, now)
    }

    pub(crate) fn start(&mut self, id: &str, now: Instant) -> Result<Value, ToolError> {
        if self.busy() && !self.plans.iter().any(|plan| plan.id == id && plan.phase == "running") {
            return Err(err(ErrorCode::Busy, "another Build batch is running"));
        }
        let plan = self
            .plans
            .iter_mut()
            .find(|plan| plan.id == id)
            .ok_or_else(|| err(ErrorCode::NotFound, "batch plan not found"))?;
        if plan.phase == "previewed" {
            if now.saturating_duration_since(plan.created) > TTL {
                return Err(stale("batch preview expired"));
            }
            plan.phase = "running";
        }
        Ok(plan.answer())
    }

    pub(crate) fn status(&self, id: &str) -> Result<Value, ToolError> {
        self.plans
            .iter()
            .find(|plan| plan.id == id)
            .map(Plan::answer)
            .ok_or_else(|| err(ErrorCode::NotFound, "batch plan not found"))
    }

    pub(crate) fn cancel(&mut self, id: &str) -> Result<Option<String>, ToolError> {
        let plan = self
            .plans
            .iter_mut()
            .find(|plan| plan.id == id)
            .ok_or_else(|| err(ErrorCode::NotFound, "batch plan not found"))?;
        if plan.phase == "previewed" {
            plan.phase = "cancelled";
        }
        if plan.phase == "running" {
            plan.cancel_requested = true;
            if plan.active.is_none() {
                plan.phase = "cancelled";
            }
        }
        Ok(plan.active.as_ref().map(|active| active.request_id.clone()))
    }

    pub(crate) fn close(&mut self) {
        for plan in self.plans.iter_mut().filter(|plan| plan.phase == "running") {
            plan.cancel_requested = true;
            plan.phase = "cancelled";
            if let Some(step) = plan.steps.get_mut(plan.next)
                && step.status == "submitted"
            {
                step.status = "unconfirmed";
            }
            plan.active = None;
        }
    }

    pub(crate) fn tick(
        &mut self,
        building: &mut Building,
        objects: &Objects,
        cx: &Ctx,
        now: Instant,
        permission: folderstorm_mcp_bridge::Level,
        read_allowed: bool,
    ) -> Option<Pending> {
        let plan = self.plans.iter_mut().find(|plan| plan.phase == "running")?;
        if !read_allowed {
            plan.cancel_requested = true;
        }
        if let Some(active) = &plan.active {
            let answer = match active.receiver.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err(err(ErrorCode::Internal, "batch step answer lost")),
            };
            plan.active = None;
            let step = &mut plan.steps[plan.next];
            match answer {
                Ok(result) if result["done"] == true && read_allowed => {
                    step.result = Some(result);
                    match step.observe(objects, cx, now) {
                        Ok(after) => {
                            step.after = Some(after);
                            step.status = "observed";
                            plan.next += 1;
                        }
                        Err(error) => {
                            step.status = "unconfirmed";
                            step.result =
                                Some(json!({"receipt":step.result,"client_request_id":step.request_id,"observation_error":error}));
                            plan.phase = if plan.cancel_requested { "cancelled" } else { "partial" };
                            return None;
                        }
                    }
                }
                Ok(result) => {
                    step.status = "unconfirmed";
                    step.result = Some(result);
                    plan.phase = if plan.cancel_requested { "cancelled" } else { "partial" };
                    return None;
                }
                Err(error) => {
                    step.status = "refused";
                    step.result = Some(json!({"error":error}));
                    plan.phase = if plan.cancel_requested { "cancelled" } else { "partial" };
                    return None;
                }
            }
        }
        if plan.cancel_requested {
            plan.phase = "cancelled";
            return None;
        }
        if plan.next == plan.steps.len() {
            plan.phase = "completed";
            return None;
        }
        let step = &mut plan.steps[plan.next];
        if permission == folderstorm_mcp_bridge::Level::Never {
            step.status = "refused";
            plan.phase = if plan.cancel_requested { "cancelled" } else { "partial" };
            return None;
        }
        let mut arguments = match step.fresh_arguments(building, objects, cx, now, false) {
            Ok(args) => args,
            Err(error) => {
                step.status = "refused";
                step.result = Some(json!({"error":error}));
                plan.phase = if plan.cancel_requested { "cancelled" } else { "partial" };
                return None;
            }
        };
        let request_id = format!("{}-{}", plan.id, plan.next);
        arguments["client_request_id"] = json!(request_id);
        let (mut pending, receiver) = Pending::detached(
            &step.tool,
            arguments,
            permission == folderstorm_mcp_bridge::Level::Ask,
            Some("Cypher Build batch"),
        );
        pending.session = cx.viewer_session.clone();
        step.status = "submitted";
        step.request_id = Some(request_id.clone());
        plan.active = Some(ActiveStep { request_id, receiver });
        Some(pending)
    }
}
