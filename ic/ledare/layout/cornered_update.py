"""Writes testdata/cornered.txtpb: cornered_answers.py's cases, each with the
meetings that KLayout gives through connectivity.py's `cornered`, which the
crate `cornered` is held to. Run it where the cases change, or where a KLayout
upgrade changes an answer and cornered_answers_test fails:

    bazel run //ic/ledare/layout:cornered_update
"""

import os
from pathlib import Path

from ic.ledare.layout.cornered_answers import PATH, answers, text


def main() -> None:
    path = Path(os.environ["BUILD_WORKSPACE_DIRECTORY"], PATH)
    path.write_text(text(answers()))


if __name__ == "__main__":
    main()
