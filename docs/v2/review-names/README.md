# Five programs that run another declaration than they name

For the findings RS27 to RS67 of [the review](../review.md), section 8. From `v2`:

```sh
for f in rs28 rs36 rs40 rs42 rs58; do
    cargo run --release --bin vn2 -- test ../docs/v2/review-names/$f.rails
    cargo run --release --bin vn2 -- check ../docs/v2/review-names/$f.rails
done
```

Each directive states the right answer. On 22 December 2026, with the compiler
of `610591e7` to `2f3436be`, every run gave another one, and the checker
accepted every program. Since batch 570 of the same day each run gives the
right answer. The tests of these findings in `v2/tests/modules.rs`, each with
its finding's number at the end of its name, hold them; these five programs are
kept as the record of what went wrong.

| File | Right | Got before batch 570 |
| --- | --- | --- |
| `rs28.rails`: a library reads a field of its parameter | 0 | 1 |
| `rs36.rails`: a decision on a variant with a control of the same name | 7 | 19 |
| `rs40.rails`: a library uses the built-in `u32`, the entry file has its own | 7 | 99 |
| `rs42.rails`: an assignment from the control `cell` of the file | 99 | 7 |
| `rs58.rails`: a method of the second of two bounds at one type | 22 | 11 |
