# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The electromigration check of a target, as its report action measures
it (`measure_target`): its Rust program (electromigration_report.rs, of the
crate `signoff_electromigration`'s check.rs), run as a process on the files
that its action reads (signoff/pool_program.py), as a sweep measures a
block with it (proposals/done/layout_in_rust.md, step 16g), on the tool's
configuration of the block that it is given (`config`), the PDK's limits
filled from its estimates as the block takes them, which the check's
fixtures are measured by too (electromigration_fixtures.py, step 16j), and
which the tool's filler writes for a block's action
(fill_electromigration.rs; proposals/done/pdk_packages.md, "Step 2's toolbox
split", 2.16). Its test's verdict is electromigration_reading.rs's, which no
action's program contains."""

from __future__ import annotations

from ledare import runfiles as ledare_runfiles
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.fingers import FingerError
from ledare.layout.tech import Tech, TechError
from ledare.pdk import (
    check_estimates,
    descriptor_answers,
    descriptor_answers_pb2,
    planned_estimates,
)
from ledare.pdk import pdk as pdk_lib
from ledare.requirements import RequirementError
from ledare.signoff import pool, pool_program
from ledare.signoff.electromigration import (
    electromigration_config_pb2,
    electromigration_report_pb2,
)
from ledare.signoff.electromigration.limits import Limits
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.readings import Readings

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path(
    "ledare/toolbox/signoff/electromigration/electromigration_report_program"
)

# What reading the pool in process raises that the check reports, its
# report's error, as check.py's `measure_target` reported it: a PDK without
# limits, a use without a lifetime or that no limits cover, a layout or a
# circuit that the check can't measure.
REPORTED = (ElectromigrationError, FingerError, RequirementError, TechError)


def answers(
    pdk: pdk_lib.Pdk, limits: Limits | None = None
) -> descriptor_answers_pb2.DescriptorAnswers:
    """The answers of the PDK's limits as the block takes them: `pdk`'s
    own, unfilled, or, given `limits`, the PDK's filled from Ledare's
    estimates, with their deratings and the columns that the block
    declines, as the `electromigration` answers set's file held them."""
    if limits is None:
        own = check_estimates.Filled(pdk.descriptor.signoff, ())
        taken = planned_estimates.Taken(own, {}, {})
    else:
        taken = planned_estimates.Taken(
            limits.filled, dict(limits.deratings), dict(limits.declined)
        )
    return descriptor_answers.record(taken)


def config(
    pdk: pdk_lib.Pdk, limits: Limits | None = None
) -> electromigration_config_pb2.ElectromigrationConfig:
    """The tool's configuration of the block that the check's program
    reads, in place of its action's, which the tool's filler writes
    (fill_electromigration.rs): the PDK's own limits, `pdk`'s, and those
    limits as the block takes them (`answers`), with each fill's record and
    what it takes of each planned estimate."""
    taken = answers(pdk, limits)
    return electromigration_config_pb2.ElectromigrationConfig(
        own=pdk.descriptor.signoff.electromigration,
        answers=taken.answers.electromigration,
        fills=taken.fills,
        planned=taken.planned,
    )


def measure_target(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    readings: Readings,
    target: str,
    limits: Limits | None = None,
    in_process: bool = False,
) -> electromigration_report_pb2.ElectromigrationReport:
    """The report that `target`'s check action writes of `cell`, the layout
    of `package`, whose block's spec and pool it reads in `readings`
    (signoff/readings.py), on `tech`'s PDK, or on `limits`', the PDK's
    filled from Ledare's estimates, whose each one it names (`answers`):
    its program's, run as a process. What kept it from measuring (a PDK
    without limits, a use that states no lifetime, or that no limits
    cover, a layout or a circuit that it can't measure) is its `error`,
    naming the column above the PDK's hottest that the block declines where
    that leaves the use uncovered, but `in_process`, as a sweep reads it,
    whose error is the check's own. Raises what the program failed with,
    as the Python raised it."""
    given = pool.Given(
        target,
        tech.pdk if limits is None else limits.pdk,
        package,
        cell,
        readings,
        None,
    )
    return electromigration_report_pb2.ElectromigrationReport.FromString(
        pool_program.run(
            PROGRAM,
            given,
            None,
            REPORTED,
            cells=True,
            configs=(config(tech.pdk, limits).SerializeToString(),),
            limits=True,
            in_process=in_process,
            kind="electromigration",
        )
    )
