# The stable sort at the four places a linker can give it

A linker puts a function at a multiple of 16 bytes. The same loop then lies
within one 64-byte line of the instruction cache in one program and across two
in the next. This study times the library's stable sort at each of the four
places, with its loops where the compiler leaves them and with every loop at a
multiple of 32 or 64 bytes (finding RB37).

## How it was found

The study [`../merge_rule`](../merge_rule/README.md) had no Intel processor. A
later run ([51015657663](https://github.com/apology-is-policy/villanelle/actions/runs/51015657663),
data in `intel/`) was given three:

| Sample and link order | before | over 1.2 | worst | rule | over 1.2 | worst | tip | over 1.2 | worst |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Xeon 8573C, Clang 15, current first | 0.907 | 0 | 1.120 | 0.926 | 16 | 1.416 | 0.889 | 0 | 1.115 |
| Xeon 8573C, Clang 15, published first | 0.940 | 0 | 1.129 | 0.960 | 14 | 1.318 | 0.943 | 10 | 1.280 |
| Xeon 6975P-C, Clang 18, current first | 0.785 | 0 | 1.053 | 0.772 | 0 | 1.052 | 0.803 | 0 | 1.062 |
| Xeon 6975P-C, Clang 18, published first | 0.779 | 0 | 1.059 | 0.765 | 0 | 1.052 | 0.791 | 0 | 1.054 |
| Xeon 6975P-C, Clang 18, current first | 0.789 | 0 | 1.060 | 0.775 | 0 | 1.059 | 0.802 | 0 | 1.068 |
| Xeon 6975P-C, Clang 18, published first | 0.777 | 0 | 1.052 | 0.764 | 0 | 1.050 | 0.788 | 0 | 1.051 |

In that run `rule` and `tip` are one module, byte for byte, linked at two places
of one program. On the Xeon 8573C, in the first link order, one is over 1.2 times
Rust in 16 of 108 workloads and the other in none. The slow copy begins at 32 modulo 64 in both link
orders and is slow for ascending input. There the scan of the insertion, 6
instructions in 17 bytes, lies across two lines. The other copy begins at 16 in
the order `published first` and is slow for descending input. There the other
scan, 8 instructions in 22 bytes, lies across two.

## The study

`hosted.sh` links one object of each variant into a program behind padding of 0,
16, 32 and 48 bytes modulo 64, with the driver, the 108 workloads and the 12
rounds of [`../block_move`](../block_move/README.md). A ratio is the median of 11
rounds over the mean of Rust's medians at the four places on that machine. The
tables have the slowest of the four places for each workload: what a user can get
by changing another part of the program. `tables.py` writes them from `raw/`.

The run is [51018360144](https://github.com/apology-is-policy/villanelle/actions/runs/51018360144)
of 22 December 2026. The loops were aligned by Clang's `-falign-loops`.

| Host | Processor | Clang |
| --- | --- | --- |
| ubuntu-22.04-1 | AMD EPYC 7763 | 15.0.7 |
| ubuntu-22.04-2 | Intel Xeon Platinum 8573C | 15.0.7 |
| ubuntu-22.04-3 | AMD EPYC 7763 | 15.0.7 |
| ubuntu-22.04-4 | Intel Xeon Platinum 8370C | 15.0.7 |
| ubuntu-24.04-1 | AMD EPYC 9V45 | 18.1.3 |
| ubuntu-24.04-2 | Intel Xeon 6975P-C | 18.1.3 |
| ubuntu-24.04-3 | AMD EPYC 7763 | 18.1.3 |
| ubuntu-24.04-4 | Intel Xeon 6975P-C | 18.1.3 |

The geometric mean of the 108 ratios at the slowest place, how many are over
1.2, and the worst:

| Host | plain | over 1.2 | worst | loops 32 | over 1.2 | worst | loops 64 | over 1.2 | worst | rust | over 1.2 | worst |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ubuntu-22.04-1 | 1.060 | 2 | 1.254 | 1.015 | 3 | 1.209 | 1.015 | 1 | 1.228 | 1.072 | 1 | 1.257 |
| ubuntu-22.04-2 | 0.946 | 0 | 1.132 | 0.923 | 0 | 1.119 | 0.924 | 0 | 1.105 | 1.025 | 0 | 1.078 |
| ubuntu-22.04-3 | 1.031 | 3 | 1.227 | 0.980 | 0 | 1.180 | 0.980 | 0 | 1.161 | 1.053 | 2 | 1.384 |
| ubuntu-22.04-4 | 0.986 | 5 | 1.246 | 0.949 | 0 | 1.144 | 0.939 | 0 | 1.113 | 1.042 | 0 | 1.138 |
| ubuntu-24.04-1 | 0.905 | 2 | 1.225 | 0.843 | 0 | 1.178 | 0.844 | 0 | 1.195 | 1.112 | 36 | 1.328 |
| ubuntu-24.04-2 | 0.834 | 0 | 1.091 | 0.777 | 0 | 1.053 | 0.777 | 0 | 1.056 | 1.026 | 0 | 1.117 |
| ubuntu-24.04-3 | 0.989 | 0 | 1.189 | 0.938 | 1 | 1.271 | 0.946 | 0 | 1.174 | 1.045 | 0 | 1.151 |
| ubuntu-24.04-4 | 0.839 | 0 | 1.099 | 0.780 | 0 | 1.082 | 0.780 | 0 | 1.120 | 1.029 | 1 | 1.245 |
| All | 0.945 | 12 | 1.254 | 0.897 | 4 | 1.271 | 0.896 | 1 | 1.228 | 1.050 | 40 | 1.384 |

How far apart the slowest and the fastest place are, as the mean of the 108
quotients and the widest:

| Host | plain | widest | loops 32 | widest | loops 64 | widest | rust | widest |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ubuntu-22.04-1 | 1.180 | 1.49 | 1.134 | 1.57 | 1.132 | 1.52 | 1.151 | 1.52 |
| ubuntu-22.04-2 | 1.067 | 1.19 | 1.039 | 1.09 | 1.037 | 1.07 | 1.050 | 1.16 |
| ubuntu-22.04-3 | 1.095 | 1.23 | 1.048 | 1.22 | 1.044 | 1.19 | 1.093 | 1.61 |
| ubuntu-22.04-4 | 1.086 | 1.29 | 1.043 | 1.11 | 1.028 | 1.10 | 1.076 | 1.24 |
| ubuntu-24.04-1 | 1.120 | 1.61 | 1.047 | 1.24 | 1.027 | 1.07 | 1.171 | 1.49 |
| ubuntu-24.04-2 | 1.105 | 1.61 | 1.028 | 1.25 | 1.028 | 1.24 | 1.064 | 1.40 |
| ubuntu-24.04-3 | 1.116 | 1.28 | 1.055 | 1.32 | 1.048 | 1.27 | 1.082 | 1.25 |
| ubuntu-24.04-4 | 1.100 | 1.62 | 1.027 | 1.08 | 1.024 | 1.10 | 1.067 | 1.41 |

- With loops at 32 the slowest place is 2 to 7 % faster than without, on every
  machine. Of the 864 ratios 4 are over 1.2, where 12 were. Three of the four are
  on one EPYC 7763 and at most 1.209. The fourth is 1.271 on another.
- 64 gives the same times. The object of the sort grows by 17 %, from 5,996 to
  7,004 bytes, and by 6 % (6,332) with 32.
- Rust's sort is exposed the same way: at its slowest place 40 of its own ratios
  are over 1.2 times its mean, 36 of them on the EPYC 9V45.
- The place does not explain everything. On the Xeon 8573C of this run the loop
  across two lines costs 10 to 19 % at 32 and nothing at 16. In the run above, on a
  machine of the same model with the same object, it cost 25 to 36 % at both. What
  makes the cost of a crossing differ was not found. A loop of 17 or 22 bytes that
  begins at a multiple of 32 cannot cross.

## What the compiler does

Since 22 December 2026 the compiler can write the wish into its LLVM IR: the
branches that close a loop name a node with `llvm.loop.align` 32
(`v2/src/codegen/loops.rs`). It covers the loops of the source and those that the
backend writes itself, the merge of the sort among them. `vn2 emit-llvm` writes it
where it runs on x86-64, and elsewhere where `--align-loops yes` asks for it. The
reason is the last section.

The study was run again with that module (`loops 32`), beside the same module
without its nodes (`plain`) and beside that one under `-falign-loops=32`
(`flag 32`), in run
[51026496993](https://github.com/apology-is-policy/villanelle/actions/runs/51026496993)
of the same day (`tables.py nodes`, data in `nodes/`). The machines of
`ubuntu-22.04` have Clang 15.0.7, the others Clang 18.1.3. The slowest of the
four places:

| Host | plain | over 1.2 | worst | loops 32 | over 1.2 | worst | flag 32 | over 1.2 | worst | rust | over 1.2 | worst |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ubuntu-22.04-1 | 0.995 | 1 | 1.225 | 0.979 | 0 | 1.189 | 0.948 | 5 | 1.293 | 1.038 | 0 | 1.139 |
| ubuntu-22.04-2 | 1.046 | 4 | 1.259 | 1.047 | 4 | 1.212 | 0.997 | 1 | 1.217 | 1.058 | 1 | 1.276 |
| ubuntu-22.04-3 | 0.954 | 2 | 1.335 | 0.996 | 4 | 1.297 | 0.928 | 2 | 1.326 | 1.037 | 3 | 1.331 |
| ubuntu-24.04-1 | 0.957 | 2 | 1.259 | 0.852 | 0 | 1.099 | 0.852 | 0 | 1.076 | 1.036 | 0 | 1.129 |
| ubuntu-24.04-2 | 0.951 | 1 | 1.275 | 0.861 | 0 | 1.091 | 0.858 | 0 | 1.124 | 1.042 | 0 | 1.127 |
| ubuntu-24.04-3 | 0.943 | 0 | 1.192 | 0.872 | 1 | 1.201 | 0.873 | 0 | 1.193 | 1.038 | 2 | 1.317 |
| ubuntu-24.04-arm-1 | 0.925 | 0 | 1.142 | 0.933 | 0 | 1.149 | 0.925 | 0 | 1.138 | 1.028 | 0 | 1.162 |
| ubuntu-24.04-arm-2 | 0.925 | 0 | 1.152 | 0.935 | 0 | 1.147 | 0.928 | 0 | 1.143 | 1.027 | 0 | 1.159 |
| ubuntu-24.04-arm-3 | 0.920 | 0 | 1.137 | 0.929 | 0 | 1.126 | 0.923 | 0 | 1.133 | 1.031 | 0 | 1.151 |
| All ubuntu-22.04 | 0.998 | 7 | 1.335 | 1.007 | 8 | 1.297 | 0.957 | 8 | 1.326 | 1.044 | 4 | 1.331 |
| All ubuntu-24.04 | 0.950 | 3 | 1.275 | 0.861 | 1 | 1.201 | 0.861 | 0 | 1.193 | 1.039 | 2 | 1.317 |
| All ubuntu-24.04-arm | 0.924 | 0 | 1.152 | 0.932 | 0 | 1.149 | 0.926 | 0 | 1.143 | 1.029 | 0 | 1.162 |

- Clang 18 reads the nodes. On the three x86-64 machines with it (two EPYC 9V74
  and an EPYC 9V45) the nodes are worth what the flag is: 0.950 of Rust's time
  goes to 0.861.
- Clang 15 passes over them: its machine code is the same with and without. To
  have the loops aligned there, give it `-falign-loops=32`, which takes the mean
  from 0.998 to 0.957. The number of ratios over 1.2 does not fall with it (7 and
  8 of 324). Clang 16 and 17 were not tried.
- So on the machines with Clang 15 `plain` and `loops 32` are one code, timed
  twice in one program. Their means differ by 4 % on one of the three and by less
  than 2 % on the others, and single workloads by more. A difference of that size
  in these tables says nothing.
- On three Neoverse-N2 the nodes cost 1 %, and the flag nothing. The two do not
  give the same object. Which loops differ was not looked at.

## Arm

The same study on three Neoverse-N2 with Clang 18.1.3, run
[51021116680](https://github.com/apology-is-policy/villanelle/actions/runs/51021116680)
of the same day (`tables.py arm`, data in `arm/`). The slowest of the four places:

| Host | plain | over 1.2 | worst | loops 32 | over 1.2 | worst | loops 64 | over 1.2 | worst | rust | over 1.2 | worst |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ubuntu-24.04-arm-1 | 0.932 | 0 | 1.144 | 0.931 | 0 | 1.128 | 0.943 | 0 | 1.130 | 1.024 | 0 | 1.191 |
| ubuntu-24.04-arm-2 | 0.939 | 0 | 1.194 | 0.941 | 0 | 1.190 | 0.951 | 0 | 1.165 | 1.028 | 0 | 1.129 |
| ubuntu-24.04-arm-3 | 0.927 | 0 | 1.129 | 0.927 | 0 | 1.116 | 0.942 | 0 | 1.121 | 1.021 | 0 | 1.122 |
| All | 0.933 | 0 | 1.194 | 0.933 | 0 | 1.190 | 0.945 | 0 | 1.165 | 1.024 | 0 | 1.191 |

The place matters little there: the slowest is 2 to 4 % behind the fastest without
the alignment. It costs no time and gains none. The code of the sort goes from
5,844 to 6,408 bytes (10 %), and to 7,048 with 64.

## The kernels of phase 4

The sort is one program. Three kernels of the exit of phase 4 were timed the same
way: a search, a fold and a merge sort of small records, each with the loops where
LLVM leaves them (`none`), with every loop at a multiple of 32 (`all`) and with the
innermost loops alone (`inner`). Run
[51048011859](https://github.com/apology-is-policy/villanelle/actions/runs/51048011859)
of 22 December 2026, two EPYC 9V74 and two Neoverse-N2, Clang 18.1.3. The data is in
`kernels.csv`, and `kernels.py` writes the table. The first four columns of numbers
are times over those of `none`, as geometric means over the cases of the kernel:

| Machine | Kernel | all: mean place | slowest place | inner: mean place | slowest place | slowest over fastest: none | all | inner |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ubuntu-24.04-1 | first_match | 0.955 | 0.825 | 0.954 | 0.825 | 1.252 | 1.019 | 1.023 |
| ubuntu-24.04-1 | owned_fold | 0.993 | 0.950 | 0.991 | 0.949 | 1.081 | 1.026 | 1.025 |
| ubuntu-24.04-1 | stable_ordering | 0.989 | 0.944 | 0.991 | 0.933 | 1.142 | 1.068 | 1.043 |
| ubuntu-24.04-2 | first_match | 0.956 | 0.824 | 0.955 | 0.820 | 1.254 | 1.018 | 1.014 |
| ubuntu-24.04-2 | owned_fold | 0.991 | 0.949 | 0.990 | 0.948 | 1.083 | 1.028 | 1.026 |
| ubuntu-24.04-2 | stable_ordering | 0.975 | 0.936 | 0.975 | 0.924 | 1.137 | 1.069 | 1.041 |
| ubuntu-24.04-arm-1 | first_match | 1.040 | 1.041 | 1.040 | 1.040 | 1.014 | 1.015 | 1.014 |
| ubuntu-24.04-arm-1 | owned_fold | 1.018 | 1.011 | 1.020 | 1.010 | 1.025 | 1.009 | 1.006 |
| ubuntu-24.04-arm-1 | stable_ordering | 1.013 | 1.008 | 1.007 | 0.996 | 1.041 | 1.031 | 1.021 |
| ubuntu-24.04-arm-2 | first_match | 1.038 | 1.041 | 1.036 | 1.040 | 1.012 | 1.016 | 1.016 |
| ubuntu-24.04-arm-2 | owned_fold | 1.022 | 1.012 | 1.020 | 1.009 | 1.034 | 1.014 | 1.011 |
| ubuntu-24.04-arm-2 | stable_ordering | 1.009 | 0.996 | 1.005 | 0.988 | 1.058 | 1.035 | 1.027 |

- On x86-64 the alignment is worth 1 to 5 % at the mean place and 5 to 18 % at the
  slowest. The places of the search are 25 % apart without it and 2 % with it.
- On Arm it costs up to 4 % at the mean place, and the slowest place gains nothing
  but in one of six rows. The cost is that of short loops: a search that ends at its
  first element takes 12 to 17 % longer, since the padding is run through each time
  the loop is entered.
- The innermost loops alone do as well as all of them, within 1.3 %. All of them are
  what the study of the sort above has measured, and they stay.

So the wish is written for x86-64 and not for Arm.

Not measured: Apple silicon, other row types and other comparators.
