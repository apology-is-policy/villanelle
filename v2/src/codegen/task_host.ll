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
  %offered = call fastcc ptr @vn2_offer(ptr %scheduler, ptr %member, i64 1)
  %state = load ptr, ptr %request
  store ptr %state, ptr %offered
  %idle = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 3
  store ptr @vn2_select_host, ptr %idle
  call fastcc void @vn2_block_member(ptr %member)
  ret void
}

; The host has completed or withdrawn the member's operation, with `%tag`.
define internal fastcc void @vn2_wake_host(ptr %scheduler, ptr %member, ptr %wait, i32 %tag) {
  %result = getelementptr %vn2.pending, ptr %wait, i32 0, i32 2
  store i32 %tag, ptr %result
  %active_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  store ptr null, ptr %active_slot
  call fastcc void @vn2_make_ready(ptr %scheduler, ptr %member)
  ret void
}

; Room for the states and the members of `%capacity` operations, and for
; `%room` operations of the root in front of the states: they are offered in
; one array. What is there moves with it.
define internal fastcc void @vn2_offers_grow(ptr %scheduler, i64 %capacity, i64 %room) {
entry:
  %both = shl i64 %capacity, 1
  %slots = add i64 %both, %room
  %width = ptrtoint ptr getelementptr (ptr, ptr null, i64 1) to i64
  %size = mul i64 %slots, %width
  %block = call ptr @malloc(i64 %size)
  %failed = icmp eq ptr %block, null
  br i1 %failed, label %exhausted, label %move
exhausted:
  call void @vn2_exhaust()
  unreachable
move:
  %states = getelementptr ptr, ptr %block, i64 %room
  %members = getelementptr ptr, ptr %states, i64 %capacity
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %bytes = mul i64 %n, %width
  %states_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 12
  %old_states = load ptr, ptr %states_slot
  call ptr @memmove(ptr %states, ptr %old_states, i64 %bytes)
  %members_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 13
  %old_members = load ptr, ptr %members_slot
  call ptr @memmove(ptr %members, ptr %old_members, i64 %bytes)
  call fastcc void @vn2_offers_free(ptr %scheduler)
  store ptr %states, ptr %states_slot
  store ptr %members, ptr %members_slot
  %capacity_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 14
  store i64 %capacity, ptr %capacity_slot
  %room_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 15
  store i64 %room, ptr %room_slot
  ret void
}

; Give back the storage of the operations, where it is not that of the run.
define internal fastcc void @vn2_offers_free(ptr %scheduler) {
entry:
  %states_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 12
  %states = load ptr, ptr %states_slot
  %own = getelementptr %vn2.run, ptr %scheduler, i32 0, i32 1, i64 2
  %held = icmp eq ptr %states, %own
  br i1 %held, label %done, label %release
release:
  %room_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 15
  %room = load i64, ptr %room_slot
  %before = sub i64 0, %room
  %block = getelementptr ptr, ptr %states, i64 %before
  call void @free(ptr %block)
  br label %done
done:
  ret void
}

; The member waits for `%k` operations of the host, at least one, from now
; on. They take its place in spawn order among those that members wait for.
; Returns the address of the first of their states, which the caller writes.
define internal fastcc ptr @vn2_offer(ptr %scheduler, ptr %member, i64 %k) {
entry:
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %total = add i64 %n, %k
  %states_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 12
  %members_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 13
  %capacity_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 14
  %room_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 15
  %none = icmp eq i64 %n, 0
  br i1 %none, label %begin, label %begun
begin:
  ; No operation holds other storage: `@vn2_retract` gave it back.
  %own_states = getelementptr %vn2.run, ptr %scheduler, i32 0, i32 1, i64 2
  store ptr %own_states, ptr %states_slot
  %own_members = getelementptr %vn2.run, ptr %scheduler, i32 0, i32 2
  store ptr %own_members, ptr %members_slot
  store i64 4, ptr %capacity_slot
  store i64 2, ptr %room_slot
  br label %begun
begun:
  %capacity = load i64, ptr %capacity_slot
  %over = icmp ugt i64 %total, %capacity
  br i1 %over, label %grow, label %find
grow:
  %doubled = shl i64 %capacity, 1
  %more = icmp ugt i64 %total, %doubled
  %wanted = select i1 %more, i64 %total, i64 %doubled
  %room = load i64, ptr %room_slot
  call fastcc void @vn2_offers_grow(ptr %scheduler, i64 %wanted, i64 %room)
  br label %find
find:
  ; The first operation of a member spawned after this one.
  %states = load ptr, ptr %states_slot
  %members = load ptr, ptr %members_slot
  %number_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 10
  %number = load i64, ptr %number_slot
  br label %halve
halve:
  %low = phi i64 [ 0, %find ], [ %next_low, %probe ]
  %high = phi i64 [ %n, %find ], [ %next_high, %probe ]
  %found = icmp eq i64 %low, %high
  br i1 %found, label %place, label %probe
probe:
  %sum = add i64 %low, %high
  %middle = lshr i64 %sum, 1
  %other_slot = getelementptr ptr, ptr %members, i64 %middle
  %other = load ptr, ptr %other_slot
  %other_number_slot = getelementptr %vn2.member_header, ptr %other, i32 0, i32 10
  %other_number = load i64, ptr %other_number_slot
  %earlier = icmp ult i64 %other_number, %number
  %above = add i64 %middle, 1
  %next_low = select i1 %earlier, i64 %above, i64 %low
  %next_high = select i1 %earlier, i64 %high, i64 %middle
  br label %halve
place:
  store i64 %total, ptr %waiting
  %after = add i64 %low, %k
  %state = getelementptr ptr, ptr %states, i64 %low
  %last = icmp eq i64 %low, %n
  br i1 %last, label %name, label %shift
shift:
  %later = sub i64 %n, %low
  %width = ptrtoint ptr getelementptr (ptr, ptr null, i64 1) to i64
  %bytes = mul i64 %later, %width
  %state_after = getelementptr ptr, ptr %states, i64 %after
  call ptr @memmove(ptr %state_after, ptr %state, i64 %bytes)
  %named = getelementptr ptr, ptr %members, i64 %low
  %named_after = getelementptr ptr, ptr %members, i64 %after
  call ptr @memmove(ptr %named_after, ptr %named, i64 %bytes)
  br label %name
name:
  %i = phi i64 [ %low, %place ], [ %low, %shift ], [ %i_next, %name ]
  %name_slot = getelementptr ptr, ptr %members, i64 %i
  store ptr %member, ptr %name_slot
  %i_next = add i64 %i, 1
  %named_all = icmp eq i64 %i_next, %after
  br i1 %named_all, label %offered, label %name
offered:
  ret ptr %state
}

; The `%k` operations from `%at` on are offered no longer.
define internal fastcc void @vn2_retract_at(ptr %scheduler, i64 %at, i64 %k) {
entry:
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %left = sub i64 %n, %k
  store i64 %left, ptr %waiting
  %none = icmp eq i64 %left, 0
  br i1 %none, label %empty, label %some
empty:
  call fastcc void @vn2_offers_free(ptr %scheduler)
  ret void
some:
  %last = icmp eq i64 %left, %at
  br i1 %last, label %done, label %close
done:
  ret void
close:
  %later = sub i64 %left, %at
  %width = ptrtoint ptr getelementptr (ptr, ptr null, i64 1) to i64
  %bytes = mul i64 %later, %width
  %after = add i64 %at, %k
  %states_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 12
  %states = load ptr, ptr %states_slot
  %state = getelementptr ptr, ptr %states, i64 %at
  %state_after = getelementptr ptr, ptr %states, i64 %after
  call ptr @memmove(ptr %state, ptr %state_after, i64 %bytes)
  %members_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 13
  %members = load ptr, ptr %members_slot
  %named = getelementptr ptr, ptr %members, i64 %at
  %named_after = getelementptr ptr, ptr %members, i64 %after
  call ptr @memmove(ptr %named, ptr %named_after, i64 %bytes)
  ret void
}

; The operations of every member that waits for the host no longer, which
; its header says, are offered no longer: one pass, whatever their number.
define internal fastcc void @vn2_retract(ptr %scheduler) {
entry:
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %none = icmp eq i64 %n, 0
  br i1 %none, label %done, label %some
some:
  %states_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 12
  %states = load ptr, ptr %states_slot
  %members_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 13
  %members = load ptr, ptr %members_slot
  br label %scan
scan:
  %i = phi i64 [ 0, %some ], [ %i_next, %scan ]
  %left = phi i64 [ 0, %some ], [ %left_next, %scan ]
  %state_slot = getelementptr ptr, ptr %states, i64 %i
  %state = load ptr, ptr %state_slot
  %member_slot = getelementptr ptr, ptr %members, i64 %i
  %member = load ptr, ptr %member_slot
  %wait_slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  %wait = load ptr, ptr %wait_slot
  %waits = icmp ne ptr %wait, null
  ; Written in any case: the place is that of this operation or of one before
  ; it, which was read, and the next one that stays takes it where this goes.
  %kept_state = getelementptr ptr, ptr %states, i64 %left
  store ptr %state, ptr %kept_state
  %kept_member = getelementptr ptr, ptr %members, i64 %left
  store ptr %member, ptr %kept_member
  %one = zext i1 %waits to i64
  %left_next = add i64 %left, %one
  %i_next = add i64 %i, 1
  %end = icmp eq i64 %i_next, %n
  br i1 %end, label %counted, label %scan
counted:
  store i64 %left_next, ptr %waiting
  %empty = icmp eq i64 %left_next, 0
  br i1 %empty, label %release, label %done
release:
  call fastcc void @vn2_offers_free(ptr %scheduler)
  br label %done
done:
  ret void
}

; Root withdrawal, if any, precedes this walk over the operations that
; members wait for. The activation of a member that is ready again resumes
; only after a ready choice. A form with no operation of the host is not
; among them: the scheduler finds it at the start of the next turn.
define internal fastcc void @vn2_withdraw_members(ptr %scheduler, i1 %all) {
entry:
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %members_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 13
  %members = load ptr, ptr %members_slot
  br label %scan
scan:
  %i = phi i64 [ 0, %entry ], [ %next, %advance ]
  %end = icmp eq i64 %i, %n
  br i1 %end, label %walked, label %inspect
inspect:
  %member_slot = getelementptr ptr, ptr %members, i64 %i
  %member = load ptr, ptr %member_slot
  %slot = getelementptr %vn2.member_header, ptr %member, i32 0, i32 6
  %wait = load ptr, ptr %slot
  ; Null after the first operation of a form that this walk withdrew.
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
  %tag = call fastcc i32 %cancel(ptr %single, i1 true)
  call fastcc void @vn2_wake_host(ptr %scheduler, ptr %member, ptr %wait, i32 %tag)
  br label %advance
advance:
  %next = add i64 %i, 1
  br label %scan
walked:
  call fastcc void @vn2_retract(ptr %scheduler)
  ret void
}

; No ready tasks remain. Offer the operations of a waiting root first, in
; written order (`%roots` states of the host at `%root`: one request, or
; those of an `await first`), then waiting members in spawn order, those of
; a member at `await first` in written order. The states of the members'
; operations stay where they are between choices, and those of the root are
; put in front of them. Returns the index of the root's operation that the
; host chose, for the root to complete, or -1 where the host completed a
; member's.
define internal fastcc i64 @vn2_select_host(ptr %scheduler, ptr %root, i64 %roots) {
entry:
  %waiting = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 2
  %n = load i64, ptr %waiting
  %alone = icmp eq i64 %n, 0
  br i1 %alone, label %root_only, label %members_too
root_only:
  %own = call i64 @vn2_pick_waiting(ptr %root, i64 %roots)
  %which = urem i64 %own, %roots
  ret i64 %which
members_too:
  %count = add i64 %n, %roots
  %room_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 15
  %room = load i64, ptr %room_slot
  %over = icmp ugt i64 %roots, %room
  br i1 %over, label %widen, label %prepare
widen:
  %capacity_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 14
  %capacity = load i64, ptr %capacity_slot
  call fastcc void @vn2_offers_grow(ptr %scheduler, i64 %capacity, i64 %roots)
  br label %prepare
prepare:
  %states_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 12
  %states = load ptr, ptr %states_slot
  %before = sub i64 0, %roots
  %offered = getelementptr ptr, ptr %states, i64 %before
  br label %roots_head
roots_head:
  %r = phi i64 [ 0, %prepare ], [ %r_next, %add_root ]
  %roots_done = icmp eq i64 %r, %roots
  br i1 %roots_done, label %pick, label %add_root
add_root:
  %root_slot = getelementptr ptr, ptr %root, i64 %r
  %root_state = load ptr, ptr %root_slot
  %root_state_at = getelementptr ptr, ptr %offered, i64 %r
  store ptr %root_state, ptr %root_state_at
  %r_next = add i64 %r, 1
  br label %roots_head
pick:
  %choice = call i64 @vn2_pick_waiting(ptr %offered, i64 %count)
  %index = urem i64 %choice, %count
  %root_chosen = icmp ult i64 %index, %roots
  br i1 %root_chosen, label %root_operation, label %of_member
root_operation:
  ret i64 %index
of_member:
  %position = sub i64 %index, %roots
  %members_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 13
  %members = load ptr, ptr %members_slot
  %chosen_slot = getelementptr ptr, ptr %members, i64 %position
  %chosen = load ptr, ptr %chosen_slot
  br label %first_of
first_of:
  ; The operations of a member at `await first` are offered together: the
  ; position of the chosen one among them is its index in written order.
  %at = phi i64 [ %position, %of_member ], [ %earlier, %look_back ]
  %at_start = icmp eq i64 %at, 0
  br i1 %at_start, label %deliver, label %look_back
look_back:
  %earlier = sub i64 %at, 1
  %earlier_slot = getelementptr ptr, ptr %members, i64 %earlier
  %earlier_member = load ptr, ptr %earlier_slot
  %same = icmp eq ptr %earlier_member, %chosen
  br i1 %same, label %first_of, label %deliver
deliver:
  %operation = sub i64 %position, %at
  %active_slot = getelementptr %vn2.member_header, ptr %chosen, i32 0, i32 6
  %active = load ptr, ptr %active_slot
  %bound = load ptr, ptr %active
  %of_form = icmp eq ptr %bound, null
  br i1 %of_form, label %deliver_form, label %deliver_one
deliver_form:
  ; [E-First]: the host completes the operation and withdraws the others.
  %k = call fastcc i64 @vn2_first_complete_member(ptr %scheduler, ptr %chosen, ptr %active, i64 %operation)
  br label %done
deliver_one:
  %fn = getelementptr %vn2.pending, ptr %active, i32 0, i32 1
  %complete = load ptr, ptr %fn
  %tag = call i32 %complete(ptr %bound)
  call fastcc void @vn2_wake_host(ptr %scheduler, ptr %chosen, ptr %active, i32 %tag)
  br label %done
done:
  %fewer = phi i64 [ %k, %deliver_form ], [ 1, %deliver_one ]
  call fastcc void @vn2_retract_at(ptr %scheduler, i64 %at, i64 %fewer)
  ret i64 -1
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
