// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The handles that the routing's words give
//! (proposals/done/procedural_layouts.md, "Names, handles and records"): a
//! value of the host's type for each kind of thing, `route_point`, `junction`,
//! `via`, `boundary`, `segment`, `access`, `reach`, `collector`, `image`,
//! and the rows' objects, `bound`, `rail_bound` and `support`, which holds
//! its thing as the word recorded it, so that its attributes are
//! its parts and what the IR holds of it (`get_attr`), and which compares and
//! hashes by its thing (`equals`, `write_hash`), so that it keys a dict. An
//! image's `counterpart` is a method of its type's.

use std::fmt;
use std::hash::Hash;
use std::sync::Arc;

use allocative::Allocative;
use placed_rust_proto::ledare::rows::object::Role;
use starlark::collections::StarlarkHasher;
use starlark::environment::MethodsBuilder;
use starlark::starlark_module;
use starlark::starlark_simple_value;
use starlark::values::list::AllocList;
use starlark::values::{
    Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue, Value,
    starlark_value,
};

use crate::references::net_value;
use crate::rows::rect_value;
use crate::things::{Kind, Thing};

/// Declares the handle type `$type`, a Starlark type named `$name`, of the
/// things of its kind, with the methods `$methods` where it has any.
macro_rules! handle {
    ($type:ident, $name:literal $(, $methods:expr)?) => {
        #[doc = concat!("A handle of a ", $name, ", as its word gives it.")]
        #[derive(Debug, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative)]
        #[allocative(skip)]
        pub(crate) struct $type(pub Arc<Thing>);

        starlark_simple_value!($type);

        impl fmt::Display for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "<{} {}>", $name, self.0.name)
            }
        }

        #[starlark_value(type = $name)]
        impl<'v> StarlarkValue<'v> for $type {
            fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
                attribute_of(&self.0, attribute, heap)
            }

            fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
                attributes(&self.0).contains(&attribute)
            }

            fn dir_attr(&self) -> Vec<String> {
                attributes(&self.0).iter().map(|a| a.to_string()).collect()
            }

            fn equals(&self, other: Value<'v>) -> starlark::Result<bool> {
                Ok(thing_of(other).is_some_and(|thing| thing.index == self.0.index))
            }

            fn write_hash(&self, hasher: &mut StarlarkHasher) -> starlark::Result<()> {
                self.0.index.hash(hasher);
                Ok(())
            }

            $(
                fn get_methods() -> Option<&'static starlark::environment::Methods> {
                    Some($methods.methods())
                }
            )?
        }
    };
}

handle!(TerminalValue, "route point");
handle!(JunctionValue, "junction");
handle!(ViaValue, "via");
handle!(BoundaryValue, "boundary");
handle!(SegmentValue, "segment");
handle!(AccessValue, "access");
handle!(ReachValue, "reach");
handle!(CollectorValue, "collector");
handle!(BoundValue, "bound");
handle!(RailBoundValue, "rail_bound");
handle!(SupportValue, "support");
handle!(ImageValue, "image", IMAGE_METHODS);

/// The thing of `value`, where it is a handle.
pub(crate) fn thing_of(value: Value) -> Option<Arc<Thing>> {
    let found = TerminalValue::from_value(value)
        .map(|h| &h.0)
        .or_else(|| JunctionValue::from_value(value).map(|h| &h.0))
        .or_else(|| ViaValue::from_value(value).map(|h| &h.0))
        .or_else(|| BoundaryValue::from_value(value).map(|h| &h.0))
        .or_else(|| SegmentValue::from_value(value).map(|h| &h.0))
        .or_else(|| AccessValue::from_value(value).map(|h| &h.0))
        .or_else(|| ReachValue::from_value(value).map(|h| &h.0))
        .or_else(|| CollectorValue::from_value(value).map(|h| &h.0))
        .or_else(|| BoundValue::from_value(value).map(|h| &h.0))
        .or_else(|| RailBoundValue::from_value(value).map(|h| &h.0))
        .or_else(|| SupportValue::from_value(value).map(|h| &h.0))
        .or_else(|| ImageValue::from_value(value).map(|h| &h.0));
    found.cloned()
}

/// The handle of `thing`, a value of its kind's type.
pub(crate) fn handle<'v>(thing: &Arc<Thing>, heap: Heap<'v>) -> Value<'v> {
    let thing = thing.clone();
    match &thing.kind {
        Kind::Terminal(_) => heap.alloc(TerminalValue(thing)),
        Kind::Junction { .. } => heap.alloc(JunctionValue(thing)),
        Kind::Via(_) => heap.alloc(ViaValue(thing)),
        Kind::Boundary { .. } => heap.alloc(BoundaryValue(thing)),
        Kind::Segment(_) => heap.alloc(SegmentValue(thing)),
        Kind::Access(_) => heap.alloc(AccessValue(thing)),
        Kind::Reach(_) => heap.alloc(ReachValue(thing)),
        Kind::Collector(_) => heap.alloc(CollectorValue(thing)),
        Kind::Bound { role, .. } => match *role {
            Role::RAIL => heap.alloc(RailBoundValue(thing)),
            Role::SUPPORT => heap.alloc(SupportValue(thing)),
            _ => heap.alloc(BoundValue(thing)),
        },
        Kind::Image(_) => heap.alloc(ImageValue(thing)),
    }
}

/// The handles of `things`, as a list.
fn handles<'v>(things: &[Arc<Thing>], heap: Heap<'v>) -> Value<'v> {
    heap.alloc(AllocList(things.iter().map(|t| handle(t, heap))))
}

/// The attributes of `thing`'s handle, by its kind.
fn attributes(thing: &Thing) -> &'static [&'static str] {
    match &thing.kind {
        Kind::Terminal(_) => &["name", "source", "net", "layer", "rect", "site_key"],
        Kind::Junction { .. } => &["name", "layer", "reaching"],
        Kind::Via(_) => &["name", "bottom", "top", "at"],
        Kind::Boundary { .. } => &["name", "layer", "side"],
        Kind::Segment(_) => &[
            "name",
            "layer",
            "start",
            "end",
            "direction",
            "min_width",
            "continues",
        ],
        Kind::Access(_) => &["name", "route_point", "landing", "escape", "side"],
        Kind::Reach(_) => &[
            "name",
            "route_point",
            "landing",
            "turn",
            "escape",
            "piece",
            "side",
        ],
        Kind::Collector(_) => &["name", "layer", "taps", "spine", "accesses", "buses"],
        Kind::Bound { .. } => &["name", "row"],
        Kind::Image(_) => &["name", "kind"],
    }
}

/// The attribute `attribute` of `thing`'s handle, if it has it.
fn attribute_of<'v>(thing: &Thing, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
    let text = |s: &str| heap.alloc(s);
    if attribute == "name" {
        return Some(text(&thing.name));
    }
    Some(match (&thing.kind, attribute) {
        (Kind::Terminal(t), "source") => text(&t.source),
        (Kind::Terminal(t), "net") => net_value(&t.net, heap),
        (Kind::Terminal(t), "layer") => text(&t.layer),
        (Kind::Terminal(t), "rect") => rect_value(&t.rect, heap),
        (Kind::Terminal(t), "site_key") => text(&t.site_key),
        (Kind::Junction { layer, .. }, "layer") => text(layer),
        (Kind::Junction { reaching, .. }, "reaching") => Value::new_bool(*reaching),
        (Kind::Via(v), "bottom") => text(&v.bottom),
        (Kind::Via(v), "top") => text(&v.top),
        (Kind::Via(v), "at") => match &v.at {
            Some(at) => handle(at, heap),
            None => Value::new_none(),
        },
        (Kind::Boundary { layer, .. }, "layer") => text(layer),
        (Kind::Boundary { edge, .. }, "side") => text(edge.word()),
        (Kind::Segment(s), "layer") => text(&s.layer),
        (Kind::Segment(s), "start") => handle(&s.start, heap),
        (Kind::Segment(s), "end") => handle(&s.end, heap),
        (Kind::Segment(s), "direction") => text(s.way.word()),
        (Kind::Segment(s), "min_width") => heap.alloc(s.width),
        (Kind::Segment(s), "continues") => Value::new_bool(s.continues),
        (Kind::Access(a), "route_point") => handle(&a.terminal, heap),
        (Kind::Access(a), "landing") => handle(&a.landing, heap),
        (Kind::Access(a), "escape") => handle(&a.escape, heap),
        (Kind::Access(a), "side") => text(a.side.word()),
        (Kind::Reach(r), "route_point") => handle(&r.terminal, heap),
        (Kind::Reach(r), "landing") => handle(&r.landing, heap),
        (Kind::Reach(r), "turn") => handle(&r.turn, heap),
        (Kind::Reach(r), "escape") => handle(&r.escape, heap),
        (Kind::Reach(r), "piece") => handle(&r.piece, heap),
        (Kind::Reach(r), "side") => text(r.side.word()),
        (Kind::Collector(c), "layer") => text(&c.layer),
        (Kind::Collector(c), "taps") => handles(&c.taps, heap),
        (Kind::Collector(c), "spine") => handle(&c.spine, heap),
        (Kind::Collector(c), "accesses") => handles(&c.accesses, heap),
        (Kind::Collector(c), "buses") => handles(&c.buses, heap),
        (Kind::Bound { row, .. }, "row") => text(row),
        (Kind::Image(image), "kind") => text(image.transform.word()),
        _ => return None,
    })
}

/// The methods of an image's handle.
#[starlark_module]
fn image_methods(builder: &mut MethodsBuilder) {
    /// The image of `thing`, one of the things that the image copies or a
    /// part of one: its copy, or a route point's the one that it is attached
    /// to.
    fn counterpart<'v>(
        #[starlark(this)] this: &ImageValue,
        #[starlark(require = pos)] thing: Value<'v>,
        eval: &mut starlark::eval::Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = procedural_host::Call::new(eval);
        let Kind::Image(image) = &this.0.kind else {
            return Err(call.fail("an image's handle holds no image, a fault of Ledare's"));
        };
        let Some(given) = thing_of(thing) else {
            return Err(call.fail(format!(
                "`thing` is {}: a thing that the image `{}` copies, or a part of one",
                procedural_host::described(thing),
                this.0.name
            )));
        };
        match image.pairs.iter().find(|(a, _)| a.index == given.index) {
            Some((_, b)) => Ok(handle(b, eval.heap())),
            None => Err(call.fail(format!(
                "the {} `{}` is no thing that the image `{}` copies, nor a part of one",
                given.word(),
                given.name,
                this.0.name
            ))),
        }
    }
}

starlark::methods_static!(IMAGE_METHODS = image_methods);
