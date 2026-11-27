//! `ledare.layout.draw._failure_words_testing`: the crate `failure_words`
//! reached from Python, for failure_words_test, which holds it to
//! `str(messages.error_of_message(m))` and to diagram.py's `located` of the
//! same failure, a conflict's with its room among them; python_text's
//! `is_word`, which the test holds to Python's `\w`; and the digits that
//! aren't decimals, which it holds to Python's. For the tests alone: no
//! library but the test's links it.

#[pyo3::pymodule]
mod _failure_words_testing {
    use buffa::Message;
    use expansion_rust_proto::ledare::stick::Expanded;
    use failure_words::{Asked, RoomFound};
    use lowering_rust_proto::ledare::lowering;
    use placement_rust_proto::ledare::rows::Declarations;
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

    /// `located` of a conflict whose room its message asks for: the room,
    /// as `room` names what finding it found, "none", "found" (`found` a
    /// `Room`'s bytes), "unfound" (`found` the words of why) or "limit"
    /// (`found` a `Failure`'s bytes, a work limit's), said by the gap
    /// statements of `declarations`, a `Declarations`' bytes, where given:
    /// what it wrote or refused, as `located` gives it, and whether it
    /// asked for the room.
    #[pyfunction]
    #[allow(clippy::too_many_arguments)]
    fn located_with_room(
        failure: &[u8],
        expanded: &[u8],
        diagram: &[u8],
        name: &str,
        writer: &str,
        room: &str,
        found: &[u8],
        declarations: Option<&[u8]>,
    ) -> PyResult<(String, String, bool)> {
        let failure = failure_of(failure)?;
        let expanded = Expanded::decode_from_slice(expanded)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        let room = match room {
            "none" => RoomFound::None,
            "found" => {
                let message = lowering::Room::decode_from_slice(found)
                    .map_err(|error| PyValueError::new_err(error.to_string()))?;
                RoomFound::Found(Box::new(
                    messages::room_of_message(&message).map_err(PyValueError::new_err)?,
                ))
            }
            "unfound" => RoomFound::Unfound(String::from_utf8_lossy(found).into_owned()),
            "limit" => RoomFound::Limit(Box::new(failure_of(found)?)),
            other => return Err(PyValueError::new_err(format!("no room's kind {other}"))),
        };
        let declared = declarations
            .map(Declarations::decode_from_slice)
            .transpose()
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        let asked = std::cell::Cell::new(false);
        let find = Box::new(|| {
            asked.set(true);
            room
        });
        let said = failure_words::located_with(
            &failure,
            &expanded,
            diagram,
            name,
            writer,
            Some(Asked {
                find,
                declared: declared.as_ref(),
            }),
        );
        let (class, words) = match said {
            Ok(said) => ("said".to_string(), said),
            Err(raised) => (raised.class.to_string(), raised.words),
        };
        Ok((class, words, asked.get()))
    }

    /// The code points that Python's `str.isdigit` takes but that aren't
    /// decimals, by their ranges, as the crate holds them.
    #[pyfunction]
    fn digits_not_decimal() -> Vec<(u32, u32)> {
        failure_words::DIGITS_NOT_DECIMAL.to_vec()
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
