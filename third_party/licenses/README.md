<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Licences of code that Ledare translates

Some of Ledare's code translates another project's, mostly so that its figures
and words are the ones that the Python gave, to the bit (docs/decisions.md,
"Code that translates another project's code keeps its notice"). Each licence's
text is here once, as its project ships it:

- [CPython-LICENSE.txt](CPython-LICENSE.txt): CPython 3.12.12's LICENSE,
  including the PSF License Agreement and its full notice for 2001 through 2023.
- [MT19937-LICENSE.txt](MT19937-LICENSE.txt): the Mersenne Twister's BSD-style
  notice, "Copyright (C) 1997 - 2002, Makoto Matsumoto and Takuji Nishimura",
  its lines as CPython 3.12.12's Modules/\_randommodule.c carries them.
- [NumPy-LICENSE.txt](NumPy-LICENSE.txt): NumPy 1.26.4's BSD-3-Clause licence,
  "Copyright (c) 2005-2023, NumPy Developers", without the notices of the
  libraries that its wheels bundle, which Ledare translates none of.
- [SuperLU-License.txt](SuperLU-License.txt): SuperLU's BSD licence, "Copyright
  (c) 2003, The Regents of the University of California, through Lawrence
  Berkeley National Laboratory", as SciPy 1.16.1 ships it. Xerox's notice, which
  its file also carries, is at the head of the one file that translates it, as
  that notice asks. [SuperLU-Xerox-License.txt](SuperLU-Xerox-License.txt) makes
  the same notice available to Bazel's reports as `LicenseRef-SuperLU-Xerox`.
- [gdstk-LICENSE.txt](gdstk-LICENSE.txt): the Boost Software License 1.0, as
  gdstk 0.9.62's wheel ships it; its copyright, "Copyright 2020 Lucas Heitzmann
  Gabrielli", is in its source files.
- [rules_python-LICENSE.txt](rules_python-LICENSE.txt): the Apache License 2.0,
  as rules_python 1.7.0 ships it, which has no NOTICE file.
- [ngspice-COPYING.txt](ngspice-COPYING.txt): ngspice 47's COPYING, its Modified
  BSD licence, "Copyright 1985 - 2018, Regents of the University of California
  and others", among the licences of its parts.
- [Tcl-LICENSE.txt](Tcl-LICENSE.txt): Tcl 8.6.18's verbatim `license.terms`, for
  upstream compile probes adapted by the
  [Bazel overlay](../tcl/tcl.BUILD.bazel).

The Rust translations live under `third_party` in packages named for their
upstream projects. The source headers name the upstream code and copyright and
carry an SPDX identifier. Their Bazel targets carry package metadata that points
to its upstream licence text. The PSF License Agreement (its section 3), the
Apache License (its section 4(b)) and Xerox's notice ask a derived work to say
how it differs from what it derives from, which the table says of each, and the
Apache-licensed and Xerox-noticed files say at their heads too.

## SPDX annotations

Lumiary-owned files written for this repository use Apache-2.0, including the
tests, build files and documentation. Translations and patches use the licenses
of their upstream sources.

Patches carry the upstream and local SPDX attributions before the first diff.
OR-Tools' patch context comes from its
[Apache-2.0 source](https://github.com/google/or-tools/tree/0ea2bb6cf).
Arborium's shared build script comes from its dual-licensed
[build script template](https://github.com/bearcove/arborium/blob/v2.18.2/xtask/templates/build.stpl.rs).
The Starlark query uses the MIT identifier from the
[published crate](https://crates.io/crates/arborium-starlark/2.18.2).

Generated Cargo lockfiles and the verbatim license texts listed above are exempt
from per-file SPDX annotations. Each dependency's licensing information comes
from that dependency.

## Translations

| File | Derived from | Licence | What the translation changed |
| -- | -- | -- | -- |
| [cpython/portable_hypot.rs](../cpython/portable_hypot.rs) | CPython 3.12, Modules/mathmodule.c: `math_hypot`, `vector_norm` | PSF | Rust of a slice of floats, in the C's two passes: the magnitudes and their greatest, then their norm. C's `frexp` and `ldexp` replaced by Rust of a double's bits (`frexp_exponent`, `power_of_two`); the C's macros and its argument parsing left out. |
| [cpython/python_hash.rs](../cpython/python_hash.rs) | CPython 3.12, Objects/longobject.c: `long_hash`; Objects/tupleobject.c: `tuplehash` | PSF | Rust of 64-bit ints, bools and tuples of their hashes; Python objects and their types left out. |
| [cpython/math.rs](../cpython/math.rs), `builtin_sum` | CPython 3.12, Python/bltinmodule.c: `builtin_sum_impl`, the float path | PSF | Rust of an iterator of floats. Neumaier's compensation is added where finite and nonzero. Matching uses None for an empty iterator. Extraction, MOS capacitors, symmetry and statistics use zero. |
| [numpy/statistics.rs](../numpy/statistics.rs), `pairwise` | NumPy 1.26.4, numpy/core/src/umath/loops_utils.h.src: `pairwise_sum`, of doubles | BSD-3-Clause | Rust of a slice: fewer than eight in turn from -0.0, up to 128 in eight accumulators joined as a tree, more split at half rounded down to a multiple of eight; the C's strides and unrolling left out. |
| [cpython/textwrap.rs](../cpython/textwrap.rs), `fill` | CPython 3.12, Lib/textwrap.py: `TextWrapper._munge_whitespace`, `_split`, `_wrap_chunks`, `_handle_long_word`; "Copyright (C) 1999-2001 Gregory P. Ward", "Copyright (C) 2002, 2003 Python Software Foundation" | PSF | Rust of one fixed wrapping, 79 wide, its indents of two spaces and of four, hyphens not broken on, long words broken, `max_lines` and sentence endings left out. |
| [numpy/numpy.rs](../numpy/numpy.rs) | NumPy 1.26.4, numpy/core/src/umath/loops_utils.h.src: `pairwise_sum`; loops_minmax.dispatch.c.src: the AVX-512 max reduction (`simd_reduce_c_max_f64`); numpy/core/src/common/simd/avx512/math.h: `npyv_maxn_f64`, `npyv_reduce_maxn_f64` | BSD-3-Clause | Rust of a contiguous float64 array, the kernels' order of adds and of lanes kept, and which NaN of two each of the sum's adds keeps, as the compiled code's order of operands gives it (`joins`); their SIMD instructions as scalar operations of the same order. |
| [cpython/python_sort.rs](../cpython/python_sort.rs) | CPython 3.12, Objects/listobject.c: `list_sort_impl`, `count_run`, `binarysort`, `gallop_left`, `gallop_right`, `merge_lo`, `merge_hi`, `merge_at`, `powerloop`, `found_new_run`, `merge_force_collapse`, `merge_compute_minrun` | PSF | Rust of a slice of items ordered by a `<` that the caller gives; the C's keys, their pre-sort type checks, its reversal for `reverse=True`, and the error paths of a comparison that raises or a list that the comparison mutates, left out. |
| [numpy/size.rs](../numpy/size.rs), `size_to_string` | NumPy 1.26.4, numpy/core/\_exceptions.py: `_size_to_string` | BSD-3-Clause | Rust of a count of bytes, Python's `{:#.3g}` written out for its three significant figures. |
| [cpython/math.rs](../cpython/math.rs), `fsum` | CPython 3.12, Modules/mathmodule.c: `math_fsum` | PSF | Rust of a slice of finite doubles, where CPython takes any iterable of numbers, its sum of infinities and NaNs left out; the partials and the round-half-even fix-up as the C's; None where a sum of partials overflows, where CPython raises OverflowError for an intermediate overflow or rounds the total to an infinity, so that the caller compares in integers. |
| [cpython/py_random.rs](../cpython/py_random.rs) | CPython 3.12, Modules/\_randommodule.c: MT19937's `init_genrand`, `init_by_array`, `genrand_uint32`, `genrand_res53`, and `random_seed` of an int, `getrandbits`; Lib/random.py: `randrange`, `randint`, `_randbelow_with_getrandbits` | MT19937's; PSF | Rust of a seed below 2^32 and of ranges of i64, computed in i128 as Python's ints compute them; testonly. |
| [cpython/rows_random.rs](../cpython/rows_random.rs), `PyRandom` | The same, and Lib/random.py's `seed` of a str, version 2, by its SHA-512, and `choice` | MT19937's; PSF | Rust of a str seed and of draws of up to 32 bits; testonly. |
| [gdstk/repetition.rs](../gdstk/repetition.rs), `Repetition` | gdstk 0.9.62, src/reference.cpp: `Reference::to_gds` array-axis test, and src/library.cpp: `read_gds` AREF interpretation | BSL-1.0 | Rust of a GDS array's three points. Fill reads them as gdstk did before checking the round trip. Externals use the file's vectors and preserve row and column order for arrays that keep their placements, otherwise emitting individual references. |
| [gdstk/gdsii.rs](../gdstk/gdsii.rs) | gdstk 0.9.62, src/gdsii.cpp: `gdsii_real_to_double`, `gdsii_real_from_double` | BSL-1.0 | Rust of the floating-point conversions to and from eight GDS bytes. Extraction checks the exponent range on write. Fill uses the original Rust cast and byte mask. |
| [superlu/column_order.rs](../superlu/column_order.rs), `column_tree`, `postorder` | SuperLU's SRC/sp_coletree.c, as SciPy 1.16.1 ships it: `sp_coletree`, `TreePostorder`, `nr_etdfs` | SuperLU's BSD; Xerox's notice | Rust of a column order of a matrix whose columns hold both triangles, its arrays reserved fallibly; the disjoint sets' path halving as a loop, the postorder's walk on a stack of its own. |
| [cpython/shutil.rs](../cpython/shutil.rs), `copytree_into`, `copy2`, `copyfile`, `fastcopy_sendfile`, `copystat`, `copyxattr` | CPython 3.12.12, Lib/shutil.py: `copytree`, `_copytree`, `copy2`, `copyfile`, `_fastcopy_sendfile`, `_samefile`, `_stat`, `copystat`, `_copyxattr` | PSF | Rust of `copytree(src, dst, dirs_exist_ok=True)` of `copy2`, following links, on Linux and macOS: `os.scandir`'s entries and their kept stats, with errors formatted using Rust's display and debug formatting; the bytes sent by sendfile(2), given up where `_fastcopy_sendfile` gives up, or fcopyfile(3) on macOS. Falls back to `std::io::copy` and copies file flags on macOS. The report-copy entry point reads and writes the whole file; `ignore`, `symlinks`, other copy functions, and Windows' paths left out. |
| third_party/ngspice/cards.c, `main`'s start of the front end | ngspice 47, src/main.c: `ivars`, the `cp_in`, `cp_out` and `cp_err` streams, `SIMinit`, `cp_program`; "Copyright 1990 Regents of the University of California" | ngspice's Modified BSD | An excerpt: its other steps left out, and `SIMinit`'s failure returned as a status rather than shutting down. |

## Not translations

These give another project's results by a method of their own, or hold data that
a test generates from the interpreter, and translate none of its code:

- [cpython/py_random_tests.rs](../cpython/py_random_tests.rs) and
  [cpython/python_hash_tests.rs](../cpython/python_hash_tests.rs) exercise the
  Rust ports with locally constructed cases. Their expected values come from
  CPython's random draws and hashes. The random tests also derive the draw order
  from the MT19937 recurrence.
- [cpython/shutil_tests.rs](../cpython/shutil_tests.rs) exercises the Rust
  port's diagnostics, copied bytes and sendfile offsets. The expectations for
  sendfile failures come from a local probe of CPython 3.12.12's copy behavior.
- ledare/python_format_float.rs: a float's `repr`, the shortest digits that read
  back, as CPython's `_Py_dg_dtoa` gives them, by Rust's own conversion, laid
  out by the rules of pystrtod.c's `format_float_short`, written anew.
- ledare/python_float.rs: CPython's `float()` grammar with ASCII digits only, by
  the rules of `PyFloat_FromString`, written anew, its number read by Rust's own
  exact decimal parse.
- ledare/signoff/table/python_round.rs: Python's `round` of a float to a place,
  by the rules of floatobject.c's `float___round___impl` and `double_round`,
  written anew, its exact decimal written and its rounded one read by Rust's own
  conversions.
- ledare/layout/model/cornered.rs: where one net's merged metal meets itself
  corner to corner, as KLayout's width and space checks find it, which the DRC
  decks run, by the checks' geometry in exact integer arithmetic, written anew
  from what they find, none of KLayout's source read; held to KLayout's recorded
  answers but where KLayout's arithmetic parts from the exact, each such case
  named in its tests.
- ledare/python_printable.rs: Unicode table of Python 3.12's, which a test holds
  to the interpreter's `unicodedata`.
- ledare/sim/compile/mismatch.rs, `normal_inv_cdf`: the standard normal quantile
  function written anew in pure Rust from the published three-region minimax
  rational-approximation method and `PPND16` coefficient tables of Michael J.
  Wichura, "Algorithm AS 241: The Percentage Points of the Normal Distribution,"
  *Applied Statistics* 37(3), 1988, pp. 477–484; none of the paper's printed
  Fortran listing or CPython's `statistics.NormalDist.inv_cdf` translated.
- ledare/sim/compile/mismatch.rs, `exact_sum`: correctly rounded floating-point
  summation written anew in pure Rust from the published adaptive floating-point
  expansion algorithms (`Two-Sum`, `Grow-Expansion`, `Compress`) of Jonathan R.
  Shewchuk, "Adaptive Precision Floating-Point Arithmetic and Fast Robust
  Geometric Predicates," *Discrete & Computational Geometry* 18(3), 1997, pp.
  305–363, with exact IEEE-754 round-to-nearest-even extraction; none of
  CPython's `math_fsum` translated.
- ledare/signoff/measure/symmetry_plan.rs, `text`: a file's text as CPython's
  `Path.read_text` reads it, UTF-8 with its universal newlines, and the words of
  its `UnicodeDecodeError`, written anew from what the codec is observed to
  give; none of CPython's source translated. Its plan's maps are written in
  upb's order by upb_maps.rs (below).
- ledare/signoff/measure/extract.rs, `interpolated`, `sign` and
  `python_complex`: NumPy's `interp` at a period's start, written anew from the
  definition of linear interpolation in point-slope form, its cases at a sample,
  at repeated times and at infinite or NaN samples from what `interp` is
  observed to give; NumPy's `sign`, from its definition; and a complex sample as
  rawfile.py's `re + 1j * im` builds it, by the textbook complex product; none
  of NumPy's source translated.
- ledare/signoff/measure/upb_maps.rs: the order in which protobuf's Python (upb)
  writes a map's string keys when it serializes deterministically, by their
  bytes but a key that extends another before it, written anew from what upb is
  observed to write in the pools' plans of the build, which a test holds a
  Python-written state to, with protobuf's wire format; none of upb's source
  translated.
