# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The PDK names' check, pdk_names.py, which the `pdk_names` aspect runs:
what it reads as naming a PDK (case-insensitively, by its name or its
family's) or a PDK package across Python, Rust, JavaScript/MJS, C/C++, and
genrule commands, where it takes the names from, and what it says. What the
aspect reads is pdk_names_analysis_test.bzl's."""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.lint import pdk_names
from ledare.pdk import pdk_pb2

DESCRIPTORS = sys.argv[1:]
del sys.argv[1:]

PDKS = ("gf180mcu", "gf180mcuD", "sky130", "sky130A")


class NamedTest(unittest.TestCase):
    def test_a_string_names_a_pdk(self) -> None:
        source = '"""On sky130A, a docstring."""\n'
        source += "# A comment of sky130A's.\n"
        source += 'TITLES = {"gf180mcuD": {"SH.3": "Shoulders"}}\n'
        source += "def f(pdk: str) -> bool:\n"
        source += '    """Whether pdk is sky130A."""\n'
        source += '    "a string alone, sky130A"\n'
        source += '    return pdk == "sky130A" or f"{pdk}" == f"x_{pdk}_gf180mcuD"\n'
        self.assertEqual(
            pdk_names.named(source, ("gf180mcuD", "sky130A")),
            [(3, "gf180mcuD"), (7, "gf180mcuD"), (7, "sky130A")],
        )

    def test_a_family_is_named_as_its_pdks_are(self) -> None:
        self.assertEqual(
            pdk_names.named('if family == "gf180mcu":\n    pass\n', ("gf180mcu",)),
            [(1, "gf180mcu")],
        )

    def test_upper_and_mixed_case_names_are_caught(self) -> None:
        source = (
            '"""SKY130 and GF180MCU in a docstring are fine."""\n'
            "# GF180MCU in a comment is fine.\n"
            'MSG = "GF180MCU\'s 14.3"\n'
            'OTHER = "SKY130"\n'
            'MIXED = b"Gf180McuD"\n'
            "SKY130_LIMIT = 1\n"
        )
        self.assertEqual(
            pdk_names.named(source, PDKS),
            [
                (3, "gf180mcu"),
                (4, "sky130"),
                (5, "gf180mcu"),
                (5, "gf180mcuD"),
                (6, "sky130"),
            ],
        )

    def test_a_pdk_package_reference_is_caught(self) -> None:
        source = 'LABEL = "//pdks/foo:bar"\nPATH = "pdks/foo/bar.binpb"\n'
        self.assertEqual(
            pdk_names.named(source, ("gf180mcuD",), packages=("pdks",)),
            [(1, "//pdks"), (1, "pdks/"), (2, "pdks/")],
        )


class RustNamedTest(unittest.TestCase):
    def test_production_strings_and_identifiers_vs_comments_and_cfg_test(self) -> None:
        source = """\
// Comments may name GF180MCU or sky130A.
/// Doc comments may name SKY130.
/* Nested /* SKY130 */ comment naming GF180MCU. */
#[doc = "Doc attributes may name sky130A."]
pub fn check<'a>(s: &'a str) -> &'a str {
    let _quote = '\\'';
    let _byte = b'a';
    let _raw = r#"SKY130 rules"#;
    let _bytes = b"GF180MCU's 14.3";
    let _cstr = c"sky130A";
    let _raw_bytes = br##"pdks/foo/bar"##;
    let r#sky130 = 1;
    let _ = r#sky130;
    s
}

#[cfg(test)]
const TEST_ONLY: &str = "sky130A";

#[cfg(test)]
mod tests {
    const _S: &str = "GF180MCU";
    fn sky130_helper() {}
}

#[cfg(all(test, unix))]
fn unix_test_only() {
    let _ = "SKY130";
}

#[cfg(not(test))]
const PROD_ONLY: &str = "GF180MCU";

#[cfg(any(test, feature = "extra"))]
const MAY_BE_PROD: &str = "SKY130";

mod inner_test_mod {
    #![cfg(test)]
    const _HIDDEN: &str = "sky130A";
}
"""
        self.assertEqual(
            pdk_names.named_rust(source, PDKS, packages=("pdks",)),
            [
                (8, "sky130"),
                (9, "gf180mcu"),
                (10, "sky130"),
                (10, "sky130A"),
                (11, "pdks/"),
                (12, "sky130"),
                (13, "sky130"),
                (32, "gf180mcu"),
                (35, "sky130"),
            ],
        )

    def test_crate_traversal_skips_cfg_test_modules_and_scans_prod_modules(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root_dir = Path(tmp)
            lib_rs = root_dir / "lib.rs"
            prod_rs = root_dir / "prod.rs"
            custom_rs = root_dir / "custom_prod.rs"
            inc_rs = root_dir / "included.rs"
            unit_tests_rs = root_dir / "unit_tests.rs"
            sky130_tests_rs = root_dir / "sky130_helper_tests.rs"

            lib_rs.write_text(
                "\n".join(
                    [
                        "pub mod prod;",
                        '#[path = "custom_prod.rs"]',
                        "pub mod custom;",
                        "#[cfg(test)]",
                        "mod unit_tests;",
                        "#[cfg(test)]",
                        '#[path = "sky130_helper_tests.rs"]',
                        "mod helper_tests;",
                    ]
                )
                + "\n",
                encoding="utf-8",
            )
            prod_rs.write_text(
                'pub const A: &str = "GF180MCU";\ninclude!("included.rs");\n',
                encoding="utf-8",
            )
            custom_rs.write_text('pub const B: &str = "SKY130";\n', encoding="utf-8")
            inc_rs.write_text('pub const C: &str = "sky130A";\n', encoding="utf-8")
            unit_tests_rs.write_text('const T: &str = "sky130A";\n', encoding="utf-8")
            sky130_tests_rs.write_text(
                'const H: &str = "GF180MCU";\n', encoding="utf-8"
            )

            hits = pdk_names.named_rust_crate(
                lib_rs,
                [lib_rs, prod_rs, custom_rs, inc_rs, unit_tests_rs, sky130_tests_rs],
                PDKS,
            )
            self.assertEqual(
                [(p.name, line, term) for p, line, term in hits],
                [
                    ("custom_prod.rs", 1, "sky130"),
                    ("included.rs", 1, "sky130"),
                    ("included.rs", 1, "sky130A"),
                    ("prod.rs", 1, "gf180mcu"),
                ],
            )


class JsNamedTest(unittest.TestCase):
    def test_strings_templates_regex_and_identifiers_vs_comments(self) -> None:
        source = """\
#!/usr/bin/env node
// Comment mentioning sky130A and GF180MCU.
/* Block comment mentioning SKY130. */
const ratio = a / b;
const re = /foo'bar/;
const pdkRe = /SKY130/i;
const single = 'GF180MCU';
const dbl = "sky130A";
const tpl = `prefix ${x} ${`nested ${gf180mcuHelper()}`} //pdks/x`;
"""
        self.assertEqual(
            pdk_names.named_js(source, PDKS, packages=("pdks",)),
            [
                (6, "sky130"),
                (7, "gf180mcu"),
                (8, "sky130"),
                (8, "sky130A"),
                (9, "//pdks"),
                (9, "gf180mcu"),
                (9, "pdks/"),
            ],
        )


class CcNamedTest(unittest.TestCase):
    def test_strings_raw_strings_and_identifiers_vs_comments(self) -> None:
        source = r"""// Line comment sky130A \
still in comment GF180MCU
/* Block comment SKY130 */
constexpr int kBig = 1'000'000;
constexpr char kQuote = '\'';
const char* a = "GF180MCU";
const char* b = u8"sky130A";
const char* c = R"delim(SKY130 // not a comment)delim";
int gf180mcu_count = 0;
"""
        self.assertEqual(
            pdk_names.named_cc(source, PDKS, packages=("pdks",)),
            [
                (6, "gf180mcu"),
                (7, "sky130"),
                (7, "sky130A"),
                (8, "sky130"),
                (9, "gf180mcu"),
            ],
        )


class CmdNamedTest(unittest.TestCase):
    def test_genrule_command_matches_names_and_packages(self) -> None:
        cmd = "echo ok\ncp $(execpath //pdks/foo:bar) $@\necho GF180MCU\n"
        self.assertEqual(
            pdk_names.named_cmd(cmd, PDKS, packages=("pdks",)),
            [(2, "//pdks"), (2, "pdks/"), (3, "gf180mcu")],
        )


class MainTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.directory = Path(directory.name)
        self.descriptor = self.directory / "toy.binpb"
        self.descriptor.write_bytes(
            pdk_pb2.Pdk(name="toy1A", family="toy1").SerializeToString()
        )

    def _run(
        self, source: str, *, filename: str = "module.py"
    ) -> tuple[int, str, Path]:
        path = self.directory / filename
        path.write_text(source, encoding="utf-8")
        out = self.directory / f"{path.stem}.pdk_names"
        printed = io.StringIO()
        with contextlib.redirect_stderr(printed):
            code = pdk_names.main(
                [f"--descriptor={self.descriptor}", f"--out={out}", str(path)]
            )
        return code, printed.getvalue(), out

    def test_a_pass_writes_its_output(self) -> None:
        code, printed, out = self._run('"""Of toy1A."""\nX = 1  # toy1A\n')
        self.assertEqual((code, printed), (0, ""))
        self.assertTrue(out.exists())

    def test_a_name_or_a_family_fails_naming_the_place(self) -> None:
        code, printed, out = self._run('A = "TOY1A"\nB = "a toy1 cell"\n')
        self.assertEqual(code, 1)
        self.assertFalse(out.exists())
        self.assertIn("module.py:1: names toy1A", printed)
        self.assertIn("module.py:2: names toy1", printed)
        self.assertIn("Ledare's non-test code names no PDK or PDK package", printed)

    def test_a_descriptor_without_a_family_fails(self) -> None:
        self.descriptor.write_bytes(pdk_pb2.Pdk(name="toy1A").SerializeToString())
        with self.assertRaisesRegex(ValueError, "names no PDK or family"):
            self._run("X = 1\n")

    def test_main_scans_rust_crate_js_cc_and_genrule_cmd(self) -> None:
        # Rust crate with production string vs #[cfg(test)] module
        lib_rs = self.directory / "lib.rs"
        tests_rs = self.directory / "lib_tests.rs"
        lib_rs.write_text(
            '#[cfg(test)]\n#[path = "lib_tests.rs"]\nmod tests;\npub fn ok() {}\n',
            encoding="utf-8",
        )
        tests_rs.write_text('const _T: &str = "TOY1A";\n', encoding="utf-8")
        out_rs = self.directory / "rust.pdk_names"
        printed = io.StringIO()
        with contextlib.redirect_stderr(printed):
            code = pdk_names.main(
                [
                    f"--descriptor={self.descriptor}",
                    f"--out={out_rs}",
                    f"--rust-root={lib_rs}",
                    str(lib_rs),
                    str(tests_rs),
                ]
            )
        self.assertEqual((code, printed.getvalue()), (0, ""))
        self.assertTrue(out_rs.exists())

        # Rust crate with a production string fails
        bad_rs = self.directory / "bad.rs"
        bad_rs.write_text('pub const P: &str = "TOY1A";\n', encoding="utf-8")
        out_bad_rs = self.directory / "bad_rust.pdk_names"
        printed_bad_rs = io.StringIO()
        with contextlib.redirect_stderr(printed_bad_rs):
            code = pdk_names.main(
                [
                    f"--descriptor={self.descriptor}",
                    f"--out={out_bad_rs}",
                    f"--rust-root={bad_rs}",
                    str(bad_rs),
                ]
            )
        self.assertEqual(code, 1)
        self.assertFalse(out_bad_rs.exists())
        self.assertIn("bad.rs:1: names toy1A", printed_bad_rs.getvalue())

        # JS failure
        code, printed_js, out_js = self._run(
            'export const P = "TOY1";\n', filename="a.mjs"
        )
        self.assertEqual(code, 1)
        self.assertFalse(out_js.exists())
        self.assertIn("a.mjs:1: names toy1", printed_js)

        # C++ failure
        code, printed_cc, out_cc = self._run(
            'const char* p = "TOY1A";\n', filename="a.cc"
        )
        self.assertEqual(code, 1)
        self.assertFalse(out_cc.exists())
        self.assertIn("a.cc:1: names toy1A", printed_cc)

        # genrule cmd failure
        out_cmd = self.directory / "cmd.pdk_names"
        printed_cmd = io.StringIO()
        with contextlib.redirect_stderr(printed_cmd):
            code = pdk_names.main(
                [
                    f"--descriptor={self.descriptor}",
                    "--package=pdks",
                    f"--out={out_cmd}",
                    "--cmd=cmd:echo TOY1A > $@",
                ]
            )
        self.assertEqual(code, 1)
        self.assertFalse(out_cmd.exists())
        self.assertIn("cmd:1: names toy1A", printed_cmd.getvalue())


class DescriptorsTest(unittest.TestCase):
    def test_the_names_are_every_pdks_and_familys(self) -> None:
        """//pdks:descriptors, which the aspect reads, gives each PDK with
        its family."""
        files = runfiles.Create()
        if files is None:
            raise AssertionError("runfiles were not supplied")
        paths = [Path(files.Rlocation(name) or name) for name in DESCRIPTORS]
        self.assertEqual(
            pdk_names.names(paths), ["gf180mcu", "gf180mcuD", "sky130", "sky130A"]
        )


if __name__ == "__main__":
    unittest.main()
