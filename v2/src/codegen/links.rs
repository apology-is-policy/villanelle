//! Promises in compiled code ([E-Promise], [E-Give], [E-Abandon], [E-Take]
//! and [E-Rest] of the core; [R1], [R7]). A promise and a future are each
//! the address of their link, which is storage of its own: its state, the
//! member task that waits for it with that task's scheduler, and what was
//! given. It is freed when the second of its two ends goes.
use super::*;

/// The states of a link (core, section 6.12), as the word at its address.
pub(super) const OPEN: u32 = 0;
pub(super) const FULL: u32 = 1;
pub(super) const SPENT: u32 = 2;
pub(super) const GONE: u32 = 3;

/// The index of what was given, after the three words of `%vn2.link`.
pub(super) const GIVEN: u32 = 3;

/// The three words that every link begins with, which `task_set.ll` names
/// `%vn2.link` where the program has a task set: the state, the member
/// that waits and that member's scheduler.
const HEAD: &str = "{ i32, ptr, ptr }";

/// The layout of the link of a promise of `promised`: the three words and
/// the value.
pub(super) fn layout(program: &Program, promised: &Type, usize_bits: u32) -> String {
    format!(
        "{{ i32, ptr, ptr, {} }}",
        llvm_ty(program, promised, usize_bits)
    )
}

/// Whether a body of the program awaits `take`: such a program gives up
/// turns, and its tasks can be told `cancelled` ([E-Take], [E-Cancel]).
pub(super) fn awaits_take(program: &Program) -> bool {
    operations(program).any(|op| matches!(op, Operation::AwaitTake { .. }))
}

/// Whether a statement of `body` awaits `take`, alone or among the operands
/// of an `await first`.
pub(super) fn takes(body: &ControlBody) -> bool {
    body.bodies
        .iter()
        .flat_map(|b| &b.statements)
        .flat_map(|s| command_operations(&s.command))
        .any(|op| matches!(op, Operation::AwaitTake { .. }))
}

/// The helpers that do not depend on what is promised, for a module that
/// names a link. Where the program has a task set, `task_set.ll` has the
/// type of a link and the routines of its waiters.
pub(super) fn emit_support(out: &mut String, reg: &RuntimeRegistry<'_>) {
    if !reg.needed_links {
        return;
    }
    if !reg.has_task_sets {
        // No task waits for a link while another runs: each run has its
        // root alone. The words of the waiter stay null.
        out.push_str(
            "define internal fastcc void @vn2_link_wake(ptr %link) alwaysinline nounwind {
  ret void
}

",
        );
    }
    // [E-Abandon]: the promise is consumed and gives nothing. A task that
    // waits for the link is ready; where the future has gone, the promise
    // is the second end, and the link is no more.
    let _ = writeln!(
        out,
        "define internal fastcc void @vn2_link_abandon(ptr %link) nounwind {{
entry:
  %state = load i32, ptr %link
  %gone = icmp eq i32 %state, {GONE}
  br i1 %gone, label %last, label %open
open:
  store i32 {SPENT}, ptr %link
  call fastcc void @vn2_link_wake(ptr %link)
  ret void
last:
  call void @free(ptr %link)
  ret void
}}
"
    );
    if reg.needed_take_alone {
        // [E-Take] where the program has no task set: the task is the only
        // one of its run. It has given up its turn; the host is asked
        // whether it cancels the root, and gives the task the turn where
        // its link is not open or it is cancelled. Otherwise the run is at
        // rest ([E-Rest]).
        let _ = writeln!(
            out,
            "define internal fastcc void @vn2_take_alone(ptr %link) nounwind {{
entry:
  %flag = call fastcc i1 @vn2_poll_cancel()
  %state = load i32, ptr %link
  %settled = icmp ne i32 %state, {OPEN}
  %ready = or i1 %settled, %flag
  br i1 %ready, label %turn, label %at_rest
at_rest:
  call void @vn2_deadlock()
  unreachable
turn:
  call i64 @vn2_pick_turn(i64 1)
  ret void
}}
"
        );
    }
}

/// [E-Promise]: a fresh link in the state `open`, and its two ends. A link
/// is storage of its own, which the host may refuse ([E-Exhaust]): the
/// frame named `promise` of the oracle, and any request of a run.
pub(super) fn promise(em: &mut IrEmitter<'_, '_>, promised: &Type, out_slots: &[Vec<String>]) {
    em.reg.needed_libc = true;
    em.reg.needed_links = true;
    em.reg.request_frame(&mut em.code, "promise");
    let layout = layout(em.program, promised, em.reg.usize_bits);
    let link = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {link} = call ptr @malloc(i64 ptrtoint (ptr getelementptr ({layout}, ptr null, i32 1) to i64))"
    );
    // A link holds its state at least, so its size is not zero.
    let made = em.fresh_label("link_made");
    emit_storage_check(&mut em.code, &link, "1", &made);
    let _ = writeln!(
        em.code,
        "  store {HEAD} zeroinitializer, ptr {link}\n  store ptr {link}, ptr {}\n  store ptr {link}, ptr {}",
        out_slots[0][0], out_slots[0][1]
    );
}

/// [E-Give]: the promise and the value are consumed. Where the link is
/// open the value is left at it and a task that waits for it is ready;
/// where the future has gone the link is no more, and the value is the
/// giver's again. Gives the register of the alternative: `given` is 0 and
/// `gone` 1.
pub(super) fn give(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    arguments: &[Expr],
    promised: &Type,
    out_slots: &[Vec<String>],
) -> String {
    em.reg.needed_libc = true;
    em.reg.needed_links = true;
    let values = em.emit_exprs_ordered(arguments, &VarAccess::ControlSlots(body));
    let (link, value) = (&values[0], &values[1]);
    let layout = layout(em.program, promised, em.reg.usize_bits);
    let ll = em.llvm_ty(promised);
    let state = em.fresh_reg();
    let gone = em.fresh_reg();
    let at = em.fresh_reg();
    let tag = em.fresh_reg();
    let left = em.fresh_label("give_given");
    let back = em.fresh_label("give_gone");
    let join = em.fresh_label("give_done");
    let _ = writeln!(
        em.code,
        "  {state} = load i32, ptr {link}\n  {gone} = icmp eq i32 {state}, {GONE}\n  br i1 {gone}, label %{back}, label %{left}\n{left}:\n  {at} = getelementptr {layout}, ptr {link}, i32 0, i32 {GIVEN}\n  store {ll} {value}, ptr {at}\n  store i32 {FULL}, ptr {link}\n  call fastcc void @vn2_link_wake(ptr {link})\n  br label %{join}\n{back}:\n  call void @free(ptr {link})\n  store {ll} {value}, ptr {}\n  br label %{join}\n{join}:\n  {tag} = phi i32 [ 0, %{left} ], [ 1, %{back} ]",
        out_slots[1][0]
    );
    tag
}

/// [E-Abandon] as a decision, which completes with `done`.
pub(super) fn abandon(em: &mut IrEmitter<'_, '_>, body: &ControlBody, arguments: &[Expr]) {
    em.reg.needed_libc = true;
    em.reg.needed_links = true;
    let link = em.emit_expr(&arguments[0], &VarAccess::ControlSlots(body));
    let _ = writeln!(em.code, "  call fastcc void @vn2_link_abandon(ptr {link})");
}

/// [E-Take]. The operand is an exclusive borrow of a place, through which
/// the task reads the future that the place holds. It gives up its turn,
/// and waits for the link while the link is open and the task is not
/// cancelled. With the turn again it completes by the state of the link:
/// what was given is taken and the link is `spent` (`given`, 0), nothing
/// more will come (`abandoned`, 1), or the task is cancelled and the link
/// stays open (`cancelled`, 2). Gives the register of the alternative.
///
/// `stop` is the stop of this activation at the statement ([E-Stop]: the
/// link is as it was), and `member_fault` asks, at a scheduler, whether a
/// member's fault arrived while the task waited ([E-MemberFault]).
pub(super) fn take(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    arguments: &[Expr],
    promised: &Type,
    out_slots: &[Vec<String>],
    stop: &tasks::Emit<'_>,
    member_fault: &dyn Fn(&mut IrEmitter<'_, '_>, &str),
) -> String {
    em.reg.needed_libc = true;
    em.reg.needed_links = true;
    let operand = em.emit_read_operand(&arguments[0], &VarAccess::ControlSlots(body));
    let place = em.read_operand_ptr(&operand).to_string();
    // [B1]: the future is read through the borrow where `take` is awaited.
    let awaited = em.fresh_reg();
    let _ = writeln!(em.code, "  {awaited} = load ptr, ptr {place}");
    let link = if em.resume_points.is_some() {
        // A member task, or an activation of one: the link is kept in the
        // frame, which is what the task has when it has the turn again. A
        // checked program's borrow is live then and its place holds the
        // same future ([L3]), so this is the second reading of [E-Take].
        let points = em.resume_points.as_mut().unwrap();
        let pc = points.len() + 1;
        let resume = format!("member_take_{pc}");
        points.push(resume.clone());
        let kept = em.alloc_temp("ptr");
        let flag = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  store ptr {awaited}, ptr {kept}\n  {flag} = load i1, ptr @vn2_root_cancelled\n  call fastcc void @vn2_wait_link(ptr %task_scheduler, ptr %task_member, ptr {awaited}, i1 {flag})\n  store i32 {pc}, ptr %member_state\n  ret i32 -3\n{resume}:"
        );
        em.on_member_stop(stop);
        member_fault(em, "%task_scheduler");
        let link = em.fresh_reg();
        let _ = writeln!(em.code, "  {link} = load ptr, ptr {kept}");
        link
    } else if em.reg.has_task_sets {
        let scheduler = tasks::owner_scheduler(body);
        let _ = writeln!(
            em.code,
            "  call fastcc void @vn2_choose_taker(ptr {scheduler}, ptr {awaited})"
        );
        member_fault(em, scheduler);
        awaited
    } else {
        em.reg.needed_take_alone = true;
        let _ = writeln!(em.code, "  call fastcc void @vn2_take_alone(ptr {awaited})");
        awaited
    };
    em.finish_read_operand(operand);
    let layout = layout(em.program, promised, em.reg.usize_bits);
    let ll = em.llvm_ty(promised);
    let state = em.fresh_reg();
    let at = em.fresh_reg();
    let value = em.fresh_reg();
    let tag = em.fresh_reg();
    let given = em.fresh_label("take_given");
    let abandoned = em.fresh_label("take_abandoned");
    let cancelled = em.fresh_label("take_cancelled");
    let join = em.fresh_label("take_done");
    let _ = writeln!(
        em.code,
        "  {state} = load i32, ptr {link}\n  switch i32 {state}, label %{cancelled} [ i32 {FULL}, label %{given} i32 {SPENT}, label %{abandoned} ]\n{given}:\n  {at} = getelementptr {layout}, ptr {link}, i32 0, i32 {GIVEN}\n  {value} = load {ll}, ptr {at}\n  store {ll} {value}, ptr {}\n  store i32 {SPENT}, ptr {link}\n  br label %{join}\n{abandoned}:\n  br label %{join}\n{cancelled}:\n  br label %{join}\n{join}:\n  {tag} = phi i32 [ 0, %{given} ], [ 1, %{abandoned} ], [ 2, %{cancelled} ]",
        out_slots[0][0]
    );
    tag
}

/// The end of a promise at `%p` in a cleanup function. A fault or a stop
/// abandons the promise that it releases ([E-Abandon], [T3]). No other end
/// of a scope finds one: a promise is an obligation ([O5]).
pub(super) fn cleanup_promise(out: &mut String, is_release: bool) {
    if is_release {
        out.push_str(
            "  %link = load ptr, ptr %p\n  call fastcc void @vn2_link_abandon(ptr %link)\n",
        );
    }
    out.push_str("  ret void\n");
}

/// The end of a future at `%p` in a cleanup function: it leaves its link
/// ([E-Take], [T2]). An open link is `gone` from here on, and its promise
/// frees it. What was given and not taken is destroyed with the future, by
/// `inner`, the cleanup of the promised type where it has one; then, and
/// where the link is `spent`, the future is the second end and the link
/// is no more.
pub(super) fn cleanup_future(out: &mut String, layout: &str, inner: Option<&str>) {
    let _ = writeln!(
        out,
        "  %link = load ptr, ptr %p\n  %state = load i32, ptr %link\n  switch i32 %state, label %last [ i32 {OPEN}, label %open i32 {FULL}, label %full ]\nopen:\n  store i32 {GONE}, ptr %link\n  ret void\nfull:"
    );
    if let Some(inner) = inner {
        let _ = writeln!(
            out,
            "  %given = getelementptr {layout}, ptr %link, i32 0, i32 {GIVEN}\n  call fastcc void @{inner}(ptr %given)"
        );
    }
    out.push_str("  br label %last\nlast:\n  call void @free(ptr %link)\n  ret void\n");
}
