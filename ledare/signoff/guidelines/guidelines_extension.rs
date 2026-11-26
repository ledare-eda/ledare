//! `ledare.signoff.guidelines._guidelines`: the crate `guidelines`, the
//! package's guideline findings judged by what a block declines, which
//! guidelines.py gives until the tests' program is Rust
//! (proposals/layout_in_rust.md, step 16i-15, where this binding goes). A
//! judge's binding, which no action's program loads. A message is given as
//! the bytes of its known fields, every str as its code points,
//! `encode("utf-8", "surrogatepass")`, so that none raises in crossing, and
//! a finding as `(output, violation, source)`. Each argument is read as an
//! exact list, tuple, bytes or int, which runs none of Python's hooks,
//! before anything is computed: a TypeError of any other, a subclass among
//! them. A ValueError that the Python raised comes back as its words.

#[pyo3::pymodule]
mod _guidelines {
    use guidelines::{
        Accepted, At, DrcReport, Finding, GuidelineDeclines, Package, Pinned, Range, SignoffReport,
        Violation,
    };
    use pyo3::exceptions::{PyTypeError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyInt, PyList, PyTuple};

    fn decoded<M: buffa::Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the {what} doesn't decode: {e}")))
    }

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    /// `value`'s bytes, of exact bytes.
    fn exact_bytes(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<u8>> {
        value
            .cast_exact::<PyBytes>()
            .map(|b| b.as_bytes().to_vec())
            .map_err(|_| PyTypeError::new_err(format!("{what} is bytes")))
    }

    /// `value`'s bytes, of None or exact bytes.
    fn optional_bytes(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Option<Vec<u8>>> {
        if value.is_none() {
            Ok(None)
        } else {
            exact_bytes(value, what).map(Some)
        }
    }

    /// `value`'s items, of an exact list.
    fn exact_list<'py>(value: &Bound<'py, PyAny>, what: &str) -> PyResult<Vec<Bound<'py, PyAny>>> {
        Ok(value
            .cast_exact::<PyList>()
            .map_err(|_| PyTypeError::new_err(format!("{what} are a list")))?
            .iter()
            .collect())
    }

    /// `value`'s items, of an exact tuple of `n`.
    fn exact_tuple<'py>(
        value: &Bound<'py, PyAny>,
        n: usize,
        what: &str,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let tuple = value
            .cast_exact::<PyTuple>()
            .map_err(|_| PyTypeError::new_err(format!("{what} is a tuple")))?;
        if tuple.len() != n {
            return Err(PyTypeError::new_err(format!("{what} is a tuple of {n}")));
        }
        Ok(tuple.iter().collect())
    }

    /// `value`, of an exact int within 64 bits.
    fn exact_int(value: &Bound<'_, PyAny>, what: &str) -> PyResult<i64> {
        value
            .cast_exact::<PyInt>()
            .map_err(|_| PyTypeError::new_err(format!("{what} is an int")))?
            .extract()
    }

    /// The code points of strs, of an exact list of exact bytes.
    fn names(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<Vec<u8>>> {
        exact_list(value, what)?
            .iter()
            .map(|name| exact_bytes(name, "a name"))
            .collect()
    }

    /// A finding read: its output's code points, its violation and its
    /// source.
    type Read = (Vec<u8>, Violation, i64);

    fn read_finding(value: &Bound<'_, PyAny>) -> PyResult<Read> {
        let items = exact_tuple(value, 3, "a finding")?;
        Ok((
            exact_bytes(&items[0], "a finding's output")?,
            decoded(
                &exact_bytes(&items[1], "a finding's violation")?,
                "violation",
            )?,
            exact_int(&items[2], "a finding's source")?,
        ))
    }

    fn read_findings(value: &Bound<'_, PyAny>) -> PyResult<Vec<Read>> {
        exact_list(value, "the findings")?
            .iter()
            .map(read_finding)
            .collect()
    }

    fn as_finding(read: &Read) -> Finding<'_> {
        Finding {
            output: &read.0,
            violation: &read.1,
            source: read.2,
        }
    }

    fn signoff_of(value: &Bound<'_, PyAny>) -> PyResult<Option<SignoffReport>> {
        optional_bytes(value, "a sign-off report")?
            .map(|bytes| decoded(&bytes, "sign-off report"))
            .transpose()
    }

    fn drc_report(value: &Bound<'_, PyAny>) -> PyResult<DrcReport> {
        decoded(&exact_bytes(value, "a report")?, "report")
    }

    /// A value, or a ValueError's words.
    type Outcome<'py, T> = (Option<T>, Option<Bound<'py, PyAny>>);

    /// Each guideline ID with where each of its findings is.
    type Groups<'py> = Vec<(Bound<'py, PyAny>, Vec<(usize, usize, i64)>)>;

    /// guidelines.py's `grouped`, of the report's bytes: each guideline ID
    /// with where each of its findings is, `(output, violation, source)`,
    /// or a ValueError's words.
    #[pyfunction]
    fn grouped<'py>(
        py: Python<'py>,
        report: &Bound<'py, PyAny>,
    ) -> PyResult<Outcome<'py, Groups<'py>>> {
        let report = drc_report(report)?;
        Ok(match guidelines::grouped_at(&report) {
            Ok(found) => {
                let found = found
                    .into_iter()
                    .map(|(name, all)| {
                        let at = all
                            .into_iter()
                            .map(
                                |At {
                                     output,
                                     violation,
                                     source,
                                 }| {
                                    (output, violation, i64::from(source))
                                },
                            )
                            .collect();
                        Ok((text(py, name.as_bytes())?, at))
                    })
                    .collect::<PyResult<_>>()?;
                (Some(found), None)
            }
            Err(words) => (None, Some(text(py, words.as_bytes())?)),
        })
    }

    /// guidelines.py's `output_counts`: each output with its count.
    #[pyfunction]
    fn output_counts<'py>(
        py: Python<'py>,
        findings: &Bound<'py, PyAny>,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, i64)>> {
        let read = read_findings(findings)?;
        let findings: Vec<Finding<'_>> = read.iter().map(as_finding).collect();
        guidelines::output_counts(&findings)
            .into_iter()
            .map(|(output, count)| Ok((text(py, output)?, count)))
            .collect()
    }

    /// guidelines.py's `places`.
    #[pyfunction]
    fn places<'py>(py: Python<'py>, findings: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let read = read_findings(findings)?;
        let findings: Vec<Finding<'_>> = read.iter().map(as_finding).collect();
        text(py, &guidelines::places(&findings))
    }

    /// A reason of a finding's, of a sign-off report or None.
    fn reason<'py>(
        py: Python<'py>,
        finding: &Bound<'py, PyAny>,
        signoff: &Bound<'py, PyAny>,
        of: fn(&Finding<'_>, Option<&SignoffReport>) -> String,
    ) -> PyResult<Bound<'py, PyAny>> {
        let read = read_finding(finding)?;
        let signoff = signoff_of(signoff)?;
        text(py, of(&as_finding(&read), signoff.as_ref()).as_bytes())
    }

    /// guidelines.py's `stated_width_why`.
    #[pyfunction]
    fn stated_width_why<'py>(
        py: Python<'py>,
        finding: &Bound<'py, PyAny>,
        signoff: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        reason(py, finding, signoff, |f, s| {
            guidelines::stated_width_why(f, s).to_owned()
        })
    }

    /// guidelines.py's `stated_pad_why`.
    #[pyfunction]
    fn stated_pad_why<'py>(
        py: Python<'py>,
        finding: &Bound<'py, PyAny>,
        signoff: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        reason(py, finding, signoff, |f, s| {
            guidelines::stated_pad_why(f, s).to_owned()
        })
    }

    /// guidelines.py's `measured_pad_blocker`.
    #[pyfunction]
    fn measured_pad_blocker<'py>(
        py: Python<'py>,
        finding: &Bound<'py, PyAny>,
        signoff: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        reason(py, finding, signoff, |f, s| {
            guidelines::measured_pad_blocker(f, s).to_owned()
        })
    }

    /// guidelines.py's `stated_fill_why`.
    #[pyfunction]
    fn stated_fill_why<'py>(
        py: Python<'py>,
        finding: &Bound<'py, PyAny>,
        signoff: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        reason(py, finding, signoff, |f, s| {
            guidelines::stated_fill_why(f, s).to_owned()
        })
    }

    /// guidelines.py's `unflagged_ends`: the indices of the ends in the
    /// sign-off report's `end_pads`.
    #[pyfunction]
    fn unflagged_ends(
        findings: &Bound<'_, PyAny>,
        signoff: &Bound<'_, PyAny>,
        cell: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<usize>> {
        let read = read_findings(findings)?;
        let signoff: SignoffReport = decoded(
            &exact_bytes(signoff, "a sign-off report")?,
            "sign-off report",
        )?;
        let cell = exact_bytes(cell, "a cell")?;
        let findings: Vec<Finding<'_>> = read.iter().map(as_finding).collect();
        // A cell that isn't UTF-8, a lone surrogate's, is none of the
        // report's, whose strs are.
        Ok(match std::str::from_utf8(&cell) {
            Ok(cell) => guidelines::unflagged_ends(&findings, &signoff, cell),
            Err(_) => Vec::new(),
        })
    }

    /// A decline read: its guideline, its outputs' counts, and why.
    type Declined<'py> = (
        Bound<'py, PyAny>,
        Vec<(Bound<'py, PyAny>, i32)>,
        Bound<'py, PyAny>,
    );

    /// guidelines.py's `listed_declines` of one file's message, `path`'s,
    /// after the guidelines that earlier files declined: its declines, or a
    /// ValueError's words.
    #[pyfunction]
    fn declines<'py>(
        py: Python<'py>,
        path: &Bound<'py, PyAny>,
        message: &Bound<'py, PyAny>,
        earlier: &Bound<'py, PyAny>,
    ) -> PyResult<Outcome<'py, Vec<Declined<'py>>>> {
        let path = exact_bytes(path, "a path")?;
        let message: GuidelineDeclines = decoded(&exact_bytes(message, "a message")?, "declines")?;
        let earlier = names(earlier, "the earlier guidelines")?;
        // A guideline of an earlier file is a str of the file's, UTF-8.
        let earlier: Vec<&str> = earlier
            .iter()
            .filter_map(|name| std::str::from_utf8(name).ok())
            .collect();
        Ok(
            match guidelines::declines(&path, &message.declines, &earlier) {
                Ok(found) => {
                    let found = found
                        .iter()
                        .map(|(name, counts, why)| {
                            let counts = counts
                                .iter()
                                .map(|(output, count)| Ok((text(py, output.as_bytes())?, *count)))
                                .collect::<PyResult<_>>()?;
                            Ok((
                                text(py, name.as_bytes())?,
                                counts,
                                text(py, why.as_bytes())?,
                            ))
                        })
                        .collect::<PyResult<_>>()?;
                    (Some(found), None)
                }
                Err(words) => (None, Some(text(py, &words)?)),
            },
        )
    }

    /// What `scope` finds: the markers outside the intent by guideline,
    /// and the disagreements.
    type Scoped<'py> = (Vec<(Bound<'py, PyAny>, i64)>, Vec<Bound<'py, PyAny>>);

    /// guidelines.py's `scope`, of the reports' bytes and the matched cuts'
    /// guideline IDs, or a ValueError's words.
    #[pyfunction]
    fn scope<'py>(
        py: Python<'py>,
        report: &Bound<'py, PyAny>,
        signoff: &Bound<'py, PyAny>,
        matched: &Bound<'py, PyAny>,
    ) -> PyResult<Outcome<'py, Scoped<'py>>> {
        let report = drc_report(report)?;
        let signoff: SignoffReport = decoded(
            &exact_bytes(signoff, "a sign-off report")?,
            "sign-off report",
        )?;
        let matched = names(matched, "the matched guidelines")?;
        let matched: Vec<&[u8]> = matched.iter().map(Vec::as_slice).collect();
        Ok(match guidelines::scope(&report, &signoff, &matched) {
            Ok((outside, errors)) => {
                let outside = outside
                    .into_iter()
                    .map(|(name, count)| Ok((text(py, name.as_bytes())?, count)))
                    .collect::<PyResult<_>>()?;
                let errors = errors
                    .iter()
                    .map(|e| text(py, e.as_bytes()))
                    .collect::<PyResult<_>>()?;
                (Some((outside, errors)), None)
            }
            Err(words) => (None, Some(text(py, words.as_bytes())?)),
        })
    }

    /// A decline read, its guideline and its outputs' counts.
    type Owned = (Vec<u8>, Vec<(Vec<u8>, i64)>);

    /// A decline read, its counts as their ints.
    type Pins<'py> = (Vec<u8>, Vec<(Vec<u8>, Bound<'py, PyInt>)>);

    /// guidelines.py's `problems`, of the report's bytes, the declines,
    /// each `(guideline, [(output, count)])`, the package's guideline IDs
    /// and the sign-off report's bytes or None: the problems, or a
    /// ValueError's words.
    #[pyfunction]
    #[allow(clippy::too_many_arguments)]
    fn problems<'py>(
        py: Python<'py>,
        report: &Bound<'py, PyAny>,
        accepted: &Bound<'py, PyAny>,
        judged: &Bound<'py, PyAny>,
        matched: &Bound<'py, PyAny>,
        signoff: &Bound<'py, PyAny>,
        relaxed_widths: &Bound<'py, PyAny>,
        end_pads: &Bound<'py, PyAny>,
    ) -> PyResult<Outcome<'py, Vec<Bound<'py, PyAny>>>> {
        let report = drc_report(report)?;
        // Each count an exact int, read as one of 64 bits only once the
        // report's guidelines are found sound, as the Python found them
        // before it compared a count.
        let pinned: Vec<Pins<'py>> = exact_list(accepted, "the declines")?
            .iter()
            .map(|entry| {
                let items = exact_tuple(entry, 2, "a decline")?;
                let counts = exact_list(&items[1], "a decline's counts")?
                    .iter()
                    .map(|count| {
                        let pair = exact_tuple(count, 2, "an output's count")?;
                        let pin = pair[1]
                            .cast_exact::<PyInt>()
                            .map_err(|_| PyTypeError::new_err("a count is an int"))?
                            .clone();
                        Ok((exact_bytes(&pair[0], "an output")?, pin))
                    })
                    .collect::<PyResult<_>>()?;
                Ok((exact_bytes(&items[0], "a guideline")?, counts))
            })
            .collect::<PyResult<_>>()?;
        let judged = names(judged, "the judged guidelines")?;
        let matched = names(matched, "the matched guidelines")?;
        let signoff = signoff_of(signoff)?;
        let relaxed_widths = names(relaxed_widths, "the relaxed widths' guidelines")?;
        let end_pads = names(end_pads, "the end pads' guidelines")?;
        if let Err(words) = guidelines::grouped_at(&report) {
            return Ok((None, Some(text(py, words.as_bytes())?)));
        }
        let accepted: Vec<Owned> = pinned
            .into_iter()
            .map(|(name, counts)| {
                let counts = counts
                    .into_iter()
                    .map(|(output, pin)| Ok((output, pin.extract::<i64>()?)))
                    .collect::<PyResult<_>>()?;
                Ok((name, counts))
            })
            .collect::<PyResult<_>>()?;
        fn slices(all: &[Vec<u8>]) -> Vec<&[u8]> {
            all.iter().map(Vec::as_slice).collect()
        }
        let (judged, matched, relaxed_widths, end_pads) = (
            slices(&judged),
            slices(&matched),
            slices(&relaxed_widths),
            slices(&end_pads),
        );
        let accepted: Vec<Pinned<'_>> = accepted
            .iter()
            .map(|(name, counts)| {
                (
                    name.as_slice(),
                    counts.iter().map(|(o, c)| (o.as_slice(), *c)).collect(),
                )
            })
            .collect();
        let accepted: &Accepted<'_> = &accepted;
        let package = Package {
            judged: &judged,
            matched: &matched,
            relaxed_widths: &relaxed_widths,
            end_pads: &end_pads,
        };
        Ok(
            match guidelines::problems(&report, accepted, package, signoff.as_ref()) {
                Ok(found) => (
                    Some(found.iter().map(|w| text(py, w)).collect::<PyResult<_>>()?),
                    None,
                ),
                Err(words) => (None, Some(text(py, words.as_bytes())?)),
            },
        )
    }

    /// The blockers that G13's end-pad pass records, which the crate reads:
    /// `NO_NOTCH_FILL` and `ALREADY_COVERED`.
    #[pyfunction]
    fn blockers() -> (&'static str, &'static str) {
        (guidelines::NO_NOTCH_FILL, guidelines::ALREADY_COVERED)
    }

    /// The crate's tables of Python's Unicode by which it lowers a capital
    /// sigma: the case-ignorable characters' ranges, and the cased ones'
    /// that aren't.
    #[pyfunction]
    fn casing() -> (Vec<Range>, Vec<Range>) {
        let (ignorable, cased) = guidelines::casing();
        (ignorable.to_vec(), cased.to_vec())
    }

    /// The crate's lower case of a str's code points, Python's `str.lower`,
    /// for guidelines_test.py.
    #[pyfunction]
    fn lower<'py>(py: Python<'py>, value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        text(py, &guidelines::python_lower(&exact_bytes(value, "a str")?))
    }
}
