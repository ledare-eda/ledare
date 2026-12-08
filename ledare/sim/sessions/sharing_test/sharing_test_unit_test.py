# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests for `sharing_test.check_listing`."""

import hashlib
import unittest

from ledare.sim.sessions.sharing_test import sharing_test


def _entry(
    pool: str,
    content: str,
    *,
    cfg: str,
    nonce: str,
    input_digest: str | None = None,
    set_name: str = "ordinary",
    models: str = "models.txt",
) -> str:
    """A session's files in the listing, its protobuf's and its plot's, each
    of what the stand-in wrote, of the set `set_name` simulated with
    `models`."""
    session = hashlib.sha256(content.encode()).hexdigest()
    digest = input_digest or session
    solve = f"bazel-out/{cfg}/bin/ledare/sim/sessions/solve"
    req_path = f"{solve}/{set_name}_requests/{session}.binpb"
    results = f"{solve}/{set_name}_results"
    written = [
        f"argv: --request={req_path} --output={results}/{session}/session.binpb "
        f"--plot={results}/{session}/0_0.arrow --model-root={models}",
        "env: LEDARE_WORKERS=1",
        f"input: {digest}  ./{req_path}",
        f"input: 0000  ./ledare/sim/sessions/sharing_test/{models}",
        f"request: {content}",
        f"nonce: {nonce}",
    ]
    return "\n".join(
        [
            f"== {pool}/{set_name} {session}/session.binpb",
            *written,
            f"== {pool}/{set_name} {session}/0_0.arrow",
            *written,
        ]
    )


def _listing(
    *,
    cfg_first: str = "cfg",
    cfg_second: str = "cfg",
    nonce_first_x: str = "n1",
    nonce_second_x: str = "n1",
    nonce_first_xa: str = "n2",
    nonce_second_xb: str = "n3",
    nonce_first_dealt: str = "n4",
    dealt_models: str = "mismatch_models.txt",
) -> str:
    return "\n".join(
        [
            _entry("first", "x", cfg=cfg_first, nonce=nonce_first_x),
            _entry("first", "xa", cfg=cfg_first, nonce=nonce_first_xa),
            _entry("second", "x", cfg=cfg_second, nonce=nonce_second_x),
            _entry("second", "xb", cfg=cfg_second, nonce=nonce_second_xb),
            _entry(
                "first",
                "x",
                cfg=cfg_first,
                nonce=nonce_first_dealt,
                set_name="mismatch",
                models=dealt_models,
            ),
        ]
    )


class SharingTestUnitTest(unittest.TestCase):
    def test_assert_reuse_passes_when_mapped_nonces_match(self) -> None:
        summary = sharing_test.check_listing(
            _listing(nonce_first_x="shared", nonce_second_x="shared"),
            path_mapped=True,
            assert_reuse=True,
        )
        self.assertIn("ran once", summary)

    def test_assert_reuse_fails_when_mapped_nonces_differ(self) -> None:
        with self.assertRaisesRegex(AssertionError, "were not reused"):
            sharing_test.check_listing(
                _listing(nonce_first_x="n1", nonce_second_x="n9"),
                path_mapped=True,
                assert_reuse=True,
            )

    def test_without_assert_reuse_allows_unequal_nonces(self) -> None:
        summary = sharing_test.check_listing(
            _listing(nonce_first_x="n1", nonce_second_x="n9"),
            path_mapped=True,
            assert_reuse=False,
        )
        self.assertIn("no cache that shares them", summary)

    def test_rejects_constant_nonce_across_distinct_requests(self) -> None:
        with self.assertRaisesRegex(AssertionError, "shared a nonce"):
            sharing_test.check_listing(
                _listing(
                    nonce_first_x="same",
                    nonce_second_x="same",
                    nonce_first_xa="same",
                    nonce_second_xb="n3",
                ),
                path_mapped=True,
                assert_reuse=True,
            )

    def test_unmapped_requires_distinct_keys_and_nonces(self) -> None:
        summary = sharing_test.check_listing(
            _listing(
                cfg_first="k8-fastbuild-ST-aaa",
                cfg_second="k8-fastbuild-ST-bbb",
                nonce_first_x="n1",
                nonce_second_x="n9",
            ),
            path_mapped=False,
            assert_reuse=False,
        )
        self.assertIn("own key", summary)

        with self.assertRaisesRegex(AssertionError, "unmapped sessions ran once"):
            sharing_test.check_listing(
                _listing(
                    cfg_first="k8-fastbuild-ST-aaa",
                    cfg_second="k8-fastbuild-ST-bbb",
                    nonce_first_x="n1",
                    nonce_second_x="n1",
                ),
                path_mapped=False,
                assert_reuse=False,
            )

    def test_each_set_is_keyed_by_its_own_models(self) -> None:
        with self.assertRaises(AssertionError):
            sharing_test.check_listing(
                _listing(
                    nonce_first_x="shared",
                    nonce_second_x="shared",
                    dealt_models="models.txt",
                ),
                path_mapped=True,
                assert_reuse=True,
            )
        with self.assertRaisesRegex(AssertionError, "ran once"):
            sharing_test.check_listing(
                _listing(
                    nonce_first_x="shared",
                    nonce_second_x="shared",
                    nonce_first_dealt="shared",
                ),
                path_mapped=True,
                assert_reuse=True,
            )

    def test_assert_reuse_rejected_without_path_mapping(self) -> None:
        with self.assertRaisesRegex(AssertionError, "--assert-reuse requires"):
            sharing_test.check_listing(
                _listing(
                    cfg_first="k8-fastbuild-ST-aaa",
                    cfg_second="k8-fastbuild-ST-bbb",
                    nonce_first_x="n1",
                    nonce_second_x="n9",
                ),
                path_mapped=False,
                assert_reuse=True,
            )

    def test_an_edit_of_one_sets_models_reruns_its_sessions_alone(self) -> None:
        before = _listing()
        rerun = _listing(nonce_first_dealt="n5", dealt_models="edited_models.txt")
        self.assertEqual(
            sharing_test.check_edit(before, rerun, "mismatch"),
            "an edit of the mismatch models reran its 1 session(s) and kept the other 4",
        )
        # An edit whose set's session kept its nonce, or that reran another
        # set's, fails.
        with self.assertRaisesRegex(AssertionError, "didn't run again"):
            sharing_test.check_edit(
                before, _listing(dealt_models="edited_models.txt"), "mismatch"
            )
        with self.assertRaisesRegex(AssertionError, "after another set's models"):
            sharing_test.check_edit(
                before,
                _listing(
                    nonce_first_x="n9",
                    nonce_first_dealt="n5",
                    dealt_models="edited_models.txt",
                ),
                "mismatch",
            )


if __name__ == "__main__":
    unittest.main()
