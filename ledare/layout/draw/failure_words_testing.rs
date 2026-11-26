//! `ledare.layout.draw._failure_words_testing`: the crate `failure_words`
//! reached from Python, for failure_words_test, which holds it to
//! `str(messages.error_of_message(m))` and to diagram.py's `located` of the
//! same failure; and python_text's `is_word`, which the test holds to
//! Python's `\w`. For the tests alone: no library but the test's links it.

#[pyo3::pymodule]
mod _failure_words_testing {
    use buffa::Message;
    use expansion_rust_proto::ledare::stick::Expanded;
    use lowering_rust_proto::ledare::lowering;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;

    fn failure_of(failure: &[u8]) -> PyResult<failures::Failure> {
        let message = lowering::Failure::decode_from_slice(failure)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        messages::error_of_message(&message).map_err(PyValueError::new_err)
    }

    /// The text of the failure in `failure`, a `Failure`'s bytes, as
    /// `str(messages.error_of_message(m))` writes it: a ValueError in the
    /// decoding's words where it doesn't decode.
    #[pyfunction]
    fn text(failure: &[u8]) -> PyResult<String> {
        Ok(failure_words::text(&failure_of(failure)?))
    }

    /// The failure in `failure` as a drawing of the diagram `diagram`, its
    /// bytes, named `name`, written by `writer`, on the graph of `expanded`,
    /// an `Expanded`'s bytes, writes it (diagram.py's `located`):
    /// `("said", text)`, or what the crate refused it with, as the Python
    /// raised it (`Raised`), its class as the crate names it and its words;
    /// a ValueError where a message doesn't decode.
    #[pyfunction]
    fn located(
        failure: &[u8],
        expanded: &[u8],
        diagram: &[u8],
        name: &str,
        writer: &str,
    ) -> PyResult<(String, String)> {
        let failure = failure_of(failure)?;
        let expanded = Expanded::decode_from_slice(expanded)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok(
            match failure_words::located(&failure, &expanded, diagram, name, writer) {
                Ok(said) => ("said".to_string(), said),
                Err(raised) => (raised.class.to_string(), raised.words),
            },
        )
    }

    /// Whether `\w` matches `c` in Python, as python_text reads it.
    #[pyfunction]
    fn is_word(c: char) -> bool {
        python_text::is_word(c)
    }

    /// Whether `text` is an identifier, as python_text reads one.
    #[pyfunction]
    fn is_identifier(text: &str) -> bool {
        python_text::is_identifier(text)
    }
}
