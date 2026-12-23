// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An image of things, `image`, as a `#[starlark_module]` function
//! (proposals/done/procedural_layouts.md, "The routing", "Names, handles and
//! records"): `Design.transform`, the copies of the things of a list under
//! a transform, `"mirror_x"`, `"mirror_y"` or `"half_turn"`, each of their
//! route points attached to its image, named after the image and the thing
//! that each copies, and written into the graph after the image's
//! correspondence in the order in which the things hold their parts, as
//! `Design`'s `contents` traverses a group; a copy of a via takes the via's
//! `cuts`. The image's `counterpart` is its handle's (handles.rs).

use std::collections::BTreeMap;
use std::sync::Arc;

use expansion_rust_proto::ledare::stick::CellPinPairs;
use graph_rust_proto::ledare::routing::Pair;
use procedural_host::{Call, Keywords, described, known_keywords, str_of, strs};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;

use crate::correspondences::{
    check_checked_images, heads_unalike, recorded_cell_pins, recorded_heads,
};
use crate::handles::handle;
use crate::host::Layout;
use crate::routing::{fault, free, new_name, required, terminal_of, things_in, two};
use crate::stating::state_cuts;
use crate::things::{
    Access, Axis, Collector, Image, Kind, On, Reach, Routing, Segment, Thing, Transform, Via,
    contents, group_name,
};
use crate::words::layout_call;

/// A copy of `thing` under the image `name` by `kind`, of `copies`, the
/// copies of its parts, as `Design.transform` copies it: named after the
/// image and the thing, its directions and sides turned; refused where a
/// landing's collector isn't among the image's things.
fn copy_of(
    call: &Call,
    image: &str,
    kind: Transform,
    thing: &Thing,
    copies: &BTreeMap<usize, Arc<Thing>>,
) -> starlark::Result<Kind> {
    let of = |part: &Arc<Thing>| -> starlark::Result<Arc<Thing>> {
        copies.get(&part.index).cloned().ok_or_else(|| {
            call.fail(format!(
                "the image `{image}` copies the {} `{}` without its part `{}`, a fault of \
                 Ledare's",
                thing.word(),
                thing.name,
                part.name
            ))
        })
    };
    let all = |parts: &[Arc<Thing>]| -> starlark::Result<Vec<Arc<Thing>>> {
        parts.iter().map(&of).collect()
    };
    Ok(match &thing.kind {
        Kind::Junction { layer, reaching } => Kind::Junction {
            layer: layer.clone(),
            reaching: *reaching,
        },
        Kind::Boundary { layer, edge } => Kind::Boundary {
            layer: layer.clone(),
            edge: edge.under(kind),
        },
        Kind::Via(v) => {
            let on = match &v.on {
                Some(On::Track(on)) => match copies.get(&on.index) {
                    Some(copy) => Some(On::Track(copy.clone())),
                    None => {
                        return Err(call.fail(format!(
                            "the via `{}` lands on the collector `{}`, which the image's \
                             things don't hold: copy a landing with its collector",
                            thing.name, on.name
                        )));
                    }
                },
                Some(On::Between(first, second)) => {
                    let end = |via: &Arc<Thing>| {
                        copies.get(&via.index).cloned().ok_or_else(|| {
                            call.fail(format!(
                                "the via `{}` lands between `{}` and `{}`, and the image's \
                                 things don't hold `{}`: copy a landing with the vias that it \
                                 lands between",
                                thing.name, first.name, second.name, via.name
                            ))
                        })
                    };
                    Some(On::Between(end(first)?, end(second)?))
                }
                None => None,
            };
            Kind::Via(Via {
                bottom: v.bottom.clone(),
                top: v.top.clone(),
                at: v.at.as_ref().map(&of).transpose()?,
                on,
                cuts: v.cuts,
            })
        }
        Kind::Segment(s) => Kind::Segment(Segment {
            layer: s.layer.clone(),
            start: of(&s.start)?,
            end: of(&s.end)?,
            way: s.way.under(kind),
            width: s.width,
            continues: s.continues,
        }),
        Kind::Access(a) => Kind::Access(Access {
            terminal: of(&a.terminal)?,
            landing: of(&a.landing)?,
            escape: of(&a.escape)?,
            side: a.side.under(kind),
            envelope: all(&a.envelope)?,
        }),
        Kind::Reach(r) => Kind::Reach(Reach {
            terminal: of(&r.terminal)?,
            landing: of(&r.landing)?,
            turn: of(&r.turn)?,
            escape: of(&r.escape)?,
            piece: of(&r.piece)?,
            side: r.side.under(kind),
            kept: of(&r.kept)?,
        }),
        Kind::Collector(c) => Kind::Collector(Collector {
            contacts: all(&c.contacts)?,
            layer: c.layer.clone(),
            members: all(&c.members)?,
            spine: of(&c.spine)?,
            taps: all(&c.taps)?,
            accesses: all(&c.accesses)?,
            buses: all(&c.buses)?,
        }),
        Kind::Terminal(_) | Kind::Bound { .. } | Kind::Image(_) => {
            return Err(call.fail(format!(
                "the image `{image}` can't copy the {} `{}`, a fault of Ledare's",
                thing.word(),
                thing.name
            )));
        }
    })
}

/// Why `members`, the things that an image copies, hold a reach but in
/// part (`reaches_whole`), naming the first reach of `routing` that they
/// hold any of, the reach itself, its turn, its escape or its piece, and
/// what of it they lack: the reach, its turn, its escape, its piece, the via
/// that the piece reaches and the access that lands on that via, with its
/// escape, each a member of the reach's copper group or what owns or names
/// one. None where each reach among them comes whole.
fn reaches_whole(routing: &Routing, members: &[Arc<Thing>]) -> Option<String> {
    let held = |t: &Thing| members.iter().any(|m| m.index == t.index);
    for reach in &routing.things {
        let Kind::Reach(r) = &reach.kind else {
            continue;
        };
        let parts = [reach, &r.turn, &r.escape, &r.piece];
        let Some(first) = parts.iter().find(|t| held(t)) else {
            continue;
        };
        let mut wanted: Vec<&Arc<Thing>> = parts.to_vec();
        wanted.push(&r.landing);
        wanted.push(&r.kept);
        if let Kind::Access(a) = &r.kept.kind {
            wanted.push(&a.escape);
        }
        let missing: Vec<String> = wanted
            .iter()
            .filter(|t| !held(t))
            .map(|t| format!("the {} `{}`", t.word(), t.name))
            .collect();
        if !missing.is_empty() {
            let part = if first.index == reach.index {
                String::new()
            } else {
                format!("the {} `{}` of ", first.word(), first.name)
            };
            return Some(format!(
                "{part}the reach `{}` without {}",
                reach.name,
                missing.join(", ")
            ));
        }
    }
    None
}

/// The image's word.
#[starlark_module]
pub(crate) fn image_words(builder: &mut GlobalsBuilder) {
    /// The image named `name` of `things`, a list, under `kind`,
    /// "mirror_x", "mirror_y" or "half_turn": each of their route points
    /// attached to its image (`attach`, a dict), about the centre of two
    /// route points (`about`), free on the axes `free` (`Design.transform`).
    /// Its `counterpart(thing)` is a thing's image.
    fn image<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] things: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "image")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "image",
            &keywords,
            &["kind", "attach", "about", "free"],
        )?;
        let layout = Layout::of(call.host);
        let (thing, vias) = {
            let mut recorder = layout.recorder.borrow_mut();
            let name = new_name(&call, &recorder.routing, name, "image")?;
            let wanted = "a list of things that the image copies: nodes, segments, accesses, \
                          reaches and collectors";
            let source = things_in(&call, "things", things, wanted)?;
            if source.is_empty() {
                return Err(call.fail(format!("`things` holds none: {wanted}")));
            }
            if let Some(other) = source
                .iter()
                .find(|t| matches!(t.kind, Kind::Bound { .. } | Kind::Image(_)))
            {
                let why = if matches!(other.kind, Kind::Image(_)) {
                    "an image's copies are its `counterpart`s"
                } else {
                    "a row's bound is the rows', which stays where they place it"
                };
                return Err(call.fail(format!(
                    "`things` holds the {} `{}`: {wanted}, and {why}",
                    other.word(),
                    other.name
                )));
            }
            let kind_value = required(&call, "image", &keywords, "kind")?;
            let kinds = "\"mirror_x\", \"mirror_y\" or \"half_turn\", Stick's words for symmetry";
            let transform = Transform::named(str_of(&call, "kind", kind_value, kinds)?)
                .ok_or_else(|| call.fail(format!("`kind` is {}: {kinds}", kind_value.to_repr())))?;
            let attach_value = required(&call, "image", &keywords, "attach")?;
            let attaches = "a dict of each route point of the things to its image, a route point";
            let Some(dict) = DictRef::from_value(attach_value) else {
                return Err(call.fail(format!(
                    "`attach` is {}: {attaches}",
                    described(attach_value)
                )));
            };
            let mut attach: Vec<(Arc<Thing>, Arc<Thing>)> = Vec::new();
            for (key, value) in dict.iter() {
                let a = terminal_of(&call, "attach", key)?;
                let b = terminal_of(&call, "attach", value)?;
                attach.push((a, b));
            }
            let about_value = required(&call, "image", &keywords, "about")?;
            let abouts =
                "two route points, a tuple, the centre of whose windows the image is about";
            let Some((one, other)) = two(about_value) else {
                return Err(call.fail(format!("`about` is {}: {abouts}", described(about_value))));
            };
            let about = (
                terminal_of(&call, "about", one)?,
                terminal_of(&call, "about", other)?,
            );
            let free_axes = match keywords.given("free") {
                None => Vec::new(),
                Some(value) => {
                    let wanted = "a list of axes, \"x\" or \"y\", on which the centre is where the \
                                  pairs put it";
                    let mut axes = Vec::new();
                    for word in strs(&call, "free", value, wanted)? {
                        let axis = match word.as_str() {
                            "x" => Axis::X,
                            "y" => Axis::Y,
                            _ => return Err(call.fail(format!("`free` holds {word:?}: {wanted}"))),
                        };
                        if !transform.reflects(axis) {
                            return Err(call.fail(format!(
                                "`free` holds {word:?}: {} doesn't reflect {word}, so it has no \
                                 centre on that axis",
                                transform.word()
                            )));
                        }
                        if axes.contains(&axis) {
                            return Err(call.fail(format!("`free` holds {word:?} twice")));
                        }
                        axes.push(axis);
                    }
                    axes
                }
            };
            // Each of the things' route points attached once, to distinct
            // images.
            let members = contents(&source);
            // Each reach whole: a reach or a part of one among the copies,
            // however a handle of the call holds it, with the reach, its
            // turn, its escape, its piece, the via that the piece reaches
            // and the access that lands there, whose copies make the copy's
            // copper group; a part of one alone would copy a turn and a
            // piece to a via that no escape keeps, of no copper group.
            if let Some(why) = reaches_whole(&recorder.routing, &members) {
                return Err(call.fail(format!(
                    "`things` holds {why}: an image copies a reach whole, the reach, its turn, \
                     its escape, its piece, the via that the piece reaches and the access that \
                     lands on it, whose copper group the lowering takes as one conductor"
                )));
            }
            let terminals: Vec<&Arc<Thing>> = members
                .iter()
                .filter(|t| matches!(t.kind, Kind::Terminal(_)))
                .collect();
            for (a, _) in &attach {
                if !terminals.iter().any(|t| t.index == a.index) {
                    return Err(call.fail(format!(
                        "`attach` attaches the route point `{}`, which none of the image's things \
                         holds: it attaches each of their route points once",
                        a.name
                    )));
                }
            }
            for t in &terminals {
                if !attach.iter().any(|(a, _)| a.index == t.index) {
                    return Err(call.fail(format!(
                        "`attach` leaves out the route point `{}` of the image's things: it \
                         attaches each of their route points once",
                        t.name
                    )));
                }
            }
            for (i, (a, b)) in attach.iter().enumerate() {
                if let Some((c, _)) = attach[..i].iter().find(|(_, d)| d.index == b.index) {
                    return Err(call.fail(format!(
                        "`attach` attaches both `{}` and `{}` to `{}`: each route point's image is \
                         its own",
                        c.name, a.name, b.name
                    )));
                }
                if let (Kind::Terminal(ta), Kind::Terminal(tb)) = (&a.kind, &b.kind)
                    && ta.continues != tb.continues
                {
                    return Err(call.fail(format!(
                        "`attach` pairs `{}` (`continues = {}`) with `{}` (`continues = {}`): \
                         paired route points must agree on `continues` so reflecting a segment \
                         cannot silently lose or invent a continuation",
                        a.name,
                        if ta.continues { "True" } else { "False" },
                        b.name,
                        if tb.continues { "True" } else { "False" },
                    )));
                }
            }
            check_checked_images(&call, transform, &free_axes, (&about.0, &about.1), &attach)?;
            // The copies, each after its parts' (a part's index is below
            // its whole's), named after the image.
            let mut copies: BTreeMap<usize, Arc<Thing>> =
                attach.iter().map(|(a, b)| (a.index, b.clone())).collect();
            let mut order: Vec<&Arc<Thing>> = members
                .iter()
                .filter(|t| !copies.contains_key(&t.index))
                .collect();
            order.sort_by_key(|t| t.index);
            for thing in &order {
                let copy = format!("{name}.{}", thing.name);
                free(
                    &call,
                    &recorder.routing,
                    &copy,
                    &format!(", the image `{name}`'s copy of `{}`,", thing.name),
                )?;
                if let Kind::Reach(r) = &thing.kind {
                    free(
                        &call,
                        &recorder.routing,
                        &group_name(&copy),
                        &format!(
                            ", the copper group of the image `{name}`'s copy of `{}`,",
                            thing.name
                        ),
                    )?;
                    let Kind::Access(kept) = &r.kept.kind else {
                        return Err(fault(&call, "a reach's kept access holds no access"));
                    };
                    let (Some(terminal), Some(kept_terminal)) = (
                        copies.get(&r.terminal.index),
                        copies.get(&kept.terminal.index),
                    ) else {
                        return Err(fault(
                            &call,
                            &format!(
                                "the image `{name}` copies the reach `{}` without its route points",
                                thing.name
                            ),
                        ));
                    };
                    // Validate the copied reach's destination contacts and
                    // transformed escape directions before mutating the
                    // routing, just as `reach` checks the original.
                    crate::landings::check_reach_escapes(
                        &call,
                        recorder.placed.as_ref(),
                        (&copy, terminal, r.side.under(transform)),
                        (
                            &format!("{name}.{}", r.kept.name),
                            kept_terminal,
                            kept.side.under(transform),
                        ),
                        &format!("{name}.{}", r.landing.name),
                    )?;
                }
            }
            let routing = &mut recorder.routing;
            let mut vias = Vec::new();
            for thing in order {
                let kind = copy_of(&call, &name, transform, thing, &copies)?;
                let copy = format!("{name}.{}", thing.name);
                let what = format!(
                    "the image of the {} `{}` under the image `{name}`",
                    thing.word(),
                    thing.name
                );
                let made = routing.make(copy, &call.place, what, kind);
                if matches!(&made.kind, Kind::Via(v) if v.cuts.is_some()) {
                    vias.push(made.clone());
                }
                copies.insert(thing.index, made);
            }
            let mut pairs: Vec<(Arc<Thing>, Arc<Thing>)> = Vec::new();
            for member in &members {
                let Some(copy) = copies.get(&member.index) else {
                    return Err(fault(
                        &call,
                        &format!("the image `{name}` has no copy of `{}`", member.name),
                    ));
                };
                pairs.push((member.clone(), copy.clone()));
            }
            // Heads that the image pairs, whose cuts mirror images keep
            // alike, as `correspondence` holds them; its centre, `about`,
            // pairs none.
            if let Some(words) = heads_unalike(&recorder, &pairs) {
                return Err(call.fail(words));
            }
            let heads = recorded_heads(&recorder, &pairs);
            let cell_pins = recorded_cell_pins(&pairs);
            if !cell_pins.is_empty() {
                recorder.cell_pin_pairs.push(CellPinPairs {
                    name: name.clone(),
                    pins: cell_pins
                        .into_iter()
                        .map(|(first, second)| Pair {
                            first,
                            second,
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                });
            }
            let routing = &mut recorder.routing;
            let what = format!(
                "the image `{name}`, {} of {} thing{}",
                transform.word(),
                source.len(),
                if source.len() == 1 { "" } else { "s" }
            );
            // The centre's route points, which the lowering reads as the
            // graph's pins: a route point at a cell's pin enters the graph with
            // what meets it, an image about it among those.
            routing.write(&[about.0.clone(), about.1.clone()]);
            let thing = routing.make(
                name,
                &call.place,
                what,
                Kind::Image(Image {
                    transform,
                    about,
                    free: free_axes,
                    pairs: pairs.clone(),
                    heads,
                }),
            );
            routing.write(std::slice::from_ref(&thing));
            let images: Vec<Arc<Thing>> = pairs.into_iter().map(|(_, b)| b).collect();
            routing.write(&images);
            vias.sort_by_key(|v| v.index);
            (thing, vias)
        };
        state_cuts(&call, &vias)?;
        Ok(handle(&thing, eval.heap()))
    }
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;
