// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! KLayout's layer properties, a `.lyp` file, which a PDK ships for the look
//! that designers know from KLayout (docs/proposals/done/layout_in_rust.md, "How
//! it looks"): each entry's source, its name, its fill and frame colours
//! with their brightness, its stipple (KLayout's dither pattern), its line
//! style and width, and whether it shows, is transparent or is crossed, the
//! entries nested in groups; and the file's own stipples and line styles.
//!
//! A file names a pattern of its own as `C<n>`, the one of order n + 1 among
//! its `<custom-dither-pattern>`s (or `<custom-line-style>`s), and one of
//! KLayout's own as `I<n>`, which no file holds: this reader holds the few
//! that the PDKs' files name ([`BUILT_IN_STIPPLES`], [`BUILT_IN_LINE_STYLES`]).
//! What KLayout does with an entry's values was measured from KLayout's own
//! drawing, its `LayoutView` of the pip `klayout` package, which Ledare's
//! render uses, as noted where each is read.

use std::collections::BTreeMap;
use std::fmt;

/// Why a `.lyp` file can't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

fn error(message: impl Into<String>) -> Error {
    Error {
        message: message.into(),
    }
}

/// A stipple: its rows from the top, each `*` for a pixel drawn and `.` for
/// one left, all of one length.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Stipple {
    pub rows: Vec<String>,
}

impl Stipple {
    /// Whether it draws no pixel, as KLayout's hollow pattern.
    #[must_use]
    pub fn is_hollow(&self) -> bool {
        self.rows.iter().all(|row| !row.contains('*'))
    }
}

/// KLayout's own stipples that the PDKs' files name, by their index: `I1`
/// in sky130A's, `I3`, `I5` and `I9` in gf180mcuD's. KLayout's
/// documentation gives `I0` as solid and `I1` as hollow
/// (www.klayout.de/doc/code/class_LayerProperties.html, `dither_pattern=`);
/// the others' bitmaps were read from what KLayout's `LayoutView` 0.30.12
/// draws of a layer of each, as on the screen, the least tile that repeats.
pub const BUILT_IN_STIPPLES: &[(u32, &[&str])] = &[
    (0, &["*"]),
    (1, &["."]),
    (3, &["*...", "....", "..*.", "...."]),
    (
        5,
        &[
            "*.......", ".*......", "..*.....", "...*....", "....*...", ".....*..", "......*.",
            ".......*",
        ],
    ),
    (
        9,
        &[
            "*.......", ".......*", "......*.", ".....*..", "....*...", "...*....", "..*.....",
            ".*......",
        ],
    ),
];

/// KLayout's own line styles that the PDKs' files name, by their index, as
/// a pattern of pixels along the line: `I0` solid and `I1` dotted, read from
/// what KLayout's `LayoutView` 0.30.12 draws of a frame of each.
pub const BUILT_IN_LINE_STYLES: &[(u32, &str)] = &[(0, "*"), (1, "*.")];

/// A pattern's name in a file: KLayout's own, `I<n>`, or the file's,
/// `C<n>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reference {
    BuiltIn(u32),
    Custom(u32),
}

impl Reference {
    fn parse(text: &str) -> Result<Self, Error> {
        let (kind, number) = text.split_at_checked(1).unwrap_or(("", ""));
        let number: u32 = number
            .parse()
            .map_err(|_| error(format!("{text}: not a pattern's name, I<n> or C<n>")))?;
        match kind {
            "I" => Ok(Self::BuiltIn(number)),
            "C" => Ok(Self::Custom(number)),
            _ => Err(error(format!("{text}: not a pattern's name, I<n> or C<n>"))),
        }
    }
}

/// A colour, its red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colour(pub u8, pub u8, pub u8);

impl Colour {
    fn parse(text: &str) -> Result<Self, Error> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        let value = u32::from_str_radix(digits, 16)
            .ok()
            .filter(|_| digits.len() == 6)
            .ok_or_else(|| error(format!("{text}: not a colour, #rrggbb")))?;
        let [_, r, g, b] = value.to_be_bytes();
        Ok(Self(r, g, b))
    }

    /// The colour made brighter, `brightness` above 0, or darker, below, as
    /// KLayout makes it: each channel's distance from white, or its value,
    /// times a factor in 256ths, 2^(-|brightness| / 128) rounded, then
    /// rounded down, which matches what KLayout's `LayoutView` 0.30.12 drew to
    /// the unit at every colour and brightness tried (the tests' cases).
    #[must_use]
    pub fn brightened(self, brightness: i32) -> Self {
        if brightness == 0 {
            return self;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let factor = (256.0 * (-f64::from(brightness.abs()) / 128.0).exp2()).round() as u32;
        #[allow(clippy::cast_possible_truncation)]
        let channel = |value: u8| {
            let value = u32::from(value);
            if brightness > 0 {
                (255 - (255 - value) * factor / 256) as u8
            } else {
                (value * factor / 256) as u8
            }
        };
        Self(channel(self.0), channel(self.1), channel(self.2))
    }

    /// `#rrggbb`.
    #[must_use]
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

/// An entry of the file: what it draws and how. A group's members are
/// entries too, each with its group's name and shown only where its group
/// is.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The source as the file writes it, such as `68/20@1` or `COMP 22/0@1`.
    pub source: String,
    /// The GDS layers and datatypes that the source selects.
    pub selection: Selection,
    /// The entry's name, or its source's, where it has one.
    pub name: Option<String>,
    pub fill: Option<Colour>,
    pub frame: Option<Colour>,
    pub fill_brightness: i32,
    pub frame_brightness: i32,
    pub stipple: Option<Reference>,
    pub line_style: Option<Reference>,
    /// The frame's width in pixels; 0 draws none.
    pub width: Option<u32>,
    pub visible: bool,
    pub valid: bool,
    pub transparent: bool,
    pub xfill: bool,
    /// The name of the group that holds it, where one does.
    pub group: Option<String>,
    /// Its place in KLayout's list of the file's entries, each group's
    /// own among them, in their order, from 0: what KLayout offsets its
    /// stipple by, a pixel down for each, so that two layers of one
    /// stipple that overlap don't hide each other (its `stipple-offset`,
    /// on by default; measured from its `LayoutView` 0.30.12, an entry
    /// after a layer that the file hasn't, a group and a hidden entry
    /// offset by their places, 0, 3 and 5).
    pub place: u32,
}

/// A `.lyp` file: its entries, in its order, which is the order that KLayout
/// draws them in, the last on top; and its own stipples and line styles,
/// by their order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayerProperties {
    pub entries: Vec<Entry>,
    pub stipples: BTreeMap<u32, Stipple>,
    pub line_styles: BTreeMap<u32, String>,
}

impl LayerProperties {
    /// The stipple that `reference` names.
    ///
    /// # Errors
    ///
    /// Where it names a pattern that the file hasn't, or one of KLayout's
    /// own that this reader doesn't hold.
    pub fn stipple(&self, reference: Reference) -> Result<Stipple, Error> {
        match reference {
            Reference::BuiltIn(index) => BUILT_IN_STIPPLES
                .iter()
                .find(|(built_in, _)| *built_in == index)
                .map(|(_, rows)| Stipple {
                    rows: rows.iter().map(|&row| row.to_owned()).collect(),
                })
                .ok_or_else(|| {
                    error(format!(
                        "I{index}: a stipple of KLayout's that the view doesn't hold"
                    ))
                }),
            Reference::Custom(index) => self.stipples.get(&(index + 1)).cloned().ok_or_else(|| {
                error(format!(
                    "C{index}: no stipple of order {} in the file",
                    index + 1
                ))
            }),
        }
    }

    /// The line style that `reference` names, a pattern of pixels along the
    /// line.
    ///
    /// # Errors
    ///
    /// As [`LayerProperties::stipple`].
    pub fn line_style(&self, reference: Reference) -> Result<String, Error> {
        match reference {
            Reference::BuiltIn(index) => BUILT_IN_LINE_STYLES
                .iter()
                .find(|(built_in, _)| *built_in == index)
                .map(|(_, pattern)| (*pattern).to_owned())
                .ok_or_else(|| {
                    error(format!(
                        "I{index}: a line style of KLayout's that the view doesn't hold"
                    ))
                }),
            Reference::Custom(index) => {
                self.line_styles.get(&(index + 1)).cloned().ok_or_else(|| {
                    error(format!(
                        "C{index}: no line style of order {} in the file",
                        index + 1
                    ))
                })
            }
        }
    }
}

/// Reads a `.lyp` file's text. A file of several tabs gives its first.
///
/// # Errors
///
/// Where the text isn't XML, its root isn't `layer-properties` or
/// `layer-properties-tabs`, or a value doesn't read: a colour, a pattern's
/// name, a number or a pattern's rows.
pub fn read(text: &str) -> Result<LayerProperties, Error> {
    let document = roxmltree::Document::parse(text).map_err(|e| error(format!("not XML: {e}")))?;
    let mut root = document.root_element();
    if root.has_tag_name("layer-properties-tabs") {
        root = children(root, "layer-properties")
            .next()
            .ok_or_else(|| error("layer-properties-tabs without a tab"))?;
    }
    if !root.has_tag_name("layer-properties") {
        return Err(error(format!(
            "<{}>: not KLayout's layer properties",
            root.tag_name().name()
        )));
    }
    let mut properties = LayerProperties::default();
    let mut places = 0;
    for node in root.children().filter(roxmltree::Node::is_element) {
        match node.tag_name().name() {
            "properties" => read_entry(
                node,
                None,
                true,
                Source::default(),
                &mut places,
                &mut properties.entries,
            )?,
            "custom-dither-pattern" => {
                let order = order(node)?;
                let pattern = child(node, "pattern")
                    .ok_or_else(|| error(format!("stipple of order {order} without a pattern")))?;
                let rows: Vec<String> = children(pattern, "line")
                    .map(|line| line.text().unwrap_or("").trim().to_owned())
                    .collect();
                let width = rows.first().map_or(0, String::len);
                if width == 0
                    || rows
                        .iter()
                        .any(|row| row.len() != width || row.chars().any(|c| c != '*' && c != '.'))
                {
                    return Err(error(format!(
                        "stipple of order {order}: rows of * and . all of one length"
                    )));
                }
                properties.stipples.insert(order, Stipple { rows });
            }
            "custom-line-style" => {
                let order = order(node)?;
                let pattern = text_of(node, "pattern").unwrap_or_default();
                if pattern.is_empty() || pattern.chars().any(|c| c != '*' && c != '.') {
                    return Err(error(format!(
                        "line style of order {order}: a pattern of * and ."
                    )));
                }
                properties.line_styles.insert(order, pattern);
            }
            _ => {}
        }
    }
    Ok(properties)
}

fn children<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    name: &'static str,
) -> impl Iterator<Item = roxmltree::Node<'a, 'input>> {
    node.children()
        .filter(move |child| child.has_tag_name(name))
}

fn child<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    name: &'static str,
) -> Option<roxmltree::Node<'a, 'input>> {
    children(node, name).next()
}

/// The text of `node`'s child `name`, trimmed, where it has one.
fn text_of(node: roxmltree::Node<'_, '_>, name: &'static str) -> Option<String> {
    child(node, name).map(|child| child.text().unwrap_or("").trim().to_owned())
}

fn order(node: roxmltree::Node<'_, '_>) -> Result<u32, Error> {
    let text = text_of(node, "order").unwrap_or_default();
    text.parse()
        .map_err(|_| error(format!("<order>{text}</order>: not an order")))
}

fn flag(node: roxmltree::Node<'_, '_>, name: &'static str, default: bool) -> Result<bool, Error> {
    match text_of(node, name).as_deref() {
        None => Ok(default),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(other) => Err(error(format!(
            "<{name}>{other}</{name}>: not true or false"
        ))),
    }
}

fn number<T: std::str::FromStr>(
    node: roxmltree::Node<'_, '_>,
    name: &'static str,
) -> Result<Option<T>, Error> {
    text_of(node, name)
        .filter(|text| !text.is_empty())
        .map(|text| {
            text.parse()
                .map_err(|_| error(format!("<{name}>{text}</{name}>: not a number")))
        })
        .transpose()
}

/// A range of layer or datatype numbers that a source selects: one, a
/// range `a-b`, or `*`, every one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub least: i32,
    pub most: i32,
}

impl Span {
    fn parse(text: &str) -> Option<Self> {
        if text == "*" {
            return Some(Self {
                least: i32::MIN,
                most: i32::MAX,
            });
        }
        if let Some((least, most)) = text.split_once('-') {
            return Some(Self {
                least: least.parse().ok()?,
                most: most.parse().ok()?,
            });
        }
        let only = text.parse().ok()?;
        Some(Self {
            least: only,
            most: only,
        })
    }

    const fn contains(self, value: i32) -> bool {
        self.least <= value && value <= self.most
    }
}

/// A source as KLayout writes it: an optional layer name, then
/// `layer/datatype`, each a number, a range `a-b` or `*`, then `@n`, the
/// layout of the view, or `@*`. Each part that is `*`, or not written, is
/// unspecified: an entry in a group takes its group's there, as KLayout
/// resolves a child's source, the child's own parts overriding
/// (klayout.org's manual, "Layer Sources": `10/*` under `*/5` is `10/5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Source {
    pub layers: Option<Span>,
    pub datatypes: Option<Span>,
    /// The layout's index, from 1, where given.
    pub layout: Option<u32>,
    /// Whether it names a layer by its name alone, which a GDS file's
    /// layers haven't.
    pub named_only: bool,
}

impl Source {
    /// The source that a source's text gives.
    ///
    /// # Errors
    ///
    /// Where it has KLayout's other selectors, which the view doesn't apply
    /// (hierarchy levels `#`, transformations `(...)`, property selectors
    /// `[...]`, lists, a number alone), and would draw what KLayout
    /// doesn't; or where it doesn't read.
    pub fn parse(source: &str) -> Result<Self, Error> {
        let unsupported = || {
            error(format!(
                "source {source}: a selector of KLayout's that the view doesn't apply"
            ))
        };
        if source.contains(['#', '(', ')', '[', ']', '%', ',', ':', '{', '}']) {
            return Err(unsupported());
        }
        let Some(spec) = source.split_whitespace().last() else {
            return Ok(Self::default());
        };
        if !spec.contains(['/', '@']) {
            // A number alone, whose datatype KLayout would choose.
            if spec.parse::<i64>().is_ok() || spec.contains('-') || spec == "*" {
                return Err(unsupported());
            }
            return Ok(Self {
                named_only: true,
                ..Self::default()
            });
        }
        let (numbers, layout) = match spec.split_once('@') {
            Some((numbers, layout)) => (numbers, Some(layout)),
            None => (spec, None),
        };
        let layout = match layout {
            None | Some("*") => None,
            Some(layout) => Some(layout.parse::<u32>().map_err(|_| unsupported())?),
        };
        let part = |text: &str| -> Result<Option<Span>, Error> {
            if text == "*" {
                return Ok(None);
            }
            Span::parse(text).map(Some).ok_or_else(unsupported)
        };
        let (layers, datatypes) = if numbers.is_empty() {
            (None, None)
        } else {
            let (layers, datatypes) = numbers.split_once('/').ok_or_else(unsupported)?;
            (part(layers)?, part(datatypes)?)
        };
        Ok(Self {
            layers,
            datatypes,
            layout,
            named_only: false,
        })
    }

    /// This source in its group's, `parent`: each part that it leaves
    /// unspecified, the parent's.
    #[must_use]
    pub const fn within(self, parent: Self) -> Self {
        Self {
            layers: match self.layers {
                Some(layers) => Some(layers),
                None => parent.layers,
            },
            datatypes: match self.datatypes {
                Some(datatypes) => Some(datatypes),
                None => parent.datatypes,
            },
            layout: match self.layout {
                Some(layout) => Some(layout),
                None => parent.layout,
            },
            named_only: self.named_only,
        }
    }

    /// What it selects of a page's one file: nothing where it names
    /// another layout than the first or a layer by its name alone; each
    /// part that it leaves unspecified, every number.
    #[must_use]
    pub const fn selection(self) -> Selection {
        if self.named_only {
            return Selection::Nothing;
        }
        if let Some(layout) = self.layout
            && layout != 1
        {
            return Selection::Nothing;
        }
        let every = Span {
            least: i32::MIN,
            most: i32::MAX,
        };
        Selection::Layers {
            layers: match self.layers {
                Some(layers) => layers,
                None => every,
            },
            datatypes: match self.datatypes {
                Some(datatypes) => datatypes,
                None => every,
            },
        }
    }
}

/// What an entry's source selects of a GDS file's layers: layers and
/// datatypes, each a [`Span`]; or nothing, where it names another layout of
/// KLayout's view than its first (`@2` and on), which a page of one file
/// hasn't, or a layer by its name alone, which GDS hasn't.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Layers { layers: Span, datatypes: Span },
    Nothing,
}

impl Selection {
    /// Whether it selects the layer and datatype given.
    #[must_use]
    pub const fn matches(self, (layer, datatype): (i32, i32)) -> bool {
        match self {
            Self::Layers { layers, datatypes } => {
                layers.contains(layer) && datatypes.contains(datatype)
            }
            Self::Nothing => false,
        }
    }

    /// The layer and datatype that it selects alone, where it selects one.
    #[must_use]
    pub const fn exact(self) -> Option<(i32, i32)> {
        match self {
            Self::Layers { layers, datatypes }
                if layers.least == layers.most && datatypes.least == datatypes.most =>
            {
                Some((layers.least, datatypes.least))
            }
            _ => None,
        }
    }

    /// The selection of a source as KLayout writes it, alone ([`Source`]).
    ///
    /// # Errors
    ///
    /// As [`Source::parse`].
    pub fn parse(source: &str) -> Result<Self, Error> {
        Ok(Source::parse(source)?.selection())
    }
}

/// Reads an entry, or a group's members, into `entries`: a group is an
/// entry with `<group-members>` children, as KLayout writes it, each a
/// member with an entry's values, or a group of its own; the members take
/// the group's name, show only where it does and resolve their sources
/// within its, `parent` being the source of the groups above.
fn read_entry(
    node: roxmltree::Node<'_, '_>,
    group: Option<&str>,
    group_visible: bool,
    parent: Source,
    places: &mut u32,
    entries: &mut Vec<Entry>,
) -> Result<(), Error> {
    // This node's place in KLayout's list, a group's too.
    let place = *places;
    *places += 1;
    let source = text_of(node, "source").unwrap_or_default();
    let resolved = Source::parse(&source)?.within(parent);
    let name = text_of(node, "name").filter(|name| !name.is_empty());
    let visible = flag(node, "visible", true)?;
    if child(node, "group-members").is_some() {
        let group_name = name.clone().unwrap_or_else(|| source.clone());
        for member in children(node, "group-members") {
            read_entry(
                member,
                Some(&group_name),
                group_visible && visible,
                resolved,
                places,
                entries,
            )?;
        }
        return Ok(());
    }
    let colour = |name| {
        text_of(node, name)
            .filter(|text| !text.is_empty())
            .map(|text| Colour::parse(&text))
            .transpose()
    };
    let reference = |name| {
        text_of(node, name)
            .filter(|text| !text.is_empty())
            .map(|text| Reference::parse(&text))
            .transpose()
    };
    entries.push(Entry {
        selection: resolved.selection(),
        name,
        fill: colour("fill-color")?,
        frame: colour("frame-color")?,
        fill_brightness: number(node, "fill-brightness")?.unwrap_or(0),
        frame_brightness: number(node, "frame-brightness")?.unwrap_or(0),
        stipple: reference("dither-pattern")?,
        line_style: reference("line-style")?,
        width: number(node, "width")?,
        visible: group_visible && visible,
        valid: flag(node, "valid", true)?,
        transparent: flag(node, "transparent", false)?,
        xfill: flag(node, "xfill", false)?,
        group: group.map(str::to_owned),
        place,
        source,
    });
    Ok(())
}

#[cfg(test)]
#[path = "lyp_tests.rs"]
mod tests;
