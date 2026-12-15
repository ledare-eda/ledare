# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The check that Ledare's Rust decodes through `build_decode`
(rust_decode.py): each form that reads with buffa's own limits is refused,
each that reads as the build does is let through, and neither a comment, a
string, a test's item nor a file of tests is read."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from ledare.lint import rust_decode


def found(source: str, path: str = "ledare/x/x.rs") -> list[str]:
    return list(rust_decode.refusals(path, source))


class Refused(unittest.TestCase):
    def test_a_message_types_own_decode(self) -> None:
        (problem,) = found("fn f(b: &[u8]) { let p = Placed::decode_from_slice(b); }")
        self.assertIn("build_decode::decode::<Placed>(bytes)", problem)
        self.assertTrue(problem.startswith("ledare/x/x.rs:1:"))

    def test_a_decode_by_a_path_or_a_generic(self) -> None:
        self.assertEqual(len(found("let a = buffa::Message::decode_from_slice(b);")), 1)
        self.assertEqual(len(found("let a = M::decode_from_slice(b);")), 1)
        self.assertEqual(len(found("let a = <M as Message>::decode_from_slice(b);")), 1)
        self.assertEqual(len(found("let a = Placed\n    ::decode_from_slice(b);")), 1)

    def test_options_of_buffas_own(self) -> None:
        self.assertEqual(
            len(found("let o = DecodeOptions::new().with_unknown_field_limit(0);")), 1
        )
        self.assertEqual(len(found("let o = buffa::DecodeOptions::default();")), 1)

    def test_a_pool_or_a_dynamic_message_without_options(self) -> None:
        self.assertEqual(len(found("let p = DescriptorPool::decode(bytes);")), 1)
        self.assertEqual(
            len(found("let m = DynamicMessage::decode(pool, index, bytes);")), 1
        )

    def test_the_line_is_the_forms(self) -> None:
        (problem,) = found("fn a() {}\n\nfn b() { X::decode_from_slice(b); }\n")
        self.assertIn(":3:", problem)


class LetThrough(unittest.TestCase):
    def test_what_the_build_reads_with(self) -> None:
        self.assertEqual(found("let p = build_decode::decode::<Placed>(b);"), [])
        self.assertEqual(
            found(
                "let e = build_decode::options()\n"
                "    .with_unknown_field_limit(0)\n"
                "    .decode_from_slice::<PdkEstimate>(&bytes);"
            ),
            [],
        )
        self.assertEqual(
            found("DescriptorPool::decode_with_options(b, &build_decode::options())"),
            [],
        )

    def test_raw_wire_fields(self) -> None:
        self.assertEqual(found("let f = UnknownFields::decode_from_slice(b);"), [])
        self.assertEqual(
            found("let f = buffa::UnknownFields::decode_from_slice(b);"), []
        )

    def test_the_one_file_that_holds_the_options(self) -> None:
        source = "DecodeOptions::new().with_recursion_limit(1)"
        self.assertEqual(found(source, "ledare/build_decode.rs"), [])
        self.assertEqual(len(found(source, "ledare/other.rs")), 1)

    def test_a_comment_a_string_and_a_character(self) -> None:
        source = (
            "// Placed::decode_from_slice(b)\n"
            "/* nested /* X::decode_from_slice(b) */ still X::decode_from_slice(b) */\n"
            "/// `Y::decode_from_slice(b)` in a doc\n"
            'let a = "Z::decode_from_slice(b) \\" Z::decode_from_slice(b)";\n'
            'let b = r#"Z::decode_from_slice(b) " Z::decode_from_slice(b)"#;\n'
            "let c = '\"'; let d = '\\''; fn g<'a>(x: &'a str) {}\n"
        )
        self.assertEqual(found(source), [])

    def test_code_after_a_character_is_read(self) -> None:
        self.assertEqual(len(found("let c = '\"'; X::decode_from_slice(b);")), 1)


class Tests(unittest.TestCase):
    def test_an_item_after_cfg_test(self) -> None:
        source = (
            "#[cfg(test)]\n"
            "pub(crate) fn cards() -> CardFormat {\n"
            "    use buffa::Message;\n"
            "    CardFormat::decode_from_slice(b)\n"
            "}\n"
            "fn real() { X::decode_from_slice(b); }\n"
        )
        (problem,) = found(source)
        self.assertIn(":6:", problem)

    def test_a_module_of_tests_and_a_module_declaration(self) -> None:
        source = (
            "#[cfg(test)]\n"
            "mod tests {\n"
            "    fn t() { if true { Y::decode_from_slice(b); } }\n"
            "}\n"
            "#[cfg(test)]\n"
            "#[allow(dead_code)]\n"
            "mod more_tests;\n"
            "fn real() { X::decode_from_slice(b); }\n"
        )
        (problem,) = found(source)
        self.assertIn(":8:", problem)

    def test_a_file_of_tests_or_what_only_tests_use(self) -> None:
        source = "let a = X::decode_from_slice(b);"
        for name in (
            "a_test.rs",
            "a_tests.rs",
            "tests.rs",
            "testing.rs",
            "a_testing.rs",
            "testing/a.rs",
            "reading_tests/files.rs",
        ):
            self.assertEqual(found(source, f"ledare/x/{name}"), [], name)
        for name in ("tested.rs", "contest.rs", "attests/a.rs", "testing_a.rs"):
            self.assertEqual(len(found(source, f"ledare/x/{name}")), 1, name)


class Main(unittest.TestCase):
    def run_main(self, source: str) -> tuple[int, str, Path]:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "a.rs").write_text(source, encoding="utf-8")
            out = root / "out"
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                status = rust_decode.main([f"--out={out}", str(root / "a.rs")])
            return status, err.getvalue(), out if out.exists() else Path()

    def test_a_refusal_fails_and_writes_nothing(self) -> None:
        status, err, out = self.run_main("fn f() { X::decode_from_slice(b); }")
        self.assertEqual(status, 1)
        self.assertIn("build_decode::decode::<X>", err)
        self.assertEqual(out, Path())

    def test_a_clean_file_writes_the_report(self) -> None:
        status, err, out = self.run_main("fn f() { build_decode::decode::<X>(b); }")
        self.assertEqual((status, err), (0, ""))
        self.assertNotEqual(out, Path())


if __name__ == "__main__":
    unittest.main()
