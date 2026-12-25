# A bound on the kind of a type parameter: a proposal

**State: accepted by the author on 24 December 2026, as section 3 has it, and
part of the language since that day: [U29] of the [surface](surface.md), [T1a]
of the [core](core.md), and section 16.664 of the [oracle](oracle.md).** It
answers what is left of finding RS1 of the [review](review.md). The rest of this
document is as it was accepted.

## 1. The question

Every type has a kind. A `copy` value can be read as often as one likes, a
`drop` value can be forgotten, and a `must` value has to be used up. A type
parameter has the kind `must`, "unless its bounds say otherwise" ([T1a] of the
core). No bound can say otherwise yet: a parameter takes one trait and nothing
else.

Generic code is therefore written for the hardest case. It may move and borrow
an item, and may not copy it, forget it, overwrite it or hold it while it
waits, although nearly every item in practice allows all of that.

## 2. What it costs today

| Where | What happens |
| --- | --- |
| The library's heap | An item can only move by exchanging two places. The heap takes 1.07 to 1.64 times the time of one written for a single `copy` type in five cases of six (0.76 in the sixth). In Rust the same generic heap takes 0.78 to 0.94 of its time once it may hold a copy of the moving item. In Villanelle that form cannot be written, so it is not measured. All three heaps of the queue port have `copy` items. |
| Generic code in tasks | It holds no value of a parameter type at an `await` ([TK4]), since a stopped task has to be able to let go of what it holds. |
| Promises | Generic code makes no `promise<t>`, since what is promised has to be `copy` or `drop` ([W17]). |
| Associated types | A trait cannot say that its `item` is `copy`, so neither can code that uses the trait. |

## 3. The proposal

A kind can stand where a trait stands, alone or before one:

```
pub control fill<t: copy>(into: &~[t], value: t) ■ filled
pub control forget<t: drop>(value: t) ■ done
control rise<order: drop + placed>(…)
```

and a trait can bound its associated types:

```
pub trait placed
│ type item: copy
```

1. **Two bounds, `copy` and `drop`.** A type meets `drop` if its kind is `drop`
   or `copy`, and `copy` if its kind is `copy`. Without a bound a parameter is
   `must`, as now, so every program keeps its meaning.
2. **What a bound gives.** With `copy`, a value can be read out of a vector or
   through a borrow and used again, and a generic `copy struct` can have a
   field of that type. With either bound a value can be forgotten,
   overwritten and held at an `await`, and it can be promised: these follow from
   the rules that there are ([T3], [TK4], [W17]).
3. **Checked once, at the declaration.** Generic code is checked at a stand-in
   type of the kind that the bound names. A use whose type does not meet the
   bound is refused where it is used, and the message names the parameter, the
   bound and the kind that the type has.
4. **An implementation meets the bounds of the associated types** of its trait,
   and is refused at that type otherwise.
5. **A bound promises a kind and nothing else.** It gives no equality, no order
   and no arithmetic. Traits are for those.

The core needs no new rule, since [T1a] has the place for it. The surface gets
the two words in a bound and one after an associated type.

## 4. Other ways

- **Work it out from the body.** Nothing is written, and the compiler finds that
  a body copies its item. Then a change inside a library control can break its
  callers, and the error appears far from its cause. Every other promise of a
  signature is written, so this one should be too.
- **Make `drop` the default** and mark the parameters that take a `must` type.
  Most generic code would get simpler. The library's code that is written for
  every type today would need the mark, and one who forgets it excludes
  resources from a module without noticing.
- **Leave it.** The heap can be written twice, once for every type and once for
  each `copy` type, which is what a generic module is there to avoid. The other
  three rows of section 2 have no way around them.

## 5. What it does not settle

- **The library's heap.** Its trait could ask for `item: copy`, which makes it
  faster and shuts out items that own something. Or a second module could. That
  is a choice about a collection, to be made with measurements when the bound
  exists. (Made on 25 December 2026: the heap asks for `copy` items, section
  16.666 of the [oracle](oracle.md).)
- **A `must` type that a fault may release** (a resource declared `on fault
  release`). Such a value could be held at an `await` too. No program here has
  asked for a bound that says so.
- **`clone`.** A `drop` value need not have a clone: a cell and a promise have
  none. So `drop` does not give `clone`, and generic code still cannot clone an
  item that is not `copy`.
- **More than one trait** on a parameter. The `+` leaves room for it.

## 6. Recommendation, and the answer

Accept section 3 as it stands: the two bounds, on parameters and on associated
types, with `must` as the default. It is the smallest change that lifts
all four limits of section 2, no existing program changes, and the rules it
needs are in the core already.

The author chose this over the three ways of section 4 on 24 December 2026. What
section 5 lists stays open.
