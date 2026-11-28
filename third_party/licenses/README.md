# Licences of code that Ledare translates

Some of Ledare's code translates another project's, mostly so that its figures
and words are the ones that the Python gave, to the bit (docs/decisions.md,
"Code that translates another project's code keeps its notice"). Each licence's
text is here once, as its project ships it:

- [CPython-LICENSE.txt](CPython-LICENSE.txt): CPython 3.12's LICENSE.txt, its
  history and terms, the PSF License Agreement among them: "Copyright (c) 2001
  Python Software Foundation; All Rights Reserved".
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
  that notice asks.
- [gdstk-LICENSE.txt](gdstk-LICENSE.txt): the Boost Software License 1.0, as
  gdstk 0.9.62's wheel ships it; its copyright, "Copyright 2020 Lucas Heitzmann
  Gabrielli", is in its source files.
- [rules_python-LICENSE.txt](rules_python-LICENSE.txt): the Apache License 2.0,
  as rules_python 1.7.0 ships it, which has no NOTICE file.
- [ngspice-COPYING.txt](ngspice-COPYING.txt): ngspice 47's COPYING, its Modified
  BSD licence, "Copyright 1985 - 2018, Regents of the University of California
  and others", among the licences of its parts.

Each file that translates one carries a notice at its head: its source, its
copyright and its licence. The PSF License Agreement (its section 3), the Apache
License (its section 4(b)) and Xerox's notice ask a derived work to say how it
differs from what it derives from, which the table says of each, and the
Apache-licensed and Xerox-noticed files say at their heads too.

## Translations

| File | Derived from | Licence | What the translation changed |
| -- | -- | -- | -- |
| ledare/layout/compat/python_hypot.rs | CPython 3.12, Modules/mathmodule.c: `math_hypot`, `vector_norm` | PSF | Rust of a slice of floats, in the C's two passes: the magnitudes and their greatest, then their norm. C's `frexp` and `ldexp` replaced by Rust of a double's bits (`frexp_exponent`, `power_of_two`); the C's macros and its argument parsing left out. |
| ledare/layout/compat/python_hash.rs | CPython 3.12, Objects/longobject.c: `long_hash`; Objects/tupleobject.c: `tuplehash`; Objects/setobject.c: `set_add_entry`, `set_insert_clean`, `set_table_resize` | PSF | Rust of 64-bit ints, bools and tuples of their hashes; a set's order (`set_order`) as an insertion-only table of keys whose hashes the caller gives, its probes, perturbation, growth and reinsertion as the C's, removal and its dummies left out; Python objects and their types left out. |
| ledare/signoff/matching/python_numbers.rs, `builtin_sum` | CPython 3.12, Python/bltinmodule.c: `builtin_sum_impl`, the float path | PSF | Rust of an iterator of floats, Neumaier's compensation added at the end where it is finite and not 0, and None of none, where Python's is the int 0; the int and object paths left out. |
| ledare/signoff/mos_capacitors/mos_capacitors.rs, `builtin_sum` | the same | PSF | The same, of a slice, and 0.0 of none. |
| ledare/signoff/symmetry/groups.rs, `builtin_sum` | the same | PSF | The same, of an iterator, and 0.0 of none. |
| ledare/spec/statistics.rs, `builtin_sum` | the same | PSF | The same, of a slice, and 0.0 of none. |
| ledare/spec/statistics.rs, `pairwise` | NumPy 1.26.4, numpy/core/src/umath/loops_utils.h.src: `pairwise_sum`, of doubles | BSD-3-Clause | Rust of a slice: fewer than eight in turn from -0.0, up to 128 in eight accumulators joined as a tree, more split at half rounded down to a multiple of eight; the C's strides and unrolling left out. |
| ledare/signoff/matching/matching_reading.rs, `fill` | CPython 3.12, Lib/textwrap.py: `TextWrapper._munge_whitespace`, `_split`, `_wrap_chunks`, `_handle_long_word`; "Copyright (C) 1999-2001 Gregory P. Ward", "Copyright (C) 2002, 2003 Python Software Foundation" | PSF | Rust of one fixed wrapping, 79 wide, its indents of two spaces and of four, hyphens not broken on, long words broken, `max_lines` and sentence endings left out. |
| ledare/signoff/numpy.rs | NumPy 1.26.4, numpy/core/src/umath/loops_utils.h.src: `pairwise_sum`; loops_minmax.dispatch.c.src: the AVX-512 max reduction (`simd_reduce_c_max_f64`); numpy/core/src/common/simd/avx512/math.h: `npyv_maxn_f64`, `npyv_reduce_maxn_f64` | BSD-3-Clause | Rust of a contiguous float64 array, the kernels' order of adds and of lanes kept, and which NaN of two each of the sum's adds keeps, as the compiled code's order of operands gives it (`joins`); their SIMD instructions as scalar operations of the same order. |
| ledare/signoff/python_sort.rs | CPython 3.12, Objects/listobject.c: `list_sort_impl`, `count_run`, `binarysort`, `gallop_left`, `gallop_right`, `merge_lo`, `merge_hi`, `merge_at`, `powerloop`, `found_new_run`, `merge_force_collapse`, `merge_compute_minrun` | PSF | Rust of a slice of items ordered by a `<` that the caller gives; the C's keys, their pre-sort type checks, its reversal for `reverse=True`, and the error paths of a comparison that raises or a list that the comparison mutates, left out. |
| ledare/signoff/electromigration/worst.rs, `size_to_string` | NumPy 1.26.4, numpy/core/\_exceptions.py: `_size_to_string` | BSD-3-Clause | Rust of a count of bytes, Python's `{:#.3g}` written out for its three significant figures. |
| ledare/signoff/electromigration/figures.rs, `fsum` | CPython 3.12, Modules/mathmodule.c: `math_fsum` | PSF | Rust of a slice of finite doubles, where CPython takes any iterable of numbers, its sum of infinities and NaNs left out; the partials and the round-half-even fix-up as the C's; None where a sum of partials overflows, where CPython raises OverflowError for an intermediate overflow or rounds the total to an infinity, so that the caller compares in integers. |
| ledare/layout/routing/lowering/testing/py_random.rs | CPython 3.12, Modules/\_randommodule.c: MT19937's `init_genrand`, `init_by_array`, `genrand_uint32`, `genrand_res53`, and `random_seed` of an int, `getrandbits`; Lib/random.py: `randrange`, `randint`, `_randbelow_with_getrandbits` | MT19937's; PSF | Rust of a seed below 2^32 and of ranges of i64, computed in i128 as Python's ints compute them; testonly. |
| ledare/layout/rows/fixtures_tests.rs, `PyRandom` | The same, and Lib/random.py's `seed` of a str, version 2, by its SHA-512, and `choice` | MT19937's; PSF | Rust of a str seed and of draws of up to 32 bits; testonly. |
| ledare/layout/model/cell_gds_externals.rs, `references` | gdstk 0.9.62, src/reference.cpp: `Reference::to_gds`, its test of whether an array's vectors lie along the placed cell's axes | BSL-1.0 | Rust of the crate `gds`'s AREF, of its three points; where its vectors lie along the axes the other way round, its columns and rows kept as the file has them, where gdstk swapped them, for the same placements; the placements of an array that lies along neither written each an SREF, as gdstk wrote them, within a budget of bytes. |
| ledare/signoff/sparse/lu.rs, `column_tree`, `postorder` | SuperLU's SRC/sp_coletree.c, as SciPy 1.16.1 ships it: `sp_coletree`, `TreePostorder`, `nr_etdfs` | SuperLU's BSD; Xerox's notice | Rust of a column order of a matrix whose columns hold both triangles, its arrays reserved fallibly; the disjoint sets' path halving as a loop, the postorder's walk on a stack of its own. |
| ledare/signoff/python_runfiles.rs, `manifest`, `linked`, `mapping`, `rlocation` | rules_python 1.7.0, python/runfiles/runfiles.py: `_ManifestBased._LoadRunfiles` and `RlocationChecked`, `_RepositoryMapping`, `Runfiles.Create` and `Rlocation` | Apache-2.0 | Rust of a path's bytes; the manifest's lines decoded a chunk at a time as `io.TextIOWrapper` decodes them, with CPython's errors; the repository mapping of the main repository's source alone, as every caller is the main repository's. |
| ledare/signoff/python_runfiles.rs, `normpath`, `temporary_directory`, `mkdtemp` | CPython 3.12, Lib/posixpath.py: `normpath`, `abspath`; Lib/tempfile.py: `_candidate_tempdir_list`, `_get_default_tempdir`, `mkdtemp` | PSF | Rust of a path's bytes; the names drawn from the standard library's randomly seeded hasher, not `random.Random`; Windows' places and a `dir`, `prefix` and `suffix` of the caller's left out. |
| ledare/signoff/reading_tests/command.rs, `parse`, `usage` | CPython 3.12.12, Lib/argparse.py: `_parse_known_args`, `_parse_optional`, `_get_option_tuples`, `_SubParsersAction.__call__`, `HelpFormatter._format_usage` | PSF | Rust of reading.py's parsers alone, of options of one value, stored or appended, and one command, its subparser's; mutually exclusive groups, types, choices but the command's, and the help that `-h` prints left out, `-h` refused. |
| ledare/signoff/reading_tests/program.rs, `Stdout` | CPython 3.12.12, Modules/\_io/textio.c: `_io_TextIOWrapper_write_impl`, `_textiowrapper_writeflush`, `_io_TextIOWrapper_flush_impl`; Modules/\_io/bufferedio.c: `_io__Buffered_write_impl`, `_bufferedwriter_flush_unlocked`, `_bufferedwriter_raw_write`; Python/pythonrun.c: `flush_io`; Python/pylifecycle.c: `flush_std_files` | PSF | Rust of `sys.stdout`'s writes of UTF-8 bytes to a descriptor, of the wrapper's pending bytes and its chunk, the buffer of the descriptor's block size, line buffering and `write_through`; seeking, reading, encodings and non-blocking descriptors left out; a write of no bytes that takes none of a buffer's refused, where CPython would write again forever. |
| ledare/signoff/answers_tests/drc.rs, `copytree_into`, `copy2`, `copyfile`, `fastcopy_sendfile`, `copystat`, `copyxattr` | CPython 3.12.12, Lib/shutil.py: `copytree`, `_copytree`, `copy2`, `copyfile`, `_fastcopy_sendfile`, `_samefile`, `_stat`, `copystat`, `_copyxattr` | PSF | Rust of `copytree(src, dst, dirs_exist_ok=True)` of `copy2`, following links, on Linux: `os.scandir`'s entries and their kept stats as `DirEntry`'s, and the errors' reprs; the bytes sent by sendfile(2), given up where `_fastcopy_sendfile` gives up, then copied by `std::io::copy` as `copyfileobj` copies them, a failure there in its errno's words; `ignore`, `symlinks`, other copy functions, Windows' and macOS's paths left out. |
| tools/ngspice/cards.c, `main`'s start of the front end | ngspice 47, src/main.c: `ivars`, the `cp_in`, `cp_out` and `cp_err` streams, `SIMinit`, `cp_program`; "Copyright 1990 Regents of the University of California" | ngspice's Modified BSD | An excerpt: its other steps left out, and `SIMinit`'s failure returned as a status rather than shutting down. |

## Not translations

These give another project's results by a method of their own, or hold data that
a test generates from the interpreter, and translate none of its code:

- ledare/python_format_float.rs: a float's `repr`, the shortest digits that read
  back, as CPython's `_Py_dg_dtoa` gives them, by Rust's own conversion, laid
  out by the rules of pystrtod.c's `format_float_short`, written anew.
- ledare/python_float.rs: Python's `float()` of a str, by the rules of
  `PyFloat_FromString`, written anew, its number read by Rust's own exact
  decimal parse.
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
- ledare/layout/compat/python_words.rs, ledare/python_printable.rs and
  ledare/unicode_digits.rs: Unicode tables of Python 3.12's, which a test holds
  to the interpreter's `unicodedata`.
