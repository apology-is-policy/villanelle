//! `await first` in compiled code ([E-First], [W18]; core section 6.12).
//!
//! The task evaluates the operands of the operations in written order. If
//! an operand is complete or the task is cancelled, the host is not asked
//! and what the operations of the host were given by value is released;
//! otherwise the host starts them, in written order. The task then waits
//! until, at the start of a turn, as the oracle asks, it is cancelled or an
//! operand is complete (a link of `take` that is not open, a set of `next`
//! with no member or one that is done), and at that turn the host withdraws
//! every operation that it started, in written order; or until the host,
//! where no task is ready, completes one of its operations, and withdraws
//! the others. With the turn again exactly one site completes: the
//! operation that the host completed, or the first complete operand in
//! written order, or the form's own, with `cancelled`.
//!
//! A task that is not a member of a set (the root of a run and the defined
//! controls and boundaries that it awaits or supervises) waits in
//! `@vn2_first_wait`, which asks at each turn, and the host is offered its
//! operations before those of the members. A member task, or a defined
//! control or boundary that one awaits or supervises, gives up its turn
//! with a record of the form in its frame, which its header names where a
//! single request of the host would be. The scheduler polls such a record
//! at the start of each turn after the root (`@vn2_poll_firsts`), offers
//! its operations in spawn order and written order (`@vn2_select_host`),
//! withdraws them where the task is cancelled (`@vn2_withdraw_members`),
//! and the task's code withdraws them where it is stopped or a member's
//! fault arrives for it.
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
    /// `take`: the link of the future, read through its borrow, its index
    /// among the links of the form, and the slot of what was given.
    Take {
        link: String,
        at: usize,
        given: String,
    },
    /// `next`: the set and its address where the form is entered.
    Next {
        set: VarId,
        producer: ControlId,
        pool: String,
    },
}

/// The code of an `await first` statement. `unwind` unwinds the statement
/// with a message, and `stop` stops its activation ([E-Stop]); both serve
/// where a member's fault arrives, and `stop` where a member task is
/// stopped at the form.
pub(super) fn emit(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    form: &Form<'_>,
    bits: &[Vec<Option<usize>>],
    unwind: &dyn Fn(&mut IrEmitter<'_, '_>, &str),
    stop: &tasks::Emit<'_>,
) {
    em.reg.needed_first = true;
    let program = em.program;
    let member = em.resume_points.is_some();

    // The operands of the operations, in written order.
    let mut hosts: Vec<Host> = Vec::new();
    let mut waited = Vec::new();
    let mut reads = Vec::new();
    let mut takes = 0;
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
                waited.push(Waited::Take {
                    link,
                    at: takes,
                    given,
                });
                takes += 1;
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

    let k = hosts.len();
    let wait = Wait {
        entries: &entries,
        k,
        links: &link_array,
        m,
        pools: &pool_array,
        n,
    };
    let (won, scheduler) = if member {
        let finish_stopped = |em: &mut IrEmitter<'_, '_>| {
            // What the host may change behind a view is written back, and
            // the temporaries are done, as where any await is stopped.
            for host in &hosts {
                host.views
                    .finish(em, &program.controls[host.control], None, &host.out_slots);
                for temp in &host.temps {
                    if let ReadOperand::OwnedTemp { owner, ty, .. } = temp {
                        em.emit_drop_ptr(owner, ty);
                    }
                }
            }
            for read in &reads {
                if let ReadOperand::OwnedTemp { owner, ty, .. } = read {
                    em.emit_drop_ptr(owner, ty);
                }
            }
            stop(em);
        };
        let won = member_wait(em, &hosts, &wait, &finish_stopped);
        (won, "%task_scheduler")
    } else {
        root_wait(em, body, &hosts, &wait)
    };
    // The tag of each operation of the host, which is its completion where
    // it is the one that won.
    let tags = load_tags(em, &entries, k);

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
        let release = |em: &mut IrEmitter<'_, '_>| release_given(em, &hosts, &won, &tags);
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
            // A completion with `cancelled`, which the site of the
            // operation does not list ([W18]: `resolve` refuses it there),
            // selects the form's own (RO27).
            let contract = operand.op_kind.contract(em.program);
            if let Some(cancelled) = contract.iter().position(|alt| alt.name == "cancelled") {
                let given = em.fresh_reg();
                let own = em.fresh_label("first_host_cancelled");
                let listed = em.fresh_label("first_host_listed");
                let _ = writeln!(
                    em.code,
                    "  {given} = icmp eq i32 {}, {cancelled}\n  br i1 {given}, label %{own}, label %{listed}\n{own}:",
                    tags[*index]
                );
                cancelled_site(em, form, bits);
                let _ = writeln!(em.code, "{listed}:");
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
            Waited::Take { at, given, .. } => {
                let Operation::AwaitTake { contract } = &operand.op_kind else {
                    unreachable!("the operand of a link is `take`");
                };
                // The link as the form was entered, from the frame where the
                // task gave up its turn.
                let slot = em.fresh_reg();
                let link = em.fresh_reg();
                let _ = writeln!(
                    em.code,
                    "  {slot} = getelementptr ptr, ptr {link_array}, i64 {at}\n  {link} = load ptr, ptr {slot}"
                );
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
            Waited::Next { set, producer, .. } => {
                let pool = em.fresh_reg();
                let _ = writeln!(em.code, "  {pool} = load ptr, ptr %slot_{set}");
                let deliver = em.fresh_reg();
                let taken = em.fresh_label("first_next");
                let waits = em.fresh_label("first_next_waits");
                let _ = writeln!(
                    em.code,
                    "  {deliver} = call fastcc i1 @vn2_can_deliver(ptr {pool})\n  br i1 {deliver}, label %{taken}, label %{waits}\n{taken}:"
                );
                let (tag, slots) = tasks::next_result(em, *set, *producer, &pool);
                arms(em, operand, &tag, &slots, bits, form.next);
                let _ = writeln!(em.code, "{waits}:");
            }
        }
    }
    // 3. Otherwise the form's own site, with `cancelled`: the task is
    // cancelled.
    cancelled_site(em, form, bits);
}

/// The form's own site completes with `cancelled`. A form that does not
/// list it is not given it ([C2]).
fn cancelled_site(em: &mut IrEmitter<'_, '_>, form: &Form<'_>, bits: &[Vec<Option<usize>>]) {
    if form.arms.len() < FIRST_ALTERNATIVES.len() {
        let _ = writeln!(em.code, "  unreachable");
        return;
    }
    if let Some(bit) = bit(bits, form.site, 0) {
        let _ = writeln!(em.code, "  store i1 true, ptr %bit_{bit}");
    }
    let _ = writeln!(em.code, "  br label %{}", form.next);
}

/// The operations of the host, the links and the sets of a form, as the
/// wait reads them: arrays in the task's frame, or `null` where empty.
struct Wait<'w> {
    entries: &'w str,
    k: usize,
    links: &'w str,
    m: usize,
    pools: &'w str,
    n: usize,
}

/// Where the form is entered. Complete or cancelled, the host is not asked,
/// and the inputs of its operations are released in written order: the
/// block that the first label names does that and goes to `released`.
/// Otherwise the host starts them, in written order, in the block that the
/// second label names, which the caller ends.
fn enter(
    em: &mut IrEmitter<'_, '_>,
    hosts: &[Host],
    wait: &Wait<'_>,
    released: &str,
) -> (String, String) {
    let program = em.program;
    let flag = em.fresh_reg();
    let skip = em.fresh_reg();
    let release = em.fresh_label("first_release");
    let start = em.fresh_label("first_start");
    // In a member's turn the flag is that of the task ([E-Cancel]).
    let _ = writeln!(em.code, "  {flag} = load i1, ptr @vn2_root_cancelled");
    let complete = if wait.m + wait.n == 0 {
        "false".to_string()
    } else {
        let complete = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {complete} = call fastcc i1 @vn2_first_complete(ptr {}, i64 {}, ptr {}, i64 {})",
            wait.links, wait.m, wait.pools, wait.n
        );
        complete
    };
    let _ = writeln!(
        em.code,
        "  {skip} = or i1 {flag}, {complete}\n  br i1 {skip}, label %{release}, label %{start}\n{release}:"
    );
    for host in hosts {
        let dropped = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {dropped} = call fastcc i32 @vn2_cancel_host_{}(ptr {}, i1 false)",
            host.control, host.request
        );
    }
    let _ = writeln!(em.code, "  br label %{released}\n{start}:");
    for host in hosts {
        let name = symbol_name(&program.controls[host.control].name);
        let _ = writeln!(
            em.code,
            "  call void @vn2_start_{name}(ptr {})",
            host.request
        );
    }
    (release, start)
}

/// The wait of a task that is not a member, in `@vn2_first_wait`. Gives the
/// register of the index of the operation that the host completed, or -1,
/// and the scheduler at which a member's fault arrives.
fn root_wait(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    hosts: &[Host],
    wait: &Wait<'_>,
) -> (String, &'static str) {
    let waits = em.fresh_label("first_wait");
    let (release, start) = enter(em, hosts, wait, &waits);
    let started = em.fresh_reg();
    let won = em.fresh_reg();
    let scheduler = if em.reg.has_task_sets {
        tasks::owner_scheduler(body)
    } else {
        "null"
    };
    let _ = writeln!(
        em.code,
        "  br label %{waits}\n{waits}:\n  {started} = phi i1 [ false, %{release} ], [ true, %{start} ]
  {won} = call fastcc i64 @vn2_first_wait(ptr {scheduler}, ptr {}, i64 {}, ptr {}, i64 {}, ptr {}, i64 {}, i1 {started})",
        wait.entries, wait.k, wait.links, wait.m, wait.pools, wait.n
    );
    (won, scheduler)
}

/// The wait of a member task, or of a defined control or boundary that one
/// awaits or supervises. The task gives up its turn with the record of the
/// form in its frame: ready where the form is entered complete or
/// cancelled, and otherwise parked at it (`@vn2_member_first`). With the
/// turn again the record holds the index of the operation that the host
/// completed, or -1, or -5 where the task still waits and a member's fault
/// arrived for it ([E-MemberFault]): the host withdraws every operation of
/// the form then. Stopped at the form ([E-Stop]), the task withdraws the
/// operations where it waits, or releases what the one that won gave, and
/// `finish_stopped` ends its activation. Gives the register of the index.
fn member_wait(
    em: &mut IrEmitter<'_, '_>,
    hosts: &[Host],
    wait: &Wait<'_>,
    finish_stopped: &tasks::Emit<'_>,
) -> String {
    let record = em.alloc_temp("%vn2.member_first");
    let fields = [
        ("ptr", "null".to_string()),
        ("ptr", wait.entries.to_string()),
        ("i32", "-1".to_string()),
        ("i64", wait.k.to_string()),
        ("ptr", wait.links.to_string()),
        ("i64", wait.m.to_string()),
        ("ptr", wait.pools.to_string()),
        ("i64", wait.n.to_string()),
    ];
    for (index, (ty, value)) in fields.iter().enumerate() {
        let field = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {field} = getelementptr %vn2.member_first, ptr {record}, i32 0, i32 {index}\n  store {ty} {value}, ptr {field}"
        );
    }
    let given_up = em.fresh_label("first_given_up");
    enter(em, hosts, wait, &given_up);
    if wait.k > 0 {
        // The host is asked for the operations where no task is ready, and
        // withdraws them where the task is cancelled, as at a single await
        // of a member (`@vn2_member_host`).
        let sweep = em.fresh_reg();
        let idle = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {sweep} = getelementptr %vn2.scheduler, ptr %task_scheduler, i32 0, i32 4
  store ptr @vn2_withdraw_members, ptr {sweep}
  {idle} = getelementptr %vn2.scheduler, ptr %task_scheduler, i32 0, i32 3
  store ptr @vn2_select_host, ptr {idle}"
        );
    }
    let points = em.resume_points.as_mut().expect("a member task");
    let pc = points.len() + 1;
    let resume = format!("member_first_{pc}");
    points.push(resume.clone());
    let _ = writeln!(
        em.code,
        "  call fastcc void @vn2_member_first(ptr %task_scheduler, ptr %task_member, ptr {record})
  br label %{given_up}
{given_up}:
  store i32 {pc}, ptr %member_state
  ret i32 -3
{resume}:"
    );
    em.on_member_stop(|em| {
        let slot = em.fresh_reg();
        let state = em.fresh_reg();
        let waits = em.fresh_reg();
        let withdraw = em.fresh_label("first_stop_withdraw");
        let given = em.fresh_label("first_stop_given");
        let done = em.fresh_label("first_stop_released");
        let _ = writeln!(
            em.code,
            "  {slot} = getelementptr %vn2.member_first, ptr {record}, i32 0, i32 2
  {state} = load i32, ptr {slot}
  {waits} = icmp eq i32 {state}, -5
  br i1 {waits}, label %{withdraw}, label %{given}
{withdraw}:
  call fastcc void @vn2_first_withdraw(ptr {}, i64 {}, i64 -1)
  br label %{done}
{given}:",
            wait.entries, wait.k
        );
        let won = em.fresh_reg();
        let _ = writeln!(em.code, "  {won} = sext i32 {state} to i64");
        let tags = load_tags(em, wait.entries, wait.k);
        release_given(em, hosts, &won, &tags);
        let _ = writeln!(em.code, "  br label %{done}\n{done}:");
        finish_stopped(em);
    });
    let slot = em.fresh_reg();
    let state = em.fresh_reg();
    let waits = em.fresh_reg();
    let withdraw = em.fresh_label("first_fault_withdraw");
    let resumed = em.fresh_label("first_resumed");
    let index = em.fresh_reg();
    let won = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {slot} = getelementptr %vn2.member_first, ptr {record}, i32 0, i32 2
  {state} = load i32, ptr {slot}
  {waits} = icmp eq i32 {state}, -5
  br i1 {waits}, label %{withdraw}, label %{resumed}
{withdraw}:
  call fastcc void @vn2_first_withdraw(ptr {}, i64 {}, i64 -1)
  br label %{resumed}
{resumed}:
  {index} = select i1 {waits}, i32 -1, i32 {state}
  {won} = sext i32 {index} to i64",
        wait.entries, wait.k
    );
    won
}

/// The tag of each operation of the host in the entries at `entries`.
fn load_tags(em: &mut IrEmitter<'_, '_>, entries: &str, k: usize) -> Vec<String> {
    let mut tags = Vec::new();
    for index in 0..k {
        let slot = em.fresh_reg();
        let tag = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {slot} = getelementptr %vn2.first_host, ptr {entries}, i64 {index}, i32 3\n  {tag} = load i32, ptr {slot}"
        );
        tags.push(tag);
    }
    tags
}

/// Releases what the operation of the host that won, the one at the index
/// `won`, gave: its fault's message, or what its alternative holds. The
/// others were withdrawn and gave nothing.
fn release_given(em: &mut IrEmitter<'_, '_>, hosts: &[Host], won: &str, tags: &[String]) {
    let program = em.program;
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

/// The type of an operation of the host among the operands, and, where the
/// program has a task set, that of the record of a member task at the
/// form, with the declarations of a module whose program has an `await
/// first`: the code of a body allocates them, which LLVM reads only after
/// the types.
pub(super) fn emit_type(out: &mut String, program: &Program) {
    if !in_program(program) {
        return;
    }
    out.push_str(
        "; An operation of the host among the operands of `await first`: its
; request, its completion, its withdrawal and the tag it completed with.
%vn2.first_host = type { ptr, ptr, ptr, i32 }
",
    );
    if tasks::uses_sets(program) {
        out.push_str(
            "; A member task at `await first`: null where a single request has its own,
; the operations of the host, the state of the form (-5 while the task
; waits, then the index of the operation that the host completed, or -1),
; their count, the links of its `take` operands and their count, and the
; sets of its `next` operands and their count.
%vn2.member_first = type { ptr, ptr, i32, i64, ptr, i64, ptr, i64 }
",
        );
    }
}

/// The routines of the wait, for a module whose program has an `await
/// first`. `scheduled`: the program has a task set, and the task may share
/// its run with members; the scheduler then has the routines of a member
/// at the form, or, where the program has no form, routines that find
/// none. `hosts`: an operation of the host may be among the operands.
pub(super) fn emit_support(out: &mut String, reg: &RuntimeRegistry<'_>) {
    if reg.has_task_sets && !reg.needed_first {
        out.push_str(NO_FORM);
    }
    if !reg.needed_first {
        return;
    }
    let scheduled = reg.has_task_sets;
    if scheduled {
        out.push_str(MEMBERS);
    }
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

/// The wait of a task that is not a member, with a scheduler: the root of a
/// run that owns a set or inherits one, or with none (`%scheduler` null) in
/// a program with sets. Returns the index of the operation that the host completed, whose
/// tag is in its entry, or -1. A member's fault that arrives ends the wait
/// too ([E-MemberFault]); the caller asks after it.
const SCHEDULED: &str = "; [E-First] in a task that is not a member: it waits until it is
; cancelled, an operand is complete or the host completes one of its
; operations; at that turn the host withdraws every other one that it
; started. The members take their turns meanwhile, as at any await of
; their owner, and are asked the same after it at the start of each turn;
; the host is offered the task's operations first, then those of the
; members that wait for it. Returns the index of the operation that the
; host completed, or -1.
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
  br label %own
own:
  br i1 %waits, label %operands, label %polled
operands:
  %complete = call fastcc i1 @vn2_first_complete(ptr %links, i64 %m, ptr %pools, i64 %n)
  br i1 %complete, label %withdraw, label %polled
withdraw:
  call fastcc void @vn2_first_withdraw(ptr %hosts, i64 %k, i64 -1)
  br label %polled
polled:
  %still = phi i1 [ %waits, %own ], [ true, %operands ], [ false, %withdraw ]
  ; Then the members at `await first`, in spawn order.
  br i1 %alone, label %offer, label %poll_members
poll_members:
  call fastcc void @vn2_poll_firsts(ptr %scheduler)
  %r = load i64, ptr %ready_slot
  br label %offer
offer:
  %ready = phi i64 [ 0, %polled ], [ %r, %poll_members ]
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

/// The routines of a member task at `await first`, for a program with a
/// task set. The record of the form is in the task's frame, and its header
/// names it where a single request of the host would be (`task_set.ll`).
const MEMBERS: &str = "; [E-First] in a member task, which gives up its turn: the record of its
; form is named in its header, which the scheduler and its routines read,
; the operations of the host that it started are counted with those that
; members wait for, and the forms with those that the scheduler polls.
define internal fastcc void @vn2_member_first(ptr %scheduler, ptr %member, ptr %record) {
entry:
  %state = getelementptr %vn2.member_first, ptr %record, i32 0, i32 2
  store i32 -5, ptr %state
  %slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  store ptr %record, ptr %slot
  %k_slot = getelementptr %vn2.member_first, ptr %record, i32 0, i32 3
  %k = load i64, ptr %k_slot
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %h = load i64, ptr %waiting
  %more = add i64 %h, %k
  store i64 %more, ptr %waiting
  %forms = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 8
  %f = load i64, ptr %forms
  %more_forms = add i64 %f, 1
  store i64 %more_forms, ptr %forms
  call fastcc void @vn2_block_member(ptr %scheduler, ptr %member)
  ret void
}

; The member no longer waits at its form: its operations leave the count
; of those that members wait for, and its form that of the forms.
define internal fastcc void @vn2_first_unpark(ptr %scheduler, ptr %record) {
entry:
  %k_slot = getelementptr %vn2.member_first, ptr %record, i32 0, i32 3
  %k = load i64, ptr %k_slot
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %h = load i64, ptr %waiting
  %fewer = sub i64 %h, %k
  store i64 %fewer, ptr %waiting
  %forms = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 8
  %f = load i64, ptr %forms
  %fewer_forms = sub i64 %f, 1
  store i64 %fewer_forms, ptr %forms
  ret void
}

; [E-First]: the member is ready, where it is in spawn order. The host
; withdraws every operation of its form that it started but the one at
; `%kept`, in written order, and the record holds `%kept`.
define internal fastcc void @vn2_first_ready(ptr %scheduler, ptr %member, ptr %record, i64 %kept) {
entry:
  %hosts_slot = getelementptr %vn2.member_first, ptr %record, i32 0, i32 1
  %hosts = load ptr, ptr %hosts_slot
  %k_slot = getelementptr %vn2.member_first, ptr %record, i32 0, i32 3
  %k = load i64, ptr %k_slot
  call fastcc void @vn2_first_withdraw(ptr %hosts, i64 %k, i64 %kept)
  %state = getelementptr %vn2.member_first, ptr %record, i32 0, i32 2
  %won = trunc i64 %kept to i32
  store i32 %won, ptr %state
  %slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  store ptr null, ptr %slot
  %flag = getelementptr %vn2.member_header, ptr %member, i32 0, i32 3
  store i1 false, ptr %flag
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %r = load i64, ptr %ready
  %nr = add i64 %r, 1
  store i64 %nr, ptr %ready
  call fastcc void @vn2_first_unpark(ptr %scheduler, ptr %record)
  ret void
}

; [E-First]: the host completes the operation at `%index` of the member's
; form, and withdraws the others.
define internal fastcc void @vn2_first_complete_member(ptr %scheduler, ptr %member, ptr %record, i64 %index) {
entry:
  %hosts_slot = getelementptr %vn2.member_first, ptr %record, i32 0, i32 1
  %hosts = load ptr, ptr %hosts_slot
  %host = getelementptr %vn2.first_host, ptr %hosts, i64 %index
  %request = load ptr, ptr %host
  %complete_slot = getelementptr %vn2.first_host, ptr %host, i32 0, i32 1
  %complete = load ptr, ptr %complete_slot
  %tag = call i32 %complete(ptr %request)
  %tag_slot = getelementptr %vn2.first_host, ptr %host, i32 0, i32 3
  store i32 %tag, ptr %tag_slot
  call fastcc void @vn2_first_ready(ptr %scheduler, ptr %member, ptr %record, i64 %index)
  ret void
}

; The operations of the member's form, offered to the host from `%i` on, in
; written order: the states of their requests, each with the member.
; Returns the index after them.
define internal fastcc i64 @vn2_first_offer(ptr %record, ptr %states, ptr %frames, i64 %i, ptr %member) {
entry:
  %hosts_slot = getelementptr %vn2.member_first, ptr %record, i32 0, i32 1
  %hosts = load ptr, ptr %hosts_slot
  %k_slot = getelementptr %vn2.member_first, ptr %record, i32 0, i32 3
  %k = load i64, ptr %k_slot
  %none = icmp eq i64 %k, 0
  br i1 %none, label %done, label %offer
offer:
  %j = phi i64 [ 0, %entry ], [ %j_next, %offer ]
  %host = getelementptr %vn2.first_host, ptr %hosts, i64 %j
  %request = load ptr, ptr %host
  %state = load ptr, ptr %request
  %at = add i64 %i, %j
  %state_slot = getelementptr ptr, ptr %states, i64 %at
  store ptr %state, ptr %state_slot
  %frame_slot = getelementptr ptr, ptr %frames, i64 %at
  store ptr %member, ptr %frame_slot
  %j_next = add i64 %j, 1
  %end = icmp eq i64 %j_next, %k
  br i1 %end, label %done, label %offer
done:
  %after = add i64 %i, %k
  ret i64 %after
}

; What can make a form of a waiting member complete or cancelled, counted:
; a link that is no longer open, a member that is done or has left its set,
; a set that is cancelled. A run inside a turn of a member has a scheduler
; of its own and can give what a member of the run around it waits for, so
; the count is that of the thread, and each scheduler has the count at
; which it last looked.
@vn2_form_events = internal thread_local global i64 0
define internal fastcc void @vn2_form_event() alwaysinline nounwind {
  %n = load i64, ptr @vn2_form_events
  %next = add i64 %n, 1
  store i64 %next, ptr @vn2_form_events
  ret void
}

; [E-First] at the start of a turn, after the root: a member at the form is
; ready where it is cancelled or an operand of its form is complete, and
; the host withdraws its operations then; members in spawn order. A form
; that waits was neither where the member entered it nor where it was last
; looked at. So the members are looked at only after an event, or where the
; root is cancelled: that makes every form ready, and none waits after it.
define internal fastcc void @vn2_poll_firsts(ptr %scheduler) {
entry:
  %forms_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 8
  %forms = load i64, ptr %forms_slot
  %none = icmp eq i64 %forms, 0
  br i1 %none, label %done, label %asked
asked:
  ; Read before the members are looked at: withdrawing an operation can
  ; release a promise that an earlier member waits for.
  %events = load i64, ptr @vn2_form_events
  %seen_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 9
  %seen = load i64, ptr %seen_slot
  %same = icmp eq i64 %events, %seen
  %root = load i1, ptr @vn2_root_cancelled
  %calm = xor i1 %root, true
  %unchanged = and i1 %same, %calm
  br i1 %unchanged, label %done, label %look
look:
  store i64 %events, ptr %seen_slot
  br label %scan
scan:
  %link = phi ptr [ %scheduler, %look ], [ %member, %advance ]
  %member = load ptr, ptr %link
  %end = icmp eq ptr %member, null
  br i1 %end, label %done, label %inspect
inspect:
  %wait_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  %wait = load ptr, ptr %wait_slot
  %parked = icmp ne ptr %wait, null
  br i1 %parked, label %kind, label %advance
kind:
  %request = load ptr, ptr %wait
  %form = icmp eq ptr %request, null
  br i1 %form, label %check, label %advance
check:
  %local_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 4
  %local = load i1, ptr %local_slot
  %cancelled = or i1 %local, %root
  br i1 %cancelled, label %ready, label %operands
operands:
  %links_slot = getelementptr %vn2.member_first, ptr %wait, i32 0, i32 4
  %links = load ptr, ptr %links_slot
  %m_slot = getelementptr %vn2.member_first, ptr %wait, i32 0, i32 5
  %m = load i64, ptr %m_slot
  %pools_slot = getelementptr %vn2.member_first, ptr %wait, i32 0, i32 6
  %pools = load ptr, ptr %pools_slot
  %n_slot = getelementptr %vn2.member_first, ptr %wait, i32 0, i32 7
  %n = load i64, ptr %n_slot
  %complete = call fastcc i1 @vn2_first_complete(ptr %links, i64 %m, ptr %pools, i64 %n)
  br i1 %complete, label %ready, label %advance
ready:
  call fastcc void @vn2_first_ready(ptr %scheduler, ptr %member, ptr %wait, i64 -1)
  br label %advance
advance:
  br label %scan
done:
  ret void
}

";

/// The same routines where no task of the program waits at `await first`:
/// the scheduler polls no form, and no header names one.
const NO_FORM: &str = "; No task of this program waits at `await first`: the scheduler polls no
; form, and no header of a member names one.
define internal fastcc void @vn2_form_event() alwaysinline nounwind {
  ret void
}
define internal fastcc void @vn2_poll_firsts(ptr %scheduler) alwaysinline nounwind {
  ret void
}
define internal fastcc void @vn2_first_unpark(ptr %scheduler, ptr %record) nounwind {
  unreachable
}
define internal fastcc void @vn2_first_ready(ptr %scheduler, ptr %member, ptr %record, i64 %kept) nounwind {
  unreachable
}
define internal fastcc void @vn2_first_complete_member(ptr %scheduler, ptr %member, ptr %record, i64 %index) nounwind {
  unreachable
}
define internal fastcc i64 @vn2_first_offer(ptr %record, ptr %states, ptr %frames, i64 %i, ptr %member) nounwind {
  unreachable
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
