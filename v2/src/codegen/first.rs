//! `await first` in compiled code ([E-First], [W18]; core section 6.12) in
//! a task that is not a member of a set: the root of a run and the defined
//! controls and boundaries that it awaits or supervises. A member's form is
//! refused before code is emitted (`first_not_compiled`, a stand-in).
//!
//! The task evaluates the operands of the operations in written order. If
//! an operand is complete or the root is cancelled, the host is not asked
//! and what the operations of the host were given by value is released;
//! otherwise the host starts them, in written order. The task then waits in
//! `@vn2_first_wait`, which asks at the start of each turn, as the oracle
//! does, whether it is ready: the root is cancelled, or an operand is
//! complete (a link of `take` that is not open, a set of `next` with no
//! member or one that is done). At that turn the host withdraws every
//! operation that it started, in written order; where no task is ready,
//! the host is offered the task's operations before those of the members
//! that wait for it, and where it completes one of them, it withdraws the
//! others. With the turn again exactly one site completes: the operation
//! that the host completed, or the first complete operand in written order,
//! or the form's own, with `cancelled`.
use super::*;
use crate::typed::{Arm, FIRST_ALTERNATIVES, FirstOperand};

/// Whether a body of the program has an `await first`.
pub(super) fn in_program(program: &Program) -> bool {
    program.first_await_first().is_some()
}

/// The statement of an `await first`, as its code needs it.
pub(super) struct Form<'s> {
    pub(super) site: SiteId,
    pub(super) operands: &'s [FirstOperand],
    pub(super) arms: &'s [Arm],
    /// The label of the statement after it.
    pub(super) next: &'s str,
}

/// An operation of the host among the operands: its request, the slots of
/// the payloads it may give and of its fault, the temporaries it reads and
/// the views it may change.
struct Host {
    control: ControlId,
    request: String,
    out_slots: Vec<Vec<String>>,
    fault: Option<String>,
    temps: Vec<ReadOperand>,
    views: text_view_abi::HostInputs,
}

/// What an operand waits for.
enum Waited {
    /// The operation of the host at this index among the operations.
    Host(usize),
    /// `take`: the link of the future, read through its borrow, and the
    /// slot of what was given.
    Take { link: String, given: String },
    /// `next`: the set and its address.
    Next {
        set: VarId,
        producer: ControlId,
        pool: String,
    },
}

/// The code of an `await first` statement in a task that is not a member.
/// `unwind` unwinds the statement with a message, and `stop` stops its
/// activation ([E-Stop]); both serve where a member's fault arrives.
pub(super) fn emit(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    form: &Form<'_>,
    bits: &[Vec<Option<usize>>],
    unwind: &dyn Fn(&mut IrEmitter<'_, '_>, &str),
    stop: &tasks::Emit<'_>,
) {
    assert!(
        em.resume_points.is_none(),
        "a member's `await first` is refused before code is emitted"
    );
    em.reg.needed_first = true;
    let program = em.program;

    // The operands of the operations, in written order.
    let mut hosts: Vec<Host> = Vec::new();
    let mut waited = Vec::new();
    let mut reads = Vec::new();
    for operand in form.operands {
        match &operand.op_kind {
            Operation::AwaitControl(control) => {
                let callee = &program.controls[*control];
                let (mut arguments, temps, views) =
                    emit_call_arguments(em, body, *control, &operand.arguments);
                let mut out_slots = Vec::new();
                for alternative in &callee.contract {
                    let mut slots = Vec::new();
                    for field in &alternative.fields {
                        // A `bool` of the host is a byte ([E-Extern]).
                        let ty = if field.ty == Type::Bool {
                            "i8".to_string()
                        } else {
                            em.llvm_ty(&field.ty)
                        };
                        slots.push(em.alloc_temp(&ty));
                    }
                    out_slots.push(slots);
                }
                for slot in out_slots.iter().flatten() {
                    arguments.push(format!("ptr {slot}"));
                }
                let fault = callee.faults.then(|| em.alloc_temp("%vn2.string"));
                if let Some(slot) = &fault {
                    arguments.push(format!("ptr {slot}"));
                }
                // The request outlives the operation, as at a single await
                // (`host_wait::emit_request`).
                let ty = format!("%vn2.wait.{control}");
                let request = em.alloc_temp(&ty);
                let _ = writeln!(em.code, "  store ptr null, ptr {request}");
                for (index, argument) in arguments.iter().enumerate() {
                    let field = em.fresh_reg();
                    let _ = writeln!(
                        em.code,
                        "  {field} = getelementptr {ty}, ptr {request}, i32 0, i32 {}\n  store {argument}, ptr {field}",
                        index + 1
                    );
                }
                waited.push(Waited::Host(hosts.len()));
                hosts.push(Host {
                    control: *control,
                    request,
                    out_slots,
                    fault,
                    temps,
                    views,
                });
            }
            Operation::AwaitTake { contract } => {
                em.reg.needed_libc = true;
                em.reg.needed_links = true;
                let read =
                    em.emit_read_operand(&operand.arguments[0], &VarAccess::ControlSlots(body));
                let place = em.read_operand_ptr(&read).to_string();
                // [B1]: the future is read through the borrow where the form
                // is awaited. A checked program's borrow is live while the
                // task waits, and its place holds the same future then
                // ([L3]), so this is the second reading of [E-First] too.
                let link = em.fresh_reg();
                let _ = writeln!(em.code, "  {link} = load ptr, ptr {place}");
                let ty = em.llvm_ty(&contract[0].fields[0].ty);
                let given = em.alloc_temp(&ty);
                reads.push(read);
                waited.push(Waited::Take { link, given });
            }
            Operation::AwaitNext(set, producer) => {
                let pool = em.fresh_reg();
                let _ = writeln!(em.code, "  {pool} = load ptr, ptr %slot_{set}");
                waited.push(Waited::Next {
                    set: *set,
                    producer: *producer,
                    pool,
                });
            }
            _ => {
                unreachable!("an operand of `await first` is of the host, `take` or `next` ([W18])")
            }
        }
    }

    // The operations of the host, the links and the sets, for the wait.
    let entries = if hosts.is_empty() {
        "null".to_string()
    } else {
        let array = em.alloc_temp(&format!("[{} x %vn2.first_host]", hosts.len()));
        for (index, host) in hosts.iter().enumerate() {
            let name = symbol_name(&program.controls[host.control].name);
            let entry = em.fresh_reg();
            let complete = em.fresh_reg();
            let cancel = em.fresh_reg();
            let tag = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {entry} = getelementptr %vn2.first_host, ptr {array}, i64 {index}
  store ptr {}, ptr {entry}
  {complete} = getelementptr %vn2.first_host, ptr {entry}, i32 0, i32 1
  store ptr @vn2_complete_{name}, ptr {complete}
  {cancel} = getelementptr %vn2.first_host, ptr {entry}, i32 0, i32 2
  store ptr @vn2_cancel_host_{}, ptr {cancel}
  {tag} = getelementptr %vn2.first_host, ptr {entry}, i32 0, i32 3
  store i32 0, ptr {tag}",
                host.request, host.control
            );
        }
        array
    };
    let addresses = |em: &mut IrEmitter<'_, '_>, values: Vec<&String>| {
        if values.is_empty() {
            return "null".to_string();
        }
        let array = em.alloc_temp(&format!("[{} x ptr]", values.len()));
        for (index, value) in values.iter().enumerate() {
            let slot = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {slot} = getelementptr ptr, ptr {array}, i64 {index}\n  store ptr {value}, ptr {slot}"
            );
        }
        array
    };
    let links: Vec<&String> = waited
        .iter()
        .filter_map(|part| match part {
            Waited::Take { link, .. } => Some(link),
            _ => None,
        })
        .collect();
    let pools: Vec<&String> = waited
        .iter()
        .filter_map(|part| match part {
            Waited::Next { pool, .. } => Some(pool),
            _ => None,
        })
        .collect();
    let (m, n) = (links.len(), pools.len());
    let link_array = addresses(em, links);
    let pool_array = addresses(em, pools);

    // Complete or cancelled where the form is entered: the host is not
    // asked, and the inputs of its operations are released in written
    // order. Otherwise it starts them, in written order.
    let flag = em.fresh_reg();
    let skip = em.fresh_reg();
    let release = em.fresh_label("first_release");
    let start = em.fresh_label("first_start");
    let wait = em.fresh_label("first_wait");
    let _ = writeln!(em.code, "  {flag} = load i1, ptr @vn2_root_cancelled");
    let complete = if m + n == 0 {
        "false".to_string()
    } else {
        let complete = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {complete} = call fastcc i1 @vn2_first_complete(ptr {link_array}, i64 {m}, ptr {pool_array}, i64 {n})"
        );
        complete
    };
    let _ = writeln!(
        em.code,
        "  {skip} = or i1 {flag}, {complete}\n  br i1 {skip}, label %{release}, label %{start}\n{release}:"
    );
    for host in &hosts {
        let released = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {released} = call fastcc i32 @vn2_cancel_host_{}(ptr {}, i1 false)",
            host.control, host.request
        );
    }
    let _ = writeln!(em.code, "  br label %{wait}\n{start}:");
    for host in &hosts {
        let name = symbol_name(&program.controls[host.control].name);
        let _ = writeln!(
            em.code,
            "  call void @vn2_start_{name}(ptr {})",
            host.request
        );
    }
    let started = em.fresh_reg();
    let won = em.fresh_reg();
    let scheduler = if em.reg.has_task_sets {
        tasks::owner_scheduler(body)
    } else {
        "null"
    };
    let _ = writeln!(
        em.code,
        "  br label %{wait}\n{wait}:\n  {started} = phi i1 [ false, %{release} ], [ true, %{start} ]
  {won} = call fastcc i64 @vn2_first_wait(ptr {scheduler}, ptr {entries}, i64 {}, ptr {link_array}, i64 {m}, ptr {pool_array}, i64 {n}, i1 {started})",
        hosts.len()
    );
    // The tag of each operation of the host, which is its completion where
    // it is the one that won.
    let mut tags = Vec::new();
    for index in 0..hosts.len() {
        let slot = em.fresh_reg();
        let tag = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {slot} = getelementptr %vn2.first_host, ptr {entries}, i64 {index}, i32 3\n  {tag} = load i32, ptr {slot}"
        );
        tags.push(tag);
    }

    // What the host may change behind a view is written back, with the
    // places that the operation that won gives into it, and the
    // temporaries that the operations read are done, before a member's
    // fault is taken: the host committed its writes where it completed
    // ([E-Extern]), and the statement ends either way.
    for (index, host) in hosts.iter_mut().enumerate() {
        let callee = &program.controls[host.control];
        if !host.views.is_empty() {
            let this = em.fresh_reg();
            let back = em.fresh_label("first_written_back");
            let withdrawn = em.fresh_label("first_withdrawn_views");
            let join = em.fresh_label("first_views_done");
            let _ = writeln!(
                em.code,
                "  {this} = icmp eq i64 {won}, {index}\n  br i1 {this}, label %{back}, label %{withdrawn}\n{back}:"
            );
            host.views
                .finish(em, callee, Some(&tags[index]), &host.out_slots);
            let _ = writeln!(em.code, "  br label %{join}\n{withdrawn}:");
            host.views.finish(em, callee, None, &host.out_slots);
            let _ = writeln!(em.code, "  br label %{join}\n{join}:");
        }
        for temp in std::mem::take(&mut host.temps) {
            em.finish_read_operand(temp);
        }
    }
    for read in reads {
        em.finish_read_operand(read);
    }

    // [E-MemberFault]: the owner takes a member's fault at the form, after
    // what the operation that won gave, a payload or a fault, is released;
    // the others were withdrawn by the wait.
    if em.member_faults {
        let release = |em: &mut IrEmitter<'_, '_>| {
            for (index, host) in hosts.iter().enumerate() {
                let contract = &program.controls[host.control].contract;
                let owns = host.fault.is_some()
                    || contract
                        .iter()
                        .flat_map(|alternative| &alternative.fields)
                        .any(|field| needs_runtime_cleanup(program, &field.ty));
                if !owns {
                    continue;
                }
                let this = em.fresh_reg();
                let given = em.fresh_label("first_given");
                let done = em.fresh_label("first_released");
                let _ = writeln!(
                    em.code,
                    "  {this} = icmp eq i64 {won}, {index}\n  br i1 {this}, label %{given}, label %{done}\n{given}:"
                );
                if let Some(fault) = &host.fault {
                    let faulted = em.fresh_reg();
                    let message = em.fresh_label("first_host_fault");
                    let result = em.fresh_label("first_host_result");
                    let _ = writeln!(
                        em.code,
                        "  {faulted} = icmp eq i32 {}, -1\n  br i1 {faulted}, label %{message}, label %{result}\n{message}:",
                        tags[index]
                    );
                    em.emit_drop_ptr(fault, &Type::String);
                    let _ = writeln!(em.code, "  br label %{result}\n{result}:");
                }
                release_alternative_fields(em, &tags[index], contract, &host.out_slots);
                let _ = writeln!(em.code, "  br label %{done}\n{done}:");
            }
        };
        tasks::member_fault(em, body, scheduler, None, &release, unwind, stop);
    }

    // Exactly one site completes.
    let operands = em.fresh_label("first_operands");
    if hosts.is_empty() {
        let _ = writeln!(em.code, "  br label %{operands}");
    } else {
        let host_won = em.fresh_reg();
        let which = em.fresh_label("first_host_won");
        let none = em.fresh_label("first_no_host");
        let labels: Vec<String> = hosts.iter().map(|_| em.fresh_label("first_host")).collect();
        let cases: Vec<String> = labels
            .iter()
            .enumerate()
            .map(|(index, label)| format!("i64 {index}, label %{label}"))
            .collect();
        let _ = writeln!(
            em.code,
            "  {host_won} = icmp sge i64 {won}, 0\n  br i1 {host_won}, label %{which}, label %{operands}\n{which}:\n  switch i64 {won}, label %{none} [ {} ]\n{none}:\n  unreachable",
            cases.join(" ")
        );
        // 1. The operation that the host completed: on a fault completion
        // the fault is pending at the form.
        let mut position = 0;
        for (operand, part) in form.operands.iter().zip(&waited) {
            let Waited::Host(index) = part else {
                continue;
            };
            let host = &hosts[*index];
            let _ = writeln!(em.code, "{}:", labels[position]);
            position += 1;
            if let Some(fault) = &host.fault {
                let faulted = em.fresh_reg();
                let fault_label = em.fresh_label("first_fault");
                let result = em.fresh_label("first_result");
                let message = em.fresh_reg();
                let _ = writeln!(
                    em.code,
                    "  {faulted} = icmp eq i32 {}, -1\n  br i1 {faulted}, label %{fault_label}, label %{result}\n{fault_label}:\n  {message} = load %vn2.string, ptr {fault}",
                    tags[*index]
                );
                unwind(em, &message);
                let _ = writeln!(em.code, "{result}:");
            }
            arms(em, operand, &tags[*index], &host.out_slots, bits, form.next);
        }
    }
    // 2. Otherwise the first complete operand in written order, as its own
    // await completes.
    let _ = writeln!(em.code, "{operands}:");
    for (operand, part) in form.operands.iter().zip(&waited) {
        match part {
            Waited::Host(_) => {}
            Waited::Take { link, given } => {
                let Operation::AwaitTake { contract } = &operand.op_kind else {
                    unreachable!("the operand of a link is `take`");
                };
                let promised = &contract[0].fields[0].ty;
                let layout = links::layout(program, promised, em.reg.usize_bits);
                let ll = em.llvm_ty(promised);
                let state = em.fresh_reg();
                let at = em.fresh_reg();
                let value = em.fresh_reg();
                let full = em.fresh_label("first_given");
                let spent = em.fresh_label("first_abandoned");
                let open = em.fresh_label("first_open");
                let _ = writeln!(
                    em.code,
                    "  {state} = load i32, ptr {link}\n  switch i32 {state}, label %{open} [ i32 {}, label %{full} i32 {}, label %{spent} ]\n{full}:\n  {at} = getelementptr {layout}, ptr {link}, i32 0, i32 {}\n  {value} = load {ll}, ptr {at}\n  store {ll} {value}, ptr {given}\n  store i32 {}, ptr {link}",
                    links::FULL,
                    links::SPENT,
                    links::GIVEN,
                    links::SPENT
                );
                let slots = vec![vec![given.clone()], Vec::new(), Vec::new()];
                arms(em, operand, "0", &slots, bits, form.next);
                let _ = writeln!(em.code, "{spent}:");
                arms(em, operand, "1", &slots, bits, form.next);
                let _ = writeln!(em.code, "{open}:");
            }
            Waited::Next {
                set,
                producer,
                pool,
            } => {
                let deliver = em.fresh_reg();
                let taken = em.fresh_label("first_next");
                let waits = em.fresh_label("first_next_waits");
                let _ = writeln!(
                    em.code,
                    "  {deliver} = call fastcc i1 @vn2_can_deliver(ptr {pool})\n  br i1 {deliver}, label %{taken}, label %{waits}\n{taken}:"
                );
                let (tag, slots) = tasks::next_result(em, *set, *producer, pool);
                arms(em, operand, &tag, &slots, bits, form.next);
                let _ = writeln!(em.code, "{waits}:");
            }
        }
    }
    // 3. Otherwise the form's own site, with `cancelled`: the task is
    // cancelled. A form that does not list it is not given it ([C2]).
    if form.arms.len() < FIRST_ALTERNATIVES.len() {
        let _ = writeln!(em.code, "  unreachable");
        return;
    }
    if let Some(bit) = bit(bits, form.site, 0) {
        let _ = writeln!(em.code, "  store i1 true, ptr %bit_{bit}");
    }
    let _ = writeln!(em.code, "  br label %{}", form.next);
}

/// The bit of the alternative at `position` of `site`, where a formula
/// names it.
fn bit(bits: &[Vec<Option<usize>>], site: SiteId, position: usize) -> Option<usize> {
    bits[site].get(position).copied().flatten()
}

/// The arms of an operand by the alternative `tag` (a register or a
/// constant): the atom of the alternative holds, and its payload names are
/// bound from `slots`, by alternative and field. An alternative that the
/// operand does not list is not given ([C2]).
fn arms(
    em: &mut IrEmitter<'_, '_>,
    operand: &FirstOperand,
    tag: &str,
    slots: &[Vec<String>],
    bits: &[Vec<Option<usize>>],
    next: &str,
) {
    let contract = operand.op_kind.contract(em.program);
    let labels: Vec<String> = operand
        .arms
        .iter()
        .map(|_| em.fresh_label("first_arm"))
        .collect();
    let unlisted = em.fresh_label("first_unlisted");
    let cases: Vec<String> = operand
        .arms
        .iter()
        .zip(&labels)
        .map(|(arm, label)| format!("i32 {}, label %{label}", arm.alternative))
        .collect();
    let _ = writeln!(
        em.code,
        "  switch i32 {tag}, label %{unlisted} [ {} ]\n{unlisted}:\n  unreachable",
        cases.join(" ")
    );
    for (position, (arm, label)) in operand.arms.iter().zip(&labels).enumerate() {
        let _ = writeln!(em.code, "{label}:");
        if let Some(bit) = bit(bits, operand.site, position) {
            let _ = writeln!(em.code, "  store i1 true, ptr %bit_{bit}");
        }
        for (index, &var) in arm.vars.iter().enumerate() {
            let ty = &contract[arm.alternative].fields[index].ty;
            let value = load_result(em, &operand.op_kind, ty, &slots[arm.alternative][index]);
            let ll = em.llvm_ty(ty);
            let _ = writeln!(em.code, "  store {ll} {value}, ptr %slot_{var}");
        }
        let _ = writeln!(em.code, "  br label %{next}");
    }
}

/// The type of an operation of the host among the operands, with the
/// declarations of a module whose program has an `await first`: the code
/// of a body allocates it, which LLVM reads only after the type.
pub(super) fn emit_type(out: &mut String, program: &Program) {
    if in_program(program) {
        out.push_str(
            "; An operation of the host among the operands of `await first`: its
; request, its completion, its withdrawal and the tag it completed with.
%vn2.first_host = type { ptr, ptr, ptr, i32 }
",
        );
    }
}

/// The routines of the wait, for a module whose program has an `await
/// first` in a task that is not a member. `scheduled`: the program has a
/// task set, and the task may share its run with members. `hosts`: an
/// operation of the host may be among the operands.
pub(super) fn emit_support(out: &mut String, reg: &RuntimeRegistry<'_>) {
    if !reg.needed_first {
        return;
    }
    let scheduled = reg.has_task_sets;
    let hosts = !host_wait::targets(reg.program).is_empty();
    out.push_str(
        "; [E-First]: the host withdraws every operation of the form that it started
; but the one at `%kept`, in written order: it has no completion and no
; event, and what it was given by value is released.
define internal fastcc void @vn2_first_withdraw(ptr %hosts, i64 %k, i64 %kept) {
entry:
  %none = icmp eq i64 %k, 0
  br i1 %none, label %done, label %scan
scan:
  %i = phi i64 [ 0, %entry ], [ %next, %advance ]
  %kept_here = icmp eq i64 %i, %kept
  br i1 %kept_here, label %advance, label %withdraw
withdraw:
  %host = getelementptr %vn2.first_host, ptr %hosts, i64 %i
  %request = load ptr, ptr %host
  %cancel_slot = getelementptr %vn2.first_host, ptr %host, i32 0, i32 2
  %cancel = load ptr, ptr %cancel_slot
  %released = call fastcc i32 %cancel(ptr %request, i1 true)
  br label %advance
advance:
  %next = add i64 %i, 1
  %end = icmp eq i64 %next, %k
  br i1 %end, label %done, label %scan
done:
  ret void
}

; [E-First]: whether an operand is complete: the link of a `take` that is
; not open, or the set of a `next` with no member or one that is done.
define internal fastcc i1 @vn2_first_complete(ptr %links, i64 %m, ptr %pools, i64 %n) {
entry:
  br label %links_head
links_head:
  %i = phi i64 [ 0, %entry ], [ %i_next, %link ]
  %links_end = icmp eq i64 %i, %m
  br i1 %links_end, label %pools_entry, label %link_at
link_at:
  %link_slot = getelementptr ptr, ptr %links, i64 %i
  %awaited = load ptr, ptr %link_slot
  %state = load i32, ptr %awaited
  %settled = icmp ne i32 %state, 0
  %i_next = add i64 %i, 1
  br i1 %settled, label %complete, label %link
link:
  br label %links_head
pools_entry:
",
    );
    if scheduled {
        out.push_str(
            "  br label %pools_head
pools_head:
  %j = phi i64 [ 0, %pools_entry ], [ %j_next, %pool ]
  %pools_end = icmp eq i64 %j, %n
  br i1 %pools_end, label %none, label %pool_at
pool_at:
  %pool_slot = getelementptr ptr, ptr %pools, i64 %j
  %set = load ptr, ptr %pool_slot
  %deliver = call fastcc i1 @vn2_can_deliver(ptr %set)
  %j_next = add i64 %j, 1
  br i1 %deliver, label %complete, label %pool
pool:
  br label %pools_head
",
        );
    } else {
        // No set where the program has none.
        out.push_str("  br label %none\n");
    }
    out.push_str(
        "none:
  ret i1 false
complete:
  ret i1 true
}

",
    );
    out.push_str(if scheduled { SCHEDULED } else { ALONE });
    // Where no operation of the host is among the operands, the task's
    // count of them is 0, and a turn with no task ready is at rest: the
    // host's choice is never reached, and only names its results.
    let ask = if !hosts && scheduled {
        "  br label %at_rest
answered:
  %index = add i64 -1, 0
  br i1 false, label %complete_operation, label %next_turn
complete_operation:
  br label %next_turn
"
        .to_string()
    } else if !hosts {
        "  br label %at_rest
ask:
  %index = add i64 -1, 0
  br label %next_turn
"
        .to_string()
    } else if scheduled {
        ASK_SCHEDULED.to_string()
    } else {
        ASK_ALONE.to_string()
    };
    out.push_str(&ask);
    out.push_str(if scheduled {
        TAIL_SCHEDULED
    } else {
        TAIL_ALONE
    });
}

/// The wait of a task with a scheduler: the root of a run that owns a set
/// or inherits one, or with none (`%scheduler` null) in a program with
/// sets. Returns the index of the operation that the host completed, whose
/// tag is in its entry, or -1. A member's fault that arrives ends the wait
/// too ([E-MemberFault]); the caller asks after it.
const SCHEDULED: &str = "; [E-First] in a task that is not a member: it waits until it is
; cancelled, an operand is complete or the host completes one of its
; operations; at that turn the host withdraws every other one that it
; started. The members take their turns meanwhile, as at any await of
; their owner, and the host is offered the task's operations first, then
; those of the members that wait for it. Returns the index of the
; operation that the host completed, or -1.
define internal fastcc i64 @vn2_first_wait(ptr %scheduler, ptr %hosts, i64 %k, ptr %links, i64 %m, ptr %pools, i64 %n, i1 %started) {
entry:
  %alone = icmp eq ptr %scheduler, null
  ; Addresses only: nothing reads them where the task is alone.
  %fault_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 5
  %ready_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %hosts_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %states = alloca ptr, i64 %k
  %first_flag = call fastcc i1 @vn2_poll_cancel()
  br label %turn
turn:
  %flag = phi i1 [ %first_flag, %entry ], [ %next_flag, %next_turn ]
  %waiting = phi i1 [ %started, %entry ], [ %next_waiting, %next_turn ]
  %won = phi i64 [ -1, %entry ], [ %next_won, %next_turn ]
  ; The task is the root of the run, the first in task order: where the
  ; host cancelled it, it withdraws its operations before the members'.
  %cancel_now = and i1 %waiting, %flag
  br i1 %cancel_now, label %cancel, label %others
cancel:
  call fastcc void @vn2_first_withdraw(ptr %hosts, i64 %k, i64 -1)
  br label %others
others:
  %waits = phi i1 [ %waiting, %turn ], [ false, %cancel ]
  br i1 %alone, label %own, label %members
members:
  ; A member's fault is delivered before any task takes a turn.
  %pending_fault = load ptr, ptr %fault_slot
  %undelivered = icmp ne ptr %pending_fault, null
  br i1 %undelivered, label %faulted, label %parked
parked:
  call fastcc void @vn2_cancel_parked(ptr %scheduler, i1 %flag)
  %r = load i64, ptr %ready_slot
  br label %own
own:
  %ready = phi i64 [ 0, %others ], [ %r, %parked ]
  br i1 %waits, label %operands, label %offer
operands:
  %complete = call fastcc i1 @vn2_first_complete(ptr %links, i64 %m, ptr %pools, i64 %n)
  br i1 %complete, label %withdraw, label %offer
withdraw:
  call fastcc void @vn2_first_withdraw(ptr %hosts, i64 %k, i64 -1)
  br label %offer
offer:
  %still = phi i1 [ %waits, %own ], [ true, %operands ], [ false, %withdraw ]
  %owner = xor i1 %still, true
  %offset = zext i1 %owner to i64
  %offered = add i64 %ready, %offset
  %idle = icmp eq i64 %offered, 0
  br i1 %idle, label %host, label %pick
host:
  ; No task is ready and the task waits: the host is asked for its
  ; operations and those of the members that wait for it. With none, the
  ; run is at rest ([E-Rest]).
  br i1 %alone, label %count, label %member_hosts
member_hosts:
  %parked_hosts = load i64, ptr %hosts_slot
  br label %count
count:
  %h = phi i64 [ 0, %host ], [ %parked_hosts, %member_hosts ]
  %total = add i64 %h, %k
  %resting = icmp eq i64 %total, 0
  br i1 %resting, label %at_rest, label %states_head
at_rest:
  call void @vn2_deadlock()
  unreachable
states_head:
";

/// The host's choice among the operations, with a scheduler.
const ASK_SCHEDULED: &str = "  %s = phi i64 [ 0, %count ], [ %s_next, %state_at ]
  %states_end = icmp eq i64 %s, %k
  br i1 %states_end, label %ask, label %state_at
state_at:
  %host_s = getelementptr %vn2.first_host, ptr %hosts, i64 %s
  %request_s = load ptr, ptr %host_s
  %host_state = load ptr, ptr %request_s
  %state_slot = getelementptr ptr, ptr %states, i64 %s
  store ptr %host_state, ptr %state_slot
  %s_next = add i64 %s, 1
  br label %states_head
ask:
  br i1 %alone, label %ask_own, label %ask_all
ask_own:
  %choice_own = call i64 @vn2_pick_waiting(ptr %states, i64 %k)
  %own_index = urem i64 %choice_own, %k
  br label %answered
ask_all:
  %chosen = call fastcc i64 @vn2_select_host(ptr %scheduler, ptr %states, i64 %k)
  br label %answered
answered:
  %index = phi i64 [ %own_index, %ask_own ], [ %chosen, %ask_all ]
  %own_operation = icmp sge i64 %index, 0
  br i1 %own_operation, label %complete_operation, label %next_turn
complete_operation:
  %host_i = getelementptr %vn2.first_host, ptr %hosts, i64 %index
  %request_i = load ptr, ptr %host_i
  %complete_slot = getelementptr %vn2.first_host, ptr %host_i, i32 0, i32 1
  %complete_fn = load ptr, ptr %complete_slot
  %tag = call i32 %complete_fn(ptr %request_i)
  %tag_slot = getelementptr %vn2.first_host, ptr %host_i, i32 0, i32 3
  store i32 %tag, ptr %tag_slot
  call fastcc void @vn2_first_withdraw(ptr %hosts, i64 %k, i64 %index)
  br label %next_turn
";

const TAIL_SCHEDULED: &str = "pick:
  %choice = call i64 @vn2_pick_turn(i64 %offered)
  %picked = urem i64 %choice, %offered
  %take_owner = icmp ult i64 %picked, %offset
  br i1 %take_owner, label %selected, label %child
child:
  %member = sub i64 %picked, %offset
  call fastcc void @vn2_step_member(ptr %scheduler, i64 %member)
  ; The owner takes a member's fault in the turn in which it faulted.
  %fault = load ptr, ptr %fault_slot
  %member_faulted = icmp ne ptr %fault, null
  br i1 %member_faulted, label %faulted, label %next_turn
faulted:
  ; The operations that the task still waits for are withdrawn.
  %fault_waits = phi i1 [ %waits, %members ], [ %still, %child ]
  br i1 %fault_waits, label %fault_withdraw, label %selected
fault_withdraw:
  call fastcc void @vn2_first_withdraw(ptr %hosts, i64 %k, i64 -1)
  br label %selected
next_turn:
  %next_waiting = phi i1 [ true, %answered ], [ false, %complete_operation ], [ %still, %child ]
  %next_won = phi i64 [ %won, %answered ], [ %index, %complete_operation ], [ %won, %child ]
  %next_flag = call fastcc i1 @vn2_poll_cancel()
  br label %turn
selected:
  ret i64 %won
}

";

/// The wait of a task alone in its run, in a program with no set.
const ALONE: &str = "; [E-First] in a task alone in its run: it waits until it is cancelled
; or the host completes one of its operations; at that turn the host
; withdraws every other one that it started. No other task gives to its
; links, so an operand is complete only where the form is entered, and the
; task does not wait then. Returns the index of the operation that the
; host completed, or -1.
define internal fastcc i64 @vn2_first_wait(ptr %scheduler, ptr %hosts, i64 %k, ptr %links, i64 %m, ptr %pools, i64 %n, i1 %started) {
entry:
  %states = alloca ptr, i64 %k
  %first_flag = call fastcc i1 @vn2_poll_cancel()
  br label %turn
turn:
  %flag = phi i1 [ %first_flag, %entry ], [ %next_flag, %next_turn ]
  %waiting = phi i1 [ %started, %entry ], [ false, %next_turn ]
  %won = phi i64 [ -1, %entry ], [ %index, %next_turn ]
  %cancel_now = and i1 %waiting, %flag
  br i1 %cancel_now, label %withdraw, label %own
own:
  br i1 %waiting, label %host, label %selected
withdraw:
  call fastcc void @vn2_first_withdraw(ptr %hosts, i64 %k, i64 -1)
  br label %selected
host:
  ; With no operation of the host, the run is at rest ([E-Rest]).
  %resting = icmp eq i64 %k, 0
  br i1 %resting, label %at_rest, label %states_head
at_rest:
  call void @vn2_deadlock()
  unreachable
states_head:
";

/// The host's choice among the operations of a task alone.
const ASK_ALONE: &str = "  %s = phi i64 [ 0, %host ], [ %s_next, %state_at ]
  %states_end = icmp eq i64 %s, %k
  br i1 %states_end, label %ask, label %state_at
state_at:
  %host_s = getelementptr %vn2.first_host, ptr %hosts, i64 %s
  %request_s = load ptr, ptr %host_s
  %host_state = load ptr, ptr %request_s
  %state_slot = getelementptr ptr, ptr %states, i64 %s
  store ptr %host_state, ptr %state_slot
  %s_next = add i64 %s, 1
  br label %states_head
ask:
  %choice = call i64 @vn2_pick_waiting(ptr %states, i64 %k)
  %index = urem i64 %choice, %k
  %host_i = getelementptr %vn2.first_host, ptr %hosts, i64 %index
  %request_i = load ptr, ptr %host_i
  %complete_slot = getelementptr %vn2.first_host, ptr %host_i, i32 0, i32 1
  %complete_fn = load ptr, ptr %complete_slot
  %tag = call i32 %complete_fn(ptr %request_i)
  %tag_slot = getelementptr %vn2.first_host, ptr %host_i, i32 0, i32 3
  store i32 %tag, ptr %tag_slot
  call fastcc void @vn2_first_withdraw(ptr %hosts, i64 %k, i64 %index)
  br label %next_turn
";

const TAIL_ALONE: &str = "next_turn:
  %next_flag = call fastcc i1 @vn2_poll_cancel()
  br label %turn
selected:
  call i64 @vn2_pick_turn(i64 1)
  ret i64 %won
}

";
