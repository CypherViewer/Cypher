//! Frame-owned experiment runner. All movement goes through the native held-input lease.
use super::{
    building::{Building, batch::Batches},
    held_input, navigation,
    objects::Objects,
    recording::Recordings,
    tools::{Ctx, Session},
};
use folderstorm_mcp_bridge::{
    ErrorCode, ToolError, binding,
    protocol::recording as tools,
    scenario::{Fixture, MAX_FIXTURE_SAMPLES, Metric, Mode, ObservedMarker, ObservedSample, Outcome, Plan, Step},
};
use glam::{Quat, Vec3};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Default)]
pub struct Runner {
    run: Option<Run>,
}

struct Pose {
    position: Vec3,
    rotation: Quat,
    velocity: Vec3,
}

struct Run {
    plan: Plan,
    id: String,
    session: String,
    target: Uuid,
    trial: usize,
    repetition: u32,
    step: usize,
    waiting_since: Instant,
    settled_since: Option<Instant>,
    step_since: Option<Instant>,
    trial_since: Option<Instant>,
    initial: Option<Pose>,
    last: Option<Pose>,
    trace: Option<Fixture>,
    peak_speed: Option<f64>,
    recording_id: Option<String>,
    reports: Vec<Value>,
    setup_batch: Option<String>,
    step_batch: Option<String>,
    applied_batches: Vec<String>,
    setup_complete: bool,
    cleanup: Option<Cleanup>,
    step_reports: Vec<Value>,
    error: Option<&'static str>,
    stop_requested: bool,
    completed: bool,
}

struct Cleanup {
    sources: Vec<String>,
    restore: Option<String>,
    results: Vec<Value>,
    failure: Option<Value>,
    report_index: usize,
}

pub struct Admission {
    pub may_control: bool,
    pub may_build: bool,
    pub idle: bool,
}

pub struct Services<'a> {
    pub recordings: &'a mut Recordings,
    pub lease: &'a mut held_input::Lease,
    pub objects: &'a Objects,
    pub building: &'a mut Building,
    pub batches: &'a mut Batches,
    pub may_control: bool,
    pub may_build: bool,
}

fn invalid(message: impl Into<String>) -> ToolError {
    ToolError::new(ErrorCode::InvalidArguments, message)
}
fn check_session(cx: &Ctx, args: &Value) -> Result<String, ToolError> {
    let session = args["viewer_session"]
        .as_str()
        .filter(|id| binding::is_viewer_session(id) && cx.viewer_session.as_deref() == Some(*id))
        .ok_or_else(|| ToolError::new(ErrorCode::SessionChanged, "scenario requires the exact viewer session"))?;
    Ok(session.into())
}
fn target_pose(objects: &Objects, cx: &Ctx, plan: &Plan, id: Uuid) -> Result<Pose, &'static str> {
    let world = cx.objects.world.ok_or("world_unavailable")?;
    if !cx.nav.in_world
        || world.teleporting
        || world.frozen
        || world.objects.holds_poses()
        || world.rlva.has("showloc")
        || world.main_region != Some(plan.expected_region)
    {
        return Err("viewer_or_region_changed");
    }
    let seat = navigation::current_seat(world).map(|(seat, _)| seat.to_string());
    if seat != plan.initial.seat_object || world.agent.is_sitting() != seat.is_some() {
        return Err("seat_changed");
    }
    let target = objects
        .build_prim(&cx.objects, world, id)
        .map_err(|_| "target_unavailable_or_rights_revoked")?;
    if target.root != id || target.handle != plan.expected_region {
        return Err("target_root_or_region_changed");
    }
    let object = world.objects.get(target.idx).ok_or("target_missing")?;
    if !object.position.is_finite() || !object.rotation.is_normalized() || !object.velocity.is_finite() {
        return Err("pose_missing");
    }
    Ok(Pose {
        position: object.position,
        rotation: object.rotation,
        velocity: object.velocity,
    })
}

impl Run {
    fn active(&self) -> bool {
        !self.completed || self.cleanup.is_some()
    }
    fn status(&self) -> Value {
        json!({"scenario_id":self.id,"viewer_version":aurora_version::version(),"fixture_id":self.plan.fixture_id,"mode":self.plan.mode,"phase":if self.cleanup.is_some(){"restoring"}else if self.completed {if self.error.is_some(){"partial"}else{"complete"}}else if self.recording_id.is_none(){"settling"}else{"running"},"trial_index":self.trial,"repetition":self.repetition,"step":self.step,"recording_id":self.recording_id,"error":self.error,"reports":self.reports,"configuration":self.plan,"controls_released":self.completed})
    }
    fn metric(&self, metric: Metric) -> Option<f64> {
        let pose = self.last.as_ref()?;
        let initial = self.initial.as_ref()?;
        Some(match metric {
            Metric::Speed => f64::from(pose.velocity.length()),
            Metric::VerticalSpeed => f64::from(pose.velocity.z),
            Metric::Height => f64::from(pose.position.z),
            Metric::Travel => f64::from(pose.position.distance(initial.position)),
            Metric::LateralDrift => f64::from((pose.position - initial.position).dot(initial.rotation * Vec3::Y).abs()),
            Metric::PeakSpeed => self.peak_speed?,
            Metric::PathDistance | Metric::ImpactSpeed | Metric::ReboundHeight | Metric::StoppingDistance | Metric::RecoverySeconds => {
                self.trace.as_ref()?.metric(metric)?
            }
        })
    }
    fn finish_trial(&mut self, recordings: &mut Recordings, lease: &mut held_input::Lease, cx: &Ctx, objects: &Objects, now: Instant) {
        lease.clear();
        let id = self.recording_id.take();
        let storage = id.as_ref().and_then(|id| {
            recordings
                .call(
                    tools::STOP,
                    &json!({"viewer_session":self.session,"recording_id":id}),
                    cx,
                    objects,
                    now,
                )
                .ok()
        });
        let trial = &self.plan.trials[self.trial];
        let assertions: Vec<_> = trial
            .assertions
            .iter()
            .map(|a| {
                let observed = self.metric(a.metric);
                let outcome = if self.error.is_some() {
                    Outcome::Inconclusive
                } else {
                    a.evaluate(observed)
                };
                json!({"assertion":a,"observed":observed,"outcome":outcome})
            })
            .collect();
        let outcome = if assertions.iter().any(|a| a["outcome"] == "fail") {
            Outcome::Fail
        } else if self.error.is_some() || assertions.is_empty() || assertions.iter().any(|a| a["outcome"] == "inconclusive") {
            Outcome::Inconclusive
        } else {
            Outcome::Pass
        };
        self.reports.push(json!({"trial_id":trial.id,"repetition":self.repetition,"recording_id":id,"recording_stop":storage,"assertions":assertions,"outcome":outcome,"error":self.error,"elapsed_ms":self.trial_since.map(|start|now.saturating_duration_since(start).as_millis() as u64),"steps":std::mem::take(&mut self.step_reports),"metric_source":"viewer_observed_native_state","trace_samples":self.trace.as_ref().map(|trace|trace.samples.len()),"residual_position":self.last.as_ref().map(|p|p.position.to_array()),"cleanup":{"controls_released":true,"world_restore":if !self.applied_batches.is_empty(){"pending"}else{"no_build_changes_applied"}}}));
        if !self.applied_batches.is_empty() {
            self.cleanup = Some(Cleanup {
                sources: std::mem::take(&mut self.applied_batches),
                restore: None,
                results: Vec::new(),
                failure: None,
                report_index: self.reports.len() - 1,
            });
        }
        self.setup_batch = None;
        self.step_batch = None;
        self.setup_complete = false;
        self.initial = None;
        self.last = None;
        self.trace = None;
        self.peak_speed = None;
        self.trial_since = None;
        self.step_since = None;
        self.step = 0;
        self.settled_since = None;
        self.waiting_since = now;
        self.repetition += 1;
        if self.repetition >= trial.repetitions {
            self.trial += 1;
            self.repetition = 0;
        }
        self.completed = self.error.is_some() || self.trial >= self.plan.trials.len();
    }
    fn fail(&mut self, reason: &'static str) {
        self.error = Some(reason);
        self.stop_requested = true;
    }
}

impl Runner {
    pub fn active(&self) -> bool {
        self.run.as_ref().is_some_and(Run::active)
    }
    pub fn build_required(&self) -> bool {
        self.run
            .as_ref()
            .is_some_and(|run| run.plan.trials.iter().any(|trial| trial.requires_build()))
    }
    pub fn camera_required(&self) -> bool {
        self.run.as_ref().is_some_and(|run| run.plan.capture.camera.is_some())
    }
    pub fn cancel(&mut self, reason: &'static str, lease: &mut held_input::Lease) {
        if let Some(run) = self.run.as_mut().filter(|r| r.active()) {
            run.fail(reason);
            lease.clear();
        }
    }
    pub fn call(&mut self, args: &Value, cx: &Ctx, objects: &Objects, now: Instant, admission: Admission) -> Result<Value, ToolError> {
        let Admission {
            may_control,
            may_build,
            idle,
        } = admission;
        let session = check_session(cx, args)?;
        let action = args["action"].as_str().ok_or_else(|| invalid("action required"))?;
        if action == "fixture_report" {
            let fixture: Fixture = serde_json::from_value(args["fixture"].clone()).map_err(|_| invalid("invalid offline fixture"))?;
            return fixture.report().map_err(invalid);
        }
        if matches!(action, "validate" | "dry_run" | "start") {
            let plan: Plan = serde_json::from_value(args["plan"].clone()).map_err(|_| invalid("invalid scenario plan"))?;
            plan.validate().map_err(invalid)?;
            let target = Uuid::parse_str(&plan.target).map_err(|_| invalid("invalid target UUID"))?;
            if let Some(seat) = &plan.initial.seat_object {
                Uuid::parse_str(seat).map_err(|_| invalid("invalid seat UUID"))?;
            }
            if action == "validate" {
                return Ok(json!({"valid":true,"plan":plan}));
            }
            let mode_matches = matches!(
                (plan.mode, cx.session),
                (Mode::Demo, Session::Demo) | (Mode::Live, Session::LoggedIn)
            );
            let isolated = match plan.mode {
                Mode::Demo => crate::test_root::get().is_some() || cfg!(test),
                Mode::Live => {
                    crate::test_root::live_account().is_some_and(|account| {
                        cx.identity
                            .character
                            .as_deref()
                            .is_some_and(|character| character.eq_ignore_ascii_case(account))
                    }) && cx.identity.profile.is_some()
                }
            };
            let pose = target_pose(objects, cx, &plan, target);
            let ready = mode_matches
                && isolated
                && pose.is_ok()
                && may_control
                && (may_build || plan.trials.iter().all(|trial| !trial.requires_build()))
                && idle
                && !self.active();
            if action == "dry_run" {
                return Ok(
                    json!({"ready":ready,"mode_matches":mode_matches,"isolated":isolated,"target_error":pose.err(),"control_allowed":may_control,"build_allowed":may_build,"idle":idle,"plan":plan}),
                );
            }
            if !ready {
                return Err(ToolError::new(
                    ErrorCode::NotReady,
                    "scenario requires a matching isolated idle session, available target and allowed controls",
                ));
            }
            let id = folderstorm_mcp_bridge::receipts::new_operation_id()
                .map_err(|_| ToolError::new(ErrorCode::Internal, "cannot allocate scenario id"))?;
            self.run = Some(Run {
                plan,
                id,
                session,
                target,
                trial: 0,
                repetition: 0,
                step: 0,
                waiting_since: now,
                settled_since: None,
                step_since: None,
                trial_since: None,
                initial: None,
                last: None,
                trace: None,
                peak_speed: None,
                recording_id: None,
                reports: Vec::new(),
                setup_batch: None,
                step_batch: None,
                applied_batches: Vec::new(),
                setup_complete: false,
                cleanup: None,
                step_reports: Vec::new(),
                error: None,
                stop_requested: false,
                completed: false,
            });
        } else {
            let run = self
                .run
                .as_mut()
                .filter(|r| r.session == session)
                .ok_or_else(|| ToolError::new(ErrorCode::NotFound, "no scenario in this session"))?;
            match action {
                "status" | "report" => {
                    let allowed = cx
                        .objects
                        .world
                        .is_some_and(|w| !w.rlva.has("showloc") && objects.build_prim(&cx.objects, w, run.target).is_ok());
                    if !allowed {
                        return Ok(json!({"phase":if run.completed {"partial"} else {"running"},"error":"target_permission_unavailable"}));
                    }
                }
                "cancel" if run.active() => run.fail("cancelled"),
                "cancel" => {}
                _ => return Err(invalid("unknown scenario action")),
            }
        }
        Ok(self.run.as_ref().map_or_else(|| json!({"phase":"idle"}), Run::status))
    }
    pub fn tick(&mut self, services: Services<'_>, cx: &Ctx, now: Instant) {
        let Services {
            recordings,
            lease,
            objects,
            building,
            batches,
            may_control,
            may_build,
        } = services;
        let Some(run) = self.run.as_mut().filter(|r| r.active()) else {
            return;
        };
        if let Some(cleanup) = &mut run.cleanup {
            let may_build = may_build
                && cx.viewer_session.as_deref() == Some(run.session.as_str())
                && cx.objects.world.is_some_and(|world| {
                    world.main_region == Some(run.plan.expected_region) && !world.teleporting && !world.rlva.has("showloc")
                });
            if !may_build && let Some(restore) = &cleanup.restore {
                let _ = batches.cancel(restore);
            }
            let Some(source_id) = cleanup.sources.last() else { return };
            let source = batches.status(source_id);
            let mut result = match source {
                Ok(status) if status["phase"] == "running" => return,
                Ok(status) if !may_build => json!({"state":"permission_revoked","setup":status}),
                Ok(status) => {
                    if let Some(restore) = &cleanup.restore {
                        match batches.status(restore) {
                            Ok(result) if result["phase"] == "running" => return,
                            Ok(result) => {
                                json!({"state":if result["phase"]=="completed"{"restored"}else{"restore_partial"},"setup":status,"restore":result})
                            }
                            Err(error) => json!({"state":"restore_missing","setup":status,"error":error}),
                        }
                    } else if !status["steps"]
                        .as_array()
                        .is_some_and(|steps| steps.iter().any(|step| step["status"] == "observed"))
                    {
                        json!({"state":"no_confirmed_changes","setup":status})
                    } else {
                        match batches.restore(building, objects, cx, &json!({"plan_id":source_id}), now) {
                            Ok(preview) => {
                                if let Some(id) = preview["plan_id"].as_str()
                                    && batches.start(id, now).is_ok()
                                {
                                    cleanup.restore = Some(id.into());
                                    return;
                                }
                                json!({"state":"restore_start_failed","setup":status})
                            }
                            Err(error) => json!({"state":"restore_conflict_or_refused","setup":status,"error":error}),
                        }
                    }
                }
                Err(error) => json!({"state":"setup_evidence_missing","error":error}),
            };
            let report = &mut run.reports[cleanup.report_index];
            let unconfirmed = result["setup"]["steps"]
                .as_array()
                .is_some_and(|steps| steps.iter().any(|step| step["status"] == "unconfirmed"));
            let restored = matches!(result["state"].as_str(), Some("restored" | "no_confirmed_changes")) && !unconfirmed;
            if unconfirmed && matches!(result["state"].as_str(), Some("restored" | "no_confirmed_changes")) {
                result["state"] = json!("source_unconfirmed");
            }
            if !restored {
                cleanup.failure.get_or_insert_with(|| result.clone());
                report["outcome"] = json!(Outcome::Inconclusive);
                run.error = Some("restore_incomplete");
                run.completed = true;
            }
            cleanup.sources.pop();
            cleanup.restore = None;
            cleanup.results.push(result.clone());
            if !cleanup.sources.is_empty() {
                return;
            }
            let mut aggregate = cleanup.failure.take().unwrap_or(result);
            aggregate["batches"] = json!(cleanup.results);
            report["cleanup"] = json!({"controls_released":true,"world_restore":aggregate});
            run.cleanup = None;
            if run.stop_requested {
                run.completed = true;
            }
            run.waiting_since = now;
            return;
        }
        if !may_control || cx.viewer_session.as_deref() != Some(run.session.as_str()) {
            run.fail("permission_or_session_changed");
        }
        if run.stop_requested {
            if let Some(id) = run.applied_batches.last() {
                let _ = batches.cancel(id);
            }
            run.finish_trial(recordings, lease, cx, objects, now);
            return;
        }
        let pose = match target_pose(objects, cx, &run.plan, run.target) {
            Ok(pose) => pose,
            Err(reason) => {
                if let Some(id) = run.applied_batches.last() {
                    let _ = batches.cancel(id);
                }
                run.fail(reason);
                run.finish_trial(recordings, lease, cx, objects, now);
                return;
            }
        };
        if !may_build && !run.applied_batches.is_empty() {
            if let Some(id) = run.applied_batches.last() {
                let _ = batches.cancel(id);
            }
            run.fail("build_permission_revoked");
            run.finish_trial(recordings, lease, cx, objects, now);
            return;
        }
        if !run.setup_complete {
            let patches = &run.plan.trials[run.trial].setup;
            if patches.is_empty() {
                run.setup_complete = true;
            } else if !may_build {
                run.fail("build_permission_revoked");
                run.finish_trial(recordings, lease, cx, objects, now);
                return;
            } else if let Some(id) = &run.setup_batch {
                match batches.status(id) {
                    Ok(status) if status["phase"] == "running" => return,
                    Ok(status) if status["phase"] == "completed" => {
                        run.setup_complete = true;
                        run.waiting_since = now;
                    }
                    _ => {
                        run.fail("scenario_setup_partial");
                        run.finish_trial(recordings, lease, cx, objects, now);
                        return;
                    }
                }
            } else {
                match batches.scenario_preview(building, objects, cx, patches, now) {
                    Ok(preview) => {
                        if let Some(id) = preview["plan_id"].as_str()
                            && batches.start(id, now).is_ok()
                        {
                            run.setup_batch = Some(id.into());
                            run.applied_batches.push(id.into());
                            return;
                        }
                        run.fail("scenario_setup_start_failed");
                    }
                    Err(_) => run.fail("scenario_setup_preview_refused"),
                }
                run.finish_trial(recordings, lease, cx, objects, now);
                return;
            }
        }
        let initial = &run.plan.initial;
        if run.recording_id.is_none() {
            let settled = pose.position.distance(Vec3::from_array(initial.position)) <= initial.position_tolerance_m
                && pose.rotation.angle_between(Quat::from_array(initial.rotation)) <= initial.rotation_tolerance_rad
                && pose.velocity.length() <= initial.max_speed_mps;
            if !settled {
                run.settled_since = None;
            } else if now.saturating_duration_since(*run.settled_since.get_or_insert(now)) >= Duration::from_millis(initial.settle_ms) {
                let create=recordings.call(tools::CREATE,&json!({"viewer_session":run.session,"client_request_id":format!("{}-{}-{}",run.id,run.trial,run.repetition),"config":run.plan.capture}),cx,objects,now);
                let id = create.ok().and_then(|result| result["recording_id"].as_str().map(str::to_owned));
                if let Some(id) = id {
                    run.recording_id = Some(id.clone());
                    if recordings
                        .call(
                            tools::START,
                            &json!({"viewer_session":run.session,"recording_id":id}),
                            cx,
                            objects,
                            now,
                        )
                        .is_ok()
                    {
                        let forward = pose.rotation * Vec3::X;
                        let heading = glam::DVec2::new(f64::from(forward.x), f64::from(forward.y))
                            .try_normalize()
                            .unwrap_or(glam::DVec2::X);
                        run.trace = Some(Fixture {
                            version: 1,
                            fixture_id: run.plan.fixture_id.clone(),
                            samples: vec![ObservedSample {
                                elapsed_us: 0,
                                position: Some(pose.position.to_array().map(f64::from)),
                                velocity: Some(pose.velocity.to_array().map(f64::from)),
                            }],
                            markers: Vec::new(),
                            heading: heading.to_array(),
                            max_gap_us: 250_000,
                            stop_speed_mps: 0.1,
                            assertions: Vec::new(),
                        });
                        run.initial = Some(pose);
                        run.trial_since = Some(now);
                        return;
                    }
                }
                run.fail("capture_start_failed");
                run.finish_trial(recordings, lease, cx, objects, now);
                return;
            }
            if now.saturating_duration_since(run.waiting_since) >= Duration::from_millis(initial.timeout_ms) {
                run.fail("initial_pose_did_not_settle");
                run.finish_trial(recordings, lease, cx, objects, now);
            }
            return;
        }
        run.peak_speed = Some(run.peak_speed.unwrap_or(0.0).max(f64::from(pose.velocity.length())));
        let trial_time = run
            .trial_since
            .map_or(0, |start| now.saturating_duration_since(start).as_micros() as u64);
        if let Some(trace) = &mut run.trace
            && trace.samples.len() < MAX_FIXTURE_SAMPLES
            && trace
                .samples
                .last()
                .is_none_or(|previous| trial_time.saturating_sub(previous.elapsed_us) >= 50_000)
        {
            trace.samples.push(ObservedSample {
                elapsed_us: trial_time,
                position: Some(pose.position.to_array().map(f64::from)),
                velocity: Some(pose.velocity.to_array().map(f64::from)),
            });
        }
        run.last = Some(pose);
        let Some(step) = run.plan.trials[run.trial].steps.get(run.step).cloned() else {
            run.finish_trial(recordings, lease, cx, objects, now);
            return;
        };
        let first = run.step_since.is_none();
        let started = *run.step_since.get_or_insert(now);
        let elapsed = now.saturating_duration_since(started).as_millis() as u64;
        let done = match &step {
            Step::Hold { keys, duration_ms } => {
                if first {
                    match held_input::Request::parse(&json!({"keys":keys,"duration_ms":duration_ms})) {
                        Ok(request) => lease.replace(request, now),
                        Err(_) => run.fail("invalid_control_step"),
                    }
                }
                elapsed >= *duration_ms
            }
            Step::Wait { duration_ms } => elapsed >= *duration_ms,
            Step::WaitFor {
                metric,
                min,
                max,
                timeout_ms,
            } => {
                let hit = run.metric(*metric).is_some_and(|v| (*min..=*max).contains(&v));
                if !hit && elapsed >= *timeout_ms {
                    run.fail("event_wait_timeout");
                }
                hit
            }
            Step::Build { patches, timeout_ms } => {
                if !may_build {
                    run.fail("build_permission_revoked");
                    false
                } else if let Some(id) = &run.step_batch {
                    match batches.status(id) {
                        Ok(status) if status["phase"] == "completed" => {
                            run.step_reports.push(
                                json!({"step":run.step,"elapsed_ms":elapsed,"requested_max_ms":step.maximum_ms(),"build_receipt":status}),
                            );
                            run.step_batch = None;
                            true
                        }
                        Ok(status) if status["phase"] == "running" && elapsed < *timeout_ms => false,
                        _ => {
                            let _ = batches.cancel(id);
                            run.fail("scenario_build_step_partial_or_timeout");
                            false
                        }
                    }
                } else {
                    match batches.scenario_preview(building, objects, cx, patches, now) {
                        Ok(preview) => {
                            if let Some(id) = preview["plan_id"].as_str()
                                && batches.start(id, now).is_ok()
                            {
                                run.step_batch = Some(id.into());
                                run.applied_batches.push(id.into());
                            } else {
                                run.fail("scenario_build_step_start_failed");
                            }
                        }
                        Err(_) => run.fail("scenario_build_step_preview_refused"),
                    }
                    false
                }
            }
            Step::Mark { label } => {
                if let Some(trace) = &mut run.trace {
                    trace.markers.push(ObservedMarker {
                        label: label.clone(),
                        elapsed_us: trial_time,
                    });
                }
                if recordings.call(tools::MARK,&json!({"viewer_session":run.session,"recording_id":run.recording_id,"client_request_id":format!("step-{}",run.step),"text":label,"tags":["scenario"]}),cx,objects,now).is_err(){run.fail("marker_failed");}
                true
            }
        };
        if done {
            if !matches!(step, Step::Build { .. }) {
                run.step_reports
                    .push(json!({"step":run.step,"elapsed_ms":elapsed,"requested_max_ms":step.maximum_ms()}));
            }
            lease.clear();
            run.step += 1;
            run.step_since = None;
        }
        if run.stop_requested {
            run.finish_trial(recordings, lease, cx, objects, now);
        }
    }
}
