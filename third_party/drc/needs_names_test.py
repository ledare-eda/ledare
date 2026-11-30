# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check that the ledger's needs name features of the pinned sources.

A needed layer's GDS pair must be in one of the PDK's pinned layer maps,
under the needed name or that name with a purpose or note dropped. A
needed device class written as an identifier must be a word of the pinned
manual or of the PDK's device library: its models, its Magic technology
and its netgen setup. Ledger classes written as phrases ("OTP cell",
"RF FET in Table H5") describe what the manual describes without naming a
device, and are not checked here.
"""

from __future__ import annotations

import csv
import re
import sys
import tempfile
import unittest
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from third_party.drc import magic_rules
from third_party.drc import rules_pb2 as pb

PDK = sys.argv.pop(1)
MANUAL = sys.argv.pop(1)
LIBRARY = sys.argv.pop(1)
LEDGER = sys.argv.pop(1)

_IDENTIFIER = re.compile(r"[A-Za-z0-9_]+")


@dataclass(frozen=True)
class Sources:
    """Where one PDK's pinned layer maps and device names are."""

    # From the manual's marker file up to the manual's root.
    manual_depth: int
    manual_text: tuple[str, ...]
    # The manual's layer table, and its name, layer and datatype columns;
    # one column for both numbers holds them as "layer:datatype".
    layer_table: str
    layer_columns: tuple[int, ...]
    library_text: tuple[str, ...]
    lyp: str
    tech: str
    # The prefix that the library's own cells add to its device names.
    cell_prefix: str = ""


SOURCES = {
    "sky130A": Sources(
        manual_depth=1,
        manual_text=(
            "docs/rules/**/*.csv",
            "docs/rules/**/*.rst",
            "docs/rules/layers/table-f2a-lvs.tsv",
            "docs/contents/**/*.rst",
            "docs/known_issues.rst",
            "docs/verification.rst",
        ),
        layer_table="docs/rules/gds_layers.csv",
        layer_columns=(0, 2),
        library_text=(
            "sky130A/libs.tech/ngspice/**/*",
            "sky130A/libs.ref/sky130_fd_pr/spice/*",
            "sky130A/libs.tech/magic/sky130A.tech",
            "sky130A/libs.tech/netgen/*.tcl",
        ),
        lyp="sky130A/libs.tech/klayout/tech/sky130A.lyp",
        tech="sky130A/libs.tech/magic/sky130A.tech",
    ),
    "gf180mcuD": Sources(
        manual_depth=3,
        manual_text=(
            "docs/physical_verification/design_manual/tables_clear/*.csv",
            "docs/physical_verification/design_manual/drm_*.rst",
        ),
        layer_table=(
            "docs/physical_verification/design_manual/tables_clear/06_Drawn_layer10.csv"
        ),
        layer_columns=(1, 3, 4),
        library_text=(
            "gf180mcuD/libs.tech/ngspice/*",
            "gf180mcuD/libs.tech/magic/gf180mcuD.tech",
            "gf180mcuD/libs.tech/netgen/*",
        ),
        lyp="gf180mcuD/libs.tech/klayout/tech/gf180mcu.lyp",
        tech="gf180mcuD/libs.tech/magic/gf180mcuD.tech",
        # As the PDK's KLayout cells name them: gf180mcu_fd_pr__npn.
        cell_prefix="gf180mcu_fd_pr__",
    ),
}

# Per PDK: a device class the library names, and needs that no pinned
# source names, with the issue each must raise. The sky130A ones are
# names that the ledger once had.
_NAMED = {"sky130A": "sky130_fd_pr__nfet_01v8", "gf180mcuD": "nfet_03v3"}
_INVENTED: dict[str, tuple[tuple[str | tuple[str, int, int], str], ...]] = {
    "sky130A": (
        ("nwell_resistor", "no pinned source names device class nwell_resistor"),
        (("diode_id", 81, 23), r"81/23 is .*, not diode_id"),
        (("viatop", 72, 44), r"no pinned layer map has viatop \(72/44\)"),
        # A dotted layer name the maps give stays whole: areaid.ce is
        # 81/2, and 81/23 is another areaid.
        (("areaid.ce", 81, 23), r"81/23 is .*, not areaid.ce"),
    ),
    "gf180mcuD": (
        ("nwell_resistor", "no pinned source names device class nwell_resistor"),
        (("Metal1_Res", 110, 5), r"110/5 is .*, not Metal1_Res"),
        (("Metal1_Res:pin", 110, 5), r"110/5 is .*, not Metal1_Res:pin"),
        (("viatop", 72, 44), r"no pinned layer map has viatop \(72/44\)"),
    ),
}


def _locate(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(path) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"runfile not found: {path}")
    return Path(found).absolute()


def _files(root: Path, patterns: tuple[str, ...]) -> list[Path]:
    files = [path for pattern in patterns for path in root.glob(pattern)]
    files = [path for path in files if path.is_file()]
    if not files:
        raise FileNotFoundError(f"no pinned files under {root}: {patterns}")
    return files


def layer_maps(
    sources: Sources, manual: Path, library: Path
) -> dict[tuple[int, int], set[str]]:
    """Each GDS pair's names in the manual's table, KLayout's and Magic's."""
    names: dict[tuple[int, int], set[str]] = {}

    def add(name: str, layer: str, datatype: str) -> None:
        name = re.sub(r"\(\d+\)", "", name).strip().casefold()
        names.setdefault((int(layer), int(datatype)), set()).add(name)

    table = (manual / sources.layer_table).read_text(encoding="utf-8")
    for row in list(csv.reader(table.splitlines()))[1:]:
        if len(row) <= max(sources.layer_columns):
            continue
        name, *numbers = (row[column].strip() for column in sources.layer_columns)
        if len(numbers) == 1:
            numbers = numbers[0].split(":")
        if len(numbers) == 2 and all(number.isdigit() for number in numbers):
            add(name, *numbers)
    lyp = (library / sources.lyp).read_text(encoding="utf-8")
    for match in re.finditer(r"<name>(.*?) - (\d+)/(\d+)</name>", lyp):
        # KLayout names a layer and its purpose: ccu1m.mask.
        add(match[1], match[2], match[3])
        add(match[1].rsplit(".", 1)[0], match[2], match[3])
    for match in re.finditer(r"<source>(\S+) (\d+)/(\d+)@\d+</source>", lyp):
        add(match[1], match[2], match[3])
    for line in magic_rules.section(library / sources.tech, "cifinput"):
        match = re.fullmatch(r"calma\s+([A-Za-z]\S*)\s+(\d+)\s+(\d+)", line)
        if match:
            add(match[1], match[2], match[3])
    return names


def words(sources: Sources, manual: Path, library: Path) -> set[str]:
    """Every identifier in the pinned manual and device library."""
    found: set[str] = set()
    for path in (
        *_files(manual, sources.manual_text),
        *_files(library, sources.library_text),
    ):
        text = path.read_text(encoding="utf-8", errors="replace")
        found.update(_IDENTIFIER.findall(text))
    # Device names and their types can live in included technology files.
    # Read their declarations through the same include-aware section reader
    # as the rule inventory, rather than scanning unrelated .tech files.
    for section in ("types", "aliases", "extract"):
        for line in magic_rules.section(library / sources.tech, section):
            found.update(_IDENTIFIER.findall(line))
    return found


def _needs(data: pb.RuleLedger) -> Iterator[tuple[str, pb.Needs]]:
    for rule in data.rules:
        yield rule.key, rule.needs
        for case in rule.cases:
            if case.HasField("needs"):
                yield f"{rule.key}/{case.name}", case.needs


def _names(name: str, known: set[str]) -> set[str]:
    """A need's layer name less its purpose or note.

    A dotted name that a map gives, as areaid.de, stays whole; otherwise a
    purpose after a dot goes too, as of met4.fuse.
    """
    name = re.split(r" \(|:", name.casefold(), maxsplit=1)[0]
    return {name} if name in known else {name, name.split(".", 1)[0]}


def unpinned(
    data: pb.RuleLedger,
    maps: dict[tuple[int, int], set[str]],
    known: set[str],
    cell_prefix: str,
) -> list[str]:
    """Needed layers and identifier classes that no pinned source names."""
    issues: list[str] = []
    named = {name for names in maps.values() for name in names}
    for label, needs in _needs(data):
        groups = needs.any_of
        for layer in (
            *needs.layers,
            *(item for group in groups for item in group.layers),
        ):
            pair = (layer.layer, layer.datatype)
            where = f"{pair[0]}/{pair[1]}"
            if pair not in maps:
                issues.append(
                    f"{label}: no pinned layer map has {layer.name} ({where})"
                )
            elif not _names(layer.name, named) & maps[pair]:
                issues.append(
                    f"{label}: {where} is {sorted(maps[pair])}, not {layer.name}"
                )
        for name in (
            *needs.device_classes,
            *(item for group in groups for item in group.device_classes),
        ):
            if (
                _IDENTIFIER.fullmatch(name)
                and name.removeprefix(cell_prefix) not in known
            ):
                issues.append(f"{label}: no pinned source names device class {name}")
    return issues


class NeedsNamesTest(unittest.TestCase):
    sources: Sources
    maps: dict[tuple[int, int], set[str]]
    known: set[str]
    data: pb.RuleLedger

    @classmethod
    def setUpClass(cls) -> None:
        cls.sources = SOURCES[PDK]
        manual = _locate(MANUAL).parents[cls.sources.manual_depth]
        library = _locate(LIBRARY).parent
        cls.maps = layer_maps(cls.sources, manual, library)
        cls.known = words(cls.sources, manual, library)
        cls.data = text_format.Parse(
            _locate(LEDGER).read_text(encoding="utf-8"), pb.RuleLedger()
        )

    def _issues(self, data: pb.RuleLedger) -> list[str]:
        return unpinned(data, self.maps, self.known, self.sources.cell_prefix)

    def test_needs_name_pinned_features(self) -> None:
        self.assertEqual(self.data.pdk, PDK)
        self.assertEqual(self._issues(self.data), [])

    def test_split_technology_sources(self) -> None:
        """Included input mappings and extracted device names are evidence."""
        sources = Sources(
            manual_depth=0,
            manual_text=("manual.csv",),
            layer_table="manual.csv",
            layer_columns=(0, 1, 2),
            library_text=("models.spice",),
            lyp="layers.lyp",
            tech="main.tech",
        )
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "manual.csv").write_text("name,layer,datatype\n")
            (root / "models.spice").write_text("* device models\n")
            (root / "layers.lyp").write_text("<layer-properties/>\n")
            (root / "main.tech").write_text(
                "# calma comment_only 91 7\n"
                "types\nactive nfet\nend\naliases\nend\n"
                "include input\ninclude extraction\n"
            )
            (root / "input.tech").write_text(
                "cifinput\nstyle import\ncalma split_layer 91 7\nend\n"
            )
            (root / "extraction.tech").write_text(
                "extract\nstyle ngspice\ndevice mosfet split_device nfet\nend\n"
            )
            self.assertEqual(
                layer_maps(sources, root, root), {(91, 7): {"split_layer"}}
            )
            self.assertIn("split_device", words(sources, root, root))

    def test_invented_names_fail(self) -> None:
        for where in ("rule", "case", "choice"):
            for value, message in _INVENTED[PDK]:
                with self.subTest(where=where, value=value):
                    data = pb.RuleLedger()
                    data.CopyFrom(self.data)
                    rule = next(rule for rule in data.rules if rule.cases)
                    needs = rule.cases[0].needs if where == "case" else rule.needs
                    target = needs.any_of.add() if where == "choice" else needs
                    if isinstance(value, str):
                        target.device_classes.append(value)
                    else:
                        name, layer, datatype = value
                        target.layers.add(name=name, layer=layer, datatype=datatype)
                    issues = self._issues(data)
                    self.assertEqual(len(issues), 1, issues)
                    self.assertRegex(issues[0], message)

    def test_phrases_and_library_prefix(self) -> None:
        data = pb.RuleLedger()
        data.CopyFrom(self.data)
        needs = data.rules[0].needs
        needs.device_classes.append("a phrase that names no device")
        needs.device_classes.append(self.sources.cell_prefix + _NAMED[PDK])
        self.assertEqual(self._issues(data), [])
        needs.device_classes.append(self.sources.cell_prefix + "nfet_invented")
        self.assertEqual(len(self._issues(data)), 1)


if __name__ == "__main__":
    unittest.main()
