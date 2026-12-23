; A queue holds its head and the address of the link to fill on append.
; The scheduler lists unfinished members in spawn order and counts ready ones.
; A pool holds its completion queue, count, producer, spare frame, waiter and owning task's flag,
; the order of its unfinished members, its scheduler, and the member task that owns it (null
; in the root task) where its producer may fault.
%vn2.queue = type { ptr, ptr }
; Unfinished members, ready count, the count of the operations of the host that members wait for,
; idle callback, pending withdrawal callback, the set of a member whose fault is not yet delivered,
; that fault's message, the count of the members that wait for a link, the count of those that
; wait at `await first`, and the count of the events (`@vn2_form_event`) when their forms were
; last looked at.
%vn2.scheduler = type { %vn2.queue, i64, i64, ptr, ptr, ptr, %vn2.string, i64, i64, i64 }
%vn2.pool = type { %vn2.queue, i64, ptr, ptr, ptr, ptr, %vn2.queue, ptr, ptr }
; Next link, resume index/result tag, heap flag, blocked flag, cancellation flag, originating set, host wait
; (a request, or a form of `await first`, which has null where a request has its own), and the link of a
; promise that the member waits for.
%vn2.member_header = type { ptr, i32, i1, i1, i1, ptr, ptr, ptr }
; Membership next and predecessor link follow the common header in ordered sets.
%vn2.ordered_member = type { ptr, i32, i1, i1, i1, ptr, ptr, ptr, ptr, ptr }
; What a promise and its future share ([E-Promise]): its state (0 open, 1 full, 2 spent, 3 gone), the
; member that waits for it and that member's scheduler. What was given follows these, at index 3.
%vn2.link = type { i32, ptr, ptr }

; The run root observes its cancellation through @vn2_root_cancelled.
@vn2_uncancelled_owner = private constant i1 false

; An awaited owner joins the current run. The first owner in a fresh run
; supplies storage that stays live until its last set has been drained.
define internal fastcc ptr @vn2_owner_scheduler(ptr %inherited, ptr %scheduler) {
entry:
  %fresh = icmp eq ptr %inherited, null
  br i1 %fresh, label %initialize, label %inherit
inherit:
  ret ptr %inherited
initialize:
  store %vn2.scheduler zeroinitializer, ptr %scheduler
  %tail = getelementptr %vn2.queue, ptr %scheduler, i32 0, i32 1
  store ptr %scheduler, ptr %tail
  ret ptr %scheduler
}

define internal fastcc void @vn2_pool_init(ptr %pool, ptr %resume, ptr %owner_flag) {
  store %vn2.pool zeroinitializer, ptr %pool
  %tail = getelementptr %vn2.queue, ptr %pool, i32 0, i32 1
  store ptr %pool, ptr %tail
  %entry_slot = getelementptr %vn2.pool, ptr %pool, i32 0, i32 2
  store ptr %resume, ptr %entry_slot
  %owner = getelementptr %vn2.pool, ptr %pool, i32 0, i32 5
  store ptr %owner_flag, ptr %owner
  %order = getelementptr %vn2.pool, ptr %pool, i32 0, i32 6
  %last = getelementptr %vn2.queue, ptr %order, i32 0, i32 1
  store ptr %order, ptr %last
  ret void
}

; Append in spawn order. The predecessor link lets ordinary delivery remove
; a result from the middle without searching or changing completion order.
define internal fastcc void @vn2_order_append(ptr %pool, ptr %member) {
  %tail = getelementptr %vn2.pool, ptr %pool, i32 0, i32 6, i32 1
  %link = load ptr, ptr %tail
  %next = getelementptr %vn2.ordered_member, ptr %member, i32 0, i32 8
  %prev = getelementptr %vn2.ordered_member, ptr %member, i32 0, i32 9
  store ptr null, ptr %next
  store ptr %link, ptr %prev
  store ptr %member, ptr %link
  store ptr %next, ptr %tail
  ret void
}

define internal fastcc void @vn2_order_remove(ptr %pool, ptr %member) {
  %next_slot = getelementptr %vn2.ordered_member, ptr %member, i32 0, i32 8
  %prev_slot = getelementptr %vn2.ordered_member, ptr %member, i32 0, i32 9
  %next = load ptr, ptr %next_slot
  %prev = load ptr, ptr %prev_slot
  store ptr %next, ptr %prev
  %last = icmp eq ptr %next, null
  %tail = getelementptr %vn2.pool, ptr %pool, i32 0, i32 6, i32 1
  %successor_prev = getelementptr %vn2.ordered_member, ptr %next, i32 0, i32 9
  %update = select i1 %last, ptr %tail, ptr %successor_prev
  store ptr %prev, ptr %update
  ret void
}

define internal fastcc void @vn2_append(ptr %queue, ptr %member) {
  %tail = getelementptr %vn2.queue, ptr %queue, i32 0, i32 1
  %link = load ptr, ptr %tail
  store ptr null, ptr %member
  store ptr %member, ptr %link
  store ptr %member, ptr %tail
  ret void
}

; Look up the link that points to the indexed ready member. A yielding
; member retains its place in spawn order.
define internal fastcc ptr @vn2_link_at(ptr %queue, i64 %index) {
entry:
  br label %seek
seek:
  %link = phi ptr [ %queue, %entry ], [ %member, %advance ]
  %i = phi i64 [ %index, %entry ], [ %less, %advance ]
  %member = load ptr, ptr %link
  %flag = getelementptr %vn2.member_header, ptr %member, i32 0, i32 3
  %blocked = load i1, ptr %flag
  %ready = xor i1 %blocked, true
  %first = icmp eq i64 %i, 0
  %found = and i1 %ready, %first
  br i1 %found, label %return, label %advance
advance:
  %step = zext i1 %ready to i64
  %less = sub i64 %i, %step
  br label %seek
return:
  ret ptr %link
}

define internal fastcc ptr @vn2_unlink(ptr %queue, ptr %link) {
  %member = load ptr, ptr %link
  %next = load ptr, ptr %member
  store ptr %next, ptr %link
  %last = icmp eq ptr %next, null
  br i1 %last, label %last_member, label %return
last_member:
  %tail = getelementptr %vn2.queue, ptr %queue, i32 0, i32 1
  store ptr %link, ptr %tail
  br label %return
return:
  ret ptr %member
}

; All members of a set have the same producer and frame layout. A delivered
; heap frame can be rebound once the owner reaches its next spawn.
define internal fastcc ptr @vn2_take_frame(ptr %pool, i64 %size) {
entry:
  %spare = getelementptr %vn2.pool, ptr %pool, i32 0, i32 3
  %cached = load ptr, ptr %spare
  %empty = icmp eq ptr %cached, null
  br i1 %empty, label %allocate, label %reuse
reuse:
  store ptr null, ptr %spare
  ret ptr %cached
allocate:
  %new = call ptr @malloc(i64 %size)
  %failed = icmp eq ptr %new, null
  br i1 %failed, label %exhausted, label %allocated
exhausted:
  call void @vn2_exhaust()
  unreachable
allocated:
  ret ptr %new
}

define internal fastcc void @vn2_spawn(ptr %scheduler, ptr %pool, ptr %member, i1 %heap, i64 %max) {
entry:
  %total = getelementptr %vn2.pool, ptr %pool, i32 0, i32 1
  %t = load i64, ptr %total
  %full = icmp eq i64 %t, %max
  br i1 %full, label %exhausted, label %append
exhausted:
  call void @vn2_exhaust()
  unreachable
append:
  %state = getelementptr %vn2.member_header, ptr %member, i32 0, i32 1
  store i32 0, ptr %state
  %storage = getelementptr %vn2.member_header, ptr %member, i32 0, i32 2
  store i1 %heap, ptr %storage
  %flag = getelementptr %vn2.member_header, ptr %member, i32 0, i32 3
  store i1 false, ptr %flag
  %set_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 5
  store ptr %pool, ptr %set_slot
  %owner = getelementptr %vn2.pool, ptr %pool, i32 0, i32 5
  %owner_flag = load ptr, ptr %owner
  %inherited = load i1, ptr %owner_flag
  %cancelled = getelementptr %vn2.member_header, ptr %member, i32 0, i32 4
  store i1 %inherited, ptr %cancelled
  %wait = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  store ptr null, ptr %wait
  %awaited = getelementptr %vn2.member_header, ptr %member, i32 0, i32 7
  store ptr null, ptr %awaited
  call fastcc void @vn2_append(ptr %scheduler, ptr %member)
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %r = load i64, ptr %ready
  %nr = add i64 %r, 1
  %nt = add i64 %t, 1
  store i64 %nr, ptr %ready
  store i64 %nt, ptr %total
  ret void
}

define internal fastcc i1 @vn2_can_deliver(ptr %pool) {
  %head = load ptr, ptr %pool
  %has_done = icmp ne ptr %head, null
  %total = getelementptr %vn2.pool, ptr %pool, i32 0, i32 1
  %t = load i64, ptr %total
  %empty = icmp eq i64 %t, 0
  %can_deliver = or i1 %empty, %has_done
  ret i1 %can_deliver
}

define internal fastcc void @vn2_block_member(ptr %scheduler, ptr %member) {
  %flag = getelementptr %vn2.member_header, ptr %member, i32 0, i32 3
  store i1 true, ptr %flag
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %r = load i64, ptr %ready
  %nr = sub i64 %r, 1
  store i64 %nr, ptr %ready
  ret void
}

; Only the task that owns a set can wait for its next completion. Leave a
; blocked member in its original position and exclude it from turn offers.
define internal fastcc void @vn2_wait_member(ptr %scheduler, ptr %member, ptr %pool) {
entry:
  %eligible = call fastcc i1 @vn2_can_deliver(ptr %pool)
  br i1 %eligible, label %yield, label %block
block:
  %waiter = getelementptr %vn2.pool, ptr %pool, i32 0, i32 4
  store ptr %member, ptr %waiter
  call fastcc void @vn2_block_member(ptr %scheduler, ptr %member)
  br label %yield
yield:
  ret void
}

; [E-Take] in a member task. It waits for its link while the link is open and
; the task is not cancelled, and is ready otherwise: then it only gives up its
; turn. A member that waits is blocked, where it is in spawn order, and its
; link and its header name each other until it is ready again.
define internal fastcc void @vn2_wait_link(ptr %scheduler, ptr %member, ptr %link, i1 %cancelled) {
entry:
  %state = load i32, ptr %link
  %open = icmp eq i32 %state, 0
  %free = xor i1 %cancelled, true
  %waits = and i1 %open, %free
  br i1 %waits, label %block, label %yield
block:
  %waiter = getelementptr %vn2.link, ptr %link, i32 0, i32 1
  store ptr %member, ptr %waiter
  %home = getelementptr %vn2.link, ptr %link, i32 0, i32 2
  store ptr %scheduler, ptr %home
  %slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 7
  store ptr %link, ptr %slot
  call fastcc void @vn2_block_member(ptr %scheduler, ptr %member)
  %takers = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 7
  %n = load i64, ptr %takers
  %more = add i64 %n, 1
  store i64 %more, ptr %takers
  br label %yield
yield:
  ret void
}

; A member that waits for a link is ready: its link was given to or its
; promise abandoned, it was cancelled, or a fault of a member of its own set
; arrived. Neither names the other from here on, so no second cause finds it.
define internal fastcc void @vn2_unblock_taker(ptr %scheduler, ptr %member) {
  %slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 7
  %link = load ptr, ptr %slot
  store ptr null, ptr %slot
  %waiter = getelementptr %vn2.link, ptr %link, i32 0, i32 1
  store ptr null, ptr %waiter
  %flag = getelementptr %vn2.member_header, ptr %member, i32 0, i32 3
  store i1 false, ptr %flag
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %r = load i64, ptr %ready
  %nr = add i64 %r, 1
  store i64 %nr, ptr %ready
  %takers = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 7
  %n = load i64, ptr %takers
  %fewer = sub i64 %n, 1
  store i64 %fewer, ptr %takers
  ret void
}

; [E-Give], [E-Abandon]: a task that waits for the link is ready from now on.
; It may be a task of a run around the one that gives ([E-Run]), so the link
; holds its scheduler.
define internal fastcc void @vn2_link_wake(ptr %link) {
entry:
  %slot = getelementptr %vn2.link, ptr %link, i32 0, i32 1
  %waiter = load ptr, ptr %slot
  %none = icmp eq ptr %waiter, null
  br i1 %none, label %unnamed, label %wake
unnamed:
  ; A link does not name a task that waits for it at `await first`.
  call fastcc void @vn2_form_event()
  br label %done
wake:
  %home = getelementptr %vn2.link, ptr %link, i32 0, i32 2
  %scheduler = load ptr, ptr %home
  call fastcc void @vn2_unblock_taker(ptr %scheduler, ptr %waiter)
  br label %done
done:
  ret void
}

; A cancelled task that waits for a link is ready ([E-Take]): every one where
; the root of the run is cancelled, and otherwise those whose own flag is set.
define internal fastcc void @vn2_wake_takers(ptr %scheduler, i1 %all) {
entry:
  br label %scan
scan:
  %link = phi ptr [ %scheduler, %entry ], [ %member, %advance ]
  %member = load ptr, ptr %link
  %end = icmp eq ptr %member, null
  br i1 %end, label %done, label %inspect
inspect:
  %slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 7
  %awaited = load ptr, ptr %slot
  %takes = icmp ne ptr %awaited, null
  %flag = getelementptr %vn2.member_header, ptr %member, i32 0, i32 4
  %local = load i1, ptr %flag
  %affected = or i1 %all, %local
  %wake = and i1 %takes, %affected
  br i1 %wake, label %unblock, label %advance
unblock:
  call fastcc void @vn2_unblock_taker(ptr %scheduler, ptr %member)
  br label %advance
advance:
  br label %scan
done:
  ret void
}

; Run one eligible member through its next yield or completion.
define internal fastcc void @vn2_step_member(ptr %scheduler, i64 %index) {
entry:
  %link = call fastcc ptr @vn2_link_at(ptr %scheduler, i64 %index)
  call fastcc void @vn2_run_member(ptr %scheduler, ptr %link)
  ret void
}

; [E-MemberFault] in a member task: the owner of the set takes the fault
; before any task takes a turn, so it runs now, from the wait where it is.
; A host operation it awaits has no completion: its code withdraws it on
; the tag -5. Returns the link of the owner, which stays in spawn order.
define internal fastcc ptr @vn2_ready_owner(ptr %scheduler, ptr %owner) {
entry:
  ; An owner that waits for a link is ready, and the link is as it was.
  %take_slot = getelementptr %vn2.member_header, ptr %owner, i32 0, i32 7
  %awaited = load ptr, ptr %take_slot
  %taking = icmp ne ptr %awaited, null
  br i1 %taking, label %untake, label %host
untake:
  call fastcc void @vn2_unblock_taker(ptr %scheduler, ptr %owner)
  br label %scan
host:
  %wait_slot = getelementptr %vn2.member_header, ptr %owner, i32 0, i32 6
  %wait = load ptr, ptr %wait_slot
  %flag = getelementptr %vn2.member_header, ptr %owner, i32 0, i32 3
  %parked = icmp ne ptr %wait, null
  br i1 %parked, label %unpark, label %blocked
unpark:
  %request = load ptr, ptr %wait
  %form = icmp eq ptr %request, null
  br i1 %form, label %unpark_form, label %unpark_one
unpark_form:
  ; [E-First]: the owner waits at `await first`. Its code withdraws the
  ; operations of the form, which are all started.
  call fastcc void @vn2_first_unpark(ptr %scheduler, ptr %wait)
  store ptr null, ptr %wait_slot
  br label %unblock
unpark_one:
  %result = getelementptr { ptr, ptr, i32, ptr }, ptr %wait, i32 0, i32 2
  store i32 -5, ptr %result
  store ptr null, ptr %wait_slot
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %fewer = sub i64 %n, 1
  store i64 %fewer, ptr %waiting
  br label %unblock
blocked:
  %held = load i1, ptr %flag
  br i1 %held, label %unblock, label %scan
unblock:
  store i1 false, ptr %flag
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %r = load i64, ptr %ready
  %more = add i64 %r, 1
  store i64 %more, ptr %ready
  br label %scan
scan:
  %link = phi ptr [ %scheduler, %untake ], [ %scheduler, %blocked ], [ %scheduler, %unblock ], [ %member, %advance ]
  %member = load ptr, ptr %link
  %found = icmp eq ptr %member, %owner
  br i1 %found, label %return, label %advance
advance:
  br label %scan
return:
  ret ptr %link
}

define internal fastcc void @vn2_run_member(ptr %scheduler, ptr %link) {
entry:
  %member = load ptr, ptr %link
  %set_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 5
  %pool = load ptr, ptr %set_slot
  %entry_slot = getelementptr %vn2.pool, ptr %pool, i32 0, i32 2
  %resume = load ptr, ptr %entry_slot
  ; A synchronous bridge in this turn may start a run that inherits the member's flag.
  %saved = load i1, ptr @vn2_root_cancelled
  %flag_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 4
  %local = load i1, ptr %flag_slot
  %effective = or i1 %saved, %local
  store i1 %effective, ptr @vn2_root_cancelled
  %tag = call fastcc i32 %resume(ptr %member, ptr %scheduler)
  store i1 %saved, ptr @vn2_root_cancelled
  ; -3 gives up the turn, -1 is a fault. A nonnegative alternative finishes the member.
  %yielded = icmp eq i32 %tag, -3
  br i1 %yielded, label %done, label %ended
ended:
  ; The set of the member can be the operand of a form from now on.
  call fastcc void @vn2_form_event()
  %faulted = icmp eq i32 %tag, -1
  br i1 %faulted, label %fault, label %finished
fault:
  ; [E-MemberFault]: the member leaves its set, and its message waits in the
  ; scheduler for the owner. Its activation has ended all its scopes.
  call fastcc ptr @vn2_unlink(ptr %scheduler, ptr %link)
  %ready_now = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %running = load i64, ptr %ready_now
  %left = sub i64 %running, 1
  store i64 %left, ptr %ready_now
  %total = getelementptr %vn2.pool, ptr %pool, i32 0, i32 1
  %members = load i64, ptr %total
  %fewer = sub i64 %members, 1
  store i64 %fewer, ptr %total
  ; Only an ordered set lists its unfinished members, this one among them.
  %order = getelementptr %vn2.pool, ptr %pool, i32 0, i32 6
  %oldest = load ptr, ptr %order
  %ordered = icmp ne ptr %oldest, null
  br i1 %ordered, label %unorder, label %frame
unorder:
  call fastcc void @vn2_order_remove(ptr %pool, ptr %member)
  br label %frame
frame:
  %storage = getelementptr %vn2.member_header, ptr %member, i32 0, i32 2
  %heap = load i1, ptr %storage
  br i1 %heap, label %spare, label %record
spare:
  %spare_slot = getelementptr %vn2.pool, ptr %pool, i32 0, i32 3
  %previous = load ptr, ptr %spare_slot
  call void @free(ptr %previous)
  store ptr %member, ptr %spare_slot
  br label %record
record:
  %fault_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 5
  store ptr %pool, ptr %fault_slot
  %owner_slot = getelementptr %vn2.pool, ptr %pool, i32 0, i32 8
  %owner = load ptr, ptr %owner_slot
  %in_member = icmp ne ptr %owner, null
  br i1 %in_member, label %deliver, label %done
deliver:
  %owner_link = call fastcc ptr @vn2_ready_owner(ptr %scheduler, ptr %owner)
  call fastcc void @vn2_run_member(ptr %scheduler, ptr %owner_link)
  br label %done
finished:
  call fastcc ptr @vn2_unlink(ptr %scheduler, ptr %link)
  %result = getelementptr %vn2.member_header, ptr %member, i32 0, i32 1
  store i32 %tag, ptr %result
  call fastcc void @vn2_append(ptr %pool, ptr %member)
  %waiter_slot = getelementptr %vn2.pool, ptr %pool, i32 0, i32 4
  %waiter = load ptr, ptr %waiter_slot
  %waiting = icmp ne ptr %waiter, null
  br i1 %waiting, label %wake, label %retire
wake:
  ; One task leaves the ready count and one enters it.
  store ptr null, ptr %waiter_slot
  %flag = getelementptr %vn2.member_header, ptr %waiter, i32 0, i32 3
  store i1 false, ptr %flag
  br label %done
retire:
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %current = load i64, ptr %ready
  %nr = sub i64 %current, 1
  store i64 %nr, ptr %ready
  br label %done
done:
  ret void
}

; Parents precede their descendants in spawn order. Propagate their flags
; in one pass, then withdraw affected waits before the owner continues.
define internal fastcc void @vn2_cancel_set(ptr %scheduler, ptr %target) {
entry:
  br label %scan
scan:
  %link = phi ptr [ %scheduler, %entry ], [ %member, %visit ]
  %member = load ptr, ptr %link
  %end = icmp eq ptr %member, null
  br i1 %end, label %pending, label %visit
visit:
  %set_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 5
  %pool = load ptr, ptr %set_slot
  %direct = icmp eq ptr %pool, %target
  %owner = getelementptr %vn2.pool, ptr %pool, i32 0, i32 5
  %owner_flag = load ptr, ptr %owner
  %inherited = load i1, ptr %owner_flag
  %affected = or i1 %direct, %inherited
  %flag = getelementptr %vn2.member_header, ptr %member, i32 0, i32 4
  %previous = load i1, ptr %flag
  %cancelled = or i1 %previous, %affected
  store i1 %cancelled, ptr %flag
  br label %scan
pending:
  call fastcc void @vn2_form_event()
  ; A cancelled member that waits for a link is ready ([E-Take]).
  %takers_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 7
  %takers = load i64, ptr %takers_slot
  %taking = icmp ne i64 %takers, 0
  br i1 %taking, label %wake, label %requests
wake:
  call fastcc void @vn2_wake_takers(ptr %scheduler, i1 false)
  br label %requests
requests:
  %slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 4
  %sweep = load ptr, ptr %slot
  %armed = icmp ne ptr %sweep, null
  br i1 %armed, label %withdraw, label %done
withdraw:
  ; Other sets may still have parked requests.
  call fastcc void %sweep(ptr %scheduler, i1 false)
  br label %done
done:
  ret void
}

; Parking a cancellable request installs a callback. Once the root is
; cancelled, further member awaits release before issue, so scan only once.
define internal fastcc void @vn2_cancel_parked(ptr %scheduler, i1 %cancelled) {
entry:
  br i1 %cancelled, label %takers, label %done
takers:
  ; Every task of a run whose root is cancelled is cancelled, and one that
  ; waits for a link is ready ([E-Take]). A member that awaits `take` after
  ; this does not wait, so the count stays at zero.
  %takers_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 7
  %waiting_takers = load i64, ptr %takers_slot
  %taking = icmp ne i64 %waiting_takers, 0
  br i1 %taking, label %wake, label %check
wake:
  call fastcc void @vn2_wake_takers(ptr %scheduler, i1 true)
  br label %check
check:
  %slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 4
  %sweep = load ptr, ptr %slot
  %armed = icmp ne ptr %sweep, null
  br i1 %armed, label %withdraw, label %done
withdraw:
  store ptr null, ptr %slot
  call fastcc void %sweep(ptr %scheduler, i1 true)
  br label %done
done:
  ret void
}

; The owner is task zero whenever it is ready. Children follow in spawn
; order. A finished member stays counted until delivered by await next.
; At a defined await the owner is ready even with outstanding children.
; At await next it is ready only when a result or empty can be delivered.
define internal fastcc void @vn2_choose_owner(ptr %scheduler, ptr %awaited_set) {
  %flag = call fastcc i1 @vn2_poll_cancel()
  call fastcc void @vn2_choose_owner_polled(ptr %scheduler, ptr %awaited_set, i1 %flag)
  ret void
}

; A withdrawal has already polled this turn. Only poll again after a member
; runs or a host completion ends the turn.
define internal fastcc void @vn2_choose_owner_polled(ptr %scheduler, ptr %awaited_set, i1 %flag) {
entry:
  %inactive = icmp eq ptr %scheduler, null
  br i1 %inactive, label %alone, label %active
alone:
  call i64 @vn2_pick_turn(i64 1)
  ret void
active:
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %fault_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 5
  %defined_await = icmp eq ptr %awaited_set, null
  br label %choose
choose:
  %cancelled = phi i1 [ %flag, %active ], [ %next_flag, %next_turn ]
  ; A member's fault is delivered before any task takes a turn.
  %pending_fault = load ptr, ptr %fault_slot
  %undelivered = icmp ne ptr %pending_fault, null
  br i1 %undelivered, label %selected, label %parked
parked:
  call fastcc void @vn2_cancel_parked(ptr %scheduler, i1 %cancelled)
  call fastcc void @vn2_poll_firsts(ptr %scheduler)
  br i1 %defined_await, label %offer, label %waiting_next
waiting_next:
  %can_deliver = call fastcc i1 @vn2_can_deliver(ptr %awaited_set)
  br label %offer
offer:
  %owner = phi i1 [ true, %parked ], [ %can_deliver, %waiting_next ]
  %r = load i64, ptr %ready
  %offset = zext i1 %owner to i64
  %offered = add i64 %r, %offset
  %idle = icmp eq i64 %offered, 0
  br i1 %idle, label %host, label %pick
host:
  ; With the owner blocked and no ready member, a member is waiting for the
  ; host, or every task waits for a link or for a member of its set: the run
  ; is at rest, and the host, asked in this turn, cancelled no root ([E-Rest]).
  %hosts_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %hosts = load i64, ptr %hosts_slot
  %resting = icmp eq i64 %hosts, 0
  br i1 %resting, label %at_rest, label %ask
at_rest:
  call void @vn2_deadlock()
  unreachable
ask:
  %callback = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 3
  %poll = load ptr, ptr %callback
  call fastcc i64 %poll(ptr %scheduler, ptr null, i64 0)
  br label %next_turn
pick:
  %choice = call i64 @vn2_pick_turn(i64 %offered)
  %index = urem i64 %choice, %offered
  %take_owner = icmp ult i64 %index, %offset
  br i1 %take_owner, label %selected, label %child
child:
  %i = sub i64 %index, %offset
  call fastcc void @vn2_step_member(ptr %scheduler, i64 %i)
  ; The owner takes a member's fault in the turn in which it faulted.
  %fault = load ptr, ptr %fault_slot
  %faulted = icmp ne ptr %fault, null
  br i1 %faulted, label %selected, label %next_turn
next_turn:
  %next_flag = call fastcc i1 @vn2_poll_cancel()
  br label %choose
selected:
  ret void
}

; [E-Take] in a root task, which has given up its turn: it is ready when its
; link is not open or it is cancelled, and is task zero then. The members
; take their turns, as at any await of the owner, until the host gives the
; owner the turn or a member's fault arrives for it. Where no task is ready
; and none waits for the host, the run is at rest ([E-Rest]). A root that
; owns no set and inherits none is alone in its run.
define internal fastcc void @vn2_choose_taker(ptr %scheduler, ptr %link) {
entry:
  %alone = icmp eq ptr %scheduler, null
  ; An address only: nothing reads it where the root is alone.
  %fault_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 5
  br label %turn
turn:
  %flag = call fastcc i1 @vn2_poll_cancel()
  br i1 %alone, label %own, label %members
members:
  ; A member's fault is delivered before any task takes a turn.
  %pending_fault = load ptr, ptr %fault_slot
  %undelivered = icmp ne ptr %pending_fault, null
  br i1 %undelivered, label %selected, label %parked
parked:
  call fastcc void @vn2_cancel_parked(ptr %scheduler, i1 %flag)
  call fastcc void @vn2_poll_firsts(ptr %scheduler)
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %r = load i64, ptr %ready
  br label %own
own:
  %others = phi i64 [ 0, %turn ], [ %r, %parked ]
  %state = load i32, ptr %link
  %settled = icmp ne i32 %state, 0
  %owner = or i1 %settled, %flag
  %offset = zext i1 %owner to i64
  %offered = add i64 %others, %offset
  %idle = icmp eq i64 %offered, 0
  br i1 %idle, label %host, label %pick
host:
  br i1 %alone, label %at_rest, label %hosts
hosts:
  %hosts_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %waiting = load i64, ptr %hosts_slot
  %resting = icmp eq i64 %waiting, 0
  br i1 %resting, label %at_rest, label %ask
at_rest:
  call void @vn2_deadlock()
  unreachable
ask:
  %callback = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 3
  %poll = load ptr, ptr %callback
  call fastcc i64 %poll(ptr %scheduler, ptr null, i64 0)
  br label %turn
pick:
  %choice = call i64 @vn2_pick_turn(i64 %offered)
  %index = urem i64 %choice, %offered
  %take_owner = icmp ult i64 %index, %offset
  br i1 %take_owner, label %selected, label %child
child:
  %i = sub i64 %index, %offset
  call fastcc void @vn2_step_member(ptr %scheduler, i64 %i)
  ; The owner takes a member's fault in the turn in which it faulted.
  %fault = load ptr, ptr %fault_slot
  %faulted = icmp ne ptr %fault, null
  br i1 %faulted, label %selected, label %turn
selected:
  ret void
}

; Cancellation may wake a member between host completion and the owner's turn.
; Clear the originating set on each detached frame to distinguish an unfinished
; activation from a completed result. The order list still owns both. A member
; parked at a host operation leaves the waiting count, a ready one the ready
; count, one that waits for a link the count of those, and its link forgets
; it ([E-Stop]: the link is as it was), one that waits at `await first` the
; counts of its operations and of the forms (its code withdraws them), and
; one blocked at `await next` of its own set none.
define internal fastcc void @vn2_detach_members(ptr %pool) {
entry:
  %slot = getelementptr %vn2.pool, ptr %pool, i32 0, i32 7
  %scheduler = load ptr, ptr %slot
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  br label %scan
scan:
  %link = phi ptr [ %scheduler, %entry ], [ %member, %keep ], [ %link, %untake ], [ %link, %tally ], [ %link, %unpark_form ]
  %member = load ptr, ptr %link
  %end = icmp eq ptr %member, null
  br i1 %end, label %done, label %inspect
inspect:
  %set_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 5
  %set = load ptr, ptr %set_slot
  %same = icmp eq ptr %pool, %set
  br i1 %same, label %remove, label %keep
remove:
  call fastcc ptr @vn2_unlink(ptr %scheduler, ptr %link)
  store ptr null, ptr %set_slot
  %take_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 7
  %awaited = load ptr, ptr %take_slot
  %taking = icmp ne ptr %awaited, null
  br i1 %taking, label %untake, label %host
untake:
  store ptr null, ptr %take_slot
  %waiter = getelementptr %vn2.link, ptr %awaited, i32 0, i32 1
  store ptr null, ptr %waiter
  %takers = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 7
  %waiting_takers = load i64, ptr %takers
  %fewer_takers = sub i64 %waiting_takers, 1
  store i64 %fewer_takers, ptr %takers
  br label %scan
host:
  %wait_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  %pending = load ptr, ptr %wait_slot
  %parked = icmp ne ptr %pending, null
  br i1 %parked, label %kind, label %tally
kind:
  %request = load ptr, ptr %pending
  %form = icmp eq ptr %request, null
  br i1 %form, label %unpark_form, label %tally
unpark_form:
  call fastcc void @vn2_first_unpark(ptr %scheduler, ptr %pending)
  br label %scan
tally:
  %blocked_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 3
  %blocked = load i1, ptr %blocked_slot
  %ready_now = xor i1 %blocked, true
  %counts = or i1 %parked, %ready_now
  %counter = select i1 %parked, ptr %waiting, ptr %ready
  %count = load i64, ptr %counter
  %one = zext i1 %counts to i64
  %less = sub i64 %count, %one
  store i64 %less, ptr %counter
  br label %scan
keep:
  br label %scan
done:
  ret void
}

define internal fastcc ptr @vn2_take_result(ptr %pool, i1 %stopping_in_order) {
  %total = getelementptr %vn2.pool, ptr %pool, i32 0, i32 1
  %t = load i64, ptr %total
  %empty = icmp eq i64 %t, 0
  br i1 %empty, label %no_members, label %oldest
no_members:
  %last_spare = getelementptr %vn2.pool, ptr %pool, i32 0, i32 3
  %last = load ptr, ptr %last_spare
  %has_spare = icmp ne ptr %last, null
  br i1 %has_spare, label %release_spare, label %empty_set
release_spare:
  call void @free(ptr %last)
  br label %empty_set
empty_set:
  ret ptr null
oldest:
  br i1 %stopping_in_order, label %spawn_order, label %completion_order
spawn_order:
  %order = getelementptr %vn2.pool, ptr %pool, i32 0, i32 6
  %oldest_member = load ptr, ptr %order
  call fastcc void @vn2_order_remove(ptr %pool, ptr %oldest_member)
  br label %taken
completion_order:
  %done = call fastcc ptr @vn2_unlink(ptr %pool, ptr %pool)
  br label %taken
taken:
  %first = phi ptr [ %oldest_member, %spawn_order ], [ %done, %completion_order ]
  %nt = sub i64 %t, 1
  store i64 %nt, ptr %total
  %storage = getelementptr %vn2.member_header, ptr %first, i32 0, i32 2
  %heap = load i1, ptr %storage
  br i1 %heap, label %cache, label %deliver
cache:
  ; The caller moves the selected payload before it can next use the set.
  ; Retain at most one delivered frame, even when draining a large batch.
  %spare = getelementptr %vn2.pool, ptr %pool, i32 0, i32 3
  %previous = load ptr, ptr %spare
  call void @free(ptr %previous)
  store ptr %first, ptr %spare
  br label %deliver
deliver:
  ret ptr %first
}

; The set of a member whose fault waits for its owner, or null. A root that
; owns no set and inherits none has no scheduler.
define internal fastcc ptr @vn2_member_fault(ptr %scheduler) {
entry:
  %alone = icmp eq ptr %scheduler, null
  br i1 %alone, label %none, label %read
none:
  ret ptr null
read:
  %slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 5
  %pool = load ptr, ptr %slot
  ret ptr %pool
}

; The owner takes the message, and the scheduler offers turns again.
define internal fastcc %vn2.string @vn2_take_member_fault(ptr %scheduler) {
  %slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 5
  store ptr null, ptr %slot
  %held = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 6
  %message = load %vn2.string, ptr %held
  ret %vn2.string %message
}
