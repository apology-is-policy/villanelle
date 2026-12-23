//! Native task sets. Single-execution spawns can use the owner's activation.
//! Repeated spawns and recursively nested owners use separate member frames.
use super::*;

/// A named work body extends the current task's activation stack just as a
/// defined await does, while entering it in the current turn.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TaskBody {
    Control(ControlId),
    Boundary(BoundaryId),
}

impl TaskBody {
    fn body(self, program: &Program) -> Option<&ControlBody> {
        match self {
            Self::Control(id) => program.controls[id].body.as_ref(),
            Self::Boundary(id) => Some(&program.boundaries[id].body),
        }
    }

    fn all(program: &Program) -> impl Iterator<Item = (Self, &ControlBody)> {
        program
            .controls
            .iter()
            .enumerate()
            .filter_map(|(id, c)| c.body.as_ref().map(|b| (Self::Control(id), b)))
            .chain(
                program
                    .boundaries
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.is_async)
                    .map(|(id, b)| (Self::Boundary(id), &b.body)),
            )
    }
}

/// A run starts another scheduler. Only await and explicit async supervision
/// extend this task. Extern awaits are leaves in this graph, those among the
/// operands of an `await first` with them.
fn callees<'a>(program: &'a Program, body: &'a ControlBody) -> impl Iterator<Item = TaskBody> + 'a {
    body.bodies
        .iter()
        .flat_map(|b| &b.statements)
        .flat_map(move |s| {
            let supervised = match s.command {
                Command::Supervise { boundary, .. } => program.boundaries[boundary]
                    .is_async
                    .then_some(TaskBody::Boundary(boundary)),
                _ => None,
            };
            supervised
                .into_iter()
                .chain(
                    command_operations(&s.command)
                        .into_iter()
                        .filter_map(|op| match op {
                            Operation::AwaitControl(id) => Some(TaskBody::Control(*id)),
                            _ => None,
                        }),
                )
        })
}

// The member and each nested activation need their own stop continuation.
#[derive(Default)]
pub(super) struct StopTargets {
    pub(super) members: BTreeSet<ControlId>,
    pub(super) nested: BTreeSet<TaskBody>,
    pub(super) hosts: BTreeSet<ControlId>,
    /// A set owner's active callees may stop before that owner takes the fault.
    pub(super) fault_units: BTreeSet<TaskBody>,
}

impl StopTargets {
    pub(super) fn new(program: &Program) -> Self {
        let term_tys = compute_control_terminate_tys(program);
        let mut result = Self::default();
        for (_, owner) in TaskBody::all(program) {
            let unwinds = unwinds_in_turn(program, owner, &term_tys).is_some()
                || member_faults(program, owner);
            if !unwinds && !awaits(owner).any(|id| program.controls[id].faults) {
                continue;
            }
            for member in producers(owner) {
                result.register_member(program, member, unwinds);
            }
        }
        let units = fault_units(program);
        for &unit in &units {
            let body = unit.body(program).expect("a defined task body");
            for member in producers(body) {
                result.register_member(program, member, true);
            }
            for callee in awaits(body) {
                if program.controls[callee].body.is_none() {
                    result.hosts.insert(callee);
                }
            }
        }
        result.fault_units = units;
        result
    }

    fn register_member(&mut self, program: &Program, member: ControlId, ready: bool) {
        let mut members = BTreeSet::from([member]);
        let mut nested = BTreeSet::new();
        let mut hosts = BTreeSet::new();
        // A member that waits for a link is neither ready nor done when a
        // fault that the host gave reaches its owner, as one that waits for
        // the host is not ([E-Take], [E-Stop]).
        let mut takes = false;
        let mut pending = vec![TaskBody::Control(member)];
        while let Some(unit) = pending.pop() {
            let body = unit.body(program).expect("a defined task body");
            takes |= links::takes(body);
            for child in producers(body) {
                if members.insert(child) {
                    pending.push(TaskBody::Control(child));
                }
            }
            for callee in callees(program, body) {
                if callee.body(program).is_some() {
                    if nested.insert(callee) {
                        pending.push(callee);
                    }
                } else if let TaskBody::Control(id) = callee {
                    hosts.insert(id);
                }
            }
        }
        if ready || !hosts.is_empty() || takes {
            self.members.extend(members);
            self.nested.extend(nested);
            self.hosts.extend(hosts);
        }
    }
}

fn member_faults(program: &Program, body: &ControlBody) -> bool {
    producers(body).any(|member| program.controls[member].faults)
}

fn fault_units(program: &Program) -> BTreeSet<TaskBody> {
    let mut pending: Vec<_> = TaskBody::all(program)
        .filter(|(_, b)| member_faults(program, b))
        .map(|(unit, _)| unit)
        .collect();
    let mut units = BTreeSet::new();
    while let Some(unit) = pending.pop() {
        if let Some(body) = unit.body(program)
            && units.insert(unit)
        {
            pending.extend(callees(program, body));
        }
    }
    units
}

// Results with obligations and stoppable host requests need ordered membership.
fn ordered_member(reg: &RuntimeRegistry<'_>, id: ControlId) -> bool {
    reg.stop.members.contains(&id)
        || reg.program.controls[id]
            .contract
            .iter()
            .flat_map(|a| &a.fields)
            .any(|f| reg.program.holds_obligation(&f.ty))
}

fn first_input(reg: &RuntimeRegistry<'_>, id: ControlId) -> usize {
    if ordered_member(reg, id) { 13 } else { 11 }
}

#[derive(Clone, Copy)]
pub(super) enum Frame {
    Member,
    Nested,
}

fn producers(body: &ControlBody) -> impl Iterator<Item = ControlId> + '_ {
    body.vars.iter().filter_map(|var| match var.ty {
        Type::Tasks(id, _) => Some(id),
        _ => None,
    })
}

pub(super) fn uses_sets(program: &Program) -> bool {
    TaskBody::all(program).any(|(_, body)| producers(body).next().is_some())
}

/// Puts `id` in `order` after every member of the sets of its own body, once
/// each; a member on the way to itself is a recursive spawn, whose frame is
/// on the heap (`spawn`).
fn children_first(
    program: &Program,
    id: ControlId,
    members: &BTreeSet<ControlId>,
    placed: &mut BTreeSet<ControlId>,
    order: &mut Vec<ControlId>,
) {
    if !placed.insert(id) {
        return;
    }
    if let Some(body) = program.controls[id].body.as_ref() {
        for child in producers(body).filter(|child| members.contains(child)) {
            children_first(program, child, members, placed, order);
        }
    }
    order.push(id);
}

/// The operations of the host that members wait for, where the program
/// awaits none: no member offers one, and so there is none to retract.
const NO_HOST: &str =
    "define internal fastcc ptr @vn2_offer(ptr %scheduler, ptr %member, i64 %k) nounwind {
  unreachable
}
define internal fastcc void @vn2_retract(ptr %scheduler) alwaysinline nounwind {
  ret void
}

";

pub(super) fn emit_support<'a>(
    out: &mut String,
    program: &'a Program,
    reg: &mut RuntimeRegistry<'a>,
    term_tys: &[Option<Type>],
) -> Result<(), String> {
    let mut members = BTreeSet::new();
    for (_, body) in TaskBody::all(program) {
        let mut owned = producers(body).peekable();
        if owned.peek().is_none() {
            continue;
        }
        // An owner that may unwind in its own turn stops its ready members
        // ([E-Stop]), and `StopTargets::new` registers every one of them. A
        // fault that a host gives reaches the owner only through awaited
        // controls that declare `faults` ([F1]), and only when no task is
        // ready: then `StopTargets::new` has registered every member that
        // waits for the host, and the others are blocked or done.
        assert!(
            unwinds_in_turn(program, body, term_tys).is_none()
                || producers(body).all(|member| reg.stop.members.contains(&member)),
            "every member of an owner which may unwind in its turn can be stopped"
        );
        members.extend(owned);
    }
    if members.is_empty() {
        return Ok(());
    }
    reg.needed_libc = true;
    out.push_str(include_str!("task_set.ll"));
    if !host_wait::targets(program).is_empty() {
        out.push_str(include_str!("task_host.ll"));
    } else {
        out.push_str(NO_HOST);
    }
    let mut nested = BTreeSet::new();
    for &id in &members {
        let member = &program.controls[id];
        let mut pending: Vec<_> = callees(program, member.body.as_ref().unwrap()).collect();
        while let Some(callee) = pending.pop() {
            let Some(body) = callee.body(program) else {
                continue;
            };
            if (matches!(callee, TaskBody::Boundary(_)) || needs_activation(program, body))
                && nested.insert(callee)
            {
                pending.extend(callees(program, body));
            }
        }
    }
    for &unit in &reg.stop.fault_units {
        let body = unit.body(program).unwrap();
        assert!(
            producers(body).all(|member| reg.stop.members.contains(&member)),
            "all members reachable by a member fault can be stopped"
        );
    }
    // The frame of a member holds inline that of a member it spawns once
    // that spawns none (`spawn`), and clang asks for the size of a type
    // where it reads an instruction that needs it: so each member, with
    // the type of its frame, comes after the members of its own sets (RB35).
    let mut placed = BTreeSet::new();
    let mut order = Vec::new();
    for &id in &members {
        children_first(program, id, &members, &mut placed, &mut order);
    }
    for id in order {
        emit_member(out, program, id, reg, term_tys)?;
    }
    for unit in nested {
        let id = match unit {
            TaskBody::Control(id) => id,
            TaskBody::Boundary(id) => {
                emit_boundary_work(out, program, reg, term_tys, id, true)?;
                continue;
            }
        };
        let control = &program.controls[id];
        emit_body_unit(
            out,
            program,
            reg,
            term_tys,
            UnitKind::Control {
                id,
                frame: Some(Frame::Nested),
            },
            &format!("vn2_nested_{id}"),
            &control_parameters(control),
            control.body.as_ref().unwrap(),
            control.faults.then(|| "%out_fault".into()),
            term_tys[id]
                .as_ref()
                .map(|ty| ("%out_term".into(), ty.clone())),
            control.parameters.len(),
        )?;
    }
    Ok(())
}

/// The controls that a body awaits, the operations of the host among the
/// operands of an `await first` with them: an owner whose await of one may
/// fault can stop its members ([E-Stop]).
fn awaits(body: &ControlBody) -> impl Iterator<Item = ControlId> + '_ {
    body.bodies
        .iter()
        .flat_map(|b| &b.statements)
        .flat_map(|s| command_operations(&s.command))
        .filter_map(|op| match op {
            Operation::AwaitControl(callee) => Some(*callee),
            _ => None,
        })
}

// A member gives up its turn at a defined await, at await next and where it
// awaits `take`: at `await first` too, which awaits an operation of the host,
// `take` or `next` of a set of its own.
fn needs_activation(program: &Program, body: &ControlBody) -> bool {
    callees(program, body).next().is_some()
        || producers(body).next().is_some()
        || links::takes(body)
}

// These sites can unwind before the scheduler has finished ready children.
fn owner_unwinds(
    program: &Program,
    body: &ControlBody,
    term_tys: &[Option<Type>],
) -> Option<&'static str> {
    body.bodies
        .iter()
        .flat_map(|body| &body.statements)
        .find_map(|s| match &s.command {
            Command::Fault { .. }
            | Command::Escalate
            | Command::Terminate(_)
            | Command::Supervise { .. } => {
                Some("an explicit fault, termination or supervision in a task-set owner")
            }
            _ => match operation(&s.command) {
                Some(Operation::Control(cid) | Operation::RunControl(cid))
                    if program.controls[*cid].faults || term_tys[*cid].is_some() =>
                {
                    Some("a faulting or terminating call in a task-set owner")
                }
                _ => None,
            },
        })
}

// The owner, or a defined control that it awaits, may unwind in a turn of the
// owner's task, while members of its sets are ready. A fault that a host
// gives arrives only when no task is ready.
fn unwinds_in_turn(
    program: &Program,
    body: &ControlBody,
    term_tys: &[Option<Type>],
) -> Option<String> {
    if let Some(reason) = owner_unwinds(program, body, term_tys) {
        return Some(reason.into());
    }
    let mut pending: Vec<_> = awaits(body).collect();
    let mut visited = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        let Some(callee) = &program.controls[id].body else {
            continue;
        };
        if term_tys[id].is_some() || owner_unwinds(program, callee, term_tys).is_some() {
            return Some(format!(
                "a fault or termination in `{}`, awaited by a task-set owner",
                program.controls[id].name
            ));
        }
        pending.extend(awaits(callee));
    }
    None
}

fn emit_member<'a>(
    out: &mut String,
    program: &'a Program,
    id: ControlId,
    reg: &mut RuntimeRegistry<'a>,
    term_tys: &[Option<Type>],
) -> Result<(), String> {
    let member = &program.controls[id];
    let body = member
        .body
        .as_ref()
        .expect("[W10] requires a defined producer");
    // `terminate n` is in the entry control only, which is not async and
    // which nothing invokes ([F5]).
    assert!(
        term_tys[id].is_none(),
        "the producer `{}` does not terminate",
        member.name
    );

    // A member that faults leaves its message in the scheduler
    // ([E-MemberFault]); `emit_member_entry` names the slot `%out_fault`.
    if needs_activation(program, body) {
        return emit_body_unit(
            out,
            program,
            reg,
            term_tys,
            UnitKind::Control {
                id,
                frame: Some(Frame::Member),
            },
            &format!("vn2_member_{id}"),
            &control_parameters(member),
            body,
            member.faults.then(|| "%out_fault".into()),
            None,
            member.parameters.len(),
        );
    }

    let mut args = emit_member_entry(out, reg, id, &Locals::default(), &[]);
    if reg.stop.members.contains(&id) {
        // A member that never suspends is stopped only before its first turn.
        let mut em = IrEmitter::new(program, reg);
        em.can_stop = true;
        em.on_member_stop(|em| release_member_inputs(em, id));
        out.push_str(&em.code);
    }
    args.push("ptr null".into());
    let _ = writeln!(
        out,
        "  %tag = call fastcc i32 @vn2_ctrl_{id}({})\n  ret i32 %tag\n}}\n",
        args.join(", ")
    );
    Ok(())
}

/// The slots of a unit that suspends: those that its frame keeps, and those
/// of one turn ([`frame::needs`]).
#[derive(Default)]
pub(super) struct Locals<'a> {
    kept: Vec<&'a (String, String)>,
    turn: Vec<&'a (String, String)>,
}

impl<'a> Locals<'a> {
    pub(super) fn new(slots: &'a [(String, String)], needs: &frame::Needs) -> Self {
        let mut locals = Self::default();
        for (slot, kept) in slots.iter().zip(&needs.kept) {
            if *kept {
                locals.kept.push(slot);
            } else {
                locals.turn.push(slot);
            }
        }
        frame::order(&mut locals.kept);
        locals
    }
}

// The common header precedes the inputs, result destinations and the local slots that outlive a
// turn. Every resume gets fresh SSA addresses for the same slots in this invocation of the owner.
pub(super) fn emit_member_entry(
    out: &mut String,
    reg: &RuntimeRegistry<'_>,
    id: ControlId,
    locals: &Locals<'_>,
    resume_points: &[String],
) -> Vec<String> {
    let program = reg.program;
    let bits = reg.usize_bits;
    let member = &program.controls[id];
    let ty = format!("%vn2.member.{id}");
    let mut fields = vec![
        "ptr".into(),
        "i32".into(),
        "i1".into(),
        "i1".into(),
        "i1".into(),
        "ptr".into(),
        "ptr".into(),
        "ptr".into(),
        "ptr".into(),
        "ptr".into(),
        "i64".into(),
    ];
    if ordered_member(reg, id) {
        fields.extend(["ptr".into(), "ptr".into()]);
    }
    fields.extend(
        member
            .parameters
            .iter()
            .chain(member.contract.iter().flat_map(|alt| &alt.fields))
            .map(|f| llvm_ty(program, &f.ty, bits)),
    );
    let locals_start = fields.len();
    fields.extend(locals.kept.iter().map(|(_, ty)| ty.clone()));
    let _ = writeln!(out, "{ty} = type {{ {} }}", fields.join(", "));
    let _ = writeln!(
        out,
        "define internal fastcc i32 @vn2_member_{id}(ptr %task_member, ptr %task_scheduler) nounwind {{\nentry:"
    );
    let mut args: Vec<_> = member
        .parameters
        .iter()
        .enumerate()
        .map(|(i, _)| format!("{} %p{i}", fields[first_input(reg, id) + i]))
        .collect();
    let mut index = first_input(reg, id) + member.parameters.len();
    for (alt, alternative) in member.contract.iter().enumerate() {
        for field in 0..alternative.fields.len() {
            let name = format!("%out_{alt}_{field}");
            let _ = writeln!(
                out,
                "  {name} = getelementptr {ty}, ptr %task_member, i32 0, i32 {index}"
            );
            args.push(format!("ptr {name}"));
            index += 1;
        }
    }
    if member.faults {
        // The message waits in the scheduler until the owner takes it.
        let _ = writeln!(
            out,
            "  %out_fault = getelementptr %vn2.scheduler, ptr %task_scheduler, i32 0, i32 6"
        );
        args.push("ptr %out_fault".into());
    }
    emit_locals(out, &ty, "%task_member", locals_start, locals, reg);
    if !resume_points.is_empty() {
        let _ = writeln!(
            out,
            "  %member_state = getelementptr {ty}, ptr %task_member, i32 0, i32 1"
        );
        emit_resume_switch(out, resume_points);
    }
    if reg.instrumented {
        fill(out, &locals.kept);
    }
    for i in 0..member.parameters.len() {
        let index = first_input(reg, id) + i;
        let ll = &fields[index];
        let _ = writeln!(
            out,
            "  %in_{i} = getelementptr {ty}, ptr %task_member, i32 0, i32 {index}\n  %p{i} = load {ll}, ptr %in_{i}"
        );
    }
    args
}

fn emit_locals(
    out: &mut String,
    ty: &str,
    base: &str,
    start: usize,
    locals: &Locals<'_>,
    reg: &RuntimeRegistry<'_>,
) {
    for (i, (name, _)) in locals.kept.iter().enumerate() {
        let index = start + i;
        let _ = writeln!(
            out,
            "  {name} = getelementptr {ty}, ptr {base}, i32 0, i32 {index}"
        );
    }
    for (name, ty) in &locals.turn {
        let _ = writeln!(out, "  {name} = alloca {ty}");
    }
    if reg.instrumented {
        fill(out, &locals.turn);
    }
}

// In the harness each turn finds in the slots of the turn, and the first turn in those that are
// kept, what no program wrote. So a run goes wrong that reads what should have been kept or zeroed.
fn fill(out: &mut String, slots: &[&(String, String)]) {
    for (name, ty) in slots {
        let _ = writeln!(
            out,
            "  call void @llvm.memset.p0.i64(ptr {name}, i8 -91, i64 ptrtoint (ptr getelementptr ({ty}, ptr null, i32 1) to i64), i1 false)"
        );
    }
}

fn emit_resume_switch(out: &mut String, points: &[String]) {
    out.push_str("  %pc = load i32, ptr %member_state\n  switch i32 %pc, label %bad_pc [\n    i32 0, label %start\n");
    for (i, label) in points.iter().enumerate() {
        let _ = writeln!(out, "    i32 {}, label %{label}", i + 1);
    }
    out.push_str("  ]\nbad_pc:\n  unreachable\nstart:\n");
}

pub(super) fn emit_nested_entry(
    out: &mut String,
    reg: &RuntimeRegistry<'_>,
    id: impl std::fmt::Display + Copy,
    bound: &[(String, String)],
    locals: &Locals<'_>,
    points: &[String],
) {
    let ty = format!("%vn2.activation.{id}");
    let mut fields = vec!["i32"];
    fields.extend(locals.kept.iter().map(|(_, ll)| ll.as_str()));
    let _ = writeln!(out, "{ty} = type {{ {} }}", fields.join(", "));
    let _ = writeln!(
        out,
        "define internal fastcc ptr @vn2_activate_{id}() nounwind {{\nentry:\n  %ptr = call ptr @malloc(i64 ptrtoint (ptr getelementptr ({ty}, ptr null, i32 1) to i64))"
    );
    // A frame holds its resume index at least, so its size is not zero.
    super::emit_storage_check(out, "%ptr", "1", "ptr");
    let _ = writeln!(out, "  store i32 0, ptr %ptr\n  ret ptr %ptr\n}}");
    let _ = writeln!(
        out,
        "define internal fastcc i32 @vn2_nested_{id}(ptr %frame, ptr %member_state, ptr %task_member, ptr %task_scheduler) nounwind {{\nentry:"
    );
    load_await_fields(out, id, bound);
    emit_locals(out, &ty, "%member_state", 1, locals, reg);
    emit_resume_switch(out, points);
    if reg.instrumented {
        fill(out, &locals.kept);
    }
}

// Before its first turn the callee owns its bound parameters. They belong
// to its entry scope and unwind in reverse declaration order.
pub(super) fn release_bound_inputs(em: &mut IrEmitter<'_, '_>, id: ControlId, frame: &str) {
    let program = em.program;
    for (i, param) in program.controls[id].parameters.iter().enumerate().rev() {
        if needs_runtime_cleanup(program, &param.ty) {
            let slot = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {slot} = getelementptr %vn2.await.{id}, ptr {frame}, i32 0, i32 {i}"
            );
            em.emit_release_ptr(&slot, &param.ty);
        }
    }
}

// A member that is stopped before its first turn owns the inputs of its
// spawn, in its frame. They unwind as the bound inputs of an awaited callee.
pub(super) fn release_member_inputs(em: &mut IrEmitter<'_, '_>, id: ControlId) {
    let program = em.program;
    let first = first_input(em.reg, id);
    for (i, param) in program.controls[id].parameters.iter().enumerate().rev() {
        if needs_runtime_cleanup(program, &param.ty) {
            let slot = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {slot} = getelementptr %vn2.member.{id}, ptr %task_member, i32 0, i32 {}",
                first + i
            );
            em.emit_release_ptr(&slot, &param.ty);
        }
    }
}

// The bound arguments live in the caller. A callee that can itself suspend
// needs its own PC and locals until it returns, including on a recursive edge.
// All activations of this task park and wake the same scheduler member.
// `member_fault` asks whether a member's fault arrived ([E-MemberFault]):
// before a callee that does not suspend has begun, with its bound inputs,
// and after a callee that suspends has stopped itself (-4) for it.
pub(super) fn await_in_member(
    em: &mut IrEmitter<'_, '_>,
    id: ControlId,
    frame: &str,
    tag: &str,
    stop_activation: &Emit<'_>,
    member_fault: &dyn Fn(&mut IrEmitter<'_, '_>, Option<&str>, &Emit<'_>),
) {
    let nested = em.program.controls[id]
        .body
        .as_ref()
        .is_some_and(|body| needs_activation(em.program, body));
    let activation = nested.then(|| start_activation(em, id));

    let points = em.resume_points.as_mut().unwrap();
    let pc = points.len() + 1;
    let label = format!("member_resume_{pc}");
    points.push(label.clone());
    let _ = writeln!(
        em.code,
        "  store i32 {pc}, ptr %member_state\n  ret i32 -3\n{label}:"
    );
    if let Some(slot) = activation {
        resume_activation(em, id, frame, &slot, tag, stop_activation);
        member_fault(em, Some(tag), &|_| {});
    } else {
        em.on_member_stop(|em| {
            release_bound_inputs(em, id, frame);
            stop_activation(em);
        });
        member_fault(em, None, &|em| release_bound_inputs(em, id, frame));
        let _ = writeln!(
            em.code,
            "  {tag} = call fastcc i32 @vn2_resume_{id}(ptr {frame}, ptr null)"
        );
    }
}

pub(super) fn start_activation(em: &mut IrEmitter<'_, '_>, id: impl std::fmt::Display) -> String {
    let slot = em.alloc_temp("ptr");
    let ptr = em.fresh_reg();
    em.reg.needed_libc = true;
    let _ = writeln!(
        em.code,
        "  {ptr} = call fastcc ptr @vn2_activate_{id}()\n  store ptr {ptr}, ptr {slot}"
    );
    slot
}

/// Resume a nested activation of this member. It owns its state until its
/// final return, including a detached stop, and only its actual yield parks us.
pub(super) fn resume_activation(
    em: &mut IrEmitter<'_, '_>,
    id: impl std::fmt::Display,
    frame: &str,
    slot: &str,
    tag: &str,
    stop_activation: &Emit<'_>,
) {
    let ptr = em.fresh_reg();
    let yielded = em.fresh_reg();
    let pending = em.fresh_label("nested_yield");
    let done = em.fresh_label("nested_done");
    let _ = writeln!(
        em.code,
        "  {ptr} = load ptr, ptr {slot}\n  {tag} = call fastcc i32 @vn2_nested_{id}(ptr {frame}, ptr {ptr}, ptr %task_member, ptr %task_scheduler)"
    );
    em.on_member_stop(|em| {
        let _ = writeln!(em.code, "  call void @free(ptr {ptr})");
        stop_activation(em);
    });
    let _ = writeln!(
        em.code,
        "  {yielded} = icmp eq i32 {tag}, -3\n  br i1 {yielded}, label %{pending}, label %{done}\n{pending}:\n  ret i32 -3\n{done}:\n  call void @free(ptr {ptr})"
    );
}

fn pool(em: &mut IrEmitter<'_, '_>, set: VarId) -> String {
    let ptr = em.fresh_reg();
    let _ = writeln!(em.code, "  {ptr} = load ptr, ptr %slot_{set}");
    ptr
}

pub(super) fn init_owner(em: &mut IrEmitter<'_, '_>, body: &ControlBody) {
    if em.resume_points.is_none() && producers(body).next().is_some() {
        em.slots.push(("%root_scheduler".into(), "%vn2.run".into()));
        em.code
            .push_str("  %task_scheduler = call fastcc ptr @vn2_owner_scheduler(ptr %owner_scheduler, ptr %root_scheduler)\n");
    }
}

pub(super) fn owner_scheduler(body: &ControlBody) -> &'static str {
    if producers(body).next().is_some() {
        "%task_scheduler"
    } else {
        "%owner_scheduler"
    }
}

/// A defined await in the same task inherits every ready child of its owner.
pub(super) fn choose_owner(em: &mut IrEmitter<'_, '_>, body: &ControlBody) -> &'static str {
    if !em.reg.has_task_sets {
        root_cancel::poll(em);
        em.code.push_str("  call i64 @vn2_pick_turn(i64 1)\n");
        return "null";
    }
    let scheduler = owner_scheduler(body);
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_choose_owner(ptr {scheduler}, ptr null)"
    );
    scheduler
}

fn field(em: &mut IrEmitter<'_, '_>, ty: &str, ptr: &str, index: usize) -> String {
    let result = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {result} = getelementptr {ty}, ptr {ptr}, i32 0, i32 {index}"
    );
    result
}

pub(super) fn new_set(em: &mut IrEmitter<'_, '_>, member: ControlId) -> String {
    let ptr = em.alloc_temp("%vn2.pool");
    let owner_flag = if em.resume_points.is_some() {
        field(em, "%vn2.member_header", "%task_member", 4)
    } else {
        "@vn2_uncancelled_owner".into()
    };
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_pool_init(ptr {ptr}, ptr @vn2_member_{member}, ptr {owner_flag})"
    );
    if em.reg.stop.members.contains(&member) {
        let slot = field(em, "%vn2.pool", &ptr, 7);
        let _ = writeln!(em.code, "  store ptr %task_scheduler, ptr {slot}");
    }
    // A member's fault goes to the task that owns its set ([E-MemberFault]):
    // a member task is given it before any other turn.
    if em.resume_points.is_some() && em.program.controls[member].faults {
        let slot = field(em, "%vn2.pool", &ptr, 8);
        let _ = writeln!(em.code, "  store ptr %task_member, ptr {slot}");
    }
    ptr
}

pub(super) fn cancel(em: &mut IrEmitter<'_, '_>, set: VarId) {
    let ptr = pool(em, set);
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_cancel_set(ptr %task_scheduler, ptr {ptr})"
    );
}

pub(super) fn count(em: &mut IrEmitter<'_, '_>, set: VarId) -> String {
    let ptr = pool(em, set);
    let slot = field(em, "%vn2.pool", &ptr, 1);
    let total = em.fresh_reg();
    let _ = writeln!(em.code, "  {total} = load i64, ptr {slot}");
    if em.reg.usize_bits == 64 {
        return total;
    }
    let narrow = em.fresh_reg();
    let _ = writeln!(em.code, "  {narrow} = trunc i64 {total} to i32");
    narrow
}

pub(super) fn spawn(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    set: VarId,
    id: ControlId,
    args: &[Expr],
    repeated: bool,
) {
    let ty = format!("%vn2.member.{id}");
    let values = em.emit_exprs_ordered(args, &VarAccess::ControlSlots(body));
    let ptr = pool(em, set);
    // In the instrumented profile, a set at the capacity of the run takes
    // no member ([E-Exhaust]); elsewhere `@vn2_spawn` asks for `usize.max`.
    if em.reg.instrumented {
        let slot = field(em, "%vn2.pool", &ptr, 1);
        let total = em.fresh_reg();
        let _ = writeln!(em.code, "  {total} = load i64, ptr {slot}");
        em.exhaust_past_capacity(("i64", &total), None);
    }
    // A member frame can contain a leaf child inline. Give a nested owner
    // separate storage so even recursive spawns have finite frame layouts.
    let child = &em.program.controls[id];
    em.check_stack(super::cycles::Unit::Control(id));
    em.reg.request_frame(&mut em.code, &child.name);
    let heap_frame = repeated
        || (em.resume_points.is_some()
            && producers(child.body.as_ref().expect("defined producer"))
                .next()
                .is_some());
    let frame = if heap_frame {
        let frame = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {frame} = call fastcc ptr @vn2_take_frame(ptr {ptr}, i64 ptrtoint (ptr getelementptr ({ty}, ptr null, i32 1) to i64))"
        );
        frame
    } else {
        em.alloc_temp(&ty)
    };
    let inputs = first_input(em.reg, id);
    for (i, (arg, value)) in args.iter().zip(values).enumerate() {
        let ptr = field(em, &ty, &frame, inputs + i);
        let ll = em.llvm_ty(&arg.ty());
        let _ = writeln!(em.code, "  store {ll} {value}, ptr {ptr}");
    }
    if ordered_member(em.reg, id) {
        let _ = writeln!(
            em.code,
            "  call fastcc void @vn2_order_append(ptr {ptr}, ptr {frame})"
        );
    }
    let max = if em.reg.usize_bits == 32 {
        u64::from(u32::MAX)
    } else {
        u64::MAX
    };
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_spawn(ptr %task_scheduler, ptr {ptr}, ptr {frame}, i1 {heap_frame}, i64 {max})"
    );
}

/// `await next` of `set`. In a member, `stop` is the stop of its activation
/// at this statement, whether it is blocked here or ready to go on: the set
/// is still in its slot, and releasing it stops the members left in it.
/// `after_wait` asks whether a member's fault arrived ([E-MemberFault]). A
/// member task blocked here stays the waiter of the set: the fault ends the
/// scope of every set at this statement, since no set is in scope at a
/// boundary ([TK5]), and releasing a set does not wake its waiter.
pub(super) fn next(
    em: &mut IrEmitter<'_, '_>,
    set: VarId,
    id: ControlId,
    after_wait: impl FnOnce(&mut IrEmitter<'_, '_>),
    stop: &Emit<'_>,
) -> (String, Vec<Vec<String>>) {
    let awaited = pool(em, set);
    let ptr = if let Some(points) = &mut em.resume_points {
        let pc = points.len() + 1;
        let resume = format!("member_next_{pc}");
        points.push(resume.clone());
        let _ = writeln!(em.code, "  store i32 {pc}, ptr %member_state");
        let _ = writeln!(
            em.code,
            "  call fastcc void @vn2_wait_member(ptr %task_member, ptr {awaited})\n  ret i32 -3\n{resume}:"
        );
        em.on_member_stop(stop);
        after_wait(em);
        pool(em, set)
    } else {
        let _ = writeln!(
            em.code,
            "  call fastcc void @vn2_choose_owner(ptr %task_scheduler, ptr {awaited})"
        );
        after_wait(em);
        awaited
    };
    next_result(em, set, id, &ptr)
}

/// [E-Next] where the task that owns the set at `ptr`, the place `set`,
/// has the turn and the set can deliver: the member that was done first is
/// taken out of it, with its alternative and the addresses of its payload,
/// or, with no member, the alternative `empty` (the last), and the slot of
/// the set holds none.
pub(super) fn next_result(
    em: &mut IrEmitter<'_, '_>,
    set: VarId,
    id: ControlId,
    ptr: &str,
) -> (String, Vec<Vec<String>>) {
    let ty = format!("%vn2.member.{id}");
    let frame = em.fresh_reg();
    let empty = em.fresh_reg();
    let empty_label = em.fresh_label("pool_empty");
    let member_label = em.fresh_label("pool_member");
    let join = em.fresh_label("pool_result");
    let _ = writeln!(
        em.code,
        "  {frame} = call fastcc ptr @vn2_take_result(ptr {ptr}, i1 false)"
    );
    let _ = writeln!(
        em.code,
        "  {empty} = icmp eq ptr {frame}, null\n  br i1 {empty}, label %{empty_label}, label %{member_label}"
    );
    let _ = writeln!(
        em.code,
        "{empty_label}:\n  store ptr null, ptr %slot_{set}\n  br label %{join}\n{member_label}:"
    );
    if ordered_member(em.reg, id) {
        let _ = writeln!(
            em.code,
            "  call fastcc void @vn2_order_remove(ptr {ptr}, ptr {frame})"
        );
    }
    let tag_slot = field(em, &ty, &frame, 1);
    let member_tag = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {member_tag} = load i32, ptr {tag_slot}\n  br label %{join}\n{join}:"
    );
    let member = &em.program.controls[id];
    let tag = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {tag} = phi i32 [ {}, %{empty_label} ], [ {member_tag}, %{member_label} ]",
        member.contract.len()
    );
    // The selected arm loads each value before the frame can be reused. For a
    // borrow this copies the pointer into the owner's slot. Empty has no fields;
    // an ordinary (non-inbounds) GEP does not dereference its base.
    let mut index = first_input(em.reg, id) + member.parameters.len();
    let mut slots = Vec::new();
    for alt in &member.contract {
        let mut fields = Vec::new();
        for _ in &alt.fields {
            fields.push(field(em, &ty, &frame, index));
            index += 1;
        }
        slots.push(fields);
    }
    slots.push(Vec::new());
    (tag, slots)
}

/// Code that a wait writes: what it gives back, or the stop of its activation.
pub(super) type Emit<'f> = dyn Fn(&mut IrEmitter<'_, '_>) + 'f;

/// The question after a wait of a root task, at a scheduler, with what the
/// wait still holds ([E-MemberFault], `member_fault`).
pub(super) type FaultCheck<'f> = dyn Fn(&mut IrEmitter<'_, '_>, &str, &Emit<'_>) + 'f;

/// [E-MemberFault] after a wait of the root task in which members took
/// turns. A member that faulted has left its set, and the scheduler holds
/// the set and the message. The activation that owns the set takes the
/// fault at this statement, after `release` has given back what the wait
/// still holds. Any other activation is above the owner: it is stopped
/// ([E-Stop]) and returns -4, and its caller asks the same at its await.
/// With `stopped`, the wait was an await of a defined control that
/// returned that tag.
#[allow(clippy::too_many_arguments)]
pub(super) fn member_fault(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    scheduler: &str,
    stopped: Option<&str>,
    release: &Emit<'_>,
    deliver: &dyn Fn(&mut IrEmitter<'_, '_>, &str),
    stop: &Emit<'_>,
) {
    let arrived = em.fresh_label("member_fault");
    let on = em.fresh_label("no_member_fault");
    let pool = em.fresh_reg();
    let test = em.fresh_reg();
    if let Some(tag) = stopped {
        let _ = writeln!(
            em.code,
            "  {test} = icmp eq i32 {tag}, -4\n  br i1 {test}, label %{arrived}, label %{on}\n{arrived}:\n  {pool} = call fastcc ptr @vn2_member_fault(ptr {scheduler})"
        );
    } else {
        let _ = writeln!(
            em.code,
            "  {pool} = call fastcc ptr @vn2_member_fault(ptr {scheduler})\n  {test} = icmp ne ptr {pool}, null\n  br i1 {test}, label %{arrived}, label %{on}\n{arrived}:"
        );
    }
    release(em);
    // A set is in its slot from its binding until `await next` gives
    // `empty`; every slot is null before its name is bound.
    let owned: Vec<VarId> = body
        .vars
        .iter()
        .enumerate()
        .filter(|(_, var)| matches!(var.ty, Type::Tasks(member, _) if em.program.controls[member].faults))
        .map(|(set, _)| set)
        .collect();
    let stop_label = em.fresh_label("member_fault_stop");
    if owned.is_empty() {
        let _ = writeln!(em.code, "  br label %{stop_label}");
    } else {
        let mut own = "false".to_string();
        for set in owned {
            let held = em.fresh_reg();
            let same = em.fresh_reg();
            let any = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {held} = load ptr, ptr %slot_{set}\n  {same} = icmp eq ptr {held}, {pool}\n  {any} = or i1 {own}, {same}"
            );
            own = any;
        }
        let here = em.fresh_label("member_fault_here");
        let message = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  br i1 {own}, label %{here}, label %{stop_label}\n{here}:\n  {message} = call fastcc %vn2.string @vn2_take_member_fault(ptr {scheduler})"
        );
        deliver(em, &message);
    }
    let _ = writeln!(em.code, "{stop_label}:");
    stop(em);
    let _ = writeln!(em.code, "  ret i32 -4\n{on}:");
}

// The spare belongs to the pool until the final empty take. Detach parked
// siblings before stopping them so no scheduler entry outlives its frame.
pub(super) fn release_set(out: &mut String, reg: &RuntimeRegistry<'_>, id: ControlId) {
    let member = &reg.program.controls[id];
    let ordered = ordered_member(reg, id);
    let stoppable = reg.stop.members.contains(&id);
    let _ = writeln!(
        out,
        "  %pool = load ptr, ptr %p\n  %consumed = icmp eq ptr %pool, null\n  br i1 %consumed, label %done, label %start\nstart:"
    );
    if stoppable {
        out.push_str("  call fastcc void @vn2_detach_members(ptr %pool)\n");
    }
    out.push_str("  br label %take\ntake:\n");
    let _ = writeln!(
        out,
        "  %frame = call fastcc ptr @vn2_take_result(ptr %pool, i1 {ordered})\n  %empty = icmp eq ptr %frame, null"
    );
    if stoppable {
        let _ = writeln!(
            out,
            "  br i1 %empty, label %done, label %inspect\ninspect:\n  %set_slot = getelementptr %vn2.member_header, ptr %frame, i32 0, i32 5\n  %set = load ptr, ptr %set_slot\n  %unfinished = icmp eq ptr %set, null\n  br i1 %unfinished, label %stop, label %result\nstop:\n  call fastcc i32 @vn2_member_{id}(ptr %frame, ptr null)\n  br label %take"
        );
    } else {
        out.push_str("  br i1 %empty, label %done, label %result\n");
    }
    out.push_str("result:\n  %slot = getelementptr %vn2.member_header, ptr %frame, i32 0, i32 1\n  %tag = load i32, ptr %slot\n");
    let mut index = first_input(reg, id) + member.parameters.len();
    let mut branches = String::new();
    let _ = writeln!(out, "  switch i32 %tag, label %take [");
    for (alt, alternative) in member.contract.iter().enumerate() {
        let mut releases = String::new();
        for f in &alternative.fields {
            if needs_runtime_cleanup(reg.program, &f.ty) {
                let tid = reg.type_ids[f.ty.deref_type()];
                let _ = writeln!(
                    releases,
                    "  %field{index} = getelementptr %vn2.member.{id}, ptr %frame, i32 0, i32 {index}\n  call fastcc void @vn2_release_{tid}(ptr %field{index})"
                );
            }
            index += 1;
        }
        if !releases.is_empty() {
            let _ = writeln!(out, "    i32 {alt}, label %alt{alt}");
            let _ = writeln!(branches, "alt{alt}:\n{releases}  br label %take");
        }
    }
    let _ = writeln!(out, "  ]\n{branches}done:\n  ret void");
}
