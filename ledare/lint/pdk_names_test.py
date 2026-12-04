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

    def test_cfg_test_ignores_brace_literals_in_strings(self) -> None:
        open_brace_src = (
            '#[cfg(test)]\nfn helper() { let _ = "{"; let _ = r#"{"#; let _ = \'{\'; }\n'
            'const PROC: &str = "SKY130";\n'
        )
        self.assertEqual(
            pdk_names.named_rust(open_brace_src, PDKS),
            [(3, "sky130")],
        )

        close_brace_src = (
            '#[cfg(test)]\nfn helper() { let _ = "}"; let _ = r#"}"#; let _ = \'}\'; '
            'let _ = "GF180MCU"; }\n'
        )
        self.assertEqual(pdk_names.named_rust(close_brace_src, PDKS), [])

    def test_cfg_boolean_expressions(self) -> None:
        source = """\
#[cfg(any(test, all(test, unix)))]
const SKIPPED_ANY_TEST: &str = "SKY130";

#[cfg(any(all(test, unix), all(test, windows)))]
const SKIPPED_ALL_TEST_BRANCHES: &str = "GF180MCU";

#[cfg(any(test, unix))]
const SCANNED_ANY_UNIX: &str = "SKY130";

#[cfg(not(test))]
const SCANNED_NOT_TEST: &str = "GF180MCU";
"""
        self.assertEqual(
            pdk_names.named_rust(source, PDKS),
            [(8, "sky130"), (11, "gf180mcu")],
        )

    def test_crate_traversal_cfg_attr_path_trailing_comma_and_compile_data(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root_dir = Path(tmp)
            lib_rs = root_dir / "lib.rs"
            unix_rs = root_dir / "unix_prod.rs"
            win_rs = root_dir / "win_prod.rs"
            test_path_rs = root_dir / "test_only_path.rs"
            inc_rs = root_dir / "included_comma.rs"
            data_txt = root_dir / "embedded.css"
            data_bin = root_dir / "embedded.bin"
            test_data = root_dir / "test_only.css"

            lib_rs.write_text(
                "\n".join(
                    [
                        '#[cfg_attr(unix, path = "unix_prod.rs")]',
                        '#[cfg_attr(windows, cfg_attr(target_arch = "x86_64", path = "win_prod.rs"))]',
                        '#[cfg_attr(test, path = "test_only_path.rs")]',
                        "mod platform;",
                        'include!("included_comma.rs",);',
                        'pub const CSS: &str = include_str!("embedded.css",);',
                        'pub const RAW: &[u8] = include_bytes!("embedded.bin");',
                        "#[cfg(test)]",
                        'const TEST_CSS: &str = include_str!("test_only.css");',
                    ]
                )
                + "\n",
                encoding="utf-8",
            )
            unix_rs.write_text('pub const U: &str = "SKY130";\n', encoding="utf-8")
            win_rs.write_text('pub const W: &str = "GF180MCU";\n', encoding="utf-8")
            test_path_rs.write_text(
                'pub const T: &str = "sky130A";\n', encoding="utf-8"
            )
            inc_rs.write_text('pub const I: &str = "sky130A";\n', encoding="utf-8")
            data_txt.write_text(
                "/* css */\n.banner { content: 'SKY130'; }\n", encoding="utf-8"
            )
            data_bin.write_bytes(b"\x00\xffGF180MCU\x00")
            test_data.write_text("sky130A\n", encoding="utf-8")

            hits = pdk_names.named_rust_crate(
                lib_rs,
                [lib_rs, unix_rs, win_rs, test_path_rs, inc_rs],
                PDKS,
                compile_data=[data_txt, data_bin, test_data],
            )
            self.assertEqual(
                [(p.name, line, term) for p, line, term in hits],
                [
                    ("embedded.bin", 1, "gf180mcu"),
                    ("embedded.css", 2, "sky130"),
                    ("included_comma.rs", 1, "sky130"),
                    ("included_comma.rs", 1, "sky130A"),
                    ("unix_prod.rs", 1, "sky130"),
                    ("win_prod.rs", 1, "gf180mcu"),
                ],
            )

    def test_crate_traversal_nested_cfg_attr_dir_and_not_test_path_override(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root_dir = Path(tmp)
            # Case 1: `#[cfg_attr(unix, path = "alternate")] mod backend { #[path = "child.rs"] mod sub; }`
            # Both `backend/child.rs` (clean) and `alternate/child.rs` (names SKY130) exist.
            (root_dir / "backend").mkdir()
            (root_dir / "alternate").mkdir()
            backend_child = root_dir / "backend" / "child.rs"
            alternate_child = root_dir / "alternate" / "child.rs"
            backend_child.write_text(
                'pub const OK: &str = "clean";\n', encoding="utf-8"
            )
            alternate_child.write_text(
                'pub const ALT: &str = "SKY130";\n', encoding="utf-8"
            )
            lib_nested = root_dir / "lib_nested.rs"
            lib_nested.write_text(
                '#[cfg_attr(unix, path = "alternate")]\n'
                "mod backend {\n"
                '    #[path = "child.rs"]\n'
                "    mod sub;\n"
                "}\n",
                encoding="utf-8",
            )
            hits_nested = pdk_names.named_rust_crate(
                lib_nested,
                [lib_nested, backend_child, alternate_child],
                PDKS,
            )
            self.assertEqual(
                [(p.parent.name, p.name, line, term) for p, line, term in hits_nested],
                [("alternate", "child.rs", 1, "sky130")],
            )

            # Case 2: `#[cfg_attr(not(test), path = "alternate.rs")] mod backend;`
            # `alternate.rs` always applies outside tests; `backend.rs` is test-only.
            default_backend = root_dir / "backend.rs"
            prod_alternate = root_dir / "alternate.rs"
            default_backend.write_text(
                'pub const TEST_ONLY: &str = "GF180MCU";\n', encoding="utf-8"
            )
            prod_alternate.write_text(
                'pub const PROD: &str = "SKY130";\n', encoding="utf-8"
            )
            lib_override = root_dir / "lib_override.rs"
            lib_override.write_text(
                '#[cfg_attr(not(test), path = "alternate.rs")]\nmod backend;\n',
                encoding="utf-8",
            )
            hits_override = pdk_names.named_rust_crate(
                lib_override,
                [lib_override, default_backend, prod_alternate],
                PDKS,
            )
            self.assertEqual(
                [(p.name, line, term) for p, line, term in hits_override],
                [("alternate.rs", 1, "sky130")],
            )

            # Clean production override ignores PDK name in test-only default `backend.rs`.
            prod_alternate.write_text(
                'pub const PROD: &str = "clean";\n', encoding="utf-8"
            )
            self.assertEqual(
                pdk_names.named_rust_crate(
                    lib_override,
                    [lib_override, default_backend, prod_alternate],
                    PDKS,
                ),
                [],
            )

    def test_first_path_attr_wins_over_later_cfg_attr_path(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root_dir = Path(tmp)
            lib_rs = root_dir / "lib.rs"
            backend_rs = root_dir / "backend.rs"
            alternate_rs = root_dir / "alternate.rs"
            lib_rs.write_text(
                '#[path = "backend.rs"]\n'
                '#[cfg_attr(not(test), path = "alternate.rs")]\n'
                "mod backend;\n",
                encoding="utf-8",
            )
            backend_rs.write_text('pub const P: &str = "SKY130";\n', encoding="utf-8")
            alternate_rs.write_text('pub const P: &str = "clean";\n', encoding="utf-8")
            hits = pdk_names.named_rust_crate(
                lib_rs,
                [lib_rs, backend_rs, alternate_rs],
                PDKS,
            )
            self.assertEqual(
                [(p.name, line, term) for p, line, term in hits],
                [("backend.rs", 1, "sky130")],
            )

    def test_crate_traversal_deduplicates_by_file_and_mod_dir(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root_dir = Path(tmp)
            alt_dir = root_dir / "alt"
            alt_child_dir = alt_dir / "child"
            alt_child_dir.mkdir(parents=True)
            lib_rs = root_dir / "lib.rs"
            alt_rs = root_dir / "alt.rs"
            child_rs = alt_dir / "child.rs"
            sibling_leaf_rs = alt_dir / "leaf.rs"
            nested_leaf_rs = alt_child_dir / "leaf.rs"
            lib_rs.write_text(
                '#[cfg_attr(unix, path = "alt/child.rs")]\nmod first;\nmod alt;\n',
                encoding="utf-8",
            )
            alt_rs.write_text("mod child;\n", encoding="utf-8")
            child_rs.write_text("mod leaf;\n", encoding="utf-8")
            sibling_leaf_rs.write_text(
                'pub const CLEAN: &str = "ok";\n', encoding="utf-8"
            )
            nested_leaf_rs.write_text(
                'pub const BAD: &str = "SKY130";\n', encoding="utf-8"
            )
            hits = pdk_names.named_rust_crate(
                lib_rs,
                [lib_rs, alt_rs, child_rs, sibling_leaf_rs, nested_leaf_rs],
                PDKS,
            )
            self.assertEqual(
                [
                    (p.relative_to(root_dir).as_posix(), line, term)
                    for p, line, term in hits
                ],
                [("alt/child/leaf.rs", 1, "sky130")],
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

    def test_regex_after_control_flow_condition_and_division_after_method_call(
        self,
    ) -> None:
        source = """\
if (ok) /[/*]/.test(s);
export const PROC = "SKY130";
while (a && (b || c)) /foo\\/[/*]/.test(s);
export const OTHER = "GF180MCU";
for (let i = 0; i < n; i++) /[/*]/.test(s);
export const THIRD = "sky130A";
const a = obj.if(x) / 2; const refA = "//pdks:descriptor";
const b = this.#if() / 2; const refB = "//pdks:descriptor";
"""
        self.assertEqual(
            pdk_names.named_js(source, PDKS, packages=("pdks",)),
            [
                (2, "sky130"),
                (4, "gf180mcu"),
                (6, "sky130"),
                (6, "sky130A"),
                (7, "//pdks"),
                (8, "//pdks"),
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

    def test_include_angle_brackets_and_spliced_block_comment_terminator(
        self,
    ) -> None:
        source = (
            "#include <vector>\n"
            "#include <pdks/sky130A/foo.h>\n"
            "#include_next <gf180mcu/bar.h>\n"
            "# /* comment */ include <pdks/shared.h>\n"
            "#inc\\\n"
            "lude <pdks/spliced.h>\n"
            "/* comment *\\\n"
            "/\n"
            'const char* s = "SKY130";\n'
            "/\\\n"
            "* spliced open sky130 *\\\n"
            "/\n"
            'const char* clean = "ok";\n'
        )
        self.assertEqual(
            pdk_names.named_cc(source, PDKS, packages=("pdks",)),
            [
                (2, "pdks/"),
                (2, "sky130"),
                (2, "sky130A"),
                (3, "gf180mcu"),
                (4, "pdks/"),
                (6, "pdks/"),
                (9, "sky130"),
            ],
        )

    def test_spliced_raw_string_prefix(self) -> None:
        source = 'u8\\\nR"(" // )"; const char* pdk = "SKY130";\n'
        self.assertEqual(
            pdk_names.named_cc(source, PDKS),
            [(2, "sky130")],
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

        # Rust compile_data failure via --rust-data
        inc_data_rs = self.directory / "inc_data.rs"
        inc_data_css = self.directory / "inc_data.css"
        inc_data_rs.write_text(
            'pub const CSS: &str = include_str!("inc_data.css");\n', encoding="utf-8"
        )
        inc_data_css.write_text(".x { content: 'TOY1A'; }\n", encoding="utf-8")
        out_data_rs = self.directory / "data_rust.pdk_names"
        printed_data_rs = io.StringIO()
        with contextlib.redirect_stderr(printed_data_rs):
            code = pdk_names.main(
                [
                    f"--descriptor={self.descriptor}",
                    f"--out={out_data_rs}",
                    f"--rust-root={inc_data_rs}",
                    f"--rust-data={inc_data_css}",
                    str(inc_data_rs),
                ]
            )
        self.assertEqual(code, 1)
        self.assertFalse(out_data_rs.exists())
        self.assertIn("inc_data.css:1: names toy1A", printed_data_rs.getvalue())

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
