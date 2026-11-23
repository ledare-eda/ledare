"""CLI that validates a block's exceptions file and extracts per-check binaries.

Accepts `@<argfile>` (both direct filesystem paths from Bazel actions and
runfile rlocations via `ledare.arguments`) so Bazel rules can pass all check
metadata and output paths cleanly.
"""

from __future__ import annotations

import argparse
import sys
from collections import defaultdict
from collections.abc import Sequence
from pathlib import Path

from ledare import arguments, exceptions


def _parse_bool(value: str, flag: str, field_name: str) -> bool:
    lowered = value.strip().lower()
    if lowered in ("true", "1"):
        return True
    if lowered in ("false", "0"):
        return False
    raise ValueError(f"{flag}: {field_name} must be true/false or 1/0, got {value!r}")


def _parse_flag01(value: str, flag: str, field_name: str) -> bool:
    if value == "1":
        return True
    if value == "0":
        return False
    raise ValueError(f"{flag}: {field_name} must be 0 or 1, got {value!r}")


def _parse_readers(
    raw_readers: Sequence[str],
    target: str,
) -> dict[str, exceptions.TargetSpec]:
    if not raw_readers:
        raise ValueError("at least one --reader is required")
    readers: dict[str, exceptions.TargetSpec] = {}
    for raw in raw_readers:
        parts = raw.split("|")
        if len(parts) != 4:
            raise ValueError(
                f"--reader={raw!r} must be "
                "<target>|<pdk1>,<pdk2>,...|<layout:0|1>|<spec:0|1>"
            )
        name, raw_pdks, raw_layout, raw_spec = parts
        if not name or name != name.strip():
            raise ValueError(
                f"--reader={raw!r}: target name must be non-empty and trimmed"
            )
        if name in readers:
            raise ValueError(f"--reader names target {name!r} more than once")
        processes: list[str] = []
        if raw_pdks:
            seen_pdks: set[str] = set()
            for pdk in raw_pdks.split(","):
                if not pdk or pdk != pdk.strip():
                    raise ValueError(
                        f"--reader={raw!r}: empty or untrimmed PDK in {raw_pdks!r}"
                    )
                if pdk in seen_pdks:
                    raise ValueError(f"--reader={raw!r}: duplicate PDK {pdk!r}")
                seen_pdks.add(pdk)
                processes.append(pdk)
        layout = _parse_flag01(raw_layout, f"--reader={raw}", "layout")
        spec = _parse_flag01(raw_spec, f"--reader={raw}", "spec")
        readers[name] = exceptions.TargetSpec(
            processes=tuple(processes),
            layout=layout,
            spec=spec,
        )
    if target not in readers:
        raise ValueError(
            f"--target={target!r} is not among --reader targets "
            f"({', '.join(sorted(readers))})"
        )
    return readers


def _parse_checks(raw_checks: Sequence[str]) -> dict[str, exceptions.CheckSpec]:
    checks: dict[str, exceptions.CheckSpec] = {}
    for raw in raw_checks:
        parts = raw.split("|")
        if len(parts) != 6 or not parts[0]:
            raise ValueError(
                f"--check={raw!r} must be "
                "<name>|<figure>|<layout>|<opt_out>|<spec>|<unfinished>"
            )
        name, figure, layout, opt_out, spec, unfinished = parts
        if name in checks:
            raise ValueError(f"--check names {name!r} more than once")
        checks[name] = exceptions.CheckSpec(
            figure=_parse_bool(figure, f"--check={raw}", "figure"),
            layout=_parse_bool(layout, f"--check={raw}", "layout"),
            opt_out=_parse_bool(opt_out, f"--check={raw}", "opt_out"),
            spec=_parse_bool(spec, f"--check={raw}", "spec"),
            unfinished=_parse_bool(unfinished, f"--check={raw}", "unfinished"),
        )
    return checks


def _parse_pair_map(raw_pairs: Sequence[str], flag: str) -> dict[str, set[str]]:
    mapping: dict[str, set[str]] = defaultdict(set)
    for raw in raw_pairs:
        pdk, sep, item = raw.partition("|")
        if not sep or not pdk or not item:
            raise ValueError(f"{flag}={raw!r} must be <pdk>|<name>")
        mapping[pdk].add(item)
    return dict(mapping)


def _parse_out_checks(raw_outputs: Sequence[str]) -> list[tuple[str, str, Path]]:
    outputs: list[tuple[str, str, Path]] = []
    for raw in raw_outputs:
        parts = raw.split("|", 2)
        if len(parts) != 3 or not parts[0] or not parts[1] or not parts[2]:
            raise ValueError(f"--out-check={raw!r} must be <pdk>|<check>|<path>")
        outputs.append((parts[0], parts[1], Path(parts[2])))
    return outputs


def _parse_out_guidelines(raw_outputs: Sequence[str]) -> list[tuple[str, Path]]:
    outputs: list[tuple[str, Path]] = []
    for raw in raw_outputs:
        pdk, sep, path = raw.partition("|")
        if not sep or not pdk or not path:
            raise ValueError(f"--out-guidelines={raw!r} must be <pdk>|<path>")
        outputs.append((pdk, Path(path)))
    return outputs


def _parse_out_opt_outs(raw_outputs: Sequence[str]) -> list[tuple[str, Path]]:
    outputs: list[tuple[str, Path]] = []
    for raw in raw_outputs:
        check, sep, path = raw.partition("|")
        if not sep or not check or not path:
            raise ValueError(f"--out-opt-out={raw!r} must be <check>|<path>")
        outputs.append((check, Path(path)))
    return outputs


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--file",
        required=True,
        type=Path,
        help="path to the block's exceptions .txtpb file",
    )
    parser.add_argument(
        "--target",
        required=True,
        help="target name to validate and extract for",
    )
    parser.add_argument(
        "--reader",
        action="append",
        default=[],
        help=(
            "target that reads this file: "
            "<target>|<pdk1>,<pdk2>,...|<layout:0|1>|<spec:0|1> (repeatable)"
        ),
    )
    parser.add_argument(
        "--known-pdk",
        action="append",
        default=[],
        help="known PDK name across Ledare (repeatable)",
    )
    parser.add_argument(
        "--unfinished",
        action="append",
        default=[],
        help="process on which the target declares itself unfinished (repeatable)",
    )
    parser.add_argument(
        "--check",
        action="append",
        default=[],
        help="check specification <name>|<figure>|<layout>|<opt_out>|<spec>|<unfinished>",
    )
    parser.add_argument(
        "--guideline-check",
        action="append",
        default=[],
        help="guideline check mapping <pdk>|<check>",
    )
    parser.add_argument(
        "--guideline-matching-rule",
        action="append",
        default=[],
        help="guideline matching rule mapping <pdk>|<rule>",
    )
    parser.add_argument(
        "--out-check",
        action="append",
        default=[],
        help="output path for one CheckExceptions binary: <pdk>|<check>|<path>",
    )
    parser.add_argument(
        "--out-guidelines",
        action="append",
        default=[],
        help="output path for one GuidelineDeclines binary: <pdk>|<path>",
    )
    parser.add_argument(
        "--out-opt-out",
        action="append",
        default=[],
        help="output path for one opt-out-only CheckExceptions binary: <check>|<path>",
    )
    return parser


def _expand_argv(argv: Sequence[str]) -> list[str]:
    """Expands `@<path>` (direct filesystem path or runfile rlocation)."""
    resolved: list[str] = []
    for arg in argv:
        if arg == "@":
            raise ValueError("@ names no file of arguments: give its path, @<path>")
        if not arg.startswith("@"):
            resolved.append(arg)
            continue
        ref = arg[1:]
        direct = Path(ref)
        if direct.exists():
            resolved.extend(direct.read_text(encoding="utf-8").splitlines())
        else:
            resolved.extend(arguments.expanded([arg]))
    return resolved


def main(argv: Sequence[str]) -> int:
    try:
        expanded = _expand_argv(argv)
    except (OSError, UnicodeDecodeError, ValueError) as error:
        print(f"argument file error: {error}", file=sys.stderr)
        return 2

    parser = _parser()
    args = parser.parse_args(expanded)
    try:
        readers = _parse_readers(args.reader, args.target)
        checks = _parse_checks(args.check)
        guideline_checks = _parse_pair_map(args.guideline_check, "--guideline-check")
        guideline_matching_rules = _parse_pair_map(
            args.guideline_matching_rule, "--guideline-matching-rule"
        )
        out_checks = _parse_out_checks(args.out_check)
        out_guidelines = _parse_out_guidelines(args.out_guidelines)
        out_opt_outs = _parse_out_opt_outs(args.out_opt_out)
    except ValueError as error:
        print(str(error), file=sys.stderr)
        return 2

    known_pdks: Sequence[str] | None = args.known_pdk if args.known_pdk else None
    try:
        source_text = args.file.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError, ValueError) as error:
        print(f"{args.file}: {error}", file=sys.stderr)
        return 1

    try:
        extracted = exceptions.parse_and_extract(
            source_text,
            source=str(args.file),
            target=args.target,
            readers=readers,
            checks=checks,
            guideline_checks=guideline_checks,
            guideline_matching_rules=guideline_matching_rules,
            known_pdks=known_pdks,
            unfinished_pdks=args.unfinished,
        )
    except exceptions.ExceptionsError as error:
        print(str(error), file=sys.stderr)
        return 1

    for pdk, check, path in out_checks:
        if (pdk, check) not in extracted.checks:
            print(
                f"--out-check requests ({pdk!r}, {check!r}), which is not in "
                "the target's PDKs and checks",
                file=sys.stderr,
            )
            return 2

    for pdk, path in out_guidelines:
        if pdk not in extracted.guidelines:
            print(
                f"--out-guidelines requests {pdk!r}, which is not in the target's PDKs",
                file=sys.stderr,
            )
            return 2

    for check, path in out_opt_outs:
        spec = checks.get(check)
        if spec is None or not spec.opt_out:
            print(
                f"--out-opt-out requests {check!r}, which is not an opt-out check",
                file=sys.stderr,
            )
            return 2

    for pdk, check, path in out_checks:
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(
                extracted.checks[(pdk, check)].SerializeToString(deterministic=True)
            )
        except (OSError, ValueError) as error:
            print(f"{path}: {error}", file=sys.stderr)
            return 1

    for pdk, path in out_guidelines:
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(
                extracted.guidelines[pdk].SerializeToString(deterministic=True)
            )
        except (OSError, ValueError) as error:
            print(f"{path}: {error}", file=sys.stderr)
            return 1

    for check, path in out_opt_outs:
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(
                exceptions.opt_out_message(extracted, check).SerializeToString(
                    deterministic=True
                )
            )
        except (OSError, ValueError) as error:
            print(f"{path}: {error}", file=sys.stderr)
            return 1

    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
