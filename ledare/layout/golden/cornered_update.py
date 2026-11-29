# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes testdata/cornered.txtpb: cornered_answers.py's cases, each with the
meetings that KLayout's width and space checks give, which the crate
`cornered` is held to. Run it where the cases change, or where a KLayout
upgrade changes an answer and cornered_answers_test fails:

    bazel run //ledare/layout/golden:cornered_update
"""

import os
from pathlib import Path

from ledare.layout.golden.cornered_answers import PATH, answers, text


def main() -> None:
    path = Path(os.environ["BUILD_WORKSPACE_DIRECTORY"], PATH)
    path.write_text(text(answers()))


if __name__ == "__main__":
    main()
