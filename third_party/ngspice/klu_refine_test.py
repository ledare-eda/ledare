# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression tests for klu_refine.patch (v6, DC-only KLU refinement).

Verifies the setup-time 14-device scope check (with RF port voltage source
exclusion), compensated Knuth TwoSum accumulation for every matrix write of
every in-scope device loader, deferred double-double branch accumulation for
handled linear conductances, branch-wise double-double residual evaluation,
KLU-preconditioned restarted GMRES with strict residual-improvement acceptance,
the single same-mode no-replay stock-compatibility fallback (`fb_sing`,
`fb_nonfin`), and the opt-in nonlinear KCL/KVL convergence guard
(`klu_refine_kcl=off|on`) under `.options klu`:

1. Linear floating chains (`1 mOhm` to `100 Ohm` and five `1 mOhm` wires in
   series, exact answer `3.3 V`): `apply` recovers `3.3 V` to `1e-10 V` with
   zero stderr output by default; `off` matches the default and emits no
   diagnostics; `klu_refine_debug` emits one per-`NIiter` summary line
   including `kcl=off|on`.
2. Floating resistor meshes (`10x10` at `1 mOhm`, `30x30` at `10 mOhm` and
   `1 Ohm`, exact corner voltage `2.64 V`): `apply` recovers `2.64 V` to
   `1e-10 V`.
3. Setup-time device-type scope check:
   - Off-list devices (`Switch`, `CSwitch`, `Mos1`, `VDMOS`, `BJT`, XSPICE
     `gain`, and RF port `Vsource:port`): `apply` produces byte-identical
     binary `.raw` output to `off`, emits zero stderr without debug, and logs
     `klu_refine: scope=off reason=<name>` once per circuit lifetime across
     repeated `op` calls under `klu_refine_debug`.
   - Unused off-list `.model` cards do not disable scope.
   - A deck instantiating all 14 examined device types stays in scope.
4. Review counterexamples, exact operator accumulation, and v3/v4/v5 decks:
   - `cancel.cir`: cancelling `+-1 nOhm` resistors on a `1 V` rail (`-1 nA`).
   - `order-active.cir`: netlist-order-invariant `2^-30 Ohm` + `-2^30 S` VCCS.
   - Earlier switch decks (`switch.cir`, `csw.cir`, `switchdiode.cir`,
     `overflow.cir`, `mixed.cir`, `mixed_with_1ohm`): out of scope under the
     14-device list, matching `off` byte-for-byte in binary `.raw` with
     `scope=off`.
   - In-scope resistor equivalents (`overflow_res.cir` at `1e306 V`,
     `mixed_res.cir` with `ASRC + DIO + RES` now recovering the exact `-1.0 V`
     where stock gives `-1.5 V`, and `inplace_twosum` recovering `1.0 V`).
   - `dd.cir`, `exact.cir`, `alias.cir`, `hole.cir`, `parity.cir`: v3 review
     decks exercising three-scale double-double cancellation, aliased self/
     controlled stamps with multiplied temperature-dependent resistors,
     entry-less node rejection preserved under `apply`, and default-off binary
     raw parity.
   - `dd-range.cir` and `device-parity.cir`: v4 review decks documenting
     double-double's 106-bit range limit across a 180-bit span and verifying
     default-off binary `.raw` parity across BSIM4v5 (`rbodyMod=1`), BSIM4v6,
     and Diode DC sweeps.
   - `newwrong.cir`, `wrong-answer.cir`, `newsingular.cir`: active VCCS +
     resistor cancellation cases (exact `1.0 V`).
5. Single same-mode no-replay stock-compatibility fallback (`fb_sing`,
   `fb_nonfin`) built purely from the 14 examined devices:
   - `BSIM4v5 ic=1,3,0` iter-1 `MODEINITJCT` `fb_sing` fallback redo,
     repeating iter 1 on stock with unchanged `CKTmode`, `iterno`, and
     `CKTrhsOld` to match `off` to solver tolerance with `totiter =
     off_totiter + 1`.
   - Continuation-call (`dc` sweep) iter-1 `fb_sing` fallback redo, proving
     point 2 still takes two stock solves (`iters == 2`) instead of
     prematurely converging in one.
   - Stock-compatibility singular fallback (`fb_sing > 0`) on the inconsistent
     `0*x = 1e-15` equation (linear and with a nonlinear diode).
   - List-only iter-3 non-finite solve fallback (`fb_nonfin > 0`) via `ASRC` +
     cancelling `+-2^53` `VCCS` triggering KLU's 1x1 `klu_refactor` zero-pivot
     path.
6. Compensated device-write regressions (v5 review decks):
   - 6.7% deck (`B1 = 512 S`, self-shorted `DX` at `gd = 256 + 2^-44 S`, `R2`,
     `G1`): `apply` (`kcl=off` and `kcl=on`) recovers the exact `-1.0 V`.
   - 33% deck (`B1 = 2048 S`, self-shorted `DX` at `gd = 1024 + 2^-42 S`,
     `R2`, `G1`): `apply` (`kcl=off` and `kcl=on`) recovers the exact `-1.0 V`.
   - `selfshort_xfirst` deck (negative-`m` self-shorted `DX`, `B1 = -512 S`,
     kept-apart `DW` `rs = 2^-10`, `G1`, `R2`): `apply` (`kcl=off` and
     `kcl=on`) recovers the exact `-1.0 V`.
   - Outside-`CKTload` guard (`in_load == 0`): `.dc` resistor sweep and `.sens`
     run cleanly under `apply` and match `off` to solver tolerance.
7. Reachable PDK device-internal ohmic deferrals with zero external wire
   resistors (`dioload.c`, `b4v6ld.c`, `b4v5ld.c` `rbodyMod=1`).
8. Independent two-PMOS grid (`nrd in {0, 0.2}`, 5 wires `1 mOhm..1 kOhm`):
   verifies `off` aborts on 12 of 14 cases while `apply` solves all 14 to the
   stock forced-source bisection reference.
9. DC-only isolation: `tran` refines only `tranop`, `tran ... uic` emits zero
   debug lines and matches `off` verbatim, and `ac` small-signal loads are
   untouched.
10. Nonlinear KCL/KVL guard (`klu_refine_kcl=off|on`): `diode.cir`, `rail.cir`,
    hermetic BSIM4v5 non-root trap at `reltol=1e-3`, and `nonfinite_kcl.cir`.
11. `dc` sweep, `.nodeset`, `.ic`, `rshunt`, `gshunt`, `VCCS`, inductor,
    runtime toggling & re-source state isolation, the error message for an
    unknown value of `klu_refine` or `klu_refine_kcl` (ngspice keeps the
    previous value and carries on), and SPARSE pass-through.

12. Known limit (v6 review): the right-hand side is still summed in binary64,
    so `apply` returns `-2^-9 * 8/9 V` on a deck where `off` returns the exact
    `-2^-9 V`.

13. Known limit (review of the adopted PR): rounding can make the matrix that
    KLU factors singular where the exact one is not; `apply` then falls back to
    stock and returns stock's `0.625 V` for an exact `1 V`.

No test depends on PDK files. The tests have been run on Linux x86_64 and on
macOS arm64; on arm64 the `rshunt` case passes only where ngspice's front end
keeps `rshunt=1e12` a real.

A deck's numbers must read as the same double whether or not the compiler fuses
the multiply and the add of ngspice's digit-by-digit reading. Clang fuses them
on arm64 and cannot for baseline x86-64, which has no fused multiply-add, so a
long literal, such as 2^-39 written in 20 digits, read an ulp or a few apart on
the two and the last-bit constructions below failed on arm64. Two of ngspice's
readers take these decks' numbers. `INPevaluate` accumulates every digit into
one significand, `mantis = 10 * mantis + *here - '0'`. While the digits,
without the point, make a number below 2^53, the multiply is exact and fusing
it changes nothing, so a value that `INPevaluate` reads then reads alike on the
two (though not always as its digits' number: the add of the character's code
can round). Each longer literal below was checked to read alike. That rule is
`INPevaluate`'s alone. The front end's `get_decimal_number`, which reads a
`let` or an `option` in a `.control` block, for example, adds the fraction with
a multiply of its own, `val += numerator * pow(10, -n)`, which fusing can
change for as short a number as 3.28. The line does not tell the reader: a `dc`
command in a `.control` block hands its numbers to `INPevaluate`. Nothing here
checks a deck's numbers, and a number that reads apart fails a test only where
an assertion feels it, so run the test on both platforms when a deck's numbers
change.
"""

from __future__ import annotations

import math
import os
import re
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

from python.runfiles import runfiles

_KV_RE = re.compile(r"([a-zA-Z0-9_]+)=([^\s]+)")
# What `dosim` (frontend/runcoms.c) writes to ngspice's error stream, one line
# per analysis (`op`, `dc`, `tran`, `ac`, `sens`), where the analysis failed.
_ABORTED_ANALYSIS_RE = re.compile(r"^\S+ simulation\(s\) aborted$", re.MULTILINE)
# Its other lines for an analysis that did not complete, and `com_resume`'s,
# which have no analysis before them: none is an abort, and no deck here
# pauses, resumes or runs an analysis that has no job.
_UNFINISHED_ANALYSIS_RE = re.compile(
    r"^(?:\S+ )?simulation (?:not started|interrupted|aborted)$", re.MULTILINE
)
# The files that a deck's `.control` block asks for.
_PRINT_TARGET_RE = re.compile(r"^print\b[^\n>]*>\s*\./(\S+\.txt)\s*$", re.MULTILINE)
_WRITE_TARGET_RE = re.compile(r"^write\s+(?:\./)?(\S+\.raw)\s*$", re.MULTILINE)
_RAW_DATE_RE = re.compile(rb"^Date:[^\n]*\n", re.MULTILINE)
_TOTITER_RE = re.compile(r"Total iterations\s*=\s*(\d+)")
# The second line of the header that `print` writes above each group of
# columns of a table (frontend/postcoms.c com_print): the plot's name, which
# may be blank, two spaces and the plot's date, which misc_time.c datestring()
# takes from the wall clock in asctime's form with a second space before the
# year, followed by a rule.
_PRINT_DATE_RE = re.compile(
    r"^([^\n]*  )"
    r"[A-Z][a-z]{2} [A-Z][a-z]{2} [ \d]\d \d\d:\d\d:\d\d  \d{4}\n(?=-+\n)",
    re.MULTILINE,
)


def _normalize_raw(data: bytes) -> bytes:
    """Normalize only the ASCII Date header line of an ngspice binary raw file."""
    marker = data.find(b"\nBinary:\n")
    if marker < 0:
        marker = data.find(b"\nValues:\n")
    if marker < 0:
        return _RAW_DATE_RE.sub(b"Date: <normalized>\n", data, count=1)
    header = _RAW_DATE_RE.sub(b"Date: <normalized>\n", data[:marker], count=1)
    return header + data[marker:]


def _normalize_print(text: str) -> str:
    """Normalize only the date in each header of an ngspice `print` table.

    A `print` of vectors of one point writes `name = value` lines and no
    header. A table repeats the header, date included, above each group of
    columns that its width holds.
    """
    return _PRINT_DATE_RE.sub(r"\1<normalized>\n", text)


# What ngspice writes to its error stream about the host's memory, which is
# the host's to say and not the deck's. Its resident size and free memory as
# `fprintmem` prints them (frontend/resource.c).
_MEMORY = r"(?: *\d+\.\d{3} MB|\d+\.\d{3} kB|\d+ bytes)"
_HOST_MEMORY_RES = (
    # `ft_ckspace`, at startup and as commands run, where the process nears
    # the host's free memory. It may follow a line that has no end yet.
    re.compile(
        r"(^)?Warning - approaching max data size: "
        rf"current size = {_MEMORY}, limit = {_MEMORY}\n",
        re.MULTILINE,
    ),
    # `OUTpBeginPlot`, before an analysis whose estimated data exceed the
    # host's free memory, zero where the query fails (frontend/outitf.c).
    re.compile(
        r"\nWarning: memory required \([^\n()]*B\), made of\n"
        r"       \d+ nodes and approximately [^\n]* time steps,\n"
        r"       is more than the DRAM memory available \([^\n()]*B\)!\n"
        r"       Swapping data to SSD may slow down the simulation\.\n"
    ),
    # The query itself where Linux's /proc/meminfo can't be opened
    # (frontend/get_avail_mem_size.c, get_phys_mem_size.c).
    re.compile(r"^fopen\(\"/proc/meminfo\"\): [^\n]*\n", re.MULTILINE),
)


def _without_host_memory_diagnostics(stderr: str) -> str:
    """ngspice's error stream without what it says of the host's memory.

    Each piece taken out is written to the test's own error stream, so that
    the log keeps it. A warning that follows a line with no end leaves that
    line its end.
    """

    def taken(match: re.Match[str]) -> str:
        sys.stderr.write(f"ngspice (not compared): {match.group(0).strip()}\n")
        ends_a_line = match.re is _HOST_MEMORY_RES[0] and match.group(1) is None
        return "\n" if ends_a_line and match.start() > 0 else ""

    for pattern in _HOST_MEMORY_RES:
        stderr = pattern.sub(taken, stderr)
    return stderr


def _aborted_analyses(stderr: str) -> int:
    """How many analyses ngspice reports as aborted.

    In batch mode with a `.control` block, a failed analysis does not change
    ngspice's exit status, which stays 0. `dosim` (frontend/runcoms.c) runs
    every `op`, `dc`, `tran`, `ac` and `sens` command through `if_run`, then
    writes to the error stream, once per analysis that failed,
    "<analysis> simulation(s) aborted". A command that follows goes on
    regardless and leaves a `print` redirect empty, or a `write` without a
    file.
    """
    return len(_ABORTED_ANALYSIS_RE.findall(stderr))


def _run_ngspice_with_raw(
    deck: str,
    extra_files: dict[str, str] | None = None,
    *,
    aborts: int | tuple[int, ...] = 0,
) -> tuple[subprocess.CompletedProcess[str], dict[str, str], dict[str, bytes]]:
    """Run ngspice on a deck and hold it to how many of its analyses abort.

    The count of "<analysis> simulation(s) aborted" lines on ngspice's error
    stream must be `aborts`: none unless the caller says so, `aborts=n` for a
    run that is expected to abort exactly n analyses (a stock
    `klu_refine=off` run of a deck that is singular, say), or a tuple of the
    counts that are allowed where the caller reads the count for itself
    (`_aborted_analyses`) and holds a total over several runs. A line that
    says an analysis was interrupted or not started fails every run. Where no
    analysis aborted, each `print ... > ./name.txt` and `write name.raw` of
    the deck must have left a file that is not empty.

    That is all this checks: the lines that ngspice wrote and the files that
    exist. It does not show that every command of the deck ran, nor that a
    file holds the analysis that the deck meant it to: a command that fails
    without such a line leaves an earlier analysis's plot to the `print` or
    `write` that follows.
    """
    files = runfiles.Create()
    assert files is not None
    ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
    assert ngspice is not None
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        (directory / "deck.cir").write_text(deck)
        if extra_files:
            for name, content in extra_files.items():
                (directory / name).write_text(content)
        ran = subprocess.run(
            [ngspice, "-b", "deck.cir"],
            cwd=directory,
            env={
                **files.EnvVars(),
                "HOME": str(directory),
                "PATH": "/usr/bin:/bin",
            },
            capture_output=True,
            text=True,
            check=False,
        )
        ran.stderr = _without_host_memory_diagnostics(ran.stderr)
        outputs = {
            path.name: _normalize_print(path.read_text())
            for path in directory.iterdir()
            if path.suffix == ".txt"
        }
        raw_outputs = {
            path.name: _normalize_raw(path.read_bytes())
            for path in directory.iterdir()
            if path.suffix == ".raw"
        }
    title = deck.splitlines()[0] if deck else ""
    report = (
        f"deck: {title}\n--- ngspice stdout ---\n{ran.stdout}\n"
        f"--- ngspice stderr ---\n{ran.stderr}"
    )
    unfinished = _UNFINISHED_ANALYSIS_RE.findall(ran.stderr)
    if unfinished:
        raise AssertionError(
            f"ngspice did not complete an analysis: {unfinished}.\n{report}"
        )
    found = _aborted_analyses(ran.stderr)
    allowed = (aborts,) if isinstance(aborts, int) else aborts
    if found not in allowed:
        raise AssertionError(
            f"ngspice aborted {found} analysis(es) where {aborts} were expected "
            f"(exit status {ran.returncode}).\n{report}"
        )
    if found == 0:
        asked = set(_PRINT_TARGET_RE.findall(deck))
        written = set(_WRITE_TARGET_RE.findall(deck))
        for name in sorted(asked | written):
            if name not in outputs and name not in raw_outputs:
                raise AssertionError(f"ngspice wrote no {name}.\n{report}")
        for name in sorted(asked):
            if not outputs[name].strip():
                raise AssertionError(f"ngspice left {name} empty.\n{report}")
        for name in sorted(written):
            if not raw_outputs[name]:
                raise AssertionError(f"ngspice left {name} empty.\n{report}")
    return ran, outputs, raw_outputs


def _run_ngspice(
    deck: str,
    extra_files: dict[str, str] | None = None,
    *,
    aborts: int | tuple[int, ...] = 0,
) -> tuple[subprocess.CompletedProcess[str], dict[str, str]]:
    ran, outputs, _ = _run_ngspice_with_raw(
        deck, extra_files=extra_files, aborts=aborts
    )
    return ran, outputs


def _totiter(stdout: str) -> int:
    match = _TOTITER_RE.search(stdout)
    assert match is not None, f"Missing Total iterations in stdout:\n{stdout}"
    return int(match.group(1))


def _printed_values(text: str) -> dict[str, float]:
    values = {
        name: float(value)
        for name, value in re.findall(r"^(\S+) = (\S+)$", text, re.MULTILINE)
    }
    # A loop over the values, or a comparison of two sets of them, passes on
    # none.
    assert values, f"No `name = value` line in:\n{text!r}"
    return values


def _parse_klu_refine_lines(stderr: str) -> list[dict[str, str]]:
    records: list[dict[str, str]] = []
    for line in stderr.splitlines():
        stripped = line.strip()
        if not stripped.startswith("klu_refine:"):
            continue
        body = stripped[len("klu_refine:") :].strip()
        records.append({k: v for k, v in _KV_RE.findall(body)})
    return records


def _chain_deck(
    wire_r: float, segments: int, mode: str | None, debug: bool = False
) -> str:
    opt = ".options klu"
    if mode is not None:
        opt += f" klu_refine={mode}"
    if debug:
        opt += " klu_refine_debug"
    lines = [
        f"* linear floating chain R={wire_r} segs={segments}",
        opt,
        "V1 src 0 3.3",
        "Rbias src n0 500G",
    ]
    for idx in range(segments):
        lines.append(f"Rw{idx} n{idx} n{idx + 1} {wire_r}")
    nodes = " ".join(f"v(n{i})" for i in range(segments + 1))
    lines.extend(
        [
            ".control",
            "set numdgt=15",
            "option reltol=1e-6",
            "op",
            f"print {nodes} > ./out.txt",
            ".endc",
            ".end",
            "",
        ]
    )
    return "\n".join(lines)


def _mesh_deck(side: int, wire_r: float, mode: str | None) -> str:
    opt = f".options klu klu_refine={mode}" if mode is not None else ".options klu"
    lines = [
        f"* {side}x{side} floating resistor mesh R={wire_r}",
        opt,
        "V1 src 0 3.3",
        "Rhi src m_0_0 1T",
        f"Rlo m_{side - 1}_{side - 1} 0 4T",
    ]
    idx = 0
    for r in range(side):
        for c in range(side):
            if c + 1 < side:
                lines.append(f"Rh{idx} m_{r}_{c} m_{r}_{c + 1} {wire_r}")
                idx += 1
            if r + 1 < side:
                lines.append(f"Rv{idx} m_{r}_{c} m_{r + 1}_{c} {wire_r}")
                idx += 1
    mid = side // 2
    lines.extend(
        [
            ".control",
            "set numdgt=15",
            "option reltol=1e-6",
            "op",
            f"print v(m_0_0) v(m_{mid}_{mid}) v(m_{side - 1}_{side - 1}) > ./out.txt",
            ".endc",
            ".end",
            "",
        ]
    )
    return "\n".join(lines)


def _bisect_zero(
    probe_fn: Callable[[float], float],
    lo: float,
    hi: float,
    steps: int = 44,
) -> float:
    f_lo = probe_fn(lo)
    f_hi = probe_fn(hi)
    if f_lo * f_hi >= 0.0:
        raise AssertionError(f"Root not bracketed on [{lo}, {hi}]: {f_lo}, {f_hi}")
    for _ in range(steps):
        mid = 0.5 * (lo + hi)
        f_mid = probe_fn(mid)
        if f_mid == 0.0:
            return mid
        if (f_lo > 0.0 and f_mid > 0.0) or (f_lo < 0.0 and f_mid < 0.0):
            lo, f_lo = mid, f_mid
        else:
            hi, f_hi = mid, f_mid
    return 0.5 * (lo + hi)


def _two_page_table(date: str, last_value: str) -> str:
    """A two-page `print` table as this build writes it, cut to two rows."""
    rule = "-" * 80 + "\n"
    header = (
        "* default-off parity over m/tc1/ac resistor and controlled branches"
        " (parity.cir)\n"
        f"DC transfer characteristic  {date}\n"
    )
    return (
        header
        + rule
        + "Index   v-sweep         v(x)            v(y)            v(out)          \n"
        + rule
        + "0\t0.00000000000000000e+00\t0.00000000000000000e+00\t"
        "0.00000000000000000e+00\t0.00000000000000000e+00\t\n"
        + "1\t1.00000000000000006e-01\t6.66666666666666657e-02\t"
        "4.44444444444444392e-02\t4.44444444444444531e-02\t\n"
        + "\f\n"
        + header
        + rule
        + "Index   v-sweep         v(z)            i(v1)           \n"
        + rule
        + "0\t0.00000000000000000e+00\t-0.00000000000000000e+00\t"
        "0.00000000000000000e+00\t\n"
        + f"1\t1.00000000000000006e-01\t4.44444444444444531e-02\t{last_value}\t\n"
    )


class HostMemoryDiagnosticsTest(unittest.TestCase):
    def test_what_ngspice_says_of_the_host_s_memory_is_dropped(self) -> None:
        kept = (
            "klu_refine: scope=off reason=Switch\n"
            "Warning: singular matrix:  check node n\n"
        )
        nearing = [
            "Warning - approaching max data size: current size =   48.812 MB,"
            " limit =   48.828 MB\n",
            "Warning - approaching max data size: current size = 812.500 kB,"
            " limit = 0.016 kB\n",
            "Warning - approaching max data size: current size = 512 bytes,"
            " limit = 513 bytes\n",
        ]
        required = (
            "\nWarning: memory required (320 B), made of\n"
            "       4 nodes and approximately 10 time steps,\n"
            "       is more than the DRAM memory available (0 B)!\n"
            "       Swapping data to SSD may slow down the simulation.\n"
        )
        meminfo = 'fopen("/proc/meminfo"): No such file or directory\n'
        drop = _without_host_memory_diagnostics
        for said in [*nearing, required, meminfo]:
            with self.subTest(said=said):
                self.assertEqual(drop(said), "")
                self.assertEqual(drop(said + kept + said), kept)
                self.assertEqual(drop(kept + said), kept)
        # A warning after a line with no end leaves the line its end.
        self.assertEqual(drop("no end yet" + nearing[0] + kept), "no end yet\n" + kept)

    def test_nothing_else_is_dropped(self) -> None:
        drop = _without_host_memory_diagnostics
        for text in [
            "",
            "klu_refine: scope=off reason=Switch\n",
            # Not as `fprintmem` prints a size.
            "Warning - approaching max data size: current size = unknown,"
            " limit = invalid diagnostic\n",
            "Warning: memory required (320 B), made of\n",
            'fopen("/proc/cpuinfo"): No such file or directory\n',
        ]:
            with self.subTest(text=text):
                self.assertEqual(drop(text), text)


class NormalizePrintTest(unittest.TestCase):
    def test_dates_of_every_page_are_normalized_and_nothing_else(self) -> None:
        before = _two_page_table("Sun Dec  6 17:59:59  2026", "-6.6666666666666670e-05")
        after = _two_page_table("Mon Dec  7 18:00:00  2026", "-6.6666666666666670e-05")
        self.assertNotEqual(before, after)
        self.assertEqual(_normalize_print(before), _normalize_print(after))
        self.assertEqual(
            _normalize_print(before),
            _two_page_table("<normalized>", "-6.6666666666666670e-05"),
        )

    def test_a_different_value_still_differs(self) -> None:
        before = _two_page_table("Sun Dec  6 17:59:59  2026", "-6.6666666666666670e-05")
        after = _two_page_table("Sun Dec  6 18:00:00  2026", "-6.6666666666666671e-05")
        self.assertNotEqual(_normalize_print(before), _normalize_print(after))

    def test_single_point_print_is_unchanged(self) -> None:
        text = "v(n) = 6.2000000000000000e-01\n"
        self.assertEqual(_normalize_print(text), text)


class KluRefineTest(unittest.TestCase):
    def test_linear_chains_apply_quiet_debug_and_off(self) -> None:
        cases: list[tuple[float, int]] = [
            (1e-3, 1),
            (1e-3, 5),
            (1e-2, 1),
            (1e-1, 1),
            (1.0, 1),
            (16.0, 1),
            (100.0, 1),
        ]
        exact = 3.3
        for wire_r, segs in cases:
            with self.subTest(wire_r=wire_r, segments=segs):
                ran_def, out_def = _run_ngspice(_chain_deck(wire_r, segs, None))
                ran_off, out_off = _run_ngspice(_chain_deck(wire_r, segs, "off"))
                ran_app, out_app = _run_ngspice(_chain_deck(wire_r, segs, "apply"))
                ran_dbg, out_dbg = _run_ngspice(
                    _chain_deck(wire_r, segs, "apply", debug=True)
                )

                for label, ran in (
                    ("default", ran_def),
                    ("off", ran_off),
                    ("apply", ran_app),
                    ("debug", ran_dbg),
                ):
                    self.assertEqual(
                        ran.returncode, 0, f"{label}: {ran.stdout}\n{ran.stderr}"
                    )

                self.assertEqual(out_def["out.txt"], out_off["out.txt"])
                self.assertEqual(ran_def.stderr.strip(), "")
                self.assertEqual(ran_off.stderr.strip(), "")

                self.assertEqual(ran_app.stderr.strip(), "")
                self.assertEqual(out_app["out.txt"], out_dbg["out.txt"])
                app_vals = _printed_values(out_app["out.txt"])
                for node, val in app_vals.items():
                    self.assertAlmostEqual(val, exact, delta=1e-10, msg=node)

                dbg_recs = _parse_klu_refine_lines(ran_dbg.stderr)
                self.assertEqual(len(dbg_recs), 1, ran_dbg.stderr)
                self.assertEqual(dbg_recs[0]["mode"], "op")
                self.assertEqual(dbg_recs[0]["status"], "ok")
                self.assertEqual(dbg_recs[0]["kcl"], "off")
                self.assertEqual(int(dbg_recs[0]["err"]), 0)
                self.assertNotIn("inplace", dbg_recs[0])
                self.assertNotIn("fb_inv", dbg_recs[0])
                self.assertEqual(int(dbg_recs[0]["fb_sing"]), 0)
                self.assertEqual(int(dbg_recs[0]["fb_nonfin"]), 0)
                self.assertEqual(int(dbg_recs[0]["kcl_nonfinite"]), 0)
                self.assertEqual(int(dbg_recs[0]["eval_fail"]), 0)

    def test_floating_meshes_apply(self) -> None:
        exact = 2.64
        for side, wire_r in ((10, 1e-3), (30, 1e-2), (30, 1.0)):
            with self.subTest(side=side, wire_r=wire_r):
                ran_app, out_app = _run_ngspice(_mesh_deck(side, wire_r, "apply"))
                self.assertEqual(
                    ran_app.returncode, 0, f"{ran_app.stdout}\n{ran_app.stderr}"
                )
                self.assertEqual(ran_app.stderr.strip(), "")
                app_vals = _printed_values(out_app["out.txt"])
                for node, val in app_vals.items():
                    self.assertAlmostEqual(val, exact, delta=1e-10, msg=node)

    def test_scope_check_off_list_devices_unused_models_and_full_allowlist(
        self,
    ) -> None:
        # 1. Off-list devices (SW, CSW, MOS1, VDMOS, BJT, XSPICE gain, and RF
        #    port Vsource): apply must match off byte-for-byte in binary .raw,
        #    stay silent without debug, and emit scope=off exactly once across
        #    two op calls under klu_refine_debug.
        off_list_cases: list[tuple[str, str, str]] = [
            (
                "sw",
                "Switch",
                """* SW off-list scope check
.options klu {opt}
V1 in 0 1
Vc ctrl 0 2
S1 in out ctrl 0 smod
R1 out 0 1k
.model smod sw(vt=1 vh=0 ron=1m roff=1g)
.control
op
set filetype=binary
write out.raw
op
quit
.endc
.end
""",
            ),
            (
                "csw",
                "CSwitch",
                """* CSW off-list scope check
.options klu {opt}
V1 in 0 1
Vc ctrl 0 1
Rc ctrl 0 1
W1 in out Vc wmod
R1 out 0 1k
.model wmod csw(it=0.5 ih=0 ron=1m roff=1g)
.control
op
set filetype=binary
write out.raw
op
quit
.endc
.end
""",
            ),
            (
                "mos1",
                "Mos1",
                """* MOS1 off-list scope check
.options klu {opt}
Vd d 0 2
Vg g 0 1.5
M1 d g 0 0 m1 w=10u l=1u
.model m1 nmos level=1 vto=0.5 kp=100u
.control
op
set filetype=binary
write out.raw
op
quit
.endc
.end
""",
            ),
            (
                "vdmos",
                "VDMOS",
                """* VDMOS off-list scope check
.options klu {opt}
Vd d 0 5
Vg g 0 3
Rs s 0 1
M1 d g s mmod
.model mmod VDMOS(Vto=1 Kp=1)
.control
op
set filetype=binary
write out.raw
op
quit
.endc
.end
""",
            ),
            (
                "bjt",
                "BJT",
                """* BJT off-list scope check
.options klu {opt}
Vcc cc 0 5
Rc cc c 1k
Rb cc b 100k
Q1 c b 0 qmod
.model qmod NPN(IS=1e-14 BF=100)
.control
op
set filetype=binary
write out.raw
op
quit
.endc
.end
""",
            ),
            (
                "xspice_gain",
                "gain",
                """* XSPICE analog gain off-list scope check
.options klu {opt}
V1 in 0 1
a1 in out gmod
.model gmod gain(gain=2)
R1 out 0 1k
.control
op
set filetype=binary
write out.raw
op
quit
.endc
.end
""",
            ),
            (
                "rf_port_vsource",
                "Vsource:port",
                """* RFSPICE RF port Vsource off-list scope check
.options klu {opt}
V1 a 0 dc 1 portnum 1 z0 50
R1 a 0 100
.control
op
set filetype=binary
write out.raw
op
quit
.endc
.end
""",
            ),
        ]
        for label, expected_reason, tmpl in off_list_cases:
            with self.subTest(case=label):
                ran_off, _, raw_off = _run_ngspice_with_raw(
                    tmpl.format(opt="klu_refine=off")
                )
                ran_app, _, raw_app = _run_ngspice_with_raw(
                    tmpl.format(opt="klu_refine=apply")
                )
                ran_dbg, _, raw_dbg = _run_ngspice_with_raw(
                    tmpl.format(opt="klu_refine=apply klu_refine_debug")
                )
                for tag, ran in (
                    ("off", ran_off),
                    ("apply", ran_app),
                    ("debug", ran_dbg),
                ):
                    self.assertEqual(
                        ran.returncode, 0, f"{label}/{tag}: {ran.stdout}\n{ran.stderr}"
                    )
                self.assertEqual(ran_app.stderr.strip(), "")
                self.assertEqual(raw_off["out.raw"], raw_app["out.raw"])
                self.assertEqual(raw_off["out.raw"], raw_dbg["out.raw"])
                recs = _parse_klu_refine_lines(ran_dbg.stderr)
                self.assertEqual(len(recs), 1, ran_dbg.stderr)
                self.assertEqual(recs[0].get("scope"), "off")
                self.assertEqual(recs[0].get("reason"), expected_reason)

        # 2. Unused off-list .model cards must not disable scope.
        unused_model_deck = """* Unused SW and BJT model cards leave circuit in scope
.options klu klu_refine=apply klu_refine_debug
V1 src 0 3.3
Rbias src n0 500G
Rw n0 n1 1m
.model swmod sw(ron=1m roff=1e12 vt=0.5)
.model qmod NPN(IS=1e-14 BF=100)
.control
set numdgt=15
option reltol=1e-6
op
print v(n0) v(n1) > ./out.txt
quit
.endc
.end
"""
        ran_um, out_um = _run_ngspice(unused_model_deck)
        self.assertEqual(ran_um.returncode, 0, ran_um.stdout + ran_um.stderr)
        vals_um = _printed_values(out_um["out.txt"])
        self.assertAlmostEqual(vals_um["v(n0)"], 3.3, delta=1e-10)
        self.assertAlmostEqual(vals_um["v(n1)"], 3.3, delta=1e-10)
        recs_um = _parse_klu_refine_lines(ran_um.stderr)
        self.assertEqual(len(recs_um), 1, ran_um.stderr)
        self.assertNotIn("scope", recs_um[0])
        self.assertEqual(recs_um[0]["mode"], "op")
        self.assertEqual(recs_um[0]["status"], "ok")

        # 3. All 14 examined device types instantiated together stay in scope.
        all14_deck = """* All 14 examined device types in one in-scope circuit
.options klu klu_refine=apply klu_refine_debug
V1 vdd 0 1.8
I1 0 n_i 10u
R1 n_i 0 100k
C1 n_i 0 1p
L1 vdd n_l1 1u
R_l1 n_l1 0 1k
L2 n_l2 0 1u
R_l2 n_l2 0 1k
K1 L1 L2 0.5
G1 n_g 0 n_i 0 1m
R_g n_g 0 1k
E1 n_e 0 n_i 0 0.5
R_e n_e 0 1k
Vsense vdd n_vs 0
R_vs n_vs 0 1k
F1 n_f 0 Vsense 0.2
R_f n_f 0 1k
H1 n_h 0 Vsense 100
R_h n_h 0 1k
B1 n_b 0 I=1e-4*v(n_b)
R_b vdd n_b 10k
D1 n_d 0 dmod
R_d vdd n_d 10k
.model dmod d(is=1e-14 rs=2)
M5 d5 n_i 0 0 nm45 w=4u l=0.5u nrd=0.2 nrs=0.2
Rd5 vdd d5 1k
.model nm45 nmos level=54 version=4.5 vth0=0.45 rsh=10 rdsmod=0 rbodymod=1 rbpb=10 rbpd=10 rbps=10 rbdb=10 rbsb=10
M6 d6 n_i 0 0 nm46 w=4u l=0.5u nrd=0.2 nrs=0.2
Rd6 vdd d6 1k
.model nm46 nmos level=54 version=4.6 vth0=0.42 rsh=10 rdsmod=0
.control
op
print v(d5) v(d6) v(n_d) > ./out.txt
quit
.endc
.end
"""
        ran_14, _ = _run_ngspice(all14_deck)
        self.assertEqual(ran_14.returncode, 0, ran_14.stdout + ran_14.stderr)
        recs_14 = _parse_klu_refine_lines(ran_14.stderr)
        self.assertEqual(len(recs_14), 1, ran_14.stderr)
        self.assertNotIn("scope", recs_14[0])
        self.assertEqual(recs_14[0]["mode"], "op")
        self.assertEqual(recs_14[0]["status"], "ok")

    def test_review_counterexamples_exact_accumulation_and_switches(self) -> None:
        # 1. cancel.cir: cancelling +-1 nOhm branches across 1 V rail -> -1 nA.
        cancel_deck = """* Driven rail with cancelling resistors (cancel.cir)
.options klu klu_refine=apply gminsteps=0 srcsteps=0
V1 n 0 1
Rs n 0 1g
Rp n 0 1n
Rm n 0 -1n
.control
set numdgt=16
op
print v(n) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_c, out_c = _run_ngspice(cancel_deck)
        self.assertEqual(ran_c.returncode, 0, ran_c.stdout + ran_c.stderr)
        self.assertEqual(ran_c.stderr.strip(), "")
        vals_c = _printed_values(out_c["out.txt"])
        self.assertAlmostEqual(vals_c["v(n)"], 1.0, delta=1e-14)
        self.assertAlmostEqual(vals_c["i(v1)"], -1e-9, delta=1e-18)

        # 2. order-active.cir: exact 2^-30 Ohm + -2^30 S VCCS in both orders.
        for label, order in (
            (
                "Rs_first",
                "Rs n 0 5.592405333333332e6\nRp n 0 9.31322574615478515625e-10",
            ),
            (
                "Rp_first",
                "Rp n 0 9.31322574615478515625e-10\nRs n 0 5.592405333333332e6",
            ),
        ):
            with self.subTest(case="order", order=label):
                order_deck = f"""* Order-sensitive VCCS with two resistors ({label})
.options klu klu_refine=apply gminsteps=0 srcsteps=0
I1 0 n 1.78813934326171875e-7
{order}
G1 n 0 n 0 -1073741824
.control
set numdgt=16
op
print v(n) > ./out.txt
quit
.endc
.end
"""
                ran_o, out_o = _run_ngspice(order_deck)
                self.assertEqual(ran_o.returncode, 0, ran_o.stdout + ran_o.stderr)
                self.assertEqual(ran_o.stderr.strip(), "")
                self.assertAlmostEqual(
                    _printed_values(out_o["out.txt"])["v(n)"], 1.0, delta=1e-12
                )

        # 3-5, 7. Earlier switch decks (switch.cir, csw.cir, switchdiode.cir,
        #         overflow.cir): SW and CSW are outside the v5 14-device list,
        #         so apply switches off at setup time and matches off
        #         byte-for-byte in binary .raw.
        scope_off_switch_decks: list[tuple[str, str, str]] = [
            (
                "switch",
                "Switch",
                """* Passive switch and two parallel hold resistors (switch.cir)
Vctrl c 0 1
S1 n m c 0 swmod ON
.model swmod sw (ron=0.0009765625 roff=1e12 vt=0.5)
R1 n 0 8796093022208
R2 n 0 8796093022208
I1 0 n 2.2737367544323206e-13
.options klu {opt} gminsteps=0 srcsteps=0
.control
op
set filetype=binary
write out.raw
quit
.endc
.end
""",
            ),
            # The switch starts off, as it ends: Vctrl's branch carries -1 A,
            # below `it`. Started `ON`, it is 1024 S at the first iteration,
            # and ngspice loads a CSW before the resistors, so each hold
            # resistor's 2^-43 S is half an ulp of 1024 S and rounds away. The
            # matrix of n and m is then singular in binary64, and with no gmin
            # or source stepping the operating point fails in both modes, which
            # ngspice exits 0 from and writes no raw file for.
            (
                "csw",
                "CSwitch",
                """* Current-controlled switch with two parallel hold resistors (csw.cir)
Vctrl c 0 1
Rctrl c 0 1
W1 n m Vctrl cswmod
.model cswmod csw (ron=0.0009765625 roff=1e12 it=-0.5)
R1 n 0 8796093022208
R2 n 0 8796093022208
I1 0 n 2.2737367544323206e-13
.options klu {opt} gminsteps=0 srcsteps=0
.control
op
set filetype=binary
write out.raw
quit
.endc
.end
""",
            ),
            (
                "switchdiode",
                "Switch",
                """* Passive switch and diode leakage (switchdiode.cir)
Vctl c 0 1
S1 n m c 0 swmod ON
.model swmod sw(ron=0.0009765625 roff=1e12 vt=0.5)
D1 n 0 dmod
.model dmod d(is=1e-30)
R1 n 0 2706490160679.3848
I1 n 0 4.547473508864641e-13
.options klu {opt} gmin=8.526512829121202e-14 gminsteps=0 srcsteps=0
.control
op
set filetype=binary
write out.raw
quit
.endc
.end
""",
            ),
            (
                "overflow_sw",
                "Switch",
                """* Equal voltages at 1e306 V across closed switch (overflow.cir)
Vctl c 0 1
S1 n m c 0 swmod ON
.model swmod sw(ron=0.0009765625 roff=1e12 vt=0.5)
R1 n 0 1
I1 0 n 1e306
.options klu {opt} gminsteps=0 srcsteps=0
.control
op
set filetype=binary
write out.raw
quit
.endc
.end
""",
            ),
        ]
        for label, expected_reason, tmpl in scope_off_switch_decks:
            with self.subTest(case=label):
                ran_off, _, raw_off = _run_ngspice_with_raw(
                    tmpl.format(opt="klu_refine=off")
                )
                ran_app, _, raw_app = _run_ngspice_with_raw(
                    tmpl.format(opt="klu_refine=apply klu_refine_debug")
                )
                self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
                self.assertEqual(ran_app.returncode, 0, ran_app.stdout + ran_app.stderr)
                # Each deck's operating point is solved and written: two
                # files that are missing would compare equal.
                self.assertEqual(raw_off["out.raw"], raw_app["out.raw"])
                recs = _parse_klu_refine_lines(ran_app.stderr)
                self.assertEqual(len(recs), 1, ran_app.stderr)
                self.assertEqual(recs[0].get("scope"), "off")
                self.assertEqual(recs[0].get("reason"), expected_reason)

        # 6. newwrong.cir, wrong-answer.cir, newsingular.cir -> exact 1.0 V.
        vccs_cases = {
            "newwrong": (
                "I1 0 n 1e-8\n"
                "Rpos n 0 9.31322574615478515625e-10\n"
                "Ghold n 0 n 0 1e-8\n"
                "Gcancel n 0 n 0 -1073741824\n"
            ),
            "wrong_answer": (
                "I1 0 n 1.5e-7\n"
                "Rpos n 0 9.31322574615478515625e-10\n"
                "Ghold n 0 n 0 1.5e-7\n"
                "Gcancel n 0 n 0 -1073741824\n"
            ),
            "newsingular": (
                "I1 0 n 1e-8\n"
                "Rpos n 0 9.31322574615478515625e-10\n"
                "Gcancel n 0 n 0 -1073741824\n"
                "Ghold n 0 n 0 1e-8\n"
            ),
        }
        for name, body in vccs_cases.items():
            with self.subTest(case=name):
                deck = f"""* {name}
.options klu klu_refine=apply gminsteps=0 srcsteps=0
{body}
.control
set numdgt=16
op
print v(n) > ./out.txt
quit
.endc
.end
"""
                ran_v, out_v = _run_ngspice(deck)
                self.assertEqual(ran_v.returncode, 0, ran_v.stdout + ran_v.stderr)
                self.assertEqual(ran_v.stderr.strip(), "")
                self.assertAlmostEqual(
                    _printed_values(out_v["out.txt"])["v(n)"], 1.0, delta=1e-12
                )

        # 7b. overflow_res.cir: in-scope 1/1024 Ohm resistor at 1e306 V passes
        #     under both kcl=off and kcl=on with zero overflow.
        for kcl in ("off", "on"):
            with self.subTest(case="overflow_res", kcl=kcl):
                ov_deck = f"""* Equal voltages at 1e306 V across 1/1024 Ohm resistor
Rw n m 0.0009765625
R1 n 0 1
I1 0 n 1e306
.options klu klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug gminsteps=0 srcsteps=0
.control
set numdgt=16
op
print v(n) v(m) > ./out.txt
quit
.endc
.end
"""
                ran_ov, out_ov = _run_ngspice(ov_deck)
                self.assertEqual(ran_ov.returncode, 0, ran_ov.stdout + ran_ov.stderr)
                vals_ov = _printed_values(out_ov["out.txt"])
                self.assertAlmostEqual(vals_ov["v(n)"] / 1e306, 1.0, delta=1e-12)
                self.assertAlmostEqual(vals_ov["v(m)"] / 1e306, 1.0, delta=1e-12)
                recs_ov = _parse_klu_refine_lines(ran_ov.stderr)
                self.assertEqual(len(recs_ov), 1, ran_ov.stderr)
                self.assertNotIn("scope", recs_ov[0])
                self.assertEqual(int(recs_ov[0]["kcl_rejects"]), 0)
                self.assertEqual(int(recs_ov[0]["kcl_nonfinite"]), 0)

    def test_running_value_invariant_and_v3_v4_review_decks(self) -> None:
        # 1. mixed.cir and mixed_with_1ohm (v3 review CSW decks): CSW is outside
        #    the v5 14-device list, so apply runs the stock path byte-for-byte
        #    with scope=off reason=CSwitch.
        mixed_csw_cases: list[tuple[str, str]] = [
            (
                "mixed_csw",
                """* A-dev accumulation with a current-controlled switch (mixed.cir)
.options klu gmin=5.6843418860808015e-14 itl2=0 itl6=0 {opt}
B1 a 0 I=-1024*v(a)
W1 a 0 Vsense wmod ON
.model wmod csw(ron=0.0009765625 roff=1e12 it=0 ih=1)
Vsense b 0 0
Ictrl 0 b 2
D1 a 0 dmod
.model dmod D(is=1e-30)
R1 a 0 8796093022208
I1 a 0 1.7053025658242404e-13
.control
op
set filetype=binary
write out.raw
quit
.endc
.end
""",
            ),
            (
                "mixed_with_1ohm_csw",
                """* A-dev accumulation with CSW and 1-ohm coupled second node
.options klu gmin=5.6843418860808015e-14 itl2=0 itl6=0 {opt}
B1 a 0 I=-1024*v(a)
W1 a 0 Vsense wmod ON
.model wmod csw(ron=0.0009765625 roff=1e12 it=0 ih=1)
Vsense ctrl 0 0
Ictrl 0 ctrl 2
D1 a 0 dmod
.model dmod D(is=1e-30)
R1 a 0 8796093022208
I1 a 0 1.7053025658242404e-13
R2 a b 1
R3 b 0 8796093022208
I2 b 0 1.1368683772161603e-13
.control
op
set filetype=binary
write out.raw
quit
.endc
.end
""",
            ),
        ]
        for label, tmpl in mixed_csw_cases:
            with self.subTest(case=label):
                ran_off, _, raw_off = _run_ngspice_with_raw(
                    tmpl.format(opt="klu_refine=off")
                )
                ran_app, _, raw_app = _run_ngspice_with_raw(
                    tmpl.format(opt="klu_refine=apply klu_refine_debug")
                )
                self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
                self.assertEqual(ran_app.returncode, 0, ran_app.stdout + ran_app.stderr)
                self.assertEqual(raw_off["out.raw"], raw_app["out.raw"])
                recs = _parse_klu_refine_lines(ran_app.stderr)
                self.assertEqual(len(recs), 1, ran_app.stderr)
                self.assertEqual(recs[0].get("scope"), "off")
                self.assertEqual(recs[0].get("reason"), "CSwitch")

        # 2. mixed_res.cir: in-scope resistor equivalent (ASRC + DIO + RES).
        #    Stock rounds D1's gmin (2^-44 S) away against B1's -1024 S and
        #    returns -1.5 V. Under v6 every in-scope device write is
        #    TwoSum-compensated, so apply retains D1's 2^-44 S and recovers the
        #    exact -1.0 V with zero fallbacks.
        mixed_res_tmpl = """* In-scope ASRC + Diode + cancelling 1/1024 Ohm resistor
.options klu gmin=5.6843418860808015e-14 itl2=0 itl6=0 {opt}
B1 a 0 I=-1024*v(a)
Rw a 0 0.0009765625
D1 a 0 dmod
.model dmod D(is=1e-30)
R1 a 0 8796093022208
I1 a 0 1.7053025658242404e-13
.control
set numdgt=16
op
print v(a) > ./out.txt
quit
.endc
.end
"""
        ran_mroff, out_mroff = _run_ngspice(mixed_res_tmpl.format(opt="klu_refine=off"))
        self.assertEqual(ran_mroff.returncode, 0, ran_mroff.stdout + ran_mroff.stderr)
        v_mroff = _printed_values(out_mroff["out.txt"])["v(a)"]
        self.assertAlmostEqual(v_mroff, -1.5, delta=1e-12)
        for kcl in ("off", "on"):
            with self.subTest(case="mixed_res", kcl=kcl):
                ran_mr, out_mr = _run_ngspice(
                    mixed_res_tmpl.format(
                        opt=f"klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug"
                    )
                )
                self.assertEqual(ran_mr.returncode, 0, ran_mr.stdout + ran_mr.stderr)
                self.assertAlmostEqual(
                    _printed_values(out_mr["out.txt"])["v(a)"], -1.0, delta=1e-12
                )
                recs_mr = _parse_klu_refine_lines(ran_mr.stderr)
                self.assertEqual(len(recs_mr), 1, ran_mr.stderr)
                self.assertNotIn("scope", recs_mr[0])
                self.assertEqual(recs_mr[0]["kcl"], kcl)
                self.assertEqual(int(recs_mr[0]["fb_sing"]), 0)
                self.assertEqual(int(recs_mr[0]["fb_nonfin"]), 0)

        # 3. inplace_twosum: cancelling ASRC (-1024) + VCCS (1023, 1 + 2^-52).
        #    Stock computes (-1024 + (1 + 2^-52)) + 1023 = 0 and aborts singular;
        #    apply retains the exact 2^-52 difference and solves to 1.0 V.
        twosum_tmpl = """* Compensated ASRC + VCCS cancellation check
.options klu gmin=0 gminsteps=0 srcsteps=0 itl2=0 itl6=0 {opt}
B1 a 0 I=-1024*v(a)
G2 a 0 a 0 1023
G1 a 0 a 0 1.0000000000000002
I1 0 a 2.220446049250313e-16
.control
set numdgt=16
op
print v(a) > ./out.txt
quit
.endc
.end
"""
        # Stock `off` is expected to abort singular on inplace_twosum.
        _run_ngspice(twosum_tmpl.format(opt="klu_refine=off"), aborts=1)
        ran_tsapp, out_tsapp = _run_ngspice(
            twosum_tmpl.format(
                opt="klu_refine=apply klu_refine_kcl=on klu_refine_debug"
            )
        )
        self.assertEqual(ran_tsapp.returncode, 0, ran_tsapp.stdout + ran_tsapp.stderr)
        self.assertAlmostEqual(
            _printed_values(out_tsapp["out.txt"])["v(a)"], 1.0, delta=1e-14
        )
        recs_ts = _parse_klu_refine_lines(ran_tsapp.stderr)
        self.assertEqual(len(recs_ts), 1, ran_tsapp.stderr)
        self.assertEqual(recs_ts[0]["kcl"], "on")
        self.assertEqual(int(recs_ts[0]["fb_sing"]), 0)
        self.assertEqual(int(recs_ts[0]["fb_nonfin"]), 0)

        # 4. dd.cir (three-scale cancellation): stock aborts singular; apply -> 1.0 V.
        dd_tmpl = """* Cancellation across three separated binary64 scales (dd.cir)
.options klu itl2=0 itl6=0 {opt}
I1 0 a 2.481541837659084e-24
R1 a 0 1.81898940354585649e-12
R2 a 0 1
R3 a 0 1.2089258196146292e24
G1 a 0 a 0 -549755813888
G2 a 0 a 0 -1
G3 a 0 a 0 1.6543612251060554e-24
.control
set numdgt=16
op
print v(a) > ./out.txt
quit
.endc
.end
"""
        _run_ngspice(dd_tmpl.format(opt="klu_refine=off"), aborts=1)
        ran_dd_app, out_dd_app = _run_ngspice(
            dd_tmpl.format(opt="klu_refine=apply klu_refine_debug")
        )
        self.assertEqual(
            ran_dd_app.returncode, 0, ran_dd_app.stdout + ran_dd_app.stderr
        )
        self.assertAlmostEqual(
            _printed_values(out_dd_app["out.txt"])["v(a)"], 1.0, delta=1e-12
        )
        recs_dd = _parse_klu_refine_lines(ran_dd_app.stderr)
        self.assertEqual(int(recs_dd[0]["fb_sing"]), 0)
        self.assertEqual(int(recs_dd[0]["fb_nonfin"]), 0)

        # 5. exact.cir (cancelling VCCS scales): stock returns 1.5 V; apply -> 1.0 V.
        exact_tmpl = """* A low word lost during cancelling VCCS stamps (exact.cir)
.options klu itl2=0 itl6=0 {opt}
I1 0 a 2.481541837659084e-24
G6 a 0 a 0 1.6543612251060554e-24
G5 a 0 a 0 -1
G4 a 0 a 0 -549755813888
G3 a 0 a 0 8.271806125530276e-25
G2 a 0 a 0 1
G1 a 0 a 0 549755813888
.control
set numdgt=16
op
print v(a) > ./out.txt
quit
.endc
.end
"""
        ran_ex_off, out_ex_off = _run_ngspice(exact_tmpl.format(opt="klu_refine=off"))
        self.assertEqual(ran_ex_off.returncode, 0, ran_ex_off.stderr)
        self.assertAlmostEqual(
            _printed_values(out_ex_off["out.txt"])["v(a)"], 1.5, delta=1e-12
        )
        ran_ex_app, out_ex_app = _run_ngspice(
            exact_tmpl.format(opt="klu_refine=apply klu_refine_debug")
        )
        self.assertEqual(ran_ex_app.returncode, 0, ran_ex_app.stderr)
        self.assertAlmostEqual(
            _printed_values(out_ex_app["out.txt"])["v(a)"], 1.0, delta=1e-12
        )
        recs_ex = _parse_klu_refine_lines(ran_ex_app.stderr)
        self.assertEqual(int(recs_ex[0]["fb_sing"]), 0)
        self.assertEqual(int(recs_ex[0]["fb_nonfin"]), 0)

        # 6. alias.cir: aliased self/controlled stamps + m/tc1/ac resistor at 37 C.
        #    Exact analytic answer: v(out) = 52/37 V, i(v1) = -0.6/37 A.
        alias_tmpl = """* Aliased linear stamps, all ordinary outputs (alias.cir)
.options klu {opt}
.temp 37
V1 ref 0 2
R1 ref out 100 m=3 tc1=0.01 ac=1
Rself out out 1m
Gself out out ref 0 1e6
Gcontrol out 0 ref ref 1e6
G1 out 0 out ref 0.02
Rhold out 0 50
.control
set numdgt=16
op
print v(out) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_al_off, out_al_off = _run_ngspice(alias_tmpl.format(opt="klu_refine=off"))
        ran_al_app, out_al_app = _run_ngspice(
            alias_tmpl.format(opt="klu_refine=apply klu_refine_kcl=on klu_refine_debug")
        )
        self.assertEqual(ran_al_off.returncode, 0, ran_al_off.stderr)
        self.assertEqual(ran_al_app.returncode, 0, ran_al_app.stderr)
        vals_al_off = _printed_values(out_al_off["out.txt"])
        vals_al_app = _printed_values(out_al_app["out.txt"])
        self.assertGreater(abs(vals_al_off["v(out)"] - 52.0 / 37.0), 1e-10)
        self.assertAlmostEqual(vals_al_app["v(out)"], 52.0 / 37.0, delta=1e-14)
        self.assertAlmostEqual(vals_al_app["i(v1)"], -0.6 / 37.0, delta=1e-14)
        recs_al = _parse_klu_refine_lines(ran_al_app.stderr)
        self.assertEqual(int(recs_al[0]["fb_sing"]), 0)
        self.assertEqual(int(recs_al[0]["fb_nonfin"]), 0)

        # 7. hole.cir: entry-less node rejection from op_soundness.patch is
        #    preserved identically under apply.
        hole_tmpl = """* Unused equation before a floating resistive chain (hole.cir)
.options klu itl1=100 itl6=0 {opt}
V1 ref 0 3.3
Iunused ghost ghost 0
Rhold ref a 500G
Rwire a b 1m
.control
set numdgt=16
op
print v(a) v(b) > ./out.txt
quit
.endc
.end
"""
        for opt in ("klu_refine=off", "klu_refine=apply klu_refine_kcl=on"):
            ran_h, _ = _run_ngspice(hole_tmpl.format(opt=opt), aborts=1)
            self.assertIn(
                "circuit node ghost has no matrix entry in its row or column",
                ran_h.stderr,
            )

        # 8. parity.cir: default and explicit klu_refine=off produce identical
        #    outputs across a DC sweep with m/tc1/ac resistor, self-loop, VCCS,
        #    VCVS, and inductor.
        parity_tmpl = """* Default-off parity over m/tc1/ac resistor and controlled branches (parity.cir)
.options klu {opt}
V1 in 0 1.2
R1 in x 1k m=2 tc1=0.003 ac=2k
R2 x 0 1k
G1 y 0 y x 0.001
R3 y 0 2k
E1 out 0 x y 2
L1 out z 100u
R4 z 0 1k
Rself x x 1m
.control
set numdgt=17
dc V1 0 1.2 0.1
print v(x) v(y) v(out) v(z) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_pdef, out_pdef = _run_ngspice(parity_tmpl.format(opt=""))
        ran_poff, out_poff = _run_ngspice(parity_tmpl.format(opt="klu_refine=off"))
        self.assertEqual(ran_pdef.returncode, 0, ran_pdef.stderr)
        self.assertEqual(ran_poff.returncode, 0, ran_poff.stderr)
        self.assertEqual(ran_pdef.stderr.strip(), "")
        self.assertEqual(ran_poff.stderr.strip(), "")
        self.assertEqual(out_pdef["out.txt"], out_poff["out.txt"])

        # 9. dd-range.cir (v4 review deck): three VCCS scales separated by 60
        #    bits each (2^60, 1, 2^-120 — a 180-bit span exceeding double-double's
        #    106-bit significand). Documents the 106-bit range limit explicitly:
        #    exact is 1.0 V, stock off gives -2^-119 V, apply gives 2.0 V.
        #    G1 is 2^60 itself and G4 its negative, written with
        #    1.152921504606847e18 so that ngspice reads it alike fused or not; the 19-digit integer read as
        #    2^60 - 256 unfused (x86-64) and 2^60 fused (arm64). Either serves:
        #    the construction needs G4 = -G1 exactly and the 1 S lost against
        #    it in binary64 (half an ulp of 2^60 - 256 is 64) and in
        #    double-double the 2^-120 S lost against 1 S, which both do.
        dd_range_tmpl = """* Three terms separated by 60 exponent bits, all handled VCCS (dd-range.cir)
.options klu gminsteps=0 srcsteps=0 {opt}
I1 0 a 1.504632769052528e-36
G6 a 0 a 0 7.52316384526264e-37
G5 a 0 a 0 -1
G4 a 0 a 0 -1.152921504606847e18
G3 a 0 a 0 7.52316384526264e-37
G2 a 0 a 0 1
G1 a 0 a 0 1.152921504606847e18
.control
set numdgt=17
op
print v(a) > ./out.txt
quit
.endc
.end
"""
        ran_droff, out_droff = _run_ngspice(dd_range_tmpl.format(opt="klu_refine=off"))
        ran_drapp, out_drapp = _run_ngspice(
            dd_range_tmpl.format(opt="klu_refine=apply klu_refine_debug")
        )
        self.assertEqual(ran_droff.returncode, 0, ran_droff.stderr)
        self.assertEqual(ran_drapp.returncode, 0, ran_drapp.stderr)
        self.assertAlmostEqual(
            _printed_values(out_droff["out.txt"])["v(a)"],
            -1.504632769052528e-36,
            delta=1e-48,
        )
        self.assertAlmostEqual(
            _printed_values(out_drapp["out.txt"])["v(a)"], 2.0, delta=1e-12
        )
        recs_dr = _parse_klu_refine_lines(ran_drapp.stderr)
        self.assertEqual(len(recs_dr), 1, ran_drapp.stderr)
        self.assertEqual(int(recs_dr[0]["fb_sing"]), 0)
        self.assertEqual(int(recs_dr[0]["fb_nonfin"]), 0)

        # 10. device-parity.cir (v4 review deck): default-off binary .raw parity
        #     across BSIM4v5 (rbodyMod=1), BSIM4v6, and Diode in a DC sweep.
        dev_parity_tmpl = """* Default-option parity across BSIM4 4.5, 4.6 and diode series branches
.options klu {opt}
Vd rail 0 0
Vg gate 0 0.85
R5 rail d5 500
R6 rail d6 830
Rd rail dd 1k
Rs5 s5 0 200
Rs6 s6 0 300
Rb b5 0 4k
M5 d5 gate s5 b5 nm5 w=8u l=0.5u nrd=0.4 nrs=0.7 ad=3p as=3p pd=7u ps=7u m=2
M6 d6 gate s6 0 nm6 w=7u l=0.65u nrd=0.6 nrs=0.8 ad=4p as=4p pd=9u ps=9u m=3
D1 dd 0 dio area=2
.model nm5 nmos level=54 version=4.5 vth0=0.45 rsh=12 rdsmod=0 rbodymod=1 rbpb=13 rbpd=17 rbps=19 rbdb=23 rbsb=29
.model nm6 nmos level=54 version=4.6 vth0=0.42 rsh=20 rdsmod=0
.model dio d(is=1e-14 rs=2.3)
.control
save all
dc Vd 0.1 1.6 0.05
set filetype=binary
write result.raw
quit
.endc
.end
"""
        ran_dp_def, _, raw_dp_def = _run_ngspice_with_raw(
            dev_parity_tmpl.format(opt="")
        )
        ran_dp_off, _, raw_dp_off = _run_ngspice_with_raw(
            dev_parity_tmpl.format(
                opt="klu_refine=off klu_refine_kcl=on klu_refine_debug"
            )
        )
        self.assertEqual(ran_dp_def.returncode, 0, ran_dp_def.stderr)
        self.assertEqual(ran_dp_off.returncode, 0, ran_dp_off.stderr)
        self.assertEqual(ran_dp_def.stderr.strip(), "")
        self.assertEqual(ran_dp_off.stderr.strip(), "")
        self.assertEqual(raw_dp_def["result.raw"], raw_dp_off["result.raw"])

    def test_single_fallback_sing_and_nonfin_stock_compatibility(self) -> None:
        # 1. Same-mode iter-1 MODEINITJCT fallback redo (fb_sing) built purely
        #    from listed devices with BSIM4v5 ic=1,3,0. When fallback fires on
        #    iter 1, v6 repeats iter 1 on stock with unchanged CKTmode
        #    (MODEINITJCT), iterno, ipass, and CKTrhsOld, charging the
        #    abandoned load to STATnumIter so totiter == off_totiter + 1 and
        #    the solution matches stock off to <1e-12 V.
        ic_fbsing_tmpl = """* BSIM4v5 ic=1,3,0 iter-1 fb_sing purely from listed devices
.options klu {opt}
Vdd vdd 0 1.8
Vg g 0 1.2
Rd vdd d 100
M1 d g 0 0 nm45 w=10u l=0.5u ic=1,3,0
.model nm45 nmos level=54 version=4.5 vth0=0.45
I1 0 a 1e-15
R1 a 0 1
R2 a 0 9007199254740992
G1 a 0 a 0 -1
G2 a 0 a 0 -1.1102230246251566e-16
.control
set numdgt=16
op
print v(d) v(a) > ./out.txt
rusage totiter
quit
.endc
.end
"""
        ran_off, out_off = _run_ngspice(ic_fbsing_tmpl.format(opt="klu_refine=off"))
        self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
        vals_off = _printed_values(out_off["out.txt"])
        off_totiter = _totiter(ran_off.stdout)
        for kcl in ("off", "on"):
            with self.subTest(case="bsim4v5_ic_iter1_fbsing", kcl=kcl):
                ran_app, out_app = _run_ngspice(
                    ic_fbsing_tmpl.format(
                        opt=f"klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug"
                    )
                )
                self.assertEqual(ran_app.returncode, 0, ran_app.stdout + ran_app.stderr)
                vals_app = _printed_values(out_app["out.txt"])
                for k, v_off in vals_off.items():
                    v_app = vals_app[k]
                    self.assertTrue(math.isfinite(v_app), f"{k}={v_app}")
                    tol = 1e-12 * max(1.0, abs(v_off))
                    self.assertAlmostEqual(v_app, v_off, delta=tol, msg=k)
                self.assertEqual(_totiter(ran_app.stdout), off_totiter + 1)
                recs = _parse_klu_refine_lines(ran_app.stderr)
                self.assertEqual(len(recs), 1, ran_app.stderr)
                self.assertEqual(recs[0]["status"], "ok")
                self.assertEqual(recs[0]["kcl"], kcl)
                self.assertEqual(int(recs[0]["solves"]), 0)
                self.assertEqual(int(recs[0]["iters"]), off_totiter)
                self.assertEqual(int(recs[0]["fb_sing"]), 1)
                self.assertEqual(int(recs[0]["fb_nonfin"]), 0)

        # 2. Continuation-call iter-1 fallback redo (2-point DC sweep with a
        #    1e-12 V step so point 2 starts inside tolerance of its answer):
        #    auxiliary inconsistent node s triggers fb_sing=1 on iter 1 of each
        #    point; repeating iter 1 with unchanged iterno/ipass ensures point 2
        #    still executes 2 stock solves (not 1) and matches stock off.
        cont_tmpl = """* Continuation-call iter-1 fb_sing fallback redo
.options klu {opt} gminsteps=0 srcsteps=0
V1 in 0 1
R1 in a 100
R2 a 0 100
I1 0 s 1e-15
Rs1 s 0 1
Rs2 s 0 9007199254740992
Gs1 s 0 s 0 -1
Gs2 s 0 s 0 -1.1102230246251566e-16
.control
set numdgt=16
dc V1 1 1.000000000001 1e-12
print v(a)[0] v(a)[1] > ./out.txt
rusage totiter
quit
.endc
.end
"""
        ran_coff, out_coff = _run_ngspice(cont_tmpl.format(opt="klu_refine=off"))
        ran_capp, out_capp = _run_ngspice(
            cont_tmpl.format(opt="klu_refine=apply klu_refine_debug")
        )
        self.assertEqual(ran_coff.returncode, 0, ran_coff.stdout + ran_coff.stderr)
        self.assertEqual(ran_capp.returncode, 0, ran_capp.stdout + ran_capp.stderr)
        self.assertEqual(out_coff["out.txt"], out_capp["out.txt"])
        coff_totiter = _totiter(ran_coff.stdout)
        self.assertEqual(_totiter(ran_capp.stdout), coff_totiter + 2)
        recs_c = _parse_klu_refine_lines(ran_capp.stderr)
        self.assertEqual(len(recs_c), 2, ran_capp.stderr)
        # Point 1 hits SMPreorder E_SINGULAR (fb_sing=1); point 2 reuses KLU's
        # symbolic factorization so klu_refactor hits a 1x1 zero pivot and
        # SMPsolve writes +/-Inf (fb_nonfin=1) on iter 1. Both repeat iter 1 on
        # stock without advancing iterno/ipass, so point 2 still runs 2 iters.
        self.assertEqual(recs_c[0]["status"], "ok")
        self.assertEqual(int(recs_c[0]["fb_sing"]), 1)
        self.assertEqual(int(recs_c[0]["fb_nonfin"]), 0)
        self.assertEqual(int(recs_c[0]["solves"]), 0)
        self.assertEqual(recs_c[1]["status"], "ok")
        self.assertEqual(int(recs_c[1]["fb_sing"]), 0)
        self.assertEqual(int(recs_c[1]["fb_nonfin"]), 1)
        self.assertEqual(int(recs_c[1]["solves"]), 0)
        self.assertEqual(int(recs_c[1]["iters"]), 2)

        # 3. Stock-compatibility singular fallback (fb_sing > 0):
        #    An explicitly inconsistent equation (0*x = 1e-15 A) whose exact
        #    double-double sum is 0 while stock sequential rounding retains
        #    -2^-53. Built purely from listed devices (I, R, G, V, D): after
        #    same-mode fallback without replay, NIiter finishes on stock and
        #    matches stock off within tolerance.
        sing_tmpl = """* Stock-compatibility singular fallback test (0*x = 1e-15)
.options klu {opt}
I1 0 a 1e-15
R1 a 0 1
R2 a 0 9007199254740992
G1 a 0 a 0 -1
G2 a 0 a 0 -1.1102230246251566e-16
{extra}
.control
set numdgt=16
op
print {nodes} > ./out.txt
quit
.endc
.end
"""
        for label, extra, nodes in (
            ("stock_compat_linear", "", "v(a)"),
            (
                "stock_compat_nonlinear_diode",
                "V1 b 0 1\nR3 b c 1k\nD1 c 0 dmod\n.model dmod d(is=1e-14 rs=10)",
                "v(a) v(c)",
            ),
        ):
            with self.subTest(case=label):
                ran_off, out_off = _run_ngspice(
                    sing_tmpl.format(opt="klu_refine=off", extra=extra, nodes=nodes)
                )
                ran_app, out_app = _run_ngspice(
                    sing_tmpl.format(
                        opt="klu_refine=apply klu_refine_kcl=on klu_refine_debug",
                        extra=extra,
                        nodes=nodes,
                    )
                )
                self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
                self.assertEqual(ran_app.returncode, 0, ran_app.stdout + ran_app.stderr)
                vals_off = _printed_values(out_off["out.txt"])
                vals_app = _printed_values(out_app["out.txt"])
                for k, v_off in vals_off.items():
                    v_app = vals_app[k]
                    self.assertTrue(math.isfinite(v_app), f"{label} {k}={v_app}")
                    tol = 1e-3 * max(abs(v_off), abs(v_app)) + 1e-6
                    self.assertAlmostEqual(v_app, v_off, delta=tol, msg=k)
                recs = _parse_klu_refine_lines(ran_app.stderr)
                self.assertEqual(len(recs), 1, ran_app.stderr)
                self.assertEqual(recs[0]["status"], "ok")
                self.assertEqual(int(recs[0]["fb_sing"]), 1)
                self.assertEqual(int(recs[0]["fb_nonfin"]), 0)
                self.assertEqual(int(recs[0]["solves"]), 0)

        # 4. List-only iter-3 non-finite solve fallback (fb_nonfin > 0):
        #    Built purely from I, B (ASRC), and G (VCCS). Iterations 1-2 have
        #    positive ASRC slope while G1..G4 cancel exactly to 0 (stock keeps
        #    +1 S). On iter 3, min(...) clamps so dI/dv = 0 and the exact 1x1
        #    matrix is 0; KLU_refactor returns OK with a 0 pivot and SMPsolve
        #    writes +Inf. v6 triggers fb_nonfin=1 on iter 3, repeats iter 3 on
        #    stock, and finishes finitely matching stock off.
        nonfin_tmpl = """* List-only iter-3 fb_nonfin via ASRC + cancelling +-2^53 VCCS
.options klu gmin=0 gminsteps=0 srcsteps=0 itl2=0 itl6=0 {opt}
I1 0 a 0.6
B1 a 0 i=min(sqrt(v(a) + 1) - 1, 0.5)
G4 a 0 a 0 1
G3 a 0 a 0 9007199254740992
G2 a 0 a 0 -1
G1 a 0 a 0 -9007199254740992
.control
set numdgt=16
op
print v(a) > ./out.txt
quit
.endc
.end
"""
        ran_nfoff, out_nfoff = _run_ngspice(nonfin_tmpl.format(opt="klu_refine=off"))
        self.assertEqual(ran_nfoff.returncode, 0, ran_nfoff.stdout + ran_nfoff.stderr)
        v_nfoff = _printed_values(out_nfoff["out.txt"])["v(a)"]
        for kcl in ("off", "on"):
            with self.subTest(case="list_only_fb_nonfin", kcl=kcl):
                ran_nfapp, out_nfapp = _run_ngspice(
                    nonfin_tmpl.format(
                        opt=f"klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug"
                    )
                )
                self.assertEqual(
                    ran_nfapp.returncode, 0, ran_nfapp.stdout + ran_nfapp.stderr
                )
                v_nfapp = _printed_values(out_nfapp["out.txt"])["v(a)"]
                self.assertTrue(math.isfinite(v_nfapp))
                self.assertAlmostEqual(v_nfapp, v_nfoff, delta=1e-6)
                recs_nf = _parse_klu_refine_lines(ran_nfapp.stderr)
                self.assertEqual(len(recs_nf), 1, ran_nfapp.stderr)
                self.assertEqual(recs_nf[0]["status"], "ok")
                self.assertEqual(recs_nf[0]["kcl"], kcl)
                self.assertGreater(int(recs_nf[0]["solves"]), 0)
                self.assertEqual(int(recs_nf[0]["fb_sing"]), 0)
                self.assertEqual(int(recs_nf[0]["fb_nonfin"]), 1)

    def test_compensated_device_writes_remove_v5_device_sum_limit(self) -> None:
        # Regression for the v5 review's device-sum decks and outside-CKTload
        # guard. Under v6, every matrix write of all 14 in-scope loaders goes
        # through CKTkluRefineAddEntry (Knuth TwoSum into comp), so all three
        # v5 counterexamples recover the exact -1.0 V with zero fallbacks and
        # zero KCL rejects.
        decks: list[tuple[str, str, float]] = [
            (
                "v5_review_6p7pct",
                """* v5 review F1 deck (B1=512, DX gd=256+2^-44, exact v(n) = -1 V)
.options klu {opt}
B1 n 0 I=512*V(n)
DX n n dx off
R2 n 0 1099511627776
G1 n 0 n 0 -512
I1 n 0 9.094947017729282e-13
.model dx d(is=6.621418753832285)
.control
set numdgt=17
op
print v(n) @dx[gd] > ./out.txt
quit
.endc
.end
""",
                256.0 + 2.0**-44,
            ),
            (
                "v5_recheck_33pct",
                """* v5 recheck F1 deck (B1=2048, DX gd=1024+2^-42, exact v(n) = -1 V)
.options klu {opt}
B1 n 0 I=2048*V(n)
DX n n dx off
R2 n 0 1099511627776
G1 n 0 n 0 -2048
I1 n 0 9.094947017729282e-13
.model dx d(is=26.48567501532922)
.control
set numdgt=17
op
print v(n) @dx[gd] > ./out.txt
quit
.endc
.end
""",
                1024.0 + 2.0**-42,
            ),
            (
                "v5_review_selfshort_xfirst",
                """* v5 review selfshort_xfirst (negative-m DX, DW rs=2^-10, exact v(n) = -1 V)
.options klu gmin=0 gminsteps=0 srcsteps=0 {opt}
DX n n dx off m=-1
B1 n 0 I=-512*V(n)
DW n 0 dw
G1 n 0 n 0 512
R2 n 0 1099511627776
I1 n 0 9.094947017729282e-13
.model dw d(is=1e-30 rs=9.765625e-4)
.model dx d(is=6.621418753832312)
.control
set numdgt=17
op
print v(n) @dx[gd] > ./out.txt
quit
.endc
.end
""",
                -(256.0 + 2.0**-44),
            ),
        ]
        for label, tmpl, expected_gd in decks:
            ran_off, out_off = _run_ngspice(tmpl.format(opt="klu_refine=off"))
            self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
            vals_off = _printed_values(out_off["out.txt"])
            if vals_off["@dx[gd]"] != expected_gd:
                self.skipTest(
                    f"{label} needs gd == {expected_gd!r} exactly; "
                    f"this build computes {vals_off['@dx[gd]']!r}"
                )
            self.assertAlmostEqual(vals_off["v(n)"], -1.0, delta=1e-12)
            for kcl in ("off", "on"):
                with self.subTest(case=label, kcl=kcl):
                    ran_app, out_app = _run_ngspice(
                        tmpl.format(
                            opt=f"klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug"
                        )
                    )
                    self.assertEqual(
                        ran_app.returncode, 0, ran_app.stdout + ran_app.stderr
                    )
                    self.assertAlmostEqual(
                        _printed_values(out_app["out.txt"])["v(n)"],
                        -1.0,
                        delta=1e-12,
                    )
                    recs = _parse_klu_refine_lines(ran_app.stderr)
                    self.assertEqual(len(recs), 1, ran_app.stderr)
                    self.assertNotIn("scope", recs[0])
                    self.assertEqual(recs[0]["status"], "ok")
                    self.assertEqual(recs[0]["kcl"], kcl)
                    for key in ("fb_sing", "fb_nonfin", "kcl_rejects"):
                        self.assertEqual(int(recs[0][key]), 0, key)

        # Outside-CKTload guard (in_load == 0): .dc resistor sweep calls RESload
        # directly and .sens calls DEVload directly while CKTkluRefineActive can
        # still be set from the preceding OP. Both must match off cleanly.
        outside_tmpl = """* Outside-CKTload calls (.dc resistor sweep and .sens)
.options klu reltol=1e-9 {opt}
V1 in 0 1.8
R1 in mid 1k
R2 mid 0 2k
D1 mid 0 dmod
.model dmod d(is=1e-14 rs=5)
.control
set numdgt=16
op
sens v(mid)
print r1 r2 v1 > ./sens.txt
dc R1 1k 3k 1k
print v(mid)[0] v(mid)[1] v(mid)[2] > ./dcres.txt
quit
.endc
.end
"""
        ran_o_off, out_o_off = _run_ngspice(outside_tmpl.format(opt="klu_refine=off"))
        ran_o_app, out_o_app = _run_ngspice(
            outside_tmpl.format(opt="klu_refine=apply klu_refine_kcl=on")
        )
        self.assertEqual(ran_o_off.returncode, 0, ran_o_off.stdout + ran_o_off.stderr)
        self.assertEqual(ran_o_app.returncode, 0, ran_o_app.stdout + ran_o_app.stderr)
        self.assertEqual(ran_o_app.stderr, ran_o_off.stderr)
        for fname in ("sens.txt", "dcres.txt"):
            vals_o_off = _printed_values(out_o_off[fname])
            vals_o_app = _printed_values(out_o_app[fname])
            self.assertTrue(vals_o_off, f"empty {fname}")
            self.assertEqual(vals_o_off.keys(), vals_o_app.keys())
            for key, v_off in vals_o_off.items():
                self.assertAlmostEqual(vals_o_app[key], v_off, delta=1e-11, msg=key)

    def test_known_limit_rounding_in_the_right_hand_side(self) -> None:
        # A known limit, pinned so that it stays documented: `apply` makes the
        # matrix exact, but the right-hand side is still summed in binary64.
        # Here the right-hand side at n is 1 + 9*2^-53 - 1, which rounds to
        # 8*2^-53. Stock's matrix sum 512 + 9*2^-44 - 512 rounds by the same
        # ratio, to 8*2^-44, so the two errors cancel and stock returns the
        # exact -2^-9 V. `apply` factors the exact 9*2^-44 S against the rounded
        # 8*2^-53 A and returns -2^-9 * 8/9 V, 11% off, with no fallback and no
        # KCL reject. It takes ampere-scale currents cancelling at a node held
        # by about 1 pS. If `apply` ever returns -2^-9 V here, the limit stated
        # in the README and the proposal needs revisiting.
        limit_tmpl = """* Rounding in the right-hand side (v6 review)
.options klu {opt}
B1 n 0 I=512*V(n)
G1 n 0 n 0 -512
Gs n 0 n 0 5.115907697472721e-13
Ib n 0 -1
Ia n 0 1
Ic n 0 9.992007221626409e-16
.control
set numdgt=17
op
print v(n) > ./out.txt
quit
.endc
.end
"""
        exact = -(2.0**-9)
        ran_off, out_off = _run_ngspice(limit_tmpl.format(opt="klu_refine=off"))
        self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
        self.assertAlmostEqual(
            _printed_values(out_off["out.txt"])["v(n)"], exact, delta=1e-15
        )
        for kcl in ("off", "on"):
            with self.subTest(kcl=kcl):
                ran_app, out_app = _run_ngspice(
                    limit_tmpl.format(
                        opt=f"klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug"
                    )
                )
                self.assertEqual(ran_app.returncode, 0, ran_app.stdout + ran_app.stderr)
                self.assertAlmostEqual(
                    _printed_values(out_app["out.txt"])["v(n)"],
                    exact * 8.0 / 9.0,
                    delta=1e-15,
                )
                recs = _parse_klu_refine_lines(ran_app.stderr)
                self.assertEqual(len(recs), 1, ran_app.stderr)
                self.assertNotIn("scope", recs[0])
                self.assertEqual(recs[0]["status"], "ok")
                for key in ("fb_sing", "fb_nonfin", "kcl_rejects"):
                    self.assertEqual(int(recs[0][key]), 0, key)

    def test_known_limit_rounded_matrix_singular_where_the_exact_one_is_not(
        self,
    ) -> None:
        # A known limit, pinned so that it stays documented: KLU factors the
        # rounded sum, and rounding can make that singular where the exact
        # operator is not. Here each of the three entries is 1024 S plus less
        # than 1.25 ulp and rounds to 1024 S plus one ulp, so the rounded
        # matrix is singular; the exact one holds a and b by 1.42e-13 S and
        # gives 1 V on both. `apply` then falls back to stock for the whole
        # solve (fb_sing = 1, no refined solve) and returns stock's 0.625 V.
        # If `apply` ever returns 1 V here, the limit stated in the README and
        # the proposal needs revisiting.
        limit_tmpl = """* Rounded matrix singular where the exact one is not
.options klu {opt} gminsteps=0 srcsteps=0
I1 0 a 1.4210854715202004e-13
Rleak a 0 7036874417766.4
Rsmall a b 7036874417766.4
Rwire a b 0.0009765625
.control
set numdgt=17
op
print v(a) v(b) > ./out.txt
quit
.endc
.end
"""
        ran_off, out_off = _run_ngspice(limit_tmpl.format(opt="klu_refine=off"))
        self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
        vals_off = _printed_values(out_off["out.txt"])
        self.assertAlmostEqual(vals_off["v(a)"], 0.625, delta=1e-12)
        self.assertAlmostEqual(vals_off["v(b)"], 0.625, delta=1e-12)
        for kcl in ("off", "on"):
            with self.subTest(kcl=kcl):
                ran_app, out_app = _run_ngspice(
                    limit_tmpl.format(
                        opt=f"klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug"
                    )
                )
                self.assertEqual(ran_app.returncode, 0, ran_app.stdout + ran_app.stderr)
                self.assertEqual(_printed_values(out_app["out.txt"]), vals_off)
                recs = _parse_klu_refine_lines(ran_app.stderr)
                self.assertEqual(len(recs), 1, ran_app.stderr)
                self.assertEqual(recs[0]["status"], "ok")
                self.assertEqual(int(recs[0]["fb_sing"]), 1)
                self.assertEqual(int(recs[0]["fb_nonfin"]), 0)
                self.assertEqual(int(recs[0]["solves"]), 0)

    def test_device_internal_ohmic_branches_without_wire_resistors(self) -> None:
        # 1. dio/dioload.c gspr: two identical reverse-biased diodes (rs=1m),
        #    zero external wire resistors -> analytic midpoint is 1.65 V.
        dio_tmpl = """* Pure diode series resistance test (zero external wires)
.options klu {opt}
Vdd vdd 0 3.3
Dtop mid vdd dmod
Dbot 0 mid dmod
.model dmod d(level=3 is=1e-18 rs=1m)
.control
set numdgt=16
option reltol=1e-6
op
print v(mid) > ./out.txt
quit
.endc
.end
"""
        ran_d_off, out_d_off = _run_ngspice(dio_tmpl.format(opt="klu_refine=off"))
        ran_d_app, out_d_app = _run_ngspice(dio_tmpl.format(opt="klu_refine=apply"))
        self.assertEqual(ran_d_off.returncode, 0, ran_d_off.stderr)
        self.assertEqual(ran_d_app.returncode, 0, ran_d_app.stderr)
        self.assertEqual(ran_d_app.stderr.strip(), "")
        self.assertGreater(
            abs(_printed_values(out_d_off["out.txt"])["v(mid)"] - 1.65), 1e-4
        )
        self.assertAlmostEqual(
            _printed_values(out_d_app["out.txt"])["v(mid)"], 1.65, delta=1e-10
        )

        # 2. bsim4v6/b4v6ld.c gdpr/gspr: two off series BSIM4v6 PMOS (rsh=0.01,
        #    nrd=nrs=0.2), zero external wire resistors.
        b4v6_model = (
            ".model pmod pmos level=54 version=4.6 "
            "vth0=-0.7 rsh=0.01 rdsmod=0 toxm=7e-9 toxe=7e-9"
        )

        def b4v6_probe(v_mid: float) -> float:
            deck = f"""* stock forced-source reference for BSIM4v6
.options klu klu_refine=off
Vdd vdd 0 3.3
Vprobe mid 0 {v_mid:.15g}
Mtop mid vdd vdd vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
Mbot 0 vdd mid vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
{b4v6_model}
.control
set numdgt=16
option reltol=1e-9 vntol=1e-12 abstol=1e-15
op
print i(vprobe) > ./out.txt
quit
.endc
.end
"""
            ran, out = _run_ngspice(deck)
            self.assertEqual(ran.returncode, 0, ran.stderr)
            return _printed_values(out["out.txt"])["i(vprobe)"]

        v_ref_46 = _bisect_zero(b4v6_probe, 0.0, 3.3)
        b4v6_tmpl = f"""* Pure BSIM4v6 gdpr/gspr test (zero external wires)
.options klu {{opt}}
Vdd vdd 0 3.3
Mtop mid vdd vdd vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0.2 nrs=0.2
Mbot 0 vdd mid vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0.2 nrs=0.2
{b4v6_model}
.control
set numdgt=16
option reltol=1e-6
op
print v(mid) > ./out.txt
quit
.endc
.end
"""
        # Plain KLU is expected to abort on BSIM4v6.
        _run_ngspice(b4v6_tmpl.format(opt="klu_refine=off"), aborts=1)
        ran_46_app, out_46_app = _run_ngspice(b4v6_tmpl.format(opt="klu_refine=apply"))
        self.assertEqual(ran_46_app.returncode, 0, ran_46_app.stderr)
        self.assertEqual(ran_46_app.stderr.strip(), "")
        self.assertAlmostEqual(
            _printed_values(out_46_app["out.txt"])["v(mid)"], v_ref_46, delta=1e-6
        )

        # 3. bsim4v5/b4v5ld.c rbodyMod=1: floating bulk with 1 mOhm body
        #    resistors, zero external wire resistors.
        b4v5_body_model = (
            ".model nmod nmos level=54 version=4.5 vth0=0.5 "
            "rdsmod=0 rgatemod=0 rbodymod=1 rbpb=1m rbpd=1m rbps=1m rbdb=1m rbsb=1m "
            "toxm=4e-9 toxe=4e-9"
        )

        def body_probe(v_b: float) -> float:
            deck = f"""* stock forced-source reference for BSIM4v5 rbodyMod=1
.options klu klu_refine=off
Vdd vdd 0 1.8
Vsub src 0 -0.2
Rbias src b0 500G
Vprobe b0 0 {v_b:.15g}
M1 vdd 0 0 b0 nmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
.model nmod nmos level=54 version=4.5 vth0=0.5 rdsmod=0 rgatemod=0 rbodymod=0 toxm=4e-9 toxe=4e-9
.control
set numdgt=16
option reltol=1e-9 vntol=1e-12 abstol=1e-15
op
print i(vprobe) > ./out.txt
quit
.endc
.end
"""
            ran, out = _run_ngspice(deck)
            self.assertEqual(ran.returncode, 0, ran.stderr)
            return _printed_values(out["out.txt"])["i(vprobe)"]

        v_ref_body = _bisect_zero(body_probe, -0.2, 1.0)
        body_tmpl = f"""* Pure BSIM4v5 rbodyMod=1 test
.options klu {{opt}}
Vdd vdd 0 1.8
Vsub src 0 -0.2
Rbias src b0 500G
M1 vdd 0 0 b0 nmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
{b4v5_body_model}
.control
set numdgt=16
option reltol=1e-6
op
print v(b0) > ./out.txt
quit
.endc
.end
"""
        # Plain KLU is expected to abort on BSIM4v5 rbodyMod=1.
        _run_ngspice(body_tmpl.format(opt="klu_refine=off"), aborts=1)
        ran_b_app, out_b_app = _run_ngspice(body_tmpl.format(opt="klu_refine=apply"))
        self.assertEqual(ran_b_app.returncode, 0, ran_b_app.stderr)
        self.assertEqual(ran_b_app.stderr.strip(), "")
        self.assertAlmostEqual(
            _printed_values(out_b_app["out.txt"])["v(b0)"], v_ref_body, delta=1e-5
        )

    def test_two_off_pmos_against_independent_forced_source_reference(self) -> None:
        model_card = (
            ".model pmod pmos level=54 version=4.5 "
            "vth0=-0.7 rsh=7 rdsmod=0 toxm=7e-9 toxe=7e-9"
        )

        def forced_current(v_mid: float) -> float:
            deck = f"""* independent forced-source probe on stock path
.options klu klu_refine=off
Vdd vdd 0 3.3
Vprobe mid 0 {v_mid:.15g}
Mtop mid vdd vdd vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
Mbot 0 vdd mid vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
{model_card}
.control
set numdgt=16
option reltol=1e-9 vntol=1e-12 abstol=1e-15
op
print i(vprobe) > ./out.txt
quit
.endc
.end
"""
            ran, out = _run_ngspice(deck)
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            return _printed_values(out["out.txt"])["i(vprobe)"]

        v_ref = _bisect_zero(forced_current, 0.0, 3.3, steps=42)

        off_aborts = 0
        for nrd in (0.0, 0.2):
            for wire_r in (1e-3, 1e-2, 1e-1, 1.0, 16.0, 100.0, 1e3):
                with self.subTest(nrd=nrd, wire_r=wire_r):
                    deck_tmpl = f"""* two off PMOS floating net nrd={nrd} R={wire_r}
.options klu klu_refine={{mode}}
Vdd vdd 0 3.3
Mtop n0 vdd vdd vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd={nrd} nrs={nrd}
Rw0 n0 n1 {wire_r}
Rw1 n1 n2 {wire_r}
Rw2 n2 n3 {wire_r}
Rw3 n3 n4 {wire_r}
Rw4 n4 n5 {wire_r}
Mbot 0 vdd n5 vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd={nrd} nrs={nrd}
{model_card}
.control
set numdgt=16
option reltol=1e-6
op
print v(n0) v(n5) > ./out.txt
quit
.endc
.end
"""
                    # Stock `off` aborts its one `op` at some points and not
                    # at others; how many of the grid's points is held below.
                    ran_off, _ = _run_ngspice(
                        deck_tmpl.format(mode="off"), aborts=(0, 1)
                    )
                    off_aborts += _aborted_analyses(ran_off.stderr)

                    ran, out = _run_ngspice(deck_tmpl.format(mode="apply"))
                    self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                    self.assertEqual(ran.stderr.strip(), "")
                    vals = _printed_values(out["out.txt"])
                    self.assertAlmostEqual(vals["v(n0)"], v_ref, delta=1e-6)
                    self.assertAlmostEqual(vals["v(n5)"], v_ref, delta=1e-6)
        self.assertEqual(off_aborts, 12)

    def test_dc_only_isolation_tran_uic_and_ac(self) -> None:
        deck = """* DC-only isolation check: op, ac, tran uic, tran
.options klu klu_refine=apply klu_refine_debug
V1 src 0 dc 3.3 ac 1 pulse(3.3 0 2n 0.5n 0.5n 2n 10n)
Rbias src n0 500G
Rw n0 n1 1m
C1 n1 0 1p
.control
set numdgt=15
option reltol=1e-6
op
ac dec 4 1k 100k
tran 0.2n 6n uic
tran 0.2n 6n
let npts = length(time)
print v(n1)[0] npts > ./tran.txt
quit
.endc
.end
"""
        ran, out = _run_ngspice(deck)
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        vals = _printed_values(out["tran.txt"])
        self.assertAlmostEqual(vals["v(n1)[0]"], 3.3, delta=1e-10)
        self.assertGreater(vals["npts"], 25.0)

        recs = _parse_klu_refine_lines(ran.stderr)
        modes = [r["mode"] for r in recs]
        self.assertEqual(modes, ["op", "op", "tranop"], ran.stderr)
        for rec in recs:
            self.assertEqual(rec["status"], "ok")
            self.assertEqual(int(rec["solves"]), int(rec["iters"]))
            self.assertLess(int(rec["solves"]), 10)

        uic_tmpl = """* uic tran parity check
.options klu klu_refine={mode}
V1 src 0 dc 3.3 pulse(3.3 0 1n 0.5n 0.5n 2n 10n)
R1 src n0 1k
Rw n0 n1 1m
C1 n1 0 1p
.ic v(n1)=1.5
.control
set numdgt=16
tran 0.5n 4n uic
print v(n1)[0] v(n1)[5] v(n1)[10] > ./uic_tran.txt
quit
.endc
.end
"""
        ran_u_off, out_u_off = _run_ngspice(uic_tmpl.format(mode="off"))
        ran_u_app, out_u_app = _run_ngspice(
            uic_tmpl.format(mode="apply klu_refine_debug")
        )
        self.assertEqual(ran_u_off.returncode, 0, ran_u_off.stderr)
        self.assertEqual(ran_u_app.returncode, 0, ran_u_app.stderr)
        self.assertEqual(ran_u_app.stderr.strip(), "")
        self.assertEqual(out_u_off["uic_tran.txt"], out_u_app["uic_tran.txt"])

    def test_kcl_guard_gating_diode_rail_trap_and_nonfinite_fallback(self) -> None:
        # 1. diode.cir: default klu_refine_kcl=off matches stock off verbatim;
        #    klu_refine_kcl=on tightens KCL with kcl_rejects > 0.
        diode_tmpl = """* Forward-biased diode without ohmic terminal terms (diode.cir)
I1 0 n 1m
D1 n 0 dmod
.model dmod D(is=1e-14)
.options klu {opt} gminsteps=0 srcsteps=0
.control
set numdgt=17
op
print v(n) > ./out.txt
quit
.endc
.end
"""
        ran_doff, out_doff = _run_ngspice(diode_tmpl.format(opt="klu_refine=off"))
        ran_dkoff, out_dkoff = _run_ngspice(
            diode_tmpl.format(opt="klu_refine=apply klu_refine_debug")
        )
        ran_dkon, out_dkon = _run_ngspice(
            diode_tmpl.format(opt="klu_refine=apply klu_refine_kcl=on klu_refine_debug")
        )
        self.assertEqual(ran_doff.returncode, 0, ran_doff.stderr)
        self.assertEqual(ran_dkoff.returncode, 0, ran_dkoff.stderr)
        self.assertEqual(ran_dkon.returncode, 0, ran_dkon.stderr)
        self.assertEqual(out_doff["out.txt"], out_dkoff["out.txt"])
        recs_koff = _parse_klu_refine_lines(ran_dkoff.stderr)
        recs_kon = _parse_klu_refine_lines(ran_dkon.stderr)
        self.assertEqual(int(recs_koff[0]["kcl_rejects"]), 0)
        self.assertGreater(int(recs_kon[0]["kcl_rejects"]), 0)
        self.assertNotEqual(out_doff["out.txt"], out_dkon["out.txt"])

        # 2. rail.cir: passes under klu_refine_kcl=on with 0 KCL rejections.
        rail_deck = """* Driven low-resistance rail (rail.cir)
.options klu klu_refine=apply klu_refine_kcl=on klu_refine_debug
V1 a 0 1
Rw a b 1u
Iload b 0 50p
.control
set numdgt=16
option reltol=1e-6
op
print v(a) v(b) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_r, out_r = _run_ngspice(rail_deck)
        self.assertEqual(ran_r.returncode, 0, ran_r.stdout + ran_r.stderr)
        vals_r = _printed_values(out_r["out.txt"])
        self.assertAlmostEqual(vals_r["v(a)"], 1.0, delta=1e-14)
        self.assertAlmostEqual(vals_r["i(v1)"], -50e-12, delta=1e-18)
        recs_r = _parse_klu_refine_lines(ran_r.stderr)
        self.assertEqual(len(recs_r), 1, ran_r.stderr)
        self.assertEqual(int(recs_r[0]["kcl_rejects"]), 0)

        # 3. Hermetic BSIM4v5 non-root trap at reltol=1e-3: klu_refine_kcl=on
        #    rejects the >20 V non-root state and converges to 0 V.
        trap_tmpl = """* Self-contained BSIM4v5 non-root convergence trap
.options klu {opt} reltol=1e-3
M1 n 0 0 0 nmod w=1.2u l=0.28u ad=0.312p pd=1.72u as=0.528p ps=3.28u nrd=0 nrs=0
.model nmod nmos level=54 version=4.5 vth0=0.6 k1=0.5 k2=-0.05 diomod=2 xjbvd=1e-4 bvd=30 jsd=1e-4
.nodeset v(n)=32.0
.control
set numdgt=16
op
print v(n) > ./out.txt
quit
.endc
.end
"""
        ran_off, out_off = _run_ngspice(trap_tmpl.format(opt="klu_refine=off"))
        ran_kon, out_kon = _run_ngspice(
            trap_tmpl.format(opt="klu_refine=apply klu_refine_kcl=on klu_refine_debug")
        )
        self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
        self.assertEqual(ran_kon.returncode, 0, ran_kon.stdout + ran_kon.stderr)
        v_off = _printed_values(out_off["out.txt"])["v(n)"]
        v_kon = _printed_values(out_kon["out.txt"])["v(n)"]
        self.assertGreater(v_off, 20.0, f"Expected stock trap >20 V, got {v_off}")
        self.assertAlmostEqual(v_kon, 0.0, delta=1e-6)
        recs_t = _parse_klu_refine_lines(ran_kon.stderr)
        self.assertGreater(sum(int(r["kcl_rejects"]) for r in recs_t), 0)

        # 4. nonfinite_kcl.cir: cancelling +-1e10 S VCCSs at 1e306 V overflow
        #    the KCL residual; klu_refine_kcl=on falls back to stock NIconvTest.
        nonfinite_deck = """* Non-finite KCL residual fallback check
.options klu klu_refine=apply klu_refine_kcl=on klu_refine_debug
V1 a 0 1e306
R1 a 0 1e306
G1 a 0 a 0 1e10
G2 a 0 a 0 -1e10
.control
set numdgt=16
op
print v(a) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_nf, out_nf = _run_ngspice(nonfinite_deck)
        self.assertEqual(ran_nf.returncode, 0, ran_nf.stdout + ran_nf.stderr)
        vals_nf = _printed_values(out_nf["out.txt"])
        self.assertAlmostEqual(vals_nf["v(a)"] / 1e306, 1.0, delta=1e-12)
        self.assertAlmostEqual(vals_nf["i(v1)"], -1.0, delta=1e-12)
        recs_nf = _parse_klu_refine_lines(ran_nf.stderr)
        self.assertEqual(len(recs_nf), 1, ran_nf.stderr)
        self.assertEqual(int(recs_nf[0]["kcl_rejects"]), 0)
        self.assertGreater(int(recs_nf[0]["kcl_nonfinite"]), 0)
        self.assertGreater(int(recs_nf[0]["eval_fail"]), 0)

    def test_dc_sweep_nodeset_ic_rshunt_gshunt_inductor_and_vccs(self) -> None:
        # 1. DC sweep emits one per-NIiter line per point under debug.
        dc_deck = """* dc sweep with klu_refine=apply
.options klu klu_refine=apply klu_refine_debug
V1 src 0 0
Rbias src n0 500G
Rw n0 n1 1m
.control
set numdgt=15
option reltol=1e-6
dc V1 1 3 1
print v(n1)[0] v(n1)[1] v(n1)[2] > ./dc.txt
quit
.endc
.end
"""
        ran_dc, out_dc = _run_ngspice(dc_deck)
        self.assertEqual(ran_dc.returncode, 0, ran_dc.stdout + ran_dc.stderr)
        dc_vals = _printed_values(out_dc["dc.txt"])
        self.assertAlmostEqual(dc_vals["v(n1)[0]"], 1.0, delta=1e-10)
        self.assertAlmostEqual(dc_vals["v(n1)[1]"], 2.0, delta=1e-10)
        self.assertAlmostEqual(dc_vals["v(n1)[2]"], 3.0, delta=1e-10)
        dc_recs = _parse_klu_refine_lines(ran_dc.stderr)
        self.assertEqual(len(dc_recs), 3, ran_dc.stderr)
        self.assertTrue(all(r["mode"] == "dc" and r["status"] == "ok" for r in dc_recs))

        # 2. .nodeset, rshunt, and VCCS (G)
        special_deck = """* nodeset, rshunt, and VCCS with klu_refine=apply
.options klu klu_refine=apply
V1 src 0 3.3
Rbias src b 500G
Rw b c 1m
G1 c 0 c 0 1e-12
.nodeset v(c)=1.0
.control
set numdgt=15
option reltol=1e-6
op
print v(b) v(c) > ./vccs.txt
option rshunt=1e12
op
print v(b) v(c) > ./rshunt.txt
quit
.endc
.end
"""
        ran_sp, out_sp = _run_ngspice(special_deck)
        self.assertEqual(ran_sp.returncode, 0, ran_sp.stdout + ran_sp.stderr)
        self.assertEqual(ran_sp.stderr.strip(), "")
        vccs_vals = _printed_values(out_sp["vccs.txt"])
        self.assertAlmostEqual(vccs_vals["v(b)"], 2.2, delta=1e-10)
        self.assertAlmostEqual(vccs_vals["v(c)"], 2.2, delta=1e-10)
        rsh_vals = _printed_values(out_sp["rshunt.txt"])
        self.assertAlmostEqual(rsh_vals["v(b)"], 1.32, delta=1e-10)
        self.assertAlmostEqual(rsh_vals["v(c)"], 1.32, delta=1e-10)

        # 3. .ic with and without uic
        ic_deck = """* .ic with and without uic
.options klu klu_refine=apply klu_refine_debug
R1 n 0 1k
C1 n 0 1n
.ic v(n)=0.4
.control
set numdgt=15
tran 1n 2n
print v(n)[0] > ./ic.txt
tran 1n 2n uic
print v(n)[0] > ./uic.txt
quit
.endc
.end
"""
        ran_ic, out_ic = _run_ngspice(ic_deck)
        self.assertEqual(ran_ic.returncode, 0, ran_ic.stdout + ran_ic.stderr)
        self.assertAlmostEqual(
            _printed_values(out_ic["ic.txt"])["v(n)[0]"], 0.4, delta=1e-6
        )
        self.assertAlmostEqual(
            _printed_values(out_ic["uic.txt"])["v(n)[0]"], 0.4, delta=1e-5
        )
        ic_recs = _parse_klu_refine_lines(ran_ic.stderr)
        self.assertEqual([r["mode"] for r in ic_recs], ["tranop"])

        # 4. gshunt + inductor parity with stock off
        gsh_tmpl = """* gshunt parity
.options klu noopiter gshunt=0.01 {opt}
V1 a 0 1
R1 a n 1000
R2 n 0 1000
.control
set numdgt=16
op
print v(n) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_goff, out_goff = _run_ngspice(gsh_tmpl.format(opt="klu_refine=off"))
        ran_gapp, out_gapp = _run_ngspice(
            gsh_tmpl.format(opt="klu_refine=apply klu_refine_kcl=on")
        )
        self.assertEqual(ran_goff.returncode, 0, ran_goff.stderr)
        self.assertEqual(ran_gapp.returncode, 0, ran_gapp.stderr)
        self.assertEqual(out_goff["out.txt"], out_gapp["out.txt"])

        ind_deck = """* inductor branch equation under apply + kcl=on
.options klu klu_refine=apply klu_refine_kcl=on gminsteps=0 srcsteps=0
V1 a 0 1
L1 a b 2u
R1 b 0 1000
.control
set numdgt=16
op
print v(b) i(v1) i(l1) > ./out.txt
quit
.endc
.end
"""
        ran_ind, out_ind = _run_ngspice(ind_deck)
        self.assertEqual(ran_ind.returncode, 0, ran_ind.stderr)
        self.assertEqual(ran_ind.stderr.strip(), "")
        vals_ind = _printed_values(out_ind["out.txt"])
        self.assertAlmostEqual(vals_ind["v(b)"], 1.0, delta=1e-12)
        self.assertAlmostEqual(vals_ind["i(v1)"], -1e-3, delta=1e-15)
        self.assertAlmostEqual(vals_ind["i(l1)"], 1e-3, delta=1e-15)

    def test_runtime_toggling_state_isolation_unknown_modes_and_sparse(self) -> None:
        second_cir = """* Second circuit with different row types
.options klu
V2 s 0 2
L1 s out 1u
R1 out 0 1k
.end
"""
        toggle_deck = """* runtime option toggling, reset, re-source, and unknown values
.options klu
V1 src 0 3.3
Rbias src n0 500G
Rw n0 n1 1m
.control
set numdgt=15
option reltol=1e-6
option klu_refine=apply
op
print v(n1) > ./on.txt
option klu_refine=off
op
print v(n1) > ./off.txt
option klu_refine=apply
reset
option klu_refine=apply
op
print v(n1) > ./after_reset.txt
source second.cir
op
print v(out) i(v2) > ./second_off.txt
option klu_refine=apply klu_refine_kcl=on
op
print v(out) i(v2) > ./second_on.txt
option klu_refine=measure
option klu_refine=measure_solve
option klu_refine=on
option klu_refine=bogus
option klu_refine_kcl=apply
option klu_refine_kcl=yes
option klu_refine_kcl=bogus
quit
.endc
.end
"""
        ran, out = _run_ngspice(toggle_deck, extra_files={"second.cir": second_cir})
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertAlmostEqual(
            _printed_values(out["on.txt"])["v(n1)"], 3.3, delta=1e-10
        )
        self.assertAlmostEqual(
            _printed_values(out["after_reset.txt"])["v(n1)"], 3.3, delta=1e-10
        )
        self.assertEqual(out["second_off.txt"], out["second_on.txt"])
        self.assertAlmostEqual(
            _printed_values(out["second_on.txt"])["v(out)"], 2.0, delta=1e-12
        )
        self.assertEqual(_parse_klu_refine_lines(ran.stderr), [])
        for bad in ("measure", "measure_solve", "on", "bogus"):
            self.assertIn(f"unknown klu_refine mode '{bad}'", ran.stderr)
        for bad_kcl in ("apply", "yes", "bogus"):
            self.assertIn(f"unknown klu_refine_kcl mode '{bad_kcl}'", ran.stderr)

        sparse_deck = """* sparse passthrough
.options klu_refine=apply klu_refine_kcl=on klu_refine_debug
V1 src 0 3.3
R1 src out 1k
R2 out 0 1k
.control
set numdgt=15
op
print v(out) > ./out.txt
quit
.endc
.end
"""
        ran_s, out_s = _run_ngspice(sparse_deck)
        self.assertEqual(ran_s.returncode, 0, ran_s.stdout + ran_s.stderr)
        self.assertAlmostEqual(
            _printed_values(out_s["out.txt"])["v(out)"], 1.65, delta=1e-10
        )
        self.assertEqual(ran_s.stderr.strip(), "")


if __name__ == "__main__":
    unittest.main()
