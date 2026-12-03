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
) -> str:
    """A session's files in the listing, its protobuf's and its plot's, each
    of what the stand-in wrote."""
    session = hashlib.sha256(content.encode()).hexdigest()
    digest = input_digest or session
    solve = f"bazel-out/{cfg}/bin/ledare/sim/sessions/solve"
    req_path = f"{solve}/requests/{session}.binpb"
    written = [
        f"argv: --request={req_path} --output={solve}/results/{session}/session.binpb "
        f"--plot={solve}/results/{session}/0_0.arrow --model-root=models.txt",
        "env: LEDARE_WORKERS=1",
        f"input: {digest}  ./{req_path}",
        f"request: {content}",
        f"nonce: {nonce}",
    ]
    return "\n".join(
        [
            f"== {pool} {session}/session.binpb",
            *written,
            f"== {pool} {session}/0_0.arrow",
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
) -> str:
    return "\n".join(
        [
            _entry("first", "x", cfg=cfg_first, nonce=nonce_first_x),
            _entry("first", "xa", cfg=cfg_first, nonce=nonce_first_xa),
            _entry("second", "x", cfg=cfg_second, nonce=nonce_second_x),
            _entry("second", "xb", cfg=cfg_second, nonce=nonce_second_xb),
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


if __name__ == "__main__":
    unittest.main()
