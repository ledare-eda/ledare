# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The configurations of a bundled PDK's sign-off checks that Ledare's tests
read, from the runfiles of `//pdks/<pdk>:<pdk>_signoff`: the sign-off tool's
own (`tool_config`), the PDK's file before the build fills it from the PDK
package's estimates; the DRC tool's judge configuration (`judge`); and the
matching configuration, filled (`matching`). Each is the file that the
PDK's package compiles for the tool that reads it, in place of the catalogue
that step 2's 2.18 removed (proposals/done/pdk_packages.md, "Step 2's toolbox
split", "What 2.18 gives a home first").

`answers` gathers each hazard's answer of those files and of the PDK's list,
unfilled, into the message of an estimate's figures (`HazardAnswers`), by the
hazard's key, so that a test fills them from an estimate as the tools'
fillers do, or breaks one in a fixture; `left_out` and `poly_resistance`
read what the checks leave out and poly's resistance of their homes, which
that message held as the catalogue's until step 6 of
proposals/done/pdk_packages.md. Test-only: no program that draws, simulates or
checks imports it.
"""

from __future__ import annotations

from pathlib import Path
from typing import TypeVar

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.pdk import list_pb2, pdk_pb2, signoff_pb2, signoff_tool_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.drc import judge_config_pb2
from ledare.signoff.hot_carriers import hot_carriers_config_pb2
from ledare.signoff.matching import matching_config_pb2
from ledare.signoff.poly_currents import poly_currents_config_pb2
from third_party.drc import rules_pb2

_Message = TypeVar("_Message", bound=Message)


def _located(pdk: pdk_lib.Pdk, name: str) -> Path | None:
    """The file `name` of `pdk`'s package in the runfiles, None where they
    don't hold it."""
    rlocation = ledare_runfiles.own_path(f"pdks/{pdk.name}/{name}")
    found = runfiles.Create()
    located = found.Rlocation(rlocation) if found is not None else None
    if located is None or not Path(located).exists():
        return None
    return Path(located)


def _read(pdk: pdk_lib.Pdk, name: str, message: type[_Message]) -> _Message:
    """The file `name` of `pdk`'s package, read as `message`; a
    FileNotFoundError, naming the library that carries it, where the
    runfiles don't."""
    located = _located(pdk, name)
    if located is None:
        raise FileNotFoundError(
            f"{ledare_runfiles.own_path(f'pdks/{pdk.name}/{name}')} is not in the "
            f"runfiles; depend on //pdks/{pdk.name}:{pdk.name}_signoff"
        )
    return message.FromString(located.read_bytes())


def path_of(pdk: pdk_lib.Pdk, name: str) -> Path:
    """The file `name` of `pdk`'s package, which `_read` reads: of
    "signoff_tool_config_own.binpb", "drc_tool_judge.binpb" or
    "matching_config.binpb", the path that a program is given."""
    located = _located(pdk, name)
    if located is None:
        raise FileNotFoundError(f"pdks/{pdk.name}/{name} is not in the runfiles")
    return located


def tool_config_path(pdk: pdk_lib.Pdk) -> Path:
    """`pdk`'s sign-off tool's configuration filled from the PDK package's
    estimates, as its runs and its test read it (`--config`)."""
    return path_of(pdk, "signoff_tool_config.binpb")


def judge_path(pdk: pdk_lib.Pdk) -> Path:
    """`pdk`'s DRC tool's judge configuration, as the DRC test reads it
    (`--config`)."""
    return path_of(pdk, "drc_tool_judge.binpb")


def tool_config(pdk: pdk_lib.Pdk) -> signoff_tool_pb2.SignoffToolConfig:
    """`pdk`'s sign-off tool's own configuration, compiled and unfilled:
    the fourteen hazards that the sign-off program checks, the hazards that
    every report begins with as unchecked, and the package's matched-cut
    guidelines."""
    return _read(
        pdk, "signoff_tool_config_own.binpb", signoff_tool_pb2.SignoffToolConfig
    )


def judge(pdk: pdk_lib.Pdk) -> judge_config_pb2.DrcJudgeConfig:
    """`pdk`'s DRC tool's judge configuration: each hazard beside `drc`
    that a deck answers, with its rules, and the package's guidelines that
    Ledare's checks judge."""
    return _read(pdk, "drc_tool_judge.binpb", judge_config_pb2.DrcJudgeConfig)


def matching(pdk: pdk_lib.Pdk) -> matching_config_pb2.MatchingConfig:
    """`pdk`'s matching configuration: its figures of the matching check,
    filled from the PDK package's estimates of `matching`, poly's resistance
    per square, and the fill's records."""
    return _read(pdk, "matching_config.binpb", matching_config_pb2.MatchingConfig)


def matching_figures(pdk: pdk_lib.Pdk) -> signoff_pb2.MatchingFigures:
    """`pdk`'s own figures of the matching check, compiled and unfilled,
    which `matching` holds filled from the PDK package's estimates."""
    return _read(pdk, "_matching_config/figures.binpb", signoff_pb2.MatchingFigures)


def answers(pdk: pdk_lib.Pdk) -> signoff_pb2.HazardAnswers:
    """Each hazard's answer of `pdk`'s files, as the PDK gives it, before an
    estimate fills it, gathered into the message of an estimate's figures by
    its key: the descriptor's four, which drawing and planning read; the
    sign-off tool's own others; each pool check's tool's own; the antenna's
    deck, of the DRC tool's judge configuration; and of the PDK's list, each
    entry that it lists unimplemented, unchecked with its reason; and the
    matching figures. A test's, which fills them from an estimate as the
    tools' fillers do, or breaks one in a fixture."""
    found = signoff_pb2.HazardAnswers()
    tool = tool_config(pdk)
    figures = signoff_pb2.HazardAnswers.DESCRIPTOR
    assert figures is not None
    for field, value in tool.ListFields():
        if field.name in figures.fields_by_name and field.message_type is not None:
            getattr(found, field.name).CopyFrom(value)
    for field, value in pdk.descriptor.signoff.ListFields():
        getattr(found, field.name).CopyFrom(value)
    for key, name, message in (
        (
            "hot_carriers",
            f"{pdk.name}_hot_carriers_config.binpb",
            hot_carriers_config_pb2.HotCarriersConfig,
        ),
        (
            "poly_currents",
            f"{pdk.name}_poly_currents_config.binpb",
            poly_currents_config_pb2.PolyCurrentsConfig,
        ),
        (
            "narrow_poly",
            f"{pdk.name}_narrow_poly_config.binpb",
            poly_currents_config_pb2.PolyCurrentsConfig,
        ),
    ):
        if _located(pdk, name) is None:
            continue
        getattr(found, key).CopyFrom(_read(pdk, name, message).own)
    for key, name, message in (
        (
            "resistor_currents",
            f"{pdk.name}_resistor_currents_config.binpb",
            signoff_pb2.ResistorCurrents,
        ),
        (
            "preferred_resistor_currents",
            f"{pdk.name}_preferred_resistor_currents_config.binpb",
            signoff_pb2.ResistorCurrents,
        ),
        (
            "high_voltage_wells",
            f"{pdk.name}_high_voltage_wells.binpb",
            signoff_pb2.HighVoltageWells,
        ),
        ("diode_bias", f"{pdk.name}_diode_bias.binpb", signoff_pb2.DiodeBias),
    ):
        if _located(pdk, name) is not None:
            getattr(found, key).CopyFrom(_read(pdk, name, message))
    found.matching.CopyFrom(matching_figures(pdk))
    drc = judge(pdk)
    for hazard in drc.hazards:
        if hazard.key in figures.fields_by_name:
            answer = getattr(found, hazard.key)
            answer.deck.CopyFrom(hazard.deck)
            answer.source = hazard.source
            answer.guideline = hazard.guideline
    listed = _read(pdk, f"{pdk.name}_list.binpb", list_pb2.PdkList)
    for entry in listed.checks:
        kind = entry.WhichOneof("kind")
        if kind == "unimplemented" and entry.key in figures.fields_by_name:
            answer = getattr(found, entry.key)
            if answer.WhichOneof("answer") is None:
                answer.unchecked.reason = entry.unimplemented.reason
    return found


def left_out(pdk: pdk_lib.Pdk) -> signoff_pb2.LeftOut:
    """What `pdk`'s sources leave out of DRC and of the matching test's
    rules, and why, of its list: its `drc` entry's omissions and its
    matching invariant's."""
    found = signoff_pb2.LeftOut()
    listed = _read(pdk, f"{pdk.name}_list.binpb", list_pb2.PdkList)
    for entry in listed.checks:
        if entry.key == "drc":
            found.drc.extend(
                signoff_pb2.Omission(
                    what=o.what, reason=o.reason, guideline=o.guideline
                )
                for o in entry.left_out
            )
    for invariant in listed.invariant_left_out:
        if invariant.key == "matching":
            found.matching.extend(
                signoff_pb2.Omission(
                    what=o.what, reason=o.reason, guideline=o.guideline
                )
                for o in invariant.left_out
            )
    return found


def matched_cut_guidelines(
    pdk: pdk_lib.Pdk,
) -> list[signoff_pb2.MatchedCutGuideline]:
    """The DRC package's guidelines of the matched cuts' check on `pdk`, of
    its DRC tool's judge configuration, none where the runfiles hold no
    such file, as of a PDK of a test's own."""
    if _located(pdk, "drc_tool_judge.binpb") is None:
        return []
    return list(judge(pdk).package_guidelines.matched_cuts)


def poly_resistance(pdk: pdk_lib.Pdk) -> pdk_pb2.LayerResistance | None:
    """Poly's resistance per square on `pdk`, of its poly current check's
    configuration, None where its package has none."""
    poly = f"{pdk.name}_poly_currents_config.binpb"
    if _located(pdk, poly) is None:
        return None
    return _read(pdk, poly, poly_currents_config_pb2.PolyCurrentsConfig).poly_resistance


# The ledger's purpose of each of the list's spec-held purposes, and its
# source of each source, as the table's lines map them
# (ledare/signoff/table/lines.rs, `purpose_from_list`), not by their names,
# which differ: `SPEC_HELD_PURPOSE_OTHER` is `other_purpose`.
_PURPOSES = {
    list_pb2.SPEC_HELD_PURPOSE_UNSPECIFIED: rules_pb2.purpose_unspecified,
    list_pb2.SPEC_HELD_PURPOSE_MANUFACTURING_YIELD: rules_pb2.manufacturing_yield,
    list_pb2.SPEC_HELD_PURPOSE_MATCHING_VARIATION: rules_pb2.matching_variation,
    list_pb2.SPEC_HELD_PURPOSE_ELECTRICAL_PERFORMANCE: rules_pb2.electrical_performance,
    list_pb2.SPEC_HELD_PURPOSE_RELIABILITY: rules_pb2.reliability,
    list_pb2.SPEC_HELD_PURPOSE_RF_NOISE: rules_pb2.rf_noise,
    list_pb2.SPEC_HELD_PURPOSE_OTHER: rules_pb2.other_purpose,
}
_SOURCES = {
    list_pb2.SPEC_HELD_PURPOSE_SOURCE_UNSPECIFIED: rules_pb2.purpose_source_unspecified,
    list_pb2.SPEC_HELD_PURPOSE_SOURCE_STATED: rules_pb2.stated,
    list_pb2.SPEC_HELD_PURPOSE_SOURCE_PACKAGE_READING: rules_pb2.package_reading,
}


def purpose_attribution(item: list_pb2.SpecHeldPurpose) -> rules_pb2.PurposeAttribution:
    """A spec-held entry's purpose of the PDK's list as the ledger states one;
    a value that neither enum names is unspecified, as the table reads it."""
    return rules_pb2.PurposeAttribution(
        purpose=_PURPOSES.get(item.purpose, rules_pb2.purpose_unspecified),
        source=_SOURCES.get(item.source, rules_pb2.purpose_source_unspecified),
        reason=item.reason,
        manual_words=item.manual_words,
    )
