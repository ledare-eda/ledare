# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression checks for SPDX notices and the Bazel metadata comparison."""

import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from tools.lint.license_lint import (
    NO_SOURCE,
    UNASSIGNED,
    Rule,
    SourceNotices,
    check_rule,
    custom_license_ids,
    load_rules,
    read_notice,
)

APACHE = "//LICENSES:apache_2_0"
GPL = "//LICENSES:gpl_3_0_only"
IDS = {"Apache-2.0", "BSD-3-Clause", "GPL-3.0-only", "MIT", "PSF-2.0"}


def labels(*values: str) -> dict[str, object]:
    return {"type": "LABEL_LIST", "stringListValue": list(values)}


def notice(term: str, owner: str) -> str:
    return f"# SPDX-License-Identifier: {term}\n# SPDX-FileCopyrightText: {owner}\n"


def license_rule(term: str, owner: str, text: str | None = None) -> Rule:
    if text is None:
        text = {
            "Apache-2.0": "//LICENSES:Apache-2.0.txt",
            "BSD-3-Clause": "//third_party/licenses:MT19937-LICENSE.txt",
            "PSF-2.0": "//third_party/licenses:CPython-LICENSE.txt",
        }[term]
    return Rule(
        "_license",
        {
            "license_kinds": labels(f"@@rules_license+//licenses/spdx:{term}"),
            "license_text": labels(text),
            "copyright_notice": {"stringValue": owner},
        },
        (),
    )


class LicenseLintTest(unittest.TestCase):
    def test_compares_mixed_notices_against_bazel_terms_and_holders(self) -> None:
        package = "third_party/example"
        path = f"{package}/port.rs"
        source = f"//{package}:port.rs"
        target = f"//{package}:port"
        psf = f"//{package}:psf"
        bsd = f"//{package}:bsd"
        python = "Port authors"
        mt19937 = "Another holder"
        rules = {
            target: Rule(
                "rust_library",
                {"package_metadata": labels(psf, bsd), "srcs": labels(source)},
                (),
            ),
            psf: license_rule("PSF-2.0", python),
            bsd: license_rule("BSD-3-Clause", mt19937),
        }
        source_notice = read_notice(
            path,
            notice("PSF-2.0 AND BSD-3-Clause", python)
            + f"# SPDX-FileCopyrightText: {mt19937}\n",
            IDS,
            set(),
        )
        sources = SourceNotices(rules, {path: source_notice})
        check_rule(target, rules, sources, IDS)
        rules[psf] = license_rule("PSF-2.0", "Unrelated holder")
        with self.assertRaisesRegex(ValueError, "metadata disagrees"):
            check_rule(target, rules, sources, IDS)

    def test_requires_license_text_label(self) -> None:
        label = "//third_party/example:lic"
        rules = {label: license_rule("BSD-3-Clause", "Holder", "")}
        with self.assertRaisesRegex(ValueError, "must name its license text"):
            check_rule(label, rules, SourceNotices(rules, {}), IDS)

    def test_requires_existing_local_license_text(self) -> None:
        label = "//third_party/example:lic"
        rules = {
            label: license_rule(
                "BSD-3-Clause", "Holder", "//third_party/example:absent.txt"
            )
        }
        with self.assertRaisesRegex(ValueError, "missing license text .*absent.txt"):
            check_rule(label, rules, SourceNotices(rules, {}, paths=set()), IDS)

    def test_rejects_configurable_license_declarations(self) -> None:
        label = "//third_party/example:lic"
        for attribute in ("copyright_notice", "license_kinds", "license_text"):
            rule = license_rule("BSD-3-Clause", "Holder")
            rule.attributes[attribute] = {"type": "SELECTOR_LIST"}
            rules = {label: rule}
            with self.assertRaisesRegex(
                ValueError, f"{attribute} must have one unconditional value"
            ):
                check_rule(label, rules, SourceNotices(rules, {}), IDS)

    def test_rejects_conflicting_canonical_texts_for_custom_id(self) -> None:
        rules = {
            f"//{package}:LicenseRef-Example": Rule(
                "_license_kind",
                {"canonical_text": labels(f"//{package}:LICENSE.txt")},
                (),
            )
            for package in ("first", "second")
        }
        errors: list[str] = []
        self.assertEqual(
            custom_license_ids(
                rules, {"first/LICENSE.txt", "second/LICENSE.txt"}, errors
            ),
            {"LicenseRef-Example"},
        )
        self.assertEqual(len(errors), 1)
        self.assertIn("conflicting canonical license texts", errors[0])

    def test_query_reads_private_manual_incompatible_and_finalizer_rules(self) -> None:
        files = runfiles.Create()
        assert files is not None
        package = "tools/lint/license_fixture"
        query = files.Rlocation(os.environ["LICENSE_QUERY_RLOCATION"])
        assert query is not None
        rules = load_rules([Path(query)])
        self.assertEqual(
            set(rules),
            {
                f"//{package}:finalized",
                f"//{package}:license_query",
                f"//{package}:probe",
                f"//{package}:probe_private",
            },
        )
        self.assertEqual(rules[f"//{package}:finalized"].metadata(), (APACHE,))
        self.assertEqual(rules[f"//{package}:probe"].metadata(), (APACHE,))
        self.assertEqual(rules[f"//{package}:probe_private"].metadata(), (APACHE,))
        self.assertEqual(
            rules[f"//{package}:probe"].labels("actual"),
            (f"//{package}:probe_private",),
        )
        self.assertIn("manual", rules[f"//{package}:probe_private"].labels("tags"))
        self.assertEqual(
            rules[f"//{package}:probe_private"].labels("target_compatible_with"),
            ("@@platforms//:incompatible",),
        )

    def test_requires_first_party_metadata_on_manual_and_alias_rules(self) -> None:
        label = "//ledare:internal"
        for kind in ("genrule", "alias"):
            for metadata in ((), (UNASSIGNED,), (APACHE,), (GPL, APACHE)):
                rules = {label: Rule(kind, {"package_metadata": labels(*metadata)}, ())}
                with self.assertRaisesRegex(ValueError, "expected package_metadata"):
                    check_rule(
                        label,
                        rules,
                        SourceNotices(rules, {}, defaults={"ledare": GPL}),
                        IDS,
                    )
        rules = {
            label: Rule(
                "alias",
                {
                    "package_metadata": {"type": "SELECTOR_LIST"},
                },
                (),
            )
        }
        with self.assertRaisesRegex(ValueError, "one unconditional value"):
            check_rule(
                label, rules, SourceNotices(rules, {}, defaults={"ledare": GPL}), IDS
            )

    def test_expression_validation_and_patch_header(self) -> None:
        for invalid in (
            "MIT AND",
            "Made-Up-1.0",
            "(MIT OR Apache-2.0",
            "MIT WITH Fake-exception",
            "MIT+AND Apache-2.0",
            "MIT +",
        ):
            with self.assertRaises(ValueError):
                read_notice("file", notice(invalid, "Holder"), IDS, set())
        self.assertEqual(
            read_notice(
                "file",
                notice("MIT OR Apache-2.0 AND BSD-3-Clause", "Holder"),
                IDS,
                set(),
            ).alternatives,
            {frozenset({"MIT"}), frozenset({"Apache-2.0", "BSD-3-Clause"})},
        )
        with self.assertRaisesRegex(ValueError, "missing"):
            read_notice(
                "file.patch", "--- a/file\n" + notice("MIT", "Holder"), IDS, set()
            )

    def test_mixed_generated_and_aggregated_sources(self) -> None:
        pkg = "third_party/example"
        upstream = f"//{pkg}:port.rs"
        local = f"//{pkg}:test.rs"
        gen = f"//{pkg}:generate"
        output = f"//{pkg}:generated.rs"
        group = f"//{pkg}:group"
        alias = f"//{pkg}:alias"
        target = f"//{pkg}:target"
        dep = f"//{pkg}:ordinary_dep"
        psf = f"//{pkg}:psf"
        rules = {
            APACHE: license_rule("Apache-2.0", "Lumiary AB"),
            psf: license_rule("PSF-2.0", "Python Software Foundation"),
            gen: Rule("genrule", {"srcs": labels(upstream)}, (output,)),
            group: Rule("filegroup", {"srcs": labels(output, local)}, ()),
            alias: Rule("alias", {"actual": labels(group)}, ()),
            dep: Rule("rust_library", {"srcs": labels(f"//{pkg}:dependency.rs")}, ()),
            target: Rule(
                "rust_library",
                {
                    "srcs": labels(output),
                    "data": labels(alias),
                    "deps": labels(dep),
                    "package_metadata": labels(psf, APACHE),
                },
                (),
            ),
        }
        paths = {
            f"{pkg}/port.rs": read_notice(
                upstream, notice("PSF-2.0", "Python Software Foundation"), IDS, set()
            ),
            f"{pkg}/test.rs": read_notice(
                local, notice("Apache-2.0", "Lumiary AB"), IDS, set()
            ),
            f"{pkg}/dependency.rs": read_notice(
                dep, notice("MIT", "Unrelated"), IDS, set()
            ),
        }
        sources = SourceNotices(rules, paths)
        check_rule(target, rules, sources, IDS)
        rules[target].attributes["package_metadata"] = labels(psf)
        with self.assertRaisesRegex(ValueError, "metadata disagrees"):
            check_rule(target, rules, sources, IDS)
        rules[target].attributes["package_metadata"] = labels(NO_SOURCE)
        with self.assertRaisesRegex(
            ValueError, "not a repository rules_license license"
        ):
            check_rule(target, rules, sources, IDS)
        rules[target].attributes["package_metadata"] = labels(psf, APACHE)
        rules[psf] = license_rule("PSF-2.0", "Wrong owner")
        with self.assertRaisesRegex(ValueError, "metadata disagrees"):
            check_rule(target, rules, sources, IDS)

    def test_tools_and_deps_exclude_both_file_and_rule_labels(self) -> None:
        pkg = "third_party/example"
        gpl_file = f"//{pkg}:tool.sh"
        tool_group = f"//{pkg}:tools"
        output = f"//{pkg}:generated.txt"
        generator = f"//{pkg}:generate"
        target = f"//{pkg}:target"
        rules = {
            tool_group: Rule("filegroup", {"srcs": labels(gpl_file)}, ()),
            generator: Rule(
                "genrule", {"tools": labels(gpl_file, tool_group)}, (output,)
            ),
            target: Rule(
                "filegroup",
                {"data": labels(output), "deps": labels(gpl_file, tool_group)},
                (),
            ),
        }
        gpl = read_notice("tool.sh", notice("GPL-3.0-only", "Holder"), IDS, set())
        self.assertEqual(
            SourceNotices(rules, {f"{pkg}/tool.sh": gpl}).contributed(target), {}
        )

    def test_forwarders_use_declared_edges_and_reject_unknown_local_edges(self) -> None:
        pkg = "third_party/example"
        group = f"//{pkg}:group"
        source = f"//{pkg}:payload"
        target = f"//{pkg}:forwarder"
        gpl = read_notice("payload", notice("GPL-3.0-only", "Holder"), IDS, set())
        for attribute, kind in (("test", "native_test"), ("binary", "native_binary")):
            rules = {
                group: Rule("filegroup", {"srcs": labels(source)}, ()),
                target: Rule(kind, {attribute: labels(group)}, ()),
            }
            self.assertEqual(
                SourceNotices(rules, {f"{pkg}/payload": gpl}).contributed(target),
                {source: gpl},
            )
        rules[target] = Rule(
            "forward_files",
            {
                "bundle": {
                    "type": "SELECTOR_LIST",
                    "selectorList": {
                        "type": "LABEL_KEYED_STRING_DICT",
                        "elements": [
                            {
                                "entries": [
                                    {
                                        "label": "//conditions:default",
                                        "labelKeyedStringDictValue": [
                                            {"key": group, "value": "payload"}
                                        ],
                                    }
                                ]
                            }
                        ],
                    },
                }
            },
            (),
        )
        with self.assertRaisesRegex(
            ValueError, "classify local label attribute 'bundle'"
        ):
            SourceNotices(rules, {f"{pkg}/payload": gpl}).contributed(target)

    def test_pdks_external_alias_requires_no_source_metadata(self) -> None:
        direct = "//pdks/example:installed"
        chained = "//pdks/example:chained"
        selected = "//pdks/example:selected"
        local = "//pdks/example:local"
        local_target = "//pdks/example:config"
        rules = {
            direct: Rule(
                "alias",
                {
                    "actual": labels("@@gf180mcu//:gf180mcuD"),
                    "package_metadata": labels(APACHE),
                },
                (),
            ),
            chained: Rule(
                "alias",
                {
                    "actual": labels(direct),
                    "package_metadata": labels(APACHE),
                },
                (),
            ),
            selected: Rule(
                "alias",
                {
                    "actual": {
                        "type": "SELECTOR_LIST",
                        "selectorList": {
                            "type": "LABEL",
                            "elements": [
                                {
                                    "entries": [
                                        {
                                            "label": "//conditions:default",
                                            "stringValue": "@@gf180mcu//:PDK_ROOT",
                                        }
                                    ]
                                }
                            ],
                        },
                    },
                    "package_metadata": labels(APACHE),
                },
                (),
            ),
            local: Rule(
                "alias",
                {
                    "actual": labels(local_target),
                    "package_metadata": labels(APACHE),
                },
                (),
            ),
            local_target: Rule(
                "filegroup",
                {"package_metadata": labels(APACHE)},
                (),
            ),
        }
        sources = SourceNotices(rules, {}, defaults={"pdks": APACHE})
        for label in (direct, chained, selected):
            with self.assertRaisesRegex(
                ValueError, "external alias in pdks/ must not claim first-party"
            ):
                check_rule(label, rules, sources, IDS)
            rules[label].attributes["package_metadata"] = labels(NO_SOURCE)
            check_rule(label, rules, sources, IDS)
        # Local aliases in pdks/ still keep the package's Apache-2.0 metadata.
        check_rule(local, rules, sources, IDS)
        rules[local].attributes["package_metadata"] = labels(NO_SOURCE)
        with self.assertRaisesRegex(ValueError, "expected package_metadata"):
            check_rule(local, rules, sources, IDS)


if __name__ == "__main__":
    unittest.main()
