//! The room that a lowering that can't hold reports, in Rust
//! (proposals/lowering_in_rust.md, steps 6 and 7): of least_gaps.py, the
//! sets of gaps between the rows that the statements hold equal
//! (`stated_alike`), which the passes' preamble reads, and those gaps held
//! equal in the solve (`held_alike`), which the discovery states; the least
//! gaps at which the constraints hold, and their room, come with step 7.

use std::collections::HashMap;

use constraints::Constraints;
use lowered_rows::Rows;
use metric::{Error, Solver};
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

/// Each set of `alike`'s gaps between `placed`'s rows (by their place in
/// `Rows.adjacent`) held equal in `freed`, whose variables `names` are the
/// rows' offsets (`held_alike`): a gap is the difference of its two rows'
/// offsets and what it was placed at beyond it, so two gaps equal are a
/// relation of four offsets, of the rows that no relation frees as of
/// those that it does. A pinned gap among them is held as placed, so the
/// others are held to it. Its constant exact, as the Python's int.
pub fn held_alike<S: Solver + Clone>(
    freed: &mut Constraints<S>,
    placed: &Rows,
    names: &[String],
    alike: &[Vec<usize>],
) -> Result<(), Error> {
    let rows = &placed.rows;
    let adjacent = placed.adjacent();
    let gap = |k: usize| {
        let (u, v) = adjacent[k];
        let (upper, lower) = (&rows[u], &rows[v]);
        let apart = i128::from(upper.envelope.y0) - i128::from(lower.envelope.y1);
        let named = format!("{} to {}", upper.name, lower.name);
        (
            u,
            v,
            apart - i128::from(upper.offset) + i128::from(lower.offset),
            named,
        )
    };
    for images in alike {
        let (u, v, c, named) = gap(images[0]);
        for &k in &images[1..] {
            let (u2, v2, c2, image) = gap(k);
            freed.summed(
                &[
                    (names[u].clone(), 1),
                    (names[v].clone(), -1),
                    (names[u2].clone(), -1),
                    (names[v2].clone(), 1),
                ],
                c2 - c,
                &format!(
                    "the gap {named} as wide as {image}, its image under the picture's symmetry"
                ),
                &[],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "least_gaps_tests.rs"]
mod tests;
