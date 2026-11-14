//! The room that a lowering that can't hold reports, in Rust
//! (proposals/lowering_in_rust.md, steps 6 and 7): of least_gaps.py, the
//! sets of gaps between the rows that the statements hold equal
//! (`stated_alike`), which the passes' preamble reads; the least gaps at
//! which the constraints hold, and their room, come with step 7.

use std::collections::HashMap;

use lowered_rows::Rows;
use statements::Stated;

/// The sets of gaps between `placed`'s rows that `stated` holds equal
/// (`Alike`), each gap by its place in `Rows.adjacent`, the sets and the
/// gaps in each in the order stated: what `held_alike` and the rows'
/// places hold equal; none where the rows aren't native (`stated_alike`).
/// A LayoutError's words where a gap isn't two adjacent rows of one frame.
pub fn stated_alike(placed: Option<&Rows>, stated: &[Stated]) -> Result<Vec<Vec<usize>>, String> {
    let Some(placed) = placed else {
        return Ok(Vec::new());
    };
    let names: Vec<&str> = placed.rows.iter().map(|r| r.name.as_str()).collect();
    // As a dict's comprehension keeps them: of a pair that two gaps share,
    // the later's place.
    let index: HashMap<(&str, &str), usize> = placed
        .adjacent()
        .into_iter()
        .enumerate()
        .map(|(k, (u, v))| ((names[u], names[v]), k))
        .collect();
    let mut found = Vec::new();
    for statement in stated {
        let Stated::Alike(alike) = statement else {
            continue;
        };
        let mut gaps = Vec::new();
        for (upper, lower) in &alike.gaps {
            let Some(&k) = index.get(&(upper.as_str(), lower.as_str())) else {
                return Err(format!(
                    "{alike}: {upper} and {lower} aren't two adjacent rows of one frame, the \
                     first above the second"
                ));
            };
            gaps.push(k);
        }
        found.push(gaps);
    }
    Ok(found)
}

#[cfg(test)]
#[path = "least_gaps_tests.rs"]
mod tests;
