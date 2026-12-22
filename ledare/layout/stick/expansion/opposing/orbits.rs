// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the symmetry statements' correspondences make of the runs' pairs
//! ([`Orbits`]): which pairs are each other's images, which open as sites
//! with their orbits, and which links no construction can keep (the module
//! `opposing`'s documentation).

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::correspondence::Transform;
use stick_frontend::Span;

use super::{Aligned, Link, Mapped, Opposing};

/// Two pairs that a correspondence links: the correspondence, and the two, the
/// lesser first.
type Linked = (String, usize, usize);

/// Which of the lesser's joins of two linked pairs maps onto which of the
/// other's, each by whether it is the upper one.
type Ends = BTreeSet<(bool, bool)>;

/// A correspondence that maps a pair as none of its vias can be mapped.
pub(super) struct Refusal {
    pub correspondence: String,
    /// The statement's place.
    pub range: Span,
    pub message: String,
}

/// The runs' pairs' places, by their constructions' names.
type Places<'o> = BTreeMap<&'o str, usize>;

/// The pair whose join `p` is, by its place of `places`, and whether `p` is its
/// upper join; none of a join of no pair.
fn place(places: &Places, p: &Mapped) -> Option<(usize, bool)> {
    let end = p.site.as_ref()?;
    let &i = places.get(end.site.as_str())?;
    Some((i, end.upper))
}

/// A `DIRECT` pair that a correspondence links onto a plain join's node.
struct DirectPlain {
    correspondence: String,
    pair: usize,
    plain: String,
    /// Whether the pair's upper join was mapped.
    upper: bool,
    range: Span,
}

/// The runs' pairs, each known by its place among them, in orbits, the pairs
/// that the links make each other's images: an orbit opens as sites or takes its
/// fallbacks as a whole.
pub(super) struct Orbits<'o> {
    pub pairs: &'o [Opposing],
    places: Places<'o>,
    /// Each image once, by its correspondence and its two pairs, the
    /// lesser first, with the transform: two pairs whose joins the
    /// correspondence maps each onto the other's, both, as the transform
    /// maps the rows. Of two that it links by one join alone, or against
    /// the rows, neither is a site: what the statement maps of them is
    /// their joins' vias, which their fallbacks pair
    /// (`Expander::pair_fallbacks`).
    pub images: BTreeMap<Linked, Transform>,
    /// Whether each pair opens.
    open: Vec<bool>,
    /// The two pairs of different families that a correspondence links, each
    /// once, and the statement's place.
    mixed: Vec<(Linked, Span)>,
    direct_plain: Vec<DirectPlain>,
}

/// The links read so far.
struct Reading<'o> {
    pairs: &'o [Opposing],
    places: Places<'o>,
    /// The orbits: each pair's parent in its orbit's tree.
    parent: Vec<usize>,
    /// The pairs that a link keeps from opening.
    mismatched: Vec<bool>,
    linked: BTreeMap<Linked, (Transform, Ends)>,
    mixed: Vec<(Linked, Span)>,
    direct_plain: Vec<DirectPlain>,
}

impl<'o> Reading<'o> {
    fn new(pairs: &'o [Opposing]) -> Self {
        Self {
            pairs,
            places: (pairs.iter().enumerate())
                .map(|(i, o)| (o.site.as_str(), i))
                .collect(),
            parent: (0..pairs.len()).collect(),
            mismatched: vec![false; pairs.len()],
            linked: BTreeMap::new(),
            mixed: Vec::new(),
            direct_plain: Vec::new(),
        }
    }

    /// The pair that stands for the orbit of pair `i`.
    fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn read(&mut self, link: &Link) {
        match (place(&self.places, &link.a), place(&self.places, &link.b)) {
            (Some(a), Some(b)) => self.link(link, a, b),
            (Some(a), None) => self.link_plain(link, a, &link.b),
            (None, Some(b)) => self.link_plain(link, b, &link.a),
            (None, None) => {}
        }
    }

    /// Reads `link`, which maps one of the joins of a pair onto one of a
    /// pair's, each given by its pair's place and whether it is the upper one.
    fn link(&mut self, link: &Link, (i, iu): (usize, bool), (j, ju): (usize, bool)) {
        let (ri, rj) = (self.root(i), self.root(j));
        self.parent[ri] = rj;
        if self.pairs[i].family != self.pairs[j].family {
            self.mismatched[i] = true;
            self.mismatched[j] = true;
            let key = (link.correspondence.clone(), i.min(j), i.max(j));
            if !self.mixed.iter().any(|(k, _)| *k == key) {
                self.mixed.push((key, link.range));
            }
        }
        let ((i, iu), (j, ju)) = if i <= j {
            ((i, iu), (j, ju))
        } else {
            ((j, ju), (i, iu))
        };
        let (_, ends) = self
            .linked
            .entry((link.correspondence.clone(), i, j))
            .or_insert_with(|| (link.transform, Ends::new()));
        ends.insert((iu, ju));
        if i == j {
            ends.insert((ju, iu));
        }
    }

    /// Reads `link`, which maps a join of pair `i`, its upper one where
    /// `upper`, onto `other`, a join of no pair.
    fn link_plain(&mut self, link: &Link, (i, upper): (usize, bool), other: &Mapped) {
        self.mismatched[i] = true;
        if self.pairs[i].family == constructions::DIRECT
            && let Some(plain) = &other.node
        {
            let seen = self.direct_plain.iter().any(|d| {
                d.correspondence == link.correspondence && d.pair == i && d.plain == *plain
            });
            if !seen {
                self.direct_plain.push(DirectPlain {
                    correspondence: link.correspondence.clone(),
                    pair: i,
                    plain: plain.clone(),
                    upper,
                    range: link.range,
                });
            }
        }
    }

    /// The images among the links ([`Orbits::images`]); the pairs of the links
    /// that are none can't open.
    fn images(&mut self) -> BTreeMap<Linked, Transform> {
        let mut images: BTreeMap<Linked, Transform> = BTreeMap::new();
        for ((c, i, j), (t, ends)) in std::mem::take(&mut self.linked) {
            let kept = !constructions::swaps_rows(t);
            let whole: Ends = [(true, kept), (false, !kept)].into();
            if ends == whole {
                images.insert((c, i, j), t);
            } else {
                self.mismatched[i] = true;
                self.mismatched[j] = true;
            }
        }
        // A correspondence gives a pair one image: two are no symmetry that
        // a site can state.
        let mut onto: BTreeMap<(String, usize), BTreeSet<usize>> = BTreeMap::new();
        for (c, i, j) in images.keys() {
            onto.entry((c.clone(), *i)).or_default().insert(*j);
            onto.entry((c.clone(), *j)).or_default().insert(*i);
        }
        for ((_, i), them) in &onto {
            if them.len() > 1 {
                self.mismatched[*i] = true;
            }
        }
        images
    }

    /// Whether each pair opens: where one of its orbit stands within its
    /// family's envelope across, and none is mismatched.
    fn open(&mut self) -> Vec<bool> {
        let roots: Vec<usize> = (0..self.pairs.len()).map(|i| self.root(i)).collect();
        let mut mismatched: BTreeSet<usize> = BTreeSet::new();
        let mut opens: BTreeSet<usize> = BTreeSet::new();
        for (i, o) in self.pairs.iter().enumerate() {
            if self.mismatched[i] {
                mismatched.insert(roots[i]);
            }
            if constructions::family(o.family)
                .is_ok_and(|f| constructions::opens(f, o.pitch, o.offset))
            {
                opens.insert(roots[i]);
            }
        }
        (roots.iter())
            .map(|root| opens.contains(root) && !mismatched.contains(root))
            .collect()
    }
}

impl<'o> Orbits<'o> {
    /// What `links` make of `pairs`.
    pub fn of(pairs: &'o [Opposing], links: &[Link]) -> Self {
        let mut reading = Reading::new(pairs);
        for link in links {
            reading.read(link);
        }
        let images = reading.images();
        let open = reading.open();
        Self {
            pairs,
            images,
            open,
            places: reading.places,
            mixed: reading.mixed,
            direct_plain: reading.direct_plain,
        }
    }

    /// Whether pair `i` is made a site, not its family's fallback.
    pub fn opens(&self, i: usize) -> bool {
        self.open[i]
    }

    /// The pair whose join `p` is, by its place, and whether `p` is its upper
    /// join; none of a join of no pair.
    pub fn place(&self, p: &Mapped) -> Option<(usize, bool)> {
        place(&self.places, p)
    }

    /// The correspondences that map a pair onto one of another family, or a
    /// `DIRECT` pair onto a plain join's via.
    pub fn unlike(&self) -> Vec<Refusal> {
        let mixed = (self.mixed.iter()).map(|(linked, range)| self.mixed_families(linked, *range));
        let plain = self.direct_plain.iter().map(|d| self.onto_plain(d));
        mixed.chain(plain).collect()
    }

    /// A wire that keeps its run and one that is its two joins'
    /// construction whole join their pairs' joins by vias of which
    /// neither can be the other's image: the one's land on the run, which
    /// stands past them as far as the lowering chooses, and the other's
    /// are a bridge's ends.
    fn mixed_families(&self, (c, i, j): &Linked, range: Span) -> Refusal {
        let (on_track, direct) = if self.pairs[*i].family == constructions::ON_TRACK {
            (&self.pairs[*i], &self.pairs[*j])
        } else {
            (&self.pairs[*j], &self.pairs[*i])
        };
        let message = format!(
            "{c} maps one of {} and one of {}, which {} joins, onto one of {} and one of \
             {}, which {} joins, but {} keeps a run of its own on its track, as a \
             statement names a via of its joins or an order holds it, where {} is the two \
             joins alone and their construction whole: no via of the one is the image of \
             one of the other, so state of both alike what keeps the one's run",
            on_track.upper.set,
            on_track.lower.set,
            on_track.words,
            direct.upper.set,
            direct.lower.set,
            direct.words,
            on_track.words,
            direct.words,
        );
        Refusal {
            correspondence: c.clone(),
            range,
            message,
        }
    }

    /// A two-join construction whole (`DIRECT`) taking its fallback joins
    /// its vias by a bridge whose wire stands past both ends, whereas a
    /// plain join's via (such as an aligned shared via) carries no such
    /// overhang, so the lowering refuses pairing them.
    fn onto_plain(&self, d: &DirectPlain) -> Refusal {
        let o = &self.pairs[d.pair];
        let (mapped_set, other_set) = if d.upper {
            (&o.upper.set, &o.lower.set)
        } else {
            (&o.lower.set, &o.upper.set)
        };
        let message = format!(
            "{} maps one of {mapped_set}, which {} joins with one of {other_set}, onto \
             {}, a plain join's via, where {} is the two joins alone and their \
             construction whole (its fallback vias are a bridge's ends, whose wire stands \
             past them): no via of {} is the image of {}, so keep a run on {} (for \
             example with a `cuts` or an order on its track) or align both pairs alike",
            d.correspondence, o.words, d.plain, o.words, o.words, d.plain, o.words,
        );
        Refusal {
            correspondence: d.correspondence.clone(),
            range: d.range,
            message,
        }
    }

    /// Whether the bridge of one of two `DIRECT` fallbacks is the image of the
    /// other's under `t`, which maps the join of pair `i`, its upper one where
    /// `iu`, onto that of pair `j`, its upper one where `ju`. Two linked by
    /// one join alone (or against the transform) can have bridge overhangs
    /// that do not map onto each other under the correspondence's transform
    /// (`graph_rows.rs`).
    fn bridges_alike(&self, (i, iu): (usize, bool), (j, ju): (usize, bool), t: Transform) -> bool {
        let reflects_x = matches!(t, Transform::MIRROR_X | Transform::HALF_TURN);
        let high = |k: usize, upper: bool| (self.pairs[k].offset > 0) == upper;
        self.pairs[i].wire == self.pairs[j].wire && high(j, ju) == (reflects_x ^ high(i, iu))
    }

    /// The correspondences among those of `links` that map a `DIRECT`
    /// fallback onto one whose bridge isn't its image
    /// ([`Orbits::bridges_alike`]), each of two pairs once.
    pub fn bridges_apart(&self, links: &[Link]) -> Vec<Refusal> {
        let direct = |i: usize| self.pairs[i].family == constructions::DIRECT;
        let mut apart: Vec<(Linked, Span)> = Vec::new();
        for link in links {
            if let (Some((i, iu)), Some((j, ju))) = (self.place(&link.a), self.place(&link.b))
                && !self.opens(i)
                && direct(i)
                && direct(j)
                && !self.bridges_alike((i, iu), (j, ju), link.transform)
            {
                let key = (link.correspondence.clone(), i.min(j), i.max(j));
                if !apart.iter().any(|(k, _)| *k == key) {
                    apart.push((key, link.range));
                }
            }
        }
        (apart.into_iter())
            .map(|((c, i, j), range)| {
                let (a, b) = (&self.pairs[i], &self.pairs[j]);
                let message = format!(
                    "{c} maps one of {} and one of {}, which {} joins, onto one of {} and one of \
                     {}, which {} joins, where both are two-join constructions whole taking their \
                     bridges, whose ends stand past their vias in directions that {c} does not map \
                     onto each other: keep a run on both (for example with a `cuts` or an order) or \
                     mirror both joins of the pairs alike",
                    a.upper.set, a.lower.set, a.words, b.upper.set, b.lower.set, b.words,
                );
                Refusal {
                    correspondence: c,
                    range,
                    message,
                }
            })
            .collect()
    }

    /// Whether `link` pairs none of its fallbacks' vias: its correspondence is
    /// refused for the pairs that it maps ([`Orbits::unlike`],
    /// [`Orbits::bridges_apart`]), or it maps a `DIRECT` pair onto a join
    /// without a via, which leaves nothing to pair and isn't refused.
    pub fn refuses(&self, link: &Link) -> bool {
        let direct = |i: usize| self.pairs[i].family == constructions::DIRECT;
        match (self.place(&link.a), self.place(&link.b)) {
            (Some((i, iu)), Some((j, ju))) => {
                self.pairs[i].family != self.pairs[j].family
                    || (!self.opens(i)
                        && direct(i)
                        && !self.bridges_alike((i, iu), (j, ju), link.transform))
            }
            (Some((i, _)), None) | (None, Some((i, _))) => direct(i),
            (None, None) => false,
        }
    }

    /// The aligned pairs that another pass opens or keeps plain, none where
    /// this one's pairs stand, by `links`, the pairs that this pass opens or
    /// keeps plain, `aligned`, and the shared vias of those that keep one,
    /// `plain` (`Expander::aligned_plain`). An aligned pair opened from its
    /// shared via opens with its whole orbit or not at all: an aligned pair
    /// that a statement maps it onto, which shares its via as no trigger of
    /// its own opens it, opens in another pass; else, where its orbit can't
    /// open, it keeps its one via in another pass, as its fallback's two vias
    /// would overlap. The pass's other work is discarded (expand.rs,
    /// `expand_freeing`).
    pub fn realigned(
        &self,
        links: &[Link],
        aligned: &Aligned,
        plain: &BTreeMap<String, Option<String>>,
    ) -> Aligned {
        let known = |site: &String| aligned.promote.contains(site) || aligned.demote.contains(site);
        let mut more = Aligned::default();
        for link in links {
            for (p, q) in [(&link.a, &link.b), (&link.b, &link.a)] {
                let Some((i, _)) = self.place(p) else {
                    continue;
                };
                if !self.pairs[i].promoted || q.site.is_some() {
                    continue;
                }
                if let Some(Some(site)) = q.node.as_ref().and_then(|n| plain.get(n))
                    && !known(site)
                {
                    more.promote.insert(site.clone());
                }
            }
        }
        if more.promote.is_empty() {
            more.demote = (self.pairs.iter().enumerate())
                .filter(|&(i, o)| o.promoted && !self.opens(i))
                .map(|(_, o)| o.site.clone())
                .filter(|site| !aligned.demote.contains(site))
                .collect();
        }
        more
    }
}
