; A parked activation owns the typed request and a slot for its completion tag.
%vn2.pending = type { ptr, ptr, i32, ptr }

; An inherited cancellation yields a ready member with its result already
; bound. The started request parks the member until completion or withdrawal.
define internal fastcc void @vn2_member_host(ptr %scheduler, ptr %member, ptr %wait, ptr %request, ptr %start, ptr %complete, ptr %cancel, i1 %skip) {
entry:
  br i1 %skip, label %release, label %issue
release:
  %tag = call fastcc i32 %cancel(ptr %request, i1 false)
  %result = getelementptr %vn2.pending, ptr %wait, i32 0, i32 2
  store i32 %tag, ptr %result
  ret void
issue:
  ; The request belongs to the host until completion or withdrawal installs
  ; its actual tag. A detached owner may stop a parked or a newly ready task.
  %started = getelementptr %vn2.pending, ptr %wait, i32 0, i32 2
  store i32 -5, ptr %started
  call void %start(ptr %request)
  store ptr %request, ptr %wait
  %fn = getelementptr %vn2.pending, ptr %wait, i32 0, i32 1
  store ptr %complete, ptr %fn
  %cleanup = getelementptr %vn2.pending, ptr %wait, i32 0, i32 3
  store ptr %cancel, ptr %cleanup
  %cancellable = icmp ne ptr %cancel, null
  br i1 %cancellable, label %arm, label %park
arm:
  %sweep = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 4
  store ptr @vn2_withdraw_members, ptr %sweep
  br label %park
park:
  %slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  store ptr %wait, ptr %slot
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %next = add i64 %n, 1
  store i64 %next, ptr %waiting
  %idle = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 3
  store ptr @vn2_select_host, ptr %idle
  call fastcc void @vn2_block_member(ptr %scheduler, ptr %member)
  ret void
}

define internal fastcc void @vn2_wake_host(ptr %scheduler, ptr %member, ptr %wait, i32 %tag) {
  %result = getelementptr %vn2.pending, ptr %wait, i32 0, i32 2
  store i32 %tag, ptr %result
  %active_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  store ptr null, ptr %active_slot
  %flag = getelementptr %vn2.member_header, ptr %member, i32 0, i32 3
  store i1 false, ptr %flag
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %r = load i64, ptr %ready
  %nr = add i64 %r, 1
  store i64 %nr, ptr %ready
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %nw = sub i64 %n, 1
  store i64 %nw, ptr %waiting
  ret void
}

; Root withdrawal, if any, precedes this walk. Waking a member leaves it
; in spawn order. Its activation resumes only after a ready choice.
define internal fastcc void @vn2_withdraw_members(ptr %scheduler, i1 %all) {
entry:
  br label %scan
scan:
  %link = phi ptr [ %scheduler, %entry ], [ %member, %advance ]
  %member = load ptr, ptr %link
  %end = icmp eq ptr %member, null
  br i1 %end, label %done, label %inspect
inspect:
  %slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  %wait = load ptr, ptr %slot
  %parked = icmp ne ptr %wait, null
  %flag = getelementptr %vn2.member_header, ptr %member, i32 0, i32 4
  %local = load i1, ptr %flag
  %affected = or i1 %all, %local
  %withdraw_wait = and i1 %parked, %affected
  br i1 %withdraw_wait, label %pending, label %advance
pending:
  %single = load ptr, ptr %wait
  %form = icmp eq ptr %single, null
  br i1 %form, label %form_ready, label %one
form_ready:
  ; [E-First]: the task is ready, and the host withdraws every operation of
  ; its form, in written order.
  call fastcc void @vn2_first_ready(ptr %scheduler, ptr %member, ptr %wait, i64 -1)
  br label %advance
one:
  %fn = getelementptr %vn2.pending, ptr %wait, i32 0, i32 3
  %cancel = load ptr, ptr %fn
  %cancellable = icmp ne ptr %cancel, null
  br i1 %cancellable, label %withdraw, label %advance
withdraw:
  %request = load ptr, ptr %wait
  %tag = call fastcc i32 %cancel(ptr %request, i1 true)
  call fastcc void @vn2_wake_host(ptr %scheduler, ptr %member, ptr %wait, i32 %tag)
  br label %advance
advance:
  br label %scan
done:
  ret void
}

; No ready tasks remain. Offer the operations of a waiting root first, in
; written order (`%roots` states of the host at `%root`: one request, or
; those of an `await first`), then waiting members in spawn order, those of
; a member at `await first` in written order. Returns the index of the
; root's operation that the host chose, for the root to complete, or -1
; where the host completed a member's.
define internal fastcc i64 @vn2_select_host(ptr %scheduler, ptr %root, i64 %roots) {
entry:
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %alone = icmp eq i64 %n, 0
  br i1 %alone, label %root_only, label %members
root_only:
  %own = call i64 @vn2_pick_waiting(ptr %root, i64 %roots)
  %which = urem i64 %own, %roots
  ret i64 %which
members:
  %count = add i64 %n, %roots
  ; Parallel arrays of host handles and member frames. The common single
  ; operation fits on the stack. Each live member frame is larger than two pointers.
  %local = alloca [2 x ptr]
  %single = icmp eq i64 %count, 1
  br i1 %single, label %prepare, label %allocate
allocate:
  %slots = shl i64 %count, 1
  %bytes = ptrtoint ptr getelementptr (ptr, ptr null, i64 1) to i64
  %size = mul i64 %slots, %bytes
  %heap = call ptr @malloc(i64 %size)
  %failed = icmp eq ptr %heap, null
  br i1 %failed, label %exhausted, label %prepare
exhausted:
  call void @vn2_exhaust()
  unreachable
prepare:
  %states = phi ptr [ %local, %members ], [ %heap, %allocate ]
  %frames = getelementptr ptr, ptr %states, i64 %count
  br label %roots_head
roots_head:
  %r = phi i64 [ 0, %prepare ], [ %r_next, %add_root ]
  %roots_done = icmp eq i64 %r, %roots
  br i1 %roots_done, label %scan_start, label %add_root
add_root:
  %root_slot = getelementptr ptr, ptr %root, i64 %r
  %root_state = load ptr, ptr %root_slot
  %root_state_at = getelementptr ptr, ptr %states, i64 %r
  store ptr %root_state, ptr %root_state_at
  %root_frame_at = getelementptr ptr, ptr %frames, i64 %r
  store ptr null, ptr %root_frame_at
  %r_next = add i64 %r, 1
  br label %roots_head
scan_start:
  br label %scan
scan:
  %link = phi ptr [ %scheduler, %scan_start ], [ %member, %advance ]
  %i = phi i64 [ %roots, %scan_start ], [ %next, %advance ]
  %member = load ptr, ptr %link
  %slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  %wait = load ptr, ptr %slot
  %pending = icmp ne ptr %wait, null
  br i1 %pending, label %add_member, label %advance
add_member:
  %request = load ptr, ptr %wait
  %form = icmp eq ptr %request, null
  br i1 %form, label %add_form, label %add_one
add_form:
  %added_form = call fastcc i64 @vn2_first_offer(ptr %wait, ptr %states, ptr %frames, i64 %i, ptr %member)
  br label %advance
add_one:
  %state = load ptr, ptr %request
  %state_slot = getelementptr ptr, ptr %states, i64 %i
  store ptr %state, ptr %state_slot
  %frame_slot = getelementptr ptr, ptr %frames, i64 %i
  store ptr %member, ptr %frame_slot
  %added = add i64 %i, 1
  br label %advance
advance:
  %next = phi i64 [ %i, %scan ], [ %added, %add_one ], [ %added_form, %add_form ]
  %full = icmp eq i64 %next, %count
  br i1 %full, label %pick, label %scan
pick:
  %choice = call i64 @vn2_pick_waiting(ptr %states, i64 %count)
  %index = urem i64 %choice, %count
  %chosen_slot = getelementptr ptr, ptr %frames, i64 %index
  %chosen = load ptr, ptr %chosen_slot
  ; The operations of a member at `await first` are offered together: the
  ; position of the chosen one among them is its index in written order.
  %member_chosen = icmp ne ptr %chosen, null
  br i1 %member_chosen, label %first_of, label %located
first_of:
  %at = phi i64 [ %index, %pick ], [ %before, %earlier ]
  %at_root = icmp eq i64 %at, %roots
  br i1 %at_root, label %located, label %look_back
look_back:
  %before = sub i64 %at, 1
  %before_slot = getelementptr ptr, ptr %frames, i64 %before
  %before_frame = load ptr, ptr %before_slot
  %same = icmp eq ptr %before_frame, %chosen
  br i1 %same, label %earlier, label %located
earlier:
  br label %first_of
located:
  %first = phi i64 [ %index, %pick ], [ %at, %first_of ], [ %at, %look_back ]
  %operation = sub i64 %index, %first
  br i1 %single, label %dispatch, label %release
release:
  call void @free(ptr %states)
  br label %dispatch
dispatch:
  %root_chosen = icmp eq ptr %chosen, null
  br i1 %root_chosen, label %done, label %deliver
deliver:
  %active_slot = getelementptr %vn2.member_header, ptr %chosen, i32 0, i32 6
  %active = load ptr, ptr %active_slot
  %bound = load ptr, ptr %active
  %of_form = icmp eq ptr %bound, null
  br i1 %of_form, label %deliver_form, label %deliver_one
deliver_form:
  ; [E-First]: the host completes the operation and withdraws the others.
  call fastcc void @vn2_first_complete_member(ptr %scheduler, ptr %chosen, ptr %active, i64 %operation)
  br label %done
deliver_one:
  %fn = getelementptr %vn2.pending, ptr %active, i32 0, i32 1
  %complete = load ptr, ptr %fn
  %tag = call i32 %complete(ptr %bound)
  call fastcc void @vn2_wake_host(ptr %scheduler, ptr %chosen, ptr %active, i32 %tag)
  br label %done
done:
  %result = phi i64 [ %index, %dispatch ], [ -1, %deliver_one ], [ -1, %deliver_form ]
  ret i64 %result
}

; The caller has started the root request. At the start of each turn decide
; withdrawal before offering ready members or any pending handle to the host.
; True means the caller must withdraw and make the root ready in this turn,
; or that a member's fault arrived ([E-MemberFault]).
define internal fastcc i1 @vn2_wait_for_root(ptr %scheduler, ptr %request, i1 %cancellable) {
entry:
  %alone = icmp eq ptr %scheduler, null
  br label %turn
turn:
  %flag = call fastcc i1 @vn2_poll_cancel()
  %stop = and i1 %cancellable, %flag
  br i1 %stop, label %withdraw, label %waiting
withdraw:
  ret i1 true
waiting:
  br i1 %alone, label %root_only, label %members
root_only:
  call i64 @vn2_pick_waiting(ptr %request, i64 1)
  ret i1 false
members:
  call fastcc void @vn2_cancel_parked(ptr %scheduler, i1 %flag)
  call fastcc void @vn2_poll_firsts(ptr %scheduler)
  %ready = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 1
  %count = load i64, ptr %ready
  %idle = icmp eq i64 %count, 0
  br i1 %idle, label %host, label %offer
offer:
  %choice = call i64 @vn2_pick_turn(i64 %count)
  %index = urem i64 %choice, %count
  call fastcc void @vn2_step_member(ptr %scheduler, i64 %index)
  ; A member's fault reaches the root before another turn: the caller
  ; withdraws its request and asks which activation takes the fault.
  %fault_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 5
  %fault = load ptr, ptr %fault_slot
  %faulted = icmp ne ptr %fault, null
  br i1 %faulted, label %withdraw, label %turn
host:
  %chosen = call fastcc i64 @vn2_select_host(ptr %scheduler, ptr %request, i64 1)
  %selected = icmp eq i64 %chosen, 0
  br i1 %selected, label %complete, label %turn
complete:
  ret i1 false
}
