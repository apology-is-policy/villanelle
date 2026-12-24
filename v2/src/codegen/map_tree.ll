; The counted B+tree of a map k ⇀ v, the tree half of the map helpers of
; compiled code (oracle section 16.45). `codegen::map_tree` instantiates it
; once for each map type, replacing:
;   $MID    the map's number          $U      usize (i32 or i64)
;   $E      its entry type            $K, $V  its key and value types
;   $N      its node type             $S      its split record
;   $KT     the key type's number: @vn2_cmp_$KT orders two keys
;   $TREE   the capacity that marks a tree: the tail bit alone
;   $TAIL1  the capacity of a tail one entry on
;   $LMAX, $LMIN, $LHALF   entries of a leaf: the most, the fewest, half the most
;   $IMAX, $IMIN, $IHALF   children of an inner node: the most, the fewest, half
;   $IMAX1  one child more than the most, the room of a node that splits
;
; A map value is { data, len, cap }. With cap = $TREE, data is the root node
; and len the number of entries. Any other is a sorted array of len entries,
; as maps were before trees: cap > 0 a buffer of its own, 0 storage of the
; host, < 0 a tail (`vector_tail_bit`); no tail has the tail bit alone,
; since `pop_first` makes one an entry on. A node ($N) holds:
;   0  the finger, for the leaf that entry_at reached last: the position of
;      its first entry in the map
;   1  its number of entries; 0 for no finger
;   2  its data
;   3  its number of children, at least two
;   4  its separators: separator j - 1 is no more than any key under child j
;      and more than any key under child j - 1
;   5, 6, 7  each child's data, number of entries and cap, as a map value
; Only a root's finger is ever set, and every change of the map forgets it.
; `entry_at` reads fields 0 and 1 for every entry, and an Arm processor reads
; both with one instruction. They come first because a block is aligned to 16
; bytes: at 8 bytes into it that read crosses a page in one block of 1,024,
; and on an Apple M2 each such read costs some 40 cycles (RB39).
; A leaf of a tree has storage for at least $LMAX entries, all of them its
; own, and cap > 0 for a buffer that begins at data, or < 0 for a tail. The
; hooks @vn2_map_key_copy_$MID and @vn2_map_key_drop_$MID copy a key into a
; separator (a clone where the key owns storage) and drop one; the hook
; @vn2_map_room_$MID asks the capacity of a run before a key is added.

; ---------------------------------------------------------------------------
; Searches

; Where key %k is among the %len entries at %data, or where it belongs: the
; first entry whose key is no less than %k, searched from the first entry on
; (the author's choice of 9 December 2026, oracle section 16.47).
define internal fastcc $U @vn2_map_leaf_find_$MID(ptr %data, $U %len, ptr %k, ptr %found) nounwind {
entry:
  store i1 false, ptr %found
  br label %loop
loop:
  %i = phi $U [ 0, %entry ], [ %i1, %next ]
  %more = icmp ult $U %i, %len
  br i1 %more, label %probe, label %miss
probe:
  %ep = getelementptr $E, ptr %data, $U %i
  %kp = getelementptr $E, ptr %ep, i32 0, i32 0
  %c = call fastcc i32 @vn2_cmp_$KT(ptr %kp, ptr %k)
  %lt = icmp slt i32 %c, 0
  br i1 %lt, label %next, label %stop
next:
  %i1 = add $U %i, 1
  br label %loop
stop:
  %eq = icmp eq i32 %c, 0
  store i1 %eq, ptr %found
  ret $U %i
miss:
  ret $U %i
}

; The child of %node under which key %k is: the number of separators that
; are no more than it, counted from the first on.
define internal fastcc $U @vn2_map_child_$MID(ptr %node, ptr %k) nounwind {
entry:
  %np = getelementptr $N, ptr %node, i32 0, i32 3
  %n = load $U, ptr %np
  %seps = sub $U %n, 1
  br label %loop
loop:
  %j = phi $U [ 0, %entry ], [ %j1, %next ]
  %more = icmp ult $U %j, %seps
  br i1 %more, label %probe, label %done
probe:
  %sp = getelementptr $N, ptr %node, i32 0, i32 4, $U %j
  %c = call fastcc i32 @vn2_cmp_$KT(ptr %sp, ptr %k)
  %le = icmp sle i32 %c, 0
  br i1 %le, label %next, label %done
next:
  %j1 = add $U %j, 1
  br label %loop
done:
  ret $U %j
}

; The entry of key %k in map %m, a tree or an array, or null: an array, a map
; of up to one leaf or one a host gave, by the bisection of the array helpers.
define internal fastcc ptr @vn2_map_lookup_$MID(ptr %m, ptr %k) nounwind {
entry:
  %found = alloca i1
  %data0 = load ptr, ptr %m
  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1
  %len0 = load $U, ptr %lp
  %cp = getelementptr %vn2.map, ptr %m, i32 0, i32 2
  %cap0 = load $U, ptr %cp
  %rooted = icmp eq $U %cap0, $TREE
  br i1 %rooted, label %descend, label %array
array:
  %ai = call fastcc $U @vn2_map_flat_find_$MID(ptr %m, ptr %k, ptr %found)
  %aok = load i1, ptr %found
  %aep = getelementptr $E, ptr %data0, $U %ai
  %ar = select i1 %aok, ptr %aep, ptr null
  ret ptr %ar
descend:
  %data = phi ptr [ %data0, %entry ], [ %cd, %inner ]
  %len = phi $U [ %len0, %entry ], [ %cl, %inner ]
  %cap = phi $U [ %cap0, %entry ], [ %cc, %inner ]
  %tree = icmp eq $U %cap, $TREE
  br i1 %tree, label %inner, label %leaf
inner:
  %c = call fastcc $U @vn2_map_child_$MID(ptr %data, ptr %k)
  %cdp = getelementptr $N, ptr %data, i32 0, i32 5, $U %c
  %cd = load ptr, ptr %cdp
  %clp = getelementptr $N, ptr %data, i32 0, i32 6, $U %c
  %cl = load $U, ptr %clp
  %ccp = getelementptr $N, ptr %data, i32 0, i32 7, $U %c
  %cc = load $U, ptr %ccp
  br label %descend
leaf:
  %i = call fastcc $U @vn2_map_leaf_find_$MID(ptr %data, $U %len, ptr %k, ptr %found)
  %ok = load i1, ptr %found
  %ep = getelementptr $E, ptr %data, $U %i
  %r = select i1 %ok, ptr %ep, ptr null
  ret ptr %r
}

; `get`: 0 and the address of the value where the key is, 1 where it is not.
define internal fastcc i32 @vn2_map_get_$MID(ptr %m, ptr %k, ptr %v_out) nounwind {
entry:
  %ep = call fastcc ptr @vn2_map_lookup_$MID(ptr %m, ptr %k)
  %miss = icmp eq ptr %ep, null
  br i1 %miss, label %none, label %some
some:
  %vp = getelementptr $E, ptr %ep, i32 0, i32 1
  store ptr %vp, ptr %v_out
  ret i32 0
none:
  ret i32 1
}

; The entry at position %pos of the tree whose root is %root, which has
; more than %pos entries. The finger holds the leaf reached last; a
; position elsewhere descends by the counts and moves the finger there.
define internal fastcc ptr @vn2_map_entry_at_$MID(ptr %root, $U %pos) nounwind {
entry:
  %fb = load $U, ptr %root
  %flp = getelementptr $N, ptr %root, i32 0, i32 1
  %fl = load $U, ptr %flp
  %fdp = getelementptr $N, ptr %root, i32 0, i32 2
  %fd = load ptr, ptr %fdp
  %off = sub $U %pos, %fb
  %near = icmp ult $U %off, %fl
  br i1 %near, label %finger, label %seek
finger:
  %ep = getelementptr $E, ptr %fd, $U %off
  ret ptr %ep
seek:
  %r = call fastcc ptr @vn2_map_seek_$MID(ptr %root, $U %pos)
  ret ptr %r
}

define internal fastcc ptr @vn2_map_seek_$MID(ptr %root, $U %pos) noinline nounwind {
entry:
  br label %node
node:
  %nd = phi ptr [ %root, %entry ], [ %cd, %descend ]
  %i = phi $U [ %pos, %entry ], [ %j, %descend ]
  %base = phi $U [ 0, %entry ], [ %b, %descend ]
  br label %scan
scan:
  %c = phi $U [ 0, %node ], [ %c1, %skip ]
  %j = phi $U [ %i, %node ], [ %j1, %skip ]
  %b = phi $U [ %base, %node ], [ %b1, %skip ]
  %cntp = getelementptr $N, ptr %nd, i32 0, i32 6, $U %c
  %cnt = load $U, ptr %cntp
  %inside = icmp ult $U %j, %cnt
  br i1 %inside, label %found, label %skip
skip:
  %j1 = sub $U %j, %cnt
  %b1 = add $U %b, %cnt
  %c1 = add $U %c, 1
  br label %scan
found:
  %cdp = getelementptr $N, ptr %nd, i32 0, i32 5, $U %c
  %cd = load ptr, ptr %cdp
  %ccp = getelementptr $N, ptr %nd, i32 0, i32 7, $U %c
  %cc = load $U, ptr %ccp
  %tree = icmp eq $U %cc, $TREE
  br i1 %tree, label %descend, label %leaf
descend:
  br label %node
leaf:
  store $U %b, ptr %root
  %flp = getelementptr $N, ptr %root, i32 0, i32 1
  store $U %cnt, ptr %flp
  %fdp = getelementptr $N, ptr %root, i32 0, i32 2
  store ptr %cd, ptr %fdp
  %ep = getelementptr $E, ptr %cd, $U %j
  ret ptr %ep
}

; The entry at position %pos of map %m, a tree or an array, which has more
; than %pos entries: for the helpers that read a map in order.
define internal fastcc ptr @vn2_map_entry_at_any_$MID(ptr %m, $U %pos) nounwind {
entry:
  %data = load ptr, ptr %m
  %cp = getelementptr %vn2.map, ptr %m, i32 0, i32 2
  %cap = load $U, ptr %cp
  %tree = icmp eq $U %cap, $TREE
  br i1 %tree, label %in_tree, label %flat
in_tree:
  %ep = call fastcc ptr @vn2_map_entry_at_$MID(ptr %data, $U %pos)
  ret ptr %ep
flat:
  %fp = getelementptr $E, ptr %data, $U %pos
  ret ptr %fp
}

; The least key under a child given by its data and cap.
define internal fastcc ptr @vn2_map_least_$MID(ptr %data0, $U %cap0) nounwind {
entry:
  br label %loop
loop:
  %data = phi ptr [ %data0, %entry ], [ %cd, %down ]
  %cap = phi $U [ %cap0, %entry ], [ %cc, %down ]
  %tree = icmp eq $U %cap, $TREE
  br i1 %tree, label %down, label %leaf
down:
  %cdp = getelementptr $N, ptr %data, i32 0, i32 5, i32 0
  %cd = load ptr, ptr %cdp
  %ccp = getelementptr $N, ptr %data, i32 0, i32 7, i32 0
  %cc = load $U, ptr %ccp
  br label %loop
leaf:
  %kp = getelementptr $E, ptr %data, i32 0, i32 0
  ret ptr %kp
}

; ---------------------------------------------------------------------------
; Storage

; A node with no finger and no children.
define internal fastcc ptr @vn2_map_node_new_$MID() nounwind {
entry:
  %sp = getelementptr $N, ptr null, i32 1
  %bytes = ptrtoint ptr %sp to i64
  %node = call ptr @malloc(i64 %bytes)
  %refused = icmp eq ptr %node, null
  br i1 %refused, label %exhausted, label %given
exhausted:
  call void @vn2_exhaust()
  unreachable
given:
  store $U 0, ptr %node
  %flp = getelementptr $N, ptr %node, i32 0, i32 1
  store $U 0, ptr %flp
  %fdp = getelementptr $N, ptr %node, i32 0, i32 2
  store ptr null, ptr %fdp
  %np = getelementptr $N, ptr %node, i32 0, i32 3
  store $U 0, ptr %np
  ret ptr %node
}

; Storage for the entries of one leaf.
define internal fastcc ptr @vn2_map_leaf_new_$MID() nounwind {
entry:
  %sp = getelementptr $E, ptr null, $U $LMAX
  %bytes = ptrtoint ptr %sp to i64
  %leaf = call ptr @malloc(i64 %bytes)
  %refused = icmp eq ptr %leaf, null
  br i1 %refused, label %exhausted, label %given
exhausted:
  call void @vn2_exhaust()
  unreachable
given:
  ret ptr %leaf
}

; Moves %n entries from %src to %dst, which may overlap.
define internal fastcc void @vn2_map_move_$MID(ptr %dst, ptr %src, $U %n) nounwind {
entry:
  %sp = getelementptr $E, ptr null, $U %n
  %bytes = ptrtoint ptr %sp to i64
  call ptr @memmove(ptr %dst, ptr %src, i64 %bytes)
  ret void
}

; A leaf whose storage begins at its data, for adding entries at its end:
; a tail moves its entries to the front of its storage.
define internal fastcc void @vn2_map_leaf_front_$MID(ptr %pd, ptr %pl, ptr %pc, $U %more) nounwind {
entry:
  %cap = load $U, ptr %pc
  %tail = icmp slt $U %cap, 0
  br i1 %tail, label %check, label %done
check:
  %len = load $U, ptr %pl
  %off = xor $U %cap, $TREE
  %used = add $U %off, %len
  %end = add $U %used, %more
  %room = icmp ule $U %end, $LMAX
  br i1 %room, label %done, label %front
front:
  %data = load ptr, ptr %pd
  %back = sub $U 0, %off
  %base = getelementptr $E, ptr %data, $U %back
  call fastcc void @vn2_map_move_$MID(ptr %base, ptr %data, $U %len)
  store ptr %base, ptr %pd
  store $U $LMAX, ptr %pc
  br label %done
done:
  ret void
}

; ---------------------------------------------------------------------------
; Insert

; Puts key %k and value %v at %i in a leaf of fewer than $LMAX entries.
define internal fastcc void @vn2_map_leaf_put_$MID(ptr %pd, ptr %pl, ptr %pc, $U %i, ptr %k, ptr %v) nounwind {
entry:
  call fastcc void @vn2_map_leaf_front_$MID(ptr %pd, ptr %pl, ptr %pc, $U 1)
  %data = load ptr, ptr %pd
  %len = load $U, ptr %pl
  %at = getelementptr $E, ptr %data, $U %i
  %i1 = add $U %i, 1
  %after = getelementptr $E, ptr %data, $U %i1
  %rest = sub $U %len, %i
  call fastcc void @vn2_map_move_$MID(ptr %after, ptr %at, $U %rest)
  %kp = getelementptr $E, ptr %at, i32 0, i32 0
  %vp = getelementptr $E, ptr %at, i32 0, i32 1
  %kv = load $K, ptr %k
  %vv = load $V, ptr %v
  store $K %kv, ptr %kp
  store $V %vv, ptr %vp
  %len1 = add $U %len, 1
  store $U %len1, ptr %pl
  ret void
}

; Splits a full leaf and puts key %k and value %v at %i of the whole: the
; leaf keeps its first half, and %split gets the second, with a copy of
; its least key as their separator.
define internal fastcc void @vn2_map_leaf_split_$MID(ptr %pd, ptr %pl, ptr %pc, $U %i, ptr %k, ptr %v, ptr %split) nounwind {
entry:
  %right = call fastcc ptr @vn2_map_leaf_new_$MID()
  %data = load ptr, ptr %pd
  %second = getelementptr $E, ptr %data, $U $LHALF
  %rlen = sub $U $LMAX, $LHALF
  call fastcc void @vn2_map_move_$MID(ptr %right, ptr %second, $U %rlen)
  store $U $LHALF, ptr %pl
  %rdp = getelementptr $S, ptr %split, i32 0, i32 1
  %rlp = getelementptr $S, ptr %split, i32 0, i32 2
  %rcp = getelementptr $S, ptr %split, i32 0, i32 3
  store ptr %right, ptr %rdp
  store $U %rlen, ptr %rlp
  store $U $LMAX, ptr %rcp
  %left = icmp ule $U %i, $LHALF
  br i1 %left, label %in_left, label %in_right
in_left:
  call fastcc void @vn2_map_leaf_put_$MID(ptr %pd, ptr %pl, ptr %pc, $U %i, ptr %k, ptr %v)
  br label %separate
in_right:
  %ri = sub $U %i, $LHALF
  call fastcc void @vn2_map_leaf_put_$MID(ptr %rdp, ptr %rlp, ptr %rcp, $U %ri, ptr %k, ptr %v)
  br label %separate
separate:
  %least = getelementptr $E, ptr %right, i32 0, i32 0
  %sep = call fastcc $K @vn2_map_key_copy_$MID(ptr %least)
  store $K %sep, ptr %split
  ret void
}

; Child %c of %node split: the part in %split follows it, after its separator.
define internal fastcc void @vn2_map_adopt_$MID(ptr %node, $U %c, ptr %split) nounwind {
entry:
  %np = getelementptr $N, ptr %node, i32 0, i32 3
  %n = load $U, ptr %np
  %c1 = add $U %c, 1
  %c2 = add $U %c, 2
  %moved = sub $U %n, %c1
  call fastcc void @vn2_map_shift_children_$MID(ptr %node, $U %c2, $U %c1, $U %moved)
  %seps = sub $U %n, 1
  %smoved = sub $U %seps, %c
  call fastcc void @vn2_map_shift_separators_$MID(ptr %node, $U %c1, $U %c, $U %smoved)
  %sep = load $K, ptr %split
  %sp = getelementptr $N, ptr %node, i32 0, i32 4, $U %c
  store $K %sep, ptr %sp
  %rdp = getelementptr $S, ptr %split, i32 0, i32 1
  %rd = load ptr, ptr %rdp
  %rlp = getelementptr $S, ptr %split, i32 0, i32 2
  %rl = load $U, ptr %rlp
  %rcp = getelementptr $S, ptr %split, i32 0, i32 3
  %rc = load $U, ptr %rcp
  %dp = getelementptr $N, ptr %node, i32 0, i32 5, $U %c1
  store ptr %rd, ptr %dp
  %lp = getelementptr $N, ptr %node, i32 0, i32 6, $U %c1
  store $U %rl, ptr %lp
  %cp = getelementptr $N, ptr %node, i32 0, i32 7, $U %c1
  store $U %rc, ptr %cp
  %n1 = add $U %n, 1
  store $U %n1, ptr %np
  ret void
}

; Moves %n children of %node from position %from to position %to (data,
; counts and caps), which may overlap.
define internal fastcc void @vn2_map_shift_children_$MID(ptr %node, $U %to, $U %from, $U %n) nounwind {
entry:
  call fastcc void @vn2_map_copy_children_$MID(ptr %node, $U %to, ptr %node, $U %from, $U %n)
  ret void
}

; Copies %n children of node %src from %from to node %dst at %to.
define internal fastcc void @vn2_map_copy_children_$MID(ptr %dst, $U %to, ptr %src, $U %from, $U %n) nounwind {
entry:
  %pb = getelementptr ptr, ptr null, $U %n
  %pbytes = ptrtoint ptr %pb to i64
  %ub = getelementptr $U, ptr null, $U %n
  %ubytes = ptrtoint ptr %ub to i64
  %dd = getelementptr $N, ptr %dst, i32 0, i32 5, $U %to
  %sd = getelementptr $N, ptr %src, i32 0, i32 5, $U %from
  call ptr @memmove(ptr %dd, ptr %sd, i64 %pbytes)
  %dl = getelementptr $N, ptr %dst, i32 0, i32 6, $U %to
  %sl = getelementptr $N, ptr %src, i32 0, i32 6, $U %from
  call ptr @memmove(ptr %dl, ptr %sl, i64 %ubytes)
  %dc = getelementptr $N, ptr %dst, i32 0, i32 7, $U %to
  %sc = getelementptr $N, ptr %src, i32 0, i32 7, $U %from
  call ptr @memmove(ptr %dc, ptr %sc, i64 %ubytes)
  ret void
}

; Moves %n separators of %node from %from to %to, which may overlap.
define internal fastcc void @vn2_map_shift_separators_$MID(ptr %node, $U %to, $U %from, $U %n) nounwind {
entry:
  call fastcc void @vn2_map_copy_separators_$MID(ptr %node, $U %to, ptr %node, $U %from, $U %n)
  ret void
}

define internal fastcc void @vn2_map_copy_separators_$MID(ptr %dst, $U %to, ptr %src, $U %from, $U %n) nounwind {
entry:
  %kb = getelementptr $K, ptr null, $U %n
  %bytes = ptrtoint ptr %kb to i64
  %d = getelementptr $N, ptr %dst, i32 0, i32 4, $U %to
  %s = getelementptr $N, ptr %src, i32 0, i32 4, $U %from
  call ptr @memmove(ptr %d, ptr %s, i64 %bytes)
  ret void
}

; The sum of the counts of %n children of %node from %from.
define internal fastcc $U @vn2_map_count_$MID(ptr %node, $U %from, $U %n) nounwind {
entry:
  %end = add $U %from, %n
  br label %loop
loop:
  %c = phi $U [ %from, %entry ], [ %c1, %add ]
  %sum = phi $U [ 0, %entry ], [ %sum1, %add ]
  %more = icmp ult $U %c, %end
  br i1 %more, label %add, label %done
add:
  %lp = getelementptr $N, ptr %node, i32 0, i32 6, $U %c
  %l = load $U, ptr %lp
  %sum1 = add $U %sum, %l
  %c1 = add $U %c, 1
  br label %loop
done:
  ret $U %sum
}

; A node of $IMAX1 children splits: it keeps the first half, and %split
; gets a new node with the rest and the separator between them.
define internal fastcc void @vn2_map_node_split_$MID(ptr %node, ptr %split) nounwind {
entry:
  %right = call fastcc ptr @vn2_map_node_new_$MID()
  %np = getelementptr $N, ptr %node, i32 0, i32 3
  %n = load $U, ptr %np
  %middle = lshr $U %n, 1
  %rn = sub $U %n, %middle
  call fastcc void @vn2_map_copy_children_$MID(ptr %right, $U 0, ptr %node, $U %middle, $U %rn)
  %rseps = sub $U %rn, 1
  call fastcc void @vn2_map_copy_separators_$MID(ptr %right, $U 0, ptr %node, $U %middle, $U %rseps)
  %upi = sub $U %middle, 1
  %upp = getelementptr $N, ptr %node, i32 0, i32 4, $U %upi
  %up = load $K, ptr %upp
  store $K %up, ptr %split
  %rnp = getelementptr $N, ptr %right, i32 0, i32 3
  store $U %rn, ptr %rnp
  store $U %middle, ptr %np
  %total = call fastcc $U @vn2_map_count_$MID(ptr %right, $U 0, $U %rn)
  %rdp = getelementptr $S, ptr %split, i32 0, i32 1
  store ptr %right, ptr %rdp
  %rlp = getelementptr $S, ptr %split, i32 0, i32 2
  store $U %total, ptr %rlp
  %rcp = getelementptr $S, ptr %split, i32 0, i32 3
  store $U $TREE, ptr %rcp
  ret void
}

; Adds key %k with value %v under %node, or replaces the value of %k (its
; old value to %prev, and the key %k dropped): 1 for a replacement, 0 for
; a key added, 2 for a key added that split %node, whose second part is
; then in %split.
define internal fastcc i32 @vn2_map_node_insert_$MID(ptr %node, ptr %k, ptr %v, ptr %prev, ptr %split) nounwind {
entry:
  %found = alloca i1
  %below = alloca $S
  %c = call fastcc $U @vn2_map_child_$MID(ptr %node, ptr %k)
  %cdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %c
  %clp = getelementptr $N, ptr %node, i32 0, i32 6, $U %c
  %ccp = getelementptr $N, ptr %node, i32 0, i32 7, $U %c
  %cd = load ptr, ptr %cdp
  %cl = load $U, ptr %clp
  %cc = load $U, ptr %ccp
  %tree = icmp eq $U %cc, $TREE
  br i1 %tree, label %inner, label %leaf
inner:
  %r = call fastcc i32 @vn2_map_node_insert_$MID(ptr %cd, ptr %k, ptr %v, ptr %prev, ptr %below)
  %replaced = icmp eq i32 %r, 1
  br i1 %replaced, label %ret_replaced, label %counted
counted:
  %cl1 = add $U %cl, 1
  %split_below = icmp eq i32 %r, 2
  br i1 %split_below, label %parted, label %whole
whole:
  store $U %cl1, ptr %clp
  br label %ret_added
parted:
  %brp = getelementptr $S, ptr %below, i32 0, i32 2
  %br = load $U, ptr %brp
  %kept = sub $U %cl1, %br
  store $U %kept, ptr %clp
  br label %adopt
leaf:
  %i = call fastcc $U @vn2_map_leaf_find_$MID(ptr %cd, $U %cl, ptr %k, ptr %found)
  %ok = load i1, ptr %found
  br i1 %ok, label %replace, label %add
replace:
  %ep = getelementptr $E, ptr %cd, $U %i
  %vp = getelementptr $E, ptr %ep, i32 0, i32 1
  %old = load $V, ptr %vp
  store $V %old, ptr %prev
  %nv = load $V, ptr %v
  store $V %nv, ptr %vp
  call fastcc void @vn2_map_key_drop_$MID(ptr %k)
  br label %ret_replaced
add:
  %room = icmp ult $U %cl, $LMAX
  br i1 %room, label %put, label %split_leaf
put:
  call fastcc void @vn2_map_leaf_put_$MID(ptr %cdp, ptr %clp, ptr %ccp, $U %i, ptr %k, ptr %v)
  br label %ret_added
split_leaf:
  call fastcc void @vn2_map_leaf_split_$MID(ptr %cdp, ptr %clp, ptr %ccp, $U %i, ptr %k, ptr %v, ptr %below)
  br label %adopt
adopt:
  call fastcc void @vn2_map_adopt_$MID(ptr %node, $U %c, ptr %below)
  %np = getelementptr $N, ptr %node, i32 0, i32 3
  %n = load $U, ptr %np
  %over = icmp ugt $U %n, $IMAX
  br i1 %over, label %split_node, label %ret_added
split_node:
  call fastcc void @vn2_map_node_split_$MID(ptr %node, ptr %split)
  ret i32 2
ret_added:
  ret i32 0
ret_replaced:
  ret i32 1
}

; An array of $LMAX entries or more becomes a tree: leaves of half to all
; of $LMAX entries, under nodes of half to all of $IMAX children. The
; entries move, and the array's storage is released.
define internal fastcc void @vn2_map_branch_$MID(ptr %m) nounwind {
entry:
  %data = load ptr, ptr %m
  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1
  %len = load $U, ptr %lp
  %cp = getelementptr %vn2.map, ptr %m, i32 0, i32 2
  %cap = load $U, ptr %cp
  %leaves = udiv $U %len, $LHALF
  %ms = getelementptr %vn2.map, ptr null, $U %leaves
  %mbytes = ptrtoint ptr %ms to i64
  %level = call ptr @malloc(i64 %mbytes)
  %refused = icmp eq ptr %level, null
  br i1 %refused, label %exhausted, label %given
exhausted:
  call void @vn2_exhaust()
  unreachable
given:
  %each = udiv $U %len, %leaves
  %over = urem $U %len, %leaves
  br label %leaf_loop
leaf_loop:
  %j = phi $U [ 0, %given ], [ %j1, %leaf_made ]
  %start = phi $U [ 0, %given ], [ %next, %leaf_made ]
  %more = icmp ult $U %j, %leaves
  br i1 %more, label %leaf_make, label %leaves_done
leaf_make:
  %extra = icmp ult $U %j, %over
  %one = zext i1 %extra to $U
  %size = add $U %each, %one
  %leaf = call fastcc ptr @vn2_map_leaf_new_$MID()
  %src = getelementptr $E, ptr %data, $U %start
  call fastcc void @vn2_map_move_$MID(ptr %leaf, ptr %src, $U %size)
  %slot = getelementptr %vn2.map, ptr %level, $U %j
  store ptr %leaf, ptr %slot
  %slp = getelementptr %vn2.map, ptr %level, $U %j, i32 1
  store $U %size, ptr %slp
  %scp = getelementptr %vn2.map, ptr %level, $U %j, i32 2
  store $U $LMAX, ptr %scp
  br label %leaf_made
leaf_made:
  %next = add $U %start, %size
  %j1 = add $U %j, 1
  br label %leaf_loop
leaves_done:
  %esp = getelementptr $E, ptr null, i32 1
  %stride = ptrtoint ptr %esp to i64
  call fastcc void @vn2_vec_release(ptr %data, $U %cap, i64 %stride)
  br label %rise
rise:
  %count = phi $U [ %leaves, %leaves_done ], [ %groups, %risen ]
  %single = icmp ule $U %count, 1
  br i1 %single, label %root, label %group_up
group_up:
  %g0 = udiv $U %count, $IHALF
  %none = icmp eq $U %g0, 0
  %groups = select i1 %none, $U 1, $U %g0
  %geach = udiv $U %count, %groups
  %gover = urem $U %count, %groups
  br label %group_loop
group_loop:
  %g = phi $U [ 0, %group_up ], [ %g1, %grouped ]
  %gstart = phi $U [ 0, %group_up ], [ %gnext, %grouped ]
  %gmore = icmp ult $U %g, %groups
  br i1 %gmore, label %group_make, label %risen
group_make:
  %gextra = icmp ult $U %g, %gover
  %gone = zext i1 %gextra to $U
  %gsize = add $U %geach, %gone
  %node = call fastcc ptr @vn2_map_node_new_$MID()
  %nnp = getelementptr $N, ptr %node, i32 0, i32 3
  store $U %gsize, ptr %nnp
  br label %child_loop
child_loop:
  %t = phi $U [ 0, %group_make ], [ %t1, %child_made ]
  %total = phi $U [ 0, %group_make ], [ %total1, %child_made ]
  %tmore = icmp ult $U %t, %gsize
  br i1 %tmore, label %child_make, label %group_done
child_make:
  %from = add $U %gstart, %t
  %fdp = getelementptr %vn2.map, ptr %level, $U %from
  %fd = load ptr, ptr %fdp
  %flp = getelementptr %vn2.map, ptr %level, $U %from, i32 1
  %fl = load $U, ptr %flp
  %fcp = getelementptr %vn2.map, ptr %level, $U %from, i32 2
  %fc = load $U, ptr %fcp
  %ndp = getelementptr $N, ptr %node, i32 0, i32 5, $U %t
  store ptr %fd, ptr %ndp
  %nlp = getelementptr $N, ptr %node, i32 0, i32 6, $U %t
  store $U %fl, ptr %nlp
  %ncp = getelementptr $N, ptr %node, i32 0, i32 7, $U %t
  store $U %fc, ptr %ncp
  %total1 = add $U %total, %fl
  %first = icmp eq $U %t, 0
  br i1 %first, label %child_made, label %child_sep
child_sep:
  %least = call fastcc ptr @vn2_map_least_$MID(ptr %fd, $U %fc)
  %sep = call fastcc $K @vn2_map_key_copy_$MID(ptr %least)
  %si = sub $U %t, 1
  %nsp = getelementptr $N, ptr %node, i32 0, i32 4, $U %si
  store $K %sep, ptr %nsp
  br label %child_made
child_made:
  %t1 = add $U %t, 1
  br label %child_loop
group_done:
  %out = getelementptr %vn2.map, ptr %level, $U %g
  store ptr %node, ptr %out
  %olp = getelementptr %vn2.map, ptr %level, $U %g, i32 1
  store $U %total, ptr %olp
  %ocp = getelementptr %vn2.map, ptr %level, $U %g, i32 2
  store $U $TREE, ptr %ocp
  br label %grouped
grouped:
  %gnext = add $U %gstart, %gsize
  %g1 = add $U %g, 1
  br label %group_loop
risen:
  br label %rise
root:
  %rd = load ptr, ptr %level
  store ptr %rd, ptr %m
  store $U $TREE, ptr %cp
  call void @free(ptr %level)
  ret void
}

; The root of a tree split: a new root holds both parts.
define internal fastcc void @vn2_map_raise_$MID(ptr %m, ptr %split) nounwind {
entry:
  %old = load ptr, ptr %m
  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1
  %len = load $U, ptr %lp
  %root = call fastcc ptr @vn2_map_node_new_$MID()
  %np = getelementptr $N, ptr %root, i32 0, i32 3
  store $U 2, ptr %np
  %rlp = getelementptr $S, ptr %split, i32 0, i32 2
  %rl = load $U, ptr %rlp
  %ll = sub $U %len, %rl
  %d0 = getelementptr $N, ptr %root, i32 0, i32 5, i32 0
  store ptr %old, ptr %d0
  %l0 = getelementptr $N, ptr %root, i32 0, i32 6, i32 0
  store $U %ll, ptr %l0
  %c0 = getelementptr $N, ptr %root, i32 0, i32 7, i32 0
  store $U $TREE, ptr %c0
  %rdp = getelementptr $S, ptr %split, i32 0, i32 1
  %rd = load ptr, ptr %rdp
  %d1 = getelementptr $N, ptr %root, i32 0, i32 5, i32 1
  store ptr %rd, ptr %d1
  %l1 = getelementptr $N, ptr %root, i32 0, i32 6, i32 1
  store $U %rl, ptr %l1
  %rcp = getelementptr $S, ptr %split, i32 0, i32 3
  %rc = load $U, ptr %rcp
  %c1 = getelementptr $N, ptr %root, i32 0, i32 7, i32 1
  store $U %rc, ptr %c1
  %sep = load $K, ptr %split
  %s0 = getelementptr $N, ptr %root, i32 0, i32 4, i32 0
  store $K %sep, ptr %s0
  store ptr %root, ptr %m
  ret void
}

; `insert`: 0 for a key added, 1 for a value replaced (the old value to
; %prev, and the key %k dropped). An array of fewer than $LMAX entries,
; or one that holds the key, stays an array; one that would pass $LMAX
; becomes a tree.
define internal fastcc i32 @vn2_map_insert_$MID(ptr %m, ptr %k, ptr %v, ptr %prev) nounwind {
entry:
  %split = alloca $S
  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1
  %len = load $U, ptr %lp
  %cp = getelementptr %vn2.map, ptr %m, i32 0, i32 2
  %cap = load $U, ptr %cp
  %tree = icmp eq $U %cap, $TREE
  br i1 %tree, label %in_tree, label %flat
flat:
  %small = icmp ult $U %len, $LMAX
  br i1 %small, label %as_flat, label %full
as_flat:
  %r0 = call fastcc i32 @vn2_map_flat_insert_$MID(ptr %m, ptr %k, ptr %v, ptr %prev)
  ret i32 %r0
full:
  %at = call fastcc ptr @vn2_map_lookup_$MID(ptr %m, ptr %k)
  %present = icmp ne ptr %at, null
  br i1 %present, label %as_flat, label %branch
branch:
  call fastcc void @vn2_map_room_$MID(ptr %m, ptr %k)
  call fastcc void @vn2_map_branch_$MID(ptr %m)
  br label %add
in_tree:
  call fastcc void @vn2_map_room_$MID(ptr %m, ptr %k)
  br label %add
add:
  %root = load ptr, ptr %m
  %flp = getelementptr $N, ptr %root, i32 0, i32 1
  store $U 0, ptr %flp
  %r = call fastcc i32 @vn2_map_node_insert_$MID(ptr %root, ptr %k, ptr %v, ptr %prev, ptr %split)
  %replaced = icmp eq i32 %r, 1
  br i1 %replaced, label %same, label %grown
same:
  ret i32 1
grown:
  %len0 = load $U, ptr %lp
  %len1 = add $U %len0, 1
  store $U %len1, ptr %lp
  %parted = icmp eq i32 %r, 2
  br i1 %parted, label %new_root, label %added
new_root:
  call fastcc void @vn2_map_raise_$MID(ptr %m, ptr %split)
  br label %added
added:
  ret i32 0
}

; ---------------------------------------------------------------------------
; Remove and pop_first

; Takes child %r of %node and the separator before it out of the node; the
; caller has dropped that separator or moved it.
define internal fastcc void @vn2_map_unlink_$MID(ptr %node, $U %r) nounwind {
entry:
  %np = getelementptr $N, ptr %node, i32 0, i32 3
  %n = load $U, ptr %np
  %r1 = add $U %r, 1
  %moved = sub $U %n, %r1
  call fastcc void @vn2_map_shift_children_$MID(ptr %node, $U %r, $U %r1, $U %moved)
  %l = sub $U %r, 1
  call fastcc void @vn2_map_shift_separators_$MID(ptr %node, $U %l, $U %r, $U %moved)
  %n1 = sub $U %n, 1
  store $U %n1, ptr %np
  ret void
}

; Child %l of %node and the one after it are leaves that fit in one: the
; second moves into the first.
define internal fastcc void @vn2_map_leaf_merge_$MID(ptr %node, $U %l) nounwind {
entry:
  %r = add $U %l, 1
  %ldp = getelementptr $N, ptr %node, i32 0, i32 5, $U %l
  %llp = getelementptr $N, ptr %node, i32 0, i32 6, $U %l
  %lcp = getelementptr $N, ptr %node, i32 0, i32 7, $U %l
  %rdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %r
  %rd = load ptr, ptr %rdp
  %rlp = getelementptr $N, ptr %node, i32 0, i32 6, $U %r
  %rl = load $U, ptr %rlp
  %rcp = getelementptr $N, ptr %node, i32 0, i32 7, $U %r
  %rc = load $U, ptr %rcp
  call fastcc void @vn2_map_leaf_front_$MID(ptr %ldp, ptr %llp, ptr %lcp, $U %rl)
  %ld = load ptr, ptr %ldp
  %ll = load $U, ptr %llp
  %end = getelementptr $E, ptr %ld, $U %ll
  call fastcc void @vn2_map_move_$MID(ptr %end, ptr %rd, $U %rl)
  %esp = getelementptr $E, ptr null, i32 1
  %stride = ptrtoint ptr %esp to i64
  call fastcc void @vn2_vec_release(ptr %rd, $U %rc, i64 %stride)
  %sum = add $U %ll, %rl
  store $U %sum, ptr %llp
  %sp = getelementptr $N, ptr %node, i32 0, i32 4, $U %l
  call fastcc void @vn2_map_key_drop_$MID(ptr %sp)
  call fastcc void @vn2_map_unlink_$MID(ptr %node, $U %r)
  ret void
}

; Child %l of %node and the one after it are leaves that do not fit in
; one: entries move between them until each holds half, and their
; separator becomes the least key of the second.
define internal fastcc void @vn2_map_leaf_share_$MID(ptr %node, $U %l) nounwind {
entry:
  %r = add $U %l, 1
  %ldp = getelementptr $N, ptr %node, i32 0, i32 5, $U %l
  %llp = getelementptr $N, ptr %node, i32 0, i32 6, $U %l
  %lcp = getelementptr $N, ptr %node, i32 0, i32 7, $U %l
  %rdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %r
  %rlp = getelementptr $N, ptr %node, i32 0, i32 6, $U %r
  %rcp = getelementptr $N, ptr %node, i32 0, i32 7, $U %r
  %ll = load $U, ptr %llp
  %rl = load $U, ptr %rlp
  %sum = add $U %ll, %rl
  %want = lshr $U %sum, 1
  %rightward = icmp ugt $U %ll, %want
  br i1 %rightward, label %to_right, label %to_left
to_right:
  ; the last %mr entries of the first go to the front of the second
  %mr = sub $U %ll, %want
  %rd = load ptr, ptr %rdp
  %rc = load $U, ptr %rcp
  %rtail = icmp slt $U %rc, 0
  %roff0 = xor $U %rc, $TREE
  %roff = select i1 %rtail, $U %roff0, $U 0
  %fits = icmp uge $U %roff, %mr
  br i1 %fits, label %before, label %shove
before:
  %back = sub $U 0, %mr
  %nd0 = getelementptr $E, ptr %rd, $U %back
  %noff0 = sub $U %roff, %mr
  br label %placed
shove:
  %rback = sub $U 0, %roff
  %rbase = getelementptr $E, ptr %rd, $U %rback
  %rdest = getelementptr $E, ptr %rbase, $U %mr
  call fastcc void @vn2_map_move_$MID(ptr %rdest, ptr %rd, $U %rl)
  br label %placed
placed:
  %nd = phi ptr [ %nd0, %before ], [ %rbase, %shove ]
  %noff = phi $U [ %noff0, %before ], [ 0, %shove ]
  %ld = load ptr, ptr %ldp
  %lsrc = getelementptr $E, ptr %ld, $U %want
  call fastcc void @vn2_map_move_$MID(ptr %nd, ptr %lsrc, $U %mr)
  store ptr %nd, ptr %rdp
  %own = icmp eq $U %noff, 0
  %ntail = or $U %noff, $TREE
  %ncap = select i1 %own, $U $LMAX, $U %ntail
  store $U %ncap, ptr %rcp
  store $U %want, ptr %llp
  %rl1 = add $U %rl, %mr
  store $U %rl1, ptr %rlp
  br label %separate
to_left:
  ; the first %ml entries of the second go to the end of the first
  %ml = sub $U %want, %ll
  call fastcc void @vn2_map_leaf_front_$MID(ptr %ldp, ptr %llp, ptr %lcp, $U %ml)
  %ld2 = load ptr, ptr %ldp
  %lend = getelementptr $E, ptr %ld2, $U %ll
  %rd2 = load ptr, ptr %rdp
  call fastcc void @vn2_map_move_$MID(ptr %lend, ptr %rd2, $U %ml)
  %rnext = getelementptr $E, ptr %rd2, $U %ml
  store ptr %rnext, ptr %rdp
  %rc2 = load $U, ptr %rcp
  %rtail2 = icmp slt $U %rc2, 0
  %rfurther = add $U %rc2, %ml
  %rfirst = or $U %ml, $TREE
  %rcap = select i1 %rtail2, $U %rfurther, $U %rfirst
  store $U %rcap, ptr %rcp
  store $U %want, ptr %llp
  %rl2 = sub $U %rl, %ml
  store $U %rl2, ptr %rlp
  br label %separate
separate:
  %sp = getelementptr $N, ptr %node, i32 0, i32 4, $U %l
  call fastcc void @vn2_map_key_drop_$MID(ptr %sp)
  %first = load ptr, ptr %rdp
  %least = getelementptr $E, ptr %first, i32 0, i32 0
  %sep = call fastcc $K @vn2_map_key_copy_$MID(ptr %least)
  store $K %sep, ptr %sp
  ret void
}

; Child %l of %node and the one after it are nodes that fit in one: the
; second, with their separator, moves into the first.
define internal fastcc void @vn2_map_node_merge_$MID(ptr %node, $U %l) nounwind {
entry:
  %r = add $U %l, 1
  %ldp = getelementptr $N, ptr %node, i32 0, i32 5, $U %l
  %left = load ptr, ptr %ldp
  %rdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %r
  %right = load ptr, ptr %rdp
  %lnp = getelementptr $N, ptr %left, i32 0, i32 3
  %ln = load $U, ptr %lnp
  %rnp = getelementptr $N, ptr %right, i32 0, i32 3
  %rn = load $U, ptr %rnp
  %sp = getelementptr $N, ptr %node, i32 0, i32 4, $U %l
  %sep = load $K, ptr %sp
  %lsi = sub $U %ln, 1
  %lsp = getelementptr $N, ptr %left, i32 0, i32 4, $U %lsi
  store $K %sep, ptr %lsp
  %rseps = sub $U %rn, 1
  call fastcc void @vn2_map_copy_separators_$MID(ptr %left, $U %ln, ptr %right, $U 0, $U %rseps)
  call fastcc void @vn2_map_copy_children_$MID(ptr %left, $U %ln, ptr %right, $U 0, $U %rn)
  %n = add $U %ln, %rn
  store $U %n, ptr %lnp
  call void @free(ptr %right)
  %llp = getelementptr $N, ptr %node, i32 0, i32 6, $U %l
  %lc = load $U, ptr %llp
  %rlp = getelementptr $N, ptr %node, i32 0, i32 6, $U %r
  %rc = load $U, ptr %rlp
  %sum = add $U %lc, %rc
  store $U %sum, ptr %llp
  call fastcc void @vn2_map_unlink_$MID(ptr %node, $U %r)
  ret void
}

; Child %l of %node and the one after it are nodes that do not fit in one:
; children move between them, through their separator, until each holds
; half.
define internal fastcc void @vn2_map_node_share_$MID(ptr %node, $U %l) nounwind {
entry:
  %r = add $U %l, 1
  %ldp = getelementptr $N, ptr %node, i32 0, i32 5, $U %l
  %left = load ptr, ptr %ldp
  %rdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %r
  %right = load ptr, ptr %rdp
  %lnp = getelementptr $N, ptr %left, i32 0, i32 3
  %ln = load $U, ptr %lnp
  %rnp = getelementptr $N, ptr %right, i32 0, i32 3
  %rn = load $U, ptr %rnp
  %sp = getelementptr $N, ptr %node, i32 0, i32 4, $U %l
  %llp = getelementptr $N, ptr %node, i32 0, i32 6, $U %l
  %rlp = getelementptr $N, ptr %node, i32 0, i32 6, $U %r
  %sum = add $U %ln, %rn
  %want = lshr $U %sum, 1
  %rightward = icmp ugt $U %ln, %want
  br i1 %rightward, label %to_right, label %to_left
to_right:
  ; the last %mr children of the first go to the front of the second
  %mr = sub $U %ln, %want
  call fastcc void @vn2_map_shift_children_$MID(ptr %right, $U %mr, $U 0, $U %rn)
  %rseps = sub $U %rn, 1
  call fastcc void @vn2_map_shift_separators_$MID(ptr %right, $U %mr, $U 0, $U %rseps)
  %sep = load $K, ptr %sp
  %ri = sub $U %mr, 1
  %rsp = getelementptr $N, ptr %right, i32 0, i32 4, $U %ri
  store $K %sep, ptr %rsp
  call fastcc void @vn2_map_copy_children_$MID(ptr %right, $U 0, ptr %left, $U %want, $U %mr)
  call fastcc void @vn2_map_copy_separators_$MID(ptr %right, $U 0, ptr %left, $U %want, $U %ri)
  %ui = sub $U %want, 1
  %up = getelementptr $N, ptr %left, i32 0, i32 4, $U %ui
  %upk = load $K, ptr %up
  store $K %upk, ptr %sp
  %movedr = call fastcc $U @vn2_map_count_$MID(ptr %right, $U 0, $U %mr)
  store $U %want, ptr %lnp
  %rn1 = add $U %rn, %mr
  store $U %rn1, ptr %rnp
  br label %recount
to_left:
  ; the first %ml children of the second go to the end of the first
  %ml = sub $U %want, %ln
  %sep2 = load $K, ptr %sp
  %li = sub $U %ln, 1
  %lsp = getelementptr $N, ptr %left, i32 0, i32 4, $U %li
  store $K %sep2, ptr %lsp
  %movedl = call fastcc $U @vn2_map_count_$MID(ptr %right, $U 0, $U %ml)
  call fastcc void @vn2_map_copy_children_$MID(ptr %left, $U %ln, ptr %right, $U 0, $U %ml)
  %lseps = sub $U %ml, 1
  call fastcc void @vn2_map_copy_separators_$MID(ptr %left, $U %ln, ptr %right, $U 0, $U %lseps)
  %upr = getelementptr $N, ptr %right, i32 0, i32 4, $U %lseps
  %upk2 = load $K, ptr %upr
  store $K %upk2, ptr %sp
  %rest = sub $U %rn, %ml
  call fastcc void @vn2_map_shift_children_$MID(ptr %right, $U 0, $U %ml, $U %rest)
  %rrest = sub $U %rest, 1
  call fastcc void @vn2_map_shift_separators_$MID(ptr %right, $U 0, $U %ml, $U %rrest)
  store $U %want, ptr %lnp
  store $U %rest, ptr %rnp
  br label %recount
recount:
  ; %moved entries went right (positive) or left
  %toward = phi i1 [ true, %to_right ], [ false, %to_left ]
  %moved = phi $U [ %movedr, %to_right ], [ %movedl, %to_left ]
  %lc = load $U, ptr %llp
  %rc = load $U, ptr %rlp
  %lc_r = sub $U %lc, %moved
  %rc_r = add $U %rc, %moved
  %lc_l = add $U %lc, %moved
  %rc_l = sub $U %rc, %moved
  %lc1 = select i1 %toward, $U %lc_r, $U %lc_l
  %rc1 = select i1 %toward, $U %rc_r, $U %rc_l
  store $U %lc1, ptr %llp
  store $U %rc1, ptr %rlp
  ret void
}

; Child %i of %node has fewer than the fewest entries or children: it
; merges with a neighbour, or shares with it.
define internal fastcc void @vn2_map_rebalance_$MID(ptr %node, $U %i) nounwind {
entry:
  %some = icmp ugt $U %i, 0
  %before = sub $U %i, 1
  %l = select i1 %some, $U %before, $U %i
  %r = add $U %l, 1
  %lcp = getelementptr $N, ptr %node, i32 0, i32 7, $U %l
  %lc = load $U, ptr %lcp
  %tree = icmp eq $U %lc, $TREE
  br i1 %tree, label %nodes, label %leaves
leaves:
  %llp = getelementptr $N, ptr %node, i32 0, i32 6, $U %l
  %ll = load $U, ptr %llp
  %rlp = getelementptr $N, ptr %node, i32 0, i32 6, $U %r
  %rl = load $U, ptr %rlp
  %lsum = add $U %ll, %rl
  %lfit = icmp ule $U %lsum, $LMAX
  br i1 %lfit, label %leaf_merge, label %leaf_share
leaf_merge:
  call fastcc void @vn2_map_leaf_merge_$MID(ptr %node, $U %l)
  ret void
leaf_share:
  call fastcc void @vn2_map_leaf_share_$MID(ptr %node, $U %l)
  ret void
nodes:
  %ldp = getelementptr $N, ptr %node, i32 0, i32 5, $U %l
  %left = load ptr, ptr %ldp
  %rdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %r
  %right = load ptr, ptr %rdp
  %lnp = getelementptr $N, ptr %left, i32 0, i32 3
  %ln = load $U, ptr %lnp
  %rnp = getelementptr $N, ptr %right, i32 0, i32 3
  %rn = load $U, ptr %rnp
  %nsum = add $U %ln, %rn
  %nfit = icmp ule $U %nsum, $IMAX
  br i1 %nfit, label %node_merge, label %node_share
node_merge:
  call fastcc void @vn2_map_node_merge_$MID(ptr %node, $U %l)
  ret void
node_share:
  call fastcc void @vn2_map_node_share_$MID(ptr %node, $U %l)
  ret void
}

; Whether child %c of %node has fewer than the fewest entries or children.
define internal fastcc i1 @vn2_map_underfull_$MID(ptr %node, $U %c) nounwind {
entry:
  %ccp = getelementptr $N, ptr %node, i32 0, i32 7, $U %c
  %cc = load $U, ptr %ccp
  %tree = icmp eq $U %cc, $TREE
  br i1 %tree, label %inner, label %leaf
inner:
  %cdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %c
  %cd = load ptr, ptr %cdp
  %cnp = getelementptr $N, ptr %cd, i32 0, i32 3
  %cn = load $U, ptr %cnp
  %few = icmp ult $U %cn, $IMIN
  ret i1 %few
leaf:
  %clp = getelementptr $N, ptr %node, i32 0, i32 6, $U %c
  %cl = load $U, ptr %clp
  %short = icmp ult $U %cl, $LMIN
  ret i1 %short
}

; Removes key %k under %node, its value to %prev and the key dropped: 0,
; or 1 where the key is not there.
define internal fastcc i32 @vn2_map_node_remove_$MID(ptr %node, ptr %k, ptr %prev) nounwind {
entry:
  %found = alloca i1
  %c = call fastcc $U @vn2_map_child_$MID(ptr %node, ptr %k)
  %cdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %c
  %clp = getelementptr $N, ptr %node, i32 0, i32 6, $U %c
  %ccp = getelementptr $N, ptr %node, i32 0, i32 7, $U %c
  %cd = load ptr, ptr %cdp
  %cl = load $U, ptr %clp
  %cc = load $U, ptr %ccp
  %tree = icmp eq $U %cc, $TREE
  br i1 %tree, label %inner, label %leaf
inner:
  %r = call fastcc i32 @vn2_map_node_remove_$MID(ptr %cd, ptr %k, ptr %prev)
  %missing = icmp eq i32 %r, 1
  br i1 %missing, label %absent, label %removed
leaf:
  %i = call fastcc $U @vn2_map_leaf_find_$MID(ptr %cd, $U %cl, ptr %k, ptr %found)
  %ok = load i1, ptr %found
  br i1 %ok, label %take, label %absent
take:
  %ep = getelementptr $E, ptr %cd, $U %i
  %vp = getelementptr $E, ptr %ep, i32 0, i32 1
  %old = load $V, ptr %vp
  store $V %old, ptr %prev
  %kp = getelementptr $E, ptr %ep, i32 0, i32 0
  call fastcc void @vn2_map_key_drop_$MID(ptr %kp)
  %i1 = add $U %i, 1
  %after = getelementptr $E, ptr %cd, $U %i1
  %rest = sub $U %cl, %i1
  call fastcc void @vn2_map_move_$MID(ptr %ep, ptr %after, $U %rest)
  br label %removed
removed:
  %cl1 = sub $U %cl, 1
  store $U %cl1, ptr %clp
  %few = call fastcc i1 @vn2_map_underfull_$MID(ptr %node, $U %c)
  br i1 %few, label %balance, label %done
balance:
  call fastcc void @vn2_map_rebalance_$MID(ptr %node, $U %c)
  br label %done
done:
  ret i32 0
absent:
  ret i32 1
}

; A root of one child gives way to it, until the root has two or more, or
; the map is an array again. A node that becomes the root has no finger:
; only a root's is ever set, and the insert that makes a root a child (by
; `raise`) has forgotten it before.
define internal fastcc void @vn2_map_collapse_$MID(ptr %m) nounwind {
entry:
  %cp = getelementptr %vn2.map, ptr %m, i32 0, i32 2
  br label %loop
loop:
  %cap = load $U, ptr %cp
  %tree = icmp eq $U %cap, $TREE
  br i1 %tree, label %check, label %done
check:
  %root = load ptr, ptr %m
  %np = getelementptr $N, ptr %root, i32 0, i32 3
  %n = load $U, ptr %np
  %one = icmp eq $U %n, 1
  br i1 %one, label %give_way, label %done
give_way:
  %cdp = getelementptr $N, ptr %root, i32 0, i32 5, i32 0
  %cd = load ptr, ptr %cdp
  %ccp = getelementptr $N, ptr %root, i32 0, i32 7, i32 0
  %cc = load $U, ptr %ccp
  call void @free(ptr %root)
  store ptr %cd, ptr %m
  store $U %cc, ptr %cp
  br label %loop
done:
  ret void
}

; `remove`: 0 with the value to %prev and the key dropped, or 1 where the
; key is not there.
define internal fastcc i32 @vn2_map_remove_$MID(ptr %m, ptr %k, ptr %prev) nounwind {
entry:
  %cp = getelementptr %vn2.map, ptr %m, i32 0, i32 2
  %cap = load $U, ptr %cp
  %tree = icmp eq $U %cap, $TREE
  br i1 %tree, label %in_tree, label %flat
flat:
  %r0 = call fastcc i32 @vn2_map_flat_remove_$MID(ptr %m, ptr %k, ptr %prev)
  ret i32 %r0
in_tree:
  %root = load ptr, ptr %m
  %flp = getelementptr $N, ptr %root, i32 0, i32 1
  store $U 0, ptr %flp
  %r = call fastcc i32 @vn2_map_node_remove_$MID(ptr %root, ptr %k, ptr %prev)
  %missing = icmp eq i32 %r, 1
  br i1 %missing, label %absent, label %removed
removed:
  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1
  %len = load $U, ptr %lp
  %len1 = sub $U %len, 1
  store $U %len1, ptr %lp
  call fastcc void @vn2_map_collapse_$MID(ptr %m)
  ret i32 0
absent:
  ret i32 1
}

; Takes the least entry under %node out, into %kout and %vout. The first
; leaf becomes a tail one entry on, as `pop_first` makes one of an array.
define internal fastcc void @vn2_map_node_pop_$MID(ptr %node, ptr %kout, ptr %vout) nounwind {
entry:
  %cdp = getelementptr $N, ptr %node, i32 0, i32 5, i32 0
  %clp = getelementptr $N, ptr %node, i32 0, i32 6, i32 0
  %ccp = getelementptr $N, ptr %node, i32 0, i32 7, i32 0
  %cd = load ptr, ptr %cdp
  %cl = load $U, ptr %clp
  %cc = load $U, ptr %ccp
  %tree = icmp eq $U %cc, $TREE
  br i1 %tree, label %inner, label %leaf
inner:
  call fastcc void @vn2_map_node_pop_$MID(ptr %cd, ptr %kout, ptr %vout)
  br label %taken
leaf:
  %kp = getelementptr $E, ptr %cd, i32 0, i32 0
  %vp = getelementptr $E, ptr %cd, i32 0, i32 1
  %key = load $K, ptr %kp
  %value = load $V, ptr %vp
  store $K %key, ptr %kout
  store $V %value, ptr %vout
  %next = getelementptr $E, ptr %cd, i32 1
  store ptr %next, ptr %cdp
  %is_tail = icmp slt $U %cc, 0
  %further = add $U %cc, 1
  %ncap = select i1 %is_tail, $U %further, $U $TAIL1
  store $U %ncap, ptr %ccp
  br label %taken
taken:
  %cl1 = sub $U %cl, 1
  store $U %cl1, ptr %clp
  %few = call fastcc i1 @vn2_map_underfull_$MID(ptr %node, $U 0)
  br i1 %few, label %balance, label %done
balance:
  call fastcc void @vn2_map_rebalance_$MID(ptr %node, $U 0)
  br label %done
done:
  ret void
}

; `pop_first` of a tree, which has an entry.
define internal fastcc void @vn2_map_pop_tree_$MID(ptr %m, ptr %kout, ptr %vout) nounwind {
entry:
  %root = load ptr, ptr %m
  %flp = getelementptr $N, ptr %root, i32 0, i32 1
  store $U 0, ptr %flp
  call fastcc void @vn2_map_node_pop_$MID(ptr %root, ptr %kout, ptr %vout)
  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1
  %len = load $U, ptr %lp
  %len1 = sub $U %len, 1
  store $U %len1, ptr %lp
  call fastcc void @vn2_map_collapse_$MID(ptr %m)
  ret void
}

; ---------------------------------------------------------------------------
; Release and copy

; Releases the tree under %node: each leaf by %leaf (its data, number of
; entries and cap), each separator by %key where it is not null, and the
; nodes.
define internal fastcc void @vn2_map_free_$MID(ptr %node, ptr %leaf, ptr %key) nounwind {
entry:
  %np = getelementptr $N, ptr %node, i32 0, i32 3
  %n = load $U, ptr %np
  br label %children
children:
  %c = phi $U [ 0, %entry ], [ %c1, %next ]
  %more = icmp ult $U %c, %n
  br i1 %more, label %child, label %separators
child:
  %cdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %c
  %cd = load ptr, ptr %cdp
  %clp = getelementptr $N, ptr %node, i32 0, i32 6, $U %c
  %cl = load $U, ptr %clp
  %ccp = getelementptr $N, ptr %node, i32 0, i32 7, $U %c
  %cc = load $U, ptr %ccp
  %tree = icmp eq $U %cc, $TREE
  br i1 %tree, label %inner, label %entries
inner:
  call fastcc void @vn2_map_free_$MID(ptr %cd, ptr %leaf, ptr %key)
  br label %next
entries:
  call fastcc void %leaf(ptr %cd, $U %cl, $U %cc)
  br label %next
next:
  %c1 = add $U %c, 1
  br label %children
separators:
  %keys = icmp ne ptr %key, null
  br i1 %keys, label %sep_loop, label %done
sep_loop:
  %s = phi $U [ 0, %separators ], [ %s1, %sep_next ]
  %seps = sub $U %n, 1
  %smore = icmp ult $U %s, %seps
  br i1 %smore, label %sep_next, label %done
sep_next:
  %sp = getelementptr $N, ptr %node, i32 0, i32 4, $U %s
  call fastcc void %key(ptr %sp)
  %s1 = add $U %s, 1
  br label %sep_loop
done:
  call void @free(ptr %node)
  ret void
}

; A copy of the tree under %node: each leaf by %leaf (its data and number
; of entries; it gives storage for $LMAX entries with copies of them), each
; separator by the copy hook.
define internal fastcc ptr @vn2_map_clone_node_$MID(ptr %node, ptr %leaf) nounwind {
entry:
  %copy = call fastcc ptr @vn2_map_node_new_$MID()
  %np = getelementptr $N, ptr %node, i32 0, i32 3
  %n = load $U, ptr %np
  %cnp = getelementptr $N, ptr %copy, i32 0, i32 3
  store $U %n, ptr %cnp
  br label %children
children:
  %c = phi $U [ 0, %entry ], [ %c1, %next ]
  %more = icmp ult $U %c, %n
  br i1 %more, label %child, label %separators
child:
  %cdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %c
  %cd = load ptr, ptr %cdp
  %clp = getelementptr $N, ptr %node, i32 0, i32 6, $U %c
  %cl = load $U, ptr %clp
  %ccp = getelementptr $N, ptr %node, i32 0, i32 7, $U %c
  %cc = load $U, ptr %ccp
  %tree = icmp eq $U %cc, $TREE
  br i1 %tree, label %inner, label %entries
inner:
  %sub = call fastcc ptr @vn2_map_clone_node_$MID(ptr %cd, ptr %leaf)
  br label %next
entries:
  %fresh = call fastcc ptr %leaf(ptr %cd, $U %cl)
  br label %next
next:
  %nd = phi ptr [ %sub, %inner ], [ %fresh, %entries ]
  %nc = phi $U [ $TREE, %inner ], [ $LMAX, %entries ]
  %ndp = getelementptr $N, ptr %copy, i32 0, i32 5, $U %c
  store ptr %nd, ptr %ndp
  %nlp = getelementptr $N, ptr %copy, i32 0, i32 6, $U %c
  store $U %cl, ptr %nlp
  %ncp = getelementptr $N, ptr %copy, i32 0, i32 7, $U %c
  store $U %nc, ptr %ncp
  %c1 = add $U %c, 1
  br label %children
separators:
  %seps = sub $U %n, 1
  br label %sep_loop
sep_loop:
  %s = phi $U [ 0, %separators ], [ %s1, %sep_next ]
  %smore = icmp ult $U %s, %seps
  br i1 %smore, label %sep_next, label %done
sep_next:
  %sp = getelementptr $N, ptr %node, i32 0, i32 4, $U %s
  %sep = call fastcc $K @vn2_map_key_copy_$MID(ptr %sp)
  %dsp = getelementptr $N, ptr %copy, i32 0, i32 4, $U %s
  store $K %sep, ptr %dsp
  %s1 = add $U %s, 1
  br label %sep_loop
done:
  ret ptr %copy
}

; ---------------------------------------------------------------------------
; Shape (the native harness)

; The greatest key under a child given by its data, number of entries and cap.
define internal fastcc ptr @vn2_map_greatest_$MID(ptr %data0, $U %len0, $U %cap0) nounwind {
entry:
  br label %loop
loop:
  %data = phi ptr [ %data0, %entry ], [ %cd, %down ]
  %len = phi $U [ %len0, %entry ], [ %cl, %down ]
  %cap = phi $U [ %cap0, %entry ], [ %cc, %down ]
  %tree = icmp eq $U %cap, $TREE
  br i1 %tree, label %down, label %leaf
down:
  %np = getelementptr $N, ptr %data, i32 0, i32 3
  %n = load $U, ptr %np
  %last = sub $U %n, 1
  %cdp = getelementptr $N, ptr %data, i32 0, i32 5, $U %last
  %cd = load ptr, ptr %cdp
  %clp = getelementptr $N, ptr %data, i32 0, i32 6, $U %last
  %cl = load $U, ptr %clp
  %ccp = getelementptr $N, ptr %data, i32 0, i32 7, $U %last
  %cc = load $U, ptr %ccp
  br label %loop
leaf:
  %at = sub $U %len, 1
  %kp = getelementptr $E, ptr %data, $U %at, i32 0
  ret ptr %kp
}

; ---------------------------------------------------------------------------
; The check of a tree's shape, which the native harness alone asks for:
; `codegen::emit_map_tree` leaves the lines from `@harness` to the end out of
; a program.
; @harness

; Whether the tree under %node, of %count entries, at %depth, is of the
; shape the helpers keep: a node of 2 (the root) or $IMIN to $IMAX
; children, and no finger but the root's; leaves of $LMIN to $LMAX entries
; in ascending order, all at the depth that %leaf_depth holds (all ones
; until the first leaf); each count the number of entries under its child;
; and each separator no more than every key under the child after it and
; more than every key under the child before it.
define internal fastcc i1 @vn2_map_valid_node_$MID(ptr %node, $U %count, i1 %root, $U %depth, ptr %leaf_depth) nounwind {
entry:
  %np = getelementptr $N, ptr %node, i32 0, i32 3
  %n = load $U, ptr %np
  %flp = getelementptr $N, ptr %node, i32 0, i32 1
  %fl = load $U, ptr %flp
  %fingerless = icmp eq $U %fl, 0
  %finger_ok = or i1 %root, %fingerless
  %fewest = select i1 %root, $U 2, $U $IMIN
  %enough = icmp uge $U %n, %fewest
  %fits = icmp ule $U %n, $IMAX
  %ok1 = and i1 %finger_ok, %enough
  %ok2 = and i1 %ok1, %fits
  %below = add $U %depth, 1
  br i1 %ok2, label %children, label %bad
children:
  %c = phi $U [ 0, %entry ], [ %c1, %next ]
  %sum = phi $U [ 0, %entry ], [ %sum1, %next ]
  %more = icmp ult $U %c, %n
  br i1 %more, label %child, label %total
child:
  %cdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %c
  %cd = load ptr, ptr %cdp
  %clp = getelementptr $N, ptr %node, i32 0, i32 6, $U %c
  %cl = load $U, ptr %clp
  %ccp = getelementptr $N, ptr %node, i32 0, i32 7, $U %c
  %cc = load $U, ptr %ccp
  %sum1 = add $U %sum, %cl
  %tree = icmp eq $U %cc, $TREE
  br i1 %tree, label %inner, label %leaf
inner:
  %sub = call fastcc i1 @vn2_map_valid_node_$MID(ptr %cd, $U %cl, i1 false, $U %below, ptr %leaf_depth)
  br i1 %sub, label %bounds, label %bad
leaf:
  %short = icmp ult $U %cl, $LMIN
  %over = icmp ugt $U %cl, $LMAX
  %sized = or i1 %short, %over
  br i1 %sized, label %bad, label %level
level:
  %ld = load $U, ptr %leaf_depth
  %first = icmp eq $U %ld, -1
  %same = icmp eq $U %ld, %below
  %level_ok = or i1 %first, %same
  store $U %below, ptr %leaf_depth
  br i1 %level_ok, label %order, label %bad
order:
  %i = phi $U [ 1, %level ], [ %i1, %ascends ]
  %in = icmp ult $U %i, %cl
  br i1 %in, label %pair, label %bounds
pair:
  %h = sub $U %i, 1
  %ka = getelementptr $E, ptr %cd, $U %h, i32 0
  %kb = getelementptr $E, ptr %cd, $U %i, i32 0
  %ab = call fastcc i32 @vn2_cmp_$KT(ptr %ka, ptr %kb)
  %up = icmp slt i32 %ab, 0
  %i1 = add $U %i, 1
  br i1 %up, label %ascends, label %bad
ascends:
  br label %order
bounds:
  %some = icmp ugt $U %c, 0
  br i1 %some, label %separator, label %next
separator:
  %s = sub $U %c, 1
  %sp = getelementptr $N, ptr %node, i32 0, i32 4, $U %s
  %least = call fastcc ptr @vn2_map_least_$MID(ptr %cd, $U %cc)
  %sl = call fastcc i32 @vn2_cmp_$KT(ptr %sp, ptr %least)
  %sl_ok = icmp sle i32 %sl, 0
  %pdp = getelementptr $N, ptr %node, i32 0, i32 5, $U %s
  %pd = load ptr, ptr %pdp
  %plp = getelementptr $N, ptr %node, i32 0, i32 6, $U %s
  %pl = load $U, ptr %plp
  %pcp = getelementptr $N, ptr %node, i32 0, i32 7, $U %s
  %pc = load $U, ptr %pcp
  %greatest = call fastcc ptr @vn2_map_greatest_$MID(ptr %pd, $U %pl, $U %pc)
  %gs = call fastcc i32 @vn2_cmp_$KT(ptr %greatest, ptr %sp)
  %gs_ok = icmp slt i32 %gs, 0
  %sep_ok = and i1 %sl_ok, %gs_ok
  br i1 %sep_ok, label %next, label %bad
next:
  %c1 = add $U %c, 1
  br label %children
total:
  %counted = icmp eq $U %sum, %count
  ret i1 %counted
bad:
  ret i1 false
}

; Whether map %m is an array, or a tree of the shape the helpers keep.
define internal fastcc i1 @vn2_map_valid_$MID(ptr %m) nounwind {
entry:
  %leaf_depth = alloca $U
  store $U -1, ptr %leaf_depth
  %data = load ptr, ptr %m
  %lp = getelementptr %vn2.map, ptr %m, i32 0, i32 1
  %len = load $U, ptr %lp
  %cp = getelementptr %vn2.map, ptr %m, i32 0, i32 2
  %cap = load $U, ptr %cp
  %tree = icmp eq $U %cap, $TREE
  br i1 %tree, label %check, label %array
check:
  %ok = call fastcc i1 @vn2_map_valid_node_$MID(ptr %data, $U %len, i1 true, $U 0, ptr %leaf_depth)
  ret i1 %ok
array:
  ret i1 true
}
