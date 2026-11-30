# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Test-only batches sharing KLayout startup, never layouts or deck state."""

from __future__ import annotations

import re
import subprocess
from dataclasses import dataclass
from decimal import Decimal
from pathlib import Path

from third_party.drc import decks_pb2, report_pb2, runner
from third_party.drc.resources import Resources


@dataclass(frozen=True)
class Job:
    gds: Path
    cell: str
    deck: decks_pb2.KlayoutDrc
    work: Path


def _signature(path: Path) -> tuple[int, ...]:
    status = path.stat()
    return (
        status.st_dev,
        status.st_ino,
        status.st_size,
        status.st_mtime_ns,
        status.st_ctime_ns,
    )


class LibraryInput:
    """Metadata of one immutable multi-top GDS for exactly one `run` call.

    Construct afresh for each batch. The caller may inspect `tops` to guard the
    complete inventory before sharding, then select jobs from those actual tops.
    Keep the input unchanged from construction through the run; no native layout
    is retained or shared. The signature check detects file replacement/writes,
    and a second run is refused rather than caching metadata across invocations.
    """

    def __init__(self, gds: Path) -> None:
        self.gds = gds.resolve()
        self._signature = _signature(self.gds)
        self.dbu_um, tops = runner.layout_metadata(self.gds)
        self.tops = tuple(tops)
        self._used = False
        self._check_unchanged()

    def _check_unchanged(self) -> None:
        if _signature(self.gds) != self._signature:
            raise ValueError(f"Library input changed during its batch: {self.gds}")

    def _claim(self) -> None:
        if self._used:
            raise ValueError("Construct a fresh LibraryInput for each batch")
        self._used = True
        self._check_unchanged()


def _quote(value: str) -> str:
    """A literal Ruby string, including quotes, backslashes and interpolation."""
    if "\0" in value:
        raise ValueError("NUL in KLayout batch argument")
    return "'" + value.replace("\\", "\\\\").replace("'", "\\'") + "'"


def run(
    resources: Resources,
    jobs: list[Job],
    work: Path,
    *,
    library: LibraryInput | None = None,
) -> list[list[report_pb2.Rule]]:
    """Run each deck in a serial child of a pristine, initialized KLayout.

    The parent loads only KLayout's built-in macros. Every job forks before any
    deck has run, then uses the same Macro.run entry point as strmrun. Each child
    gets a fresh DRC engine, Ruby variables, source selections, deep store and
    connections, its original GDS/top/deck, and its own cwd, HOME and reports.
    Child changes cannot reach the next job, even globals or Ruby definitions.
    Only one child runs at a time, retaining the one-CPU test budget.

    A batch has one Resources context. Call separately for different reduced
    decks' resources; do not combine physical-library tops into a canvas.
    By default every input must have exactly its job's single top. An explicit
    LibraryInput permits selected tops of that one immutable library and reuses
    its actual metadata, read once before the caller's inventory checks. Other
    inputs' metadata is read afresh per run, once per distinct GDS.
    """
    if not jobs:
        raise ValueError("An isolated KLayout batch needs at least one job")
    work = work.absolute()
    work.mkdir(parents=True, exist_ok=True)
    directories = [job.work.absolute() for job in jobs]
    if len(set(directories)) != len(directories):
        raise ValueError("KLayout jobs need distinct work directories")
    metadata: dict[Path, tuple[Decimal, tuple[str, ...]]] = {}
    if library is not None:
        library._claim()
        metadata[library.gds] = (library.dbu_um, library.tops)
    program = []
    for index, (job, directory) in enumerate(zip(jobs, directories, strict=True)):
        gds = job.gds.resolve()
        if library is not None and gds != library.gds:
            raise ValueError("Every library job must use the same immutable GDS")
        if gds not in metadata:
            dbu_um, tops = runner.layout_metadata(gds)
            metadata[gds] = (dbu_um, tuple(tops))
        tops = metadata[gds][1]
        if library is not None and job.cell not in tops:
            raise ValueError(f"Unknown library top {job.cell!r} in {gds}")
        if library is None and tops != (job.cell,):
            raise ValueError(f"Expected single top {job.cell!r} in {gds}")
        directory.mkdir(parents=True, exist_ok=True)
        report = directory / "drc.lyrdb"
        report.unlink(missing_ok=True)
        variables = {v.name: v.value for v in job.deck.variables} | {
            "input": str(gds),
            "report": str(report),
            "topcell": job.cell,
            "threads": "1",
        }
        if any(re.fullmatch(r"[A-Za-z_]\w*", name) is None for name in variables):
            raise ValueError("Invalid Ruby global variable name")
        assignments = "\n".join(
            f"${key} = {_quote(value)}" for key, value in variables.items()
        )
        program.append(f"""
pid = fork do
  begin
    Dir.chdir({_quote(str(directory))})
    ENV['HOME'] = {_quote(str(directory))}
    $stdout.reopen('klayout.log', 'w')
    $stderr.reopen($stdout)
    $stdout.sync = true
    {assignments}
    exit!(RBA::Macro.new({_quote(str(resources.deck_path(job.deck).absolute()))}).run)
  rescue Exception => error
    warn error.full_message
    exit!(1)
  end
end
_, status = Process.wait2(pid)
abort('KLayout job {index} failed; see ' + {_quote(str(directory / "klayout.log"))}) unless status.success?
puts 'DRC_ISOLATED_DONE {index}'
""")
    script = work / "batch.rb"
    script.write_text("\n".join(program))
    result = subprocess.run(
        [str(resources.klayout), str(script)],
        cwd=work,
        env=resources.environment(work),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )
    log = work / "batch.log"
    log.write_text(result.stdout + result.stderr)
    completed = [
        line
        for line in result.stdout.splitlines()
        if line.startswith("DRC_ISOLATED_DONE")
    ]
    if result.returncode or completed != [
        f"DRC_ISOLATED_DONE {i}" for i in range(len(jobs))
    ]:
        raise runner.ToolError(
            f"Incomplete KLayout batch; see {log}: {result.stderr[-1200:]}"
        )
    if library is not None:
        library._check_unchanged()
    results = []
    for job, directory in zip(jobs, directories, strict=True):
        report = directory / "drc.lyrdb"
        if not report.is_file():
            raise runner.ToolError(
                f"KLayout wrote no report; see {directory / 'klayout.log'}"
            )
        # Match the ordinary runner's portable native-report paths.
        content = report.read_text()
        deck = resources.deck_path(job.deck)
        for path, portable in (
            (job.gds, job.gds.name),
            (deck, job.deck.package_deck or job.deck.deck),
        ):
            for absolute in sorted(
                {str(path.absolute()), str(path.resolve())}, key=len, reverse=True
            ):
                content = content.replace(absolute, portable)
        report.write_text(content)
        results.append(
            runner.read_klayout(report, job.cell, metadata[job.gds.resolve()][0])
        )
    return results
