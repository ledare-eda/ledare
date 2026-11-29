// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::called;

/// The first line of what `text` gives once `main` has been called.
fn first(text: &str) -> String {
    called(text, "main")
        .lines()
        .next()
        .unwrap_or_default()
        .to_string()
}

#[test]
fn a_program_word_runs_as_itself_in_the_program() {
    assert_eq!(
        called(
            "def _f():\n    mark(1)\ndef main():\n    _f()\n    mark(2)\n",
            "main"
        ),
        "mark 1\nmark 2\n"
    );
}

#[test]
fn a_program_word_is_refused_at_the_top_level_before_its_arguments_bind() {
    // Given too few arguments, and too many, and a keyword that it lacks.
    for call in ["mark()", "mark(1, 2)", "mark(1, x = 2)", "mark(1)"] {
        assert_eq!(
            first(&format!("{call}\ndef main():\n    pass\n")),
            "test.star:1:1: `mark` is called at the top level",
            "{call}"
        );
    }
    // Through a helper that the top level calls: at the word's call, with
    // the helper's.
    assert_eq!(
        called(
            "def _f():\n    mark()\n_f()\ndef main():\n    pass\n",
            "main"
        ),
        "test.star:2:5: `mark` is called at the top level\n\
         \x20   mark()\n\
         \x20   ^^^^^^\n\
         test.star:3:1: called here\n\
         _f()\n\
         ^^^^\n"
    );
}

#[test]
fn a_program_words_arguments_bind_in_the_program_as_its_own() {
    // Starlark's refusal of its arguments, at the call, as an unwrapped
    // word's, `note`'s.
    let marked = first("def main():\n    mark()\n");
    let noted = first("def main():\n    note()\n");
    assert!(marked.starts_with("test.star:2:5: "), "{marked}");
    assert_eq!(marked.replace("mark", "note"), noted);
}

#[test]
fn a_program_words_call_takes_the_frame_of_an_unwrapped_words() {
    // A chain of the script's calls as deep as the bound allows whose
    // deepest calls a word: as deep with `mark` as with `note`, which isn't
    // the program's, and refused alike one deeper.
    let chain = |word: &str, depth: usize| {
        format!(
            "def _down(k):\n    if k == 0:\n        {word}(1)\n        return\n    _down(k - 1)\n\
             def main():\n    _down({depth})\n"
        )
    };
    let deepest = (0..60)
        .take_while(|&depth| called(&chain("note", depth), "main") == "1\n")
        .last()
        .expect("a chain that the bound holds");
    assert_eq!(called(&chain("mark", deepest), "main"), "mark 1\n");
    for word in ["note", "mark"] {
        let refused = first(&chain(word, deepest + 1));
        assert!(
            refused.contains("the script's calls nest deeper than"),
            "{word}: {refused}"
        );
    }
}
