# sky130A rule coverage

| Coverage | Entries |
|---|---:|
| full | 128 |
| partial | 24 |
| none | 109 |
| not_applicable | 68 |
| Not yet read | 272 |

Inventory: 601 entries. 601 periphery-table records. 329 read; 272 not yet
read. Prose and other rule sources await the next reading.

Manual: google/skywater-pdk, 7198cf64.

Table directory in the manual: docs/rules/periphery/.

Coverage describes the configured decks together. Full means the reading
found every case checked at the published figure or stricter; partial
means some case or figure is missed; none means no check was identified.
Not applicable is reserved for rules no GDS of this variant can break. A
layer or device absent from one layout does not make its rules
inapplicable to the variant.

These verdicts come from reading sources. Resolving an output name does
not prove that its code detects a violation or checks a whole rule.
Entries with fixtures name them; those fixtures are tested separately.
Followed up distinguishes readings investigated further; scopes left
unconfirmed during review await follow-up. It is not fixture evidence.
Feature inventories describe scope, not a Boolean test of applicability.
Users answer exceptions by rule in their own data and decide their own
completeness.

Counts below count entries with a case of each reason. An entry with
several reasons appears under each, so these totals need not sum to the
coverage counts. Repeated published IDs retain separate source-place keys.
The manuals' full inventory is not checked yet.

| Reason | Partial | None |
|---|---:|---:|
| not_geometric | 0 | 1 |
| needs_annotations | 0 | 0 |
| whole_chip | 0 | 13 |
| flagged | 0 | 22 |
| other_check | 0 | 4 |
| no_figure | 1 | 2 |
| not_coded | 23 | 67 |

## full

### x.2

Entry: p018-x_dotdash.csv:4.

> Angles permitted on: diff

Source: p018-x_dotdash.csv, CSV record 4.

Published figure: N/A N/A.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Only 90 degree angles permitted on diff and tap (x.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4314.

Reading detail: sky130A.tech:4314: Only 90 degree angles permitted on diff
and tap (x.2)

Deck klayout_drc: partial. Its limits: with_angle(lo..hi) on a polygon
layer selects corners whose interior angle lies in [lo, hi), not edges by
direction: only corners under 90 deg are flagged, so 45-deg chamfers and
jogs (135/225-deg corners) and rotated rectangles (90-deg corners) pass

- Output: diff_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1528.

Reading detail: sky130A_mr.drc:1528: diff_angle ('x.2 : non 90 degree
angle diff')

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's reader turns non-Manhattan edges into split tiles
(CIFMakeManhattanPath) and 'angles ... 90' flags every split tile;
KLayout's corner semantics traced in its source
(AsIfFlatRegion::produce_markers_for_angle_check). Runs because
offgrid=true.

Upstream findings: sky-klayout-angles, sky-klayout-li-angle.

### x.2

Entry: p018-x_dotdash.csv:5.

> Angles permitted on: diff except for: - diff inside "advSeal_6µm* OR
> cuPillarAdvSeal_6µm*" pcell, - diff rings around the die at min total
> L>1000 µm and W=0.3 µm

Source: p018-x_dotdash.csv, CSV record 5.

Published figure: n x 90 deg.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Only 90 degree angles permitted on diff and tap (x.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4314.

Reading detail: sky130A.tech:4314: Only 90 degree angles permitted on diff
and tap (x.2)

Deck klayout_drc: partial. Its limits: with_angle(lo..hi) on a polygon
layer selects corners whose interior angle lies in [lo, hi), not edges by
direction: only corners under 90 deg are flagged, so 45-deg chamfers and
jogs (135/225-deg corners) and rotated rectangles (90-deg corners) pass

- Output: diff_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1528.

Reading detail: sky130A_mr.drc:1528: diff_angle ('x.2 : non 90 degree
angle diff')

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's reader turns non-Manhattan edges into split tiles
(CIFMakeManhattanPath) and 'angles ... 90' flags every split tile;
KLayout's corner semantics traced in its source
(AsIfFlatRegion::produce_markers_for_angle_check). Runs because
offgrid=true.

Upstream findings: sky-klayout-angles, sky-klayout-li-angle.

### x.6

Entry: p018-x_dotdash.csv:14.

> All intra-layer separation checks will include a notch check

Source: p018-x_dotdash.csv, CSV record 14.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: checked for this group's spacing rules only; KLayout checks
elsewhere built on isolated() don't see notches

Deck magic_drc: full.

- Output: N-well spacing < %d (nwell.2a). Source:
sky130A/libs.tech/magic/sky130A.tech:4196.

Reading detail: sky130A.tech:4196: N-well spacing < %d (nwell.2a), and the
other spacing rules

Deck klayout_drc: full.

- Output: nwell.2a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:319.

- Output: difftap.3. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:445.

- Output: npc.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:549.

- Output: nsdm.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:602.

- Output: psdm.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:691.

Reading detail: sky130A_mr.drc:320, 446, 550, 602, 691: nwell.2a,
difftap.3, npc.2, nsdm.1, psdm.1, all space(), which measures notches too

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

No feature prerequisite: This specifies how every intra-layer spacing
check treats notches; it has no particular layer, area or device
prerequisite.

Interpretation: Magic's spacing rules are edge rules, so a notch is seen
like a gap.

### x.16

Entry: p018-x_dotdash.csv:32.

> Die must not overlap :drc_tag:`areaid.mt` (rule waived for test chips
> and exempted for cellnames "*tech_CD_*", "*_techCD_*", "lazX_*" or
> "lazY_*" )

Source: p018-x_dotdash.csv, CSV record 32.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: full.

- Output: moduleCut.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1457.

Reading detail: sky130A_mr.drc:1458: moduleCut.1 (any areaid.mt)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: areaid.mt (81/10).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout flags every areaid.mt shape, stricter than the
rule.

### nwell.1

Entry: p021-nwell_dotdash.csv:2.

> Width of nwell

Source: p021-nwell_dotdash.csv, CSV record 2.

Published figure: 0.840 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: N-well width < %d (nwell.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4195.

Reading detail: sky130A.tech:4195: N-well width < %d (nwell.1)

Deck klayout_drc: full.

- Output: nwell.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:315.

Reading detail: sky130A_mr.drc:316: nwell.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: nwell (64/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's nwell also holds the nwell its reader grows 0.18
um around every pfet gate (sky130A.tech:2647); that only adds area.

### nwell.2a

Entry: p021-nwell_dotdash.csv:3.

> Spacing between two n-wells

Source: p021-nwell_dotdash.csv, CSV record 3.

Published figure: 1.270 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: N-well spacing < %d (nwell.2a). Source:
sky130A/libs.tech/magic/sky130A.tech:4196.

Reading detail: sky130A.tech:4196: N-well spacing < %d (nwell.2a)

Deck klayout_drc: full.

- Output: nwell.2a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:319.

Reading detail: sky130A_mr.drc:320: nwell.2a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: nwell (64/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### nwell.2b

Entry: p021-nwell_dotdash.csv:4.

> Manual merge wells if less than minimum

Source: p021-nwell_dotdash.csv, CSV record 4.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: N-well spacing < %d (nwell.2a). Source:
sky130A/libs.tech/magic/sky130A.tech:4196.

Reading detail: sky130A.tech:4196: N-well spacing < %d (nwell.2a)

Deck klayout_drc: full.

- Output: nwell.2a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:319.

Reading detail: sky130A_mr.drc:320: nwell.2a ('merged if less')

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: nwell (64/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: No figure of its own: an unmerged gap under 1.27 um is a
nwell.2a error.

### nwell.4

Entry: p021-nwell_dotdash.csv:5.

> All n-wells will contain metal-contacted tap (rule checks only for licon
> on tap) . Rule exempted from high voltage cells inside UHVI

Source: p021-nwell_dotdash.csv, CSV record 5.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: All nwells must contain metal-connected N+ taps (nwell.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4199.

Reading detail: sky130A.tech:4199: All nwells must contain metal-connected
N+ taps (nwell.4)

Reading detail: sky130A.tech:1712, 1715: templayers nwell_with_tap,
nwell_missing_tap

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: licon1 (66/44), nwell (64/20), tap (65/44), uhvi (74/22).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic counts only an n-tap contact (nsc: licon on an n+
tap under li), stricter than "licon on tap".

### nwell.5

Entry: p021-nwell_dotdash.csv:6.

> Deep nwell must be enclosed by nwell by atleast... Exempted inside UHVI
> or :drc_tag:`areaid.lw` Nwells can merge over deep nwell if spacing too
> small (as in rule nwell.2)

Source: p021-nwell_dotdash.csv, CSV record 6.

Published figure: 0.400 µm.

Published flags: TC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: full.

- Output: N-well overlap of Deep N-well < 0.4um outside, 1.03um inside
(nwell.5a, 7). Source: sky130A/libs.tech/magic/sky130A.tech:4177.

Reading detail: sky130A.tech:4177: N-well overlap of Deep N-well < 0.4um
outside, 1.03um inside (nwell.5a, 7)

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: dnwell (64/18), nwell (64/20), uhvi (74/22).

Areas involved: areaid.lw.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's message cites nwell.5a and 7 for what the manual
calls nwell.5 and nwell.6.

Upstream findings: sky-magic-nwell-name.

### nwell.6

Entry: p021-nwell_dotdash.csv:9.

> Min enclosure of nwell hole by deep nwell outside UHVI

Source: p021-nwell_dotdash.csv, CSV record 9.

Published figure: 1.030 µm.

Published flags: TC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: full.

- Output: N-well overlap of Deep N-well < 0.4um outside, 1.03um inside
(nwell.5a, 7). Source: sky130A/libs.tech/magic/sky130A.tech:4177.

Reading detail: sky130A.tech:4177: (same cifmaxwidth nwell_missing, 1.03
um inside)

Deck klayout_drc: full.

- Output: nwell.6. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:324.

Reading detail: sky130A_mr.drc:325: nwell.6

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: dnwell (64/18), nwell (64/20), uhvi (74/22).

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: sky-magic-nwell-name.

### difftap.1

Entry: p026-difftap_dotdash.csv:2.

> Width of diff or tap

Source: p026-difftap_dotdash.csv, CSV record 2.

Published figure: 0.150 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: width is measured over diff and tap
types together, so a diff or tap under 0.15 um butted along its length to
the other passes

- Output: Diffusion width < %d (diff/tap.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4216.

Reading detail: sky130A.tech:4216: Diffusion width < %d (diff/tap.1)

Deck klayout_drc: full.

- Output: difftap.1_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:415.

- Output: difftap.1_c. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:442.

Reading detail: sky130A_mr.drc:416: difftap.1_a (diff)

Reading detail: sky130A_mr.drc:442: difftap.1_c (tap)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### difftap.2

Entry: p026-difftap_dotdash.csv:3.

> Minimum channel width (Diff And Poly) except for FETs inside
> :drc_tag:`areaid.sc`: Rule exempted in the SP8* flows only, for the
> cells listed in rule difftap.2a

Source: p026-difftap_dotdash.csv, CSV record 3.

Published figure: 0.420 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Transistor width < %d (diff/tap.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4771.

Reading detail: sky130A.tech:4771: Transistor width < %d (diff/tap.2)

Deck klayout_drc: none. Its limits: no channel-width check; its output
named difftap.2 is a core rule

Reading detail: sky130A_mr.drc:423: difftap.2 is diff width 0.14 um inside
areaid:ce

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: areaid.sc (81/4), diff (65/20), poly (66/20), tap
(65/44).

Areas involved: areaid.sc.

Device classes involved: sky130_fd_pr__esd_nfet_01v8,
sky130_fd_pr__esd_nfet_g5v0d10v5, sky130_fd_pr__esd_nfet_g5v0d10v5_nvt,
sky130_fd_pr__esd_pfet_g5v0d10v5, sky130_fd_pr__nfet_01v8,
sky130_fd_pr__nfet_01v8_lvt, sky130_fd_pr__nfet_03v3_nvt,
sky130_fd_pr__nfet_05v0_nvt, sky130_fd_pr__nfet_20v0,
sky130_fd_pr__nfet_20v0_iso, sky130_fd_pr__nfet_20v0_nvt,
sky130_fd_pr__nfet_20v0_zvt, sky130_fd_pr__nfet_extenddrain,
sky130_fd_pr__nfet_g11v0d16v0, sky130_fd_pr__nfet_g5v0d10v5,
sky130_fd_pr__nfet_g5v0d16v0, sky130_fd_pr__pfet_01v8,
sky130_fd_pr__pfet_01v8_hvt, sky130_fd_pr__pfet_01v8_lvt,
sky130_fd_pr__pfet_20v0, sky130_fd_pr__pfet_extenddrain,
sky130_fd_pr__pfet_g5v0d10v5, sky130_fd_pr__pfet_g5v0d16v0,
sky130_fd_pr__special_nfet_latch, sky130_fd_pr__special_nfet_pass,
sky130_fd_pr__special_pfet_pass.

Scope: Read the quoted rule for feature alternatives and exceptions.

### difftap.2b

Entry: p026-difftap_dotdash.csv:5.

> Minimum channel width (Diff And Poly) for FETs inside
> :drc_tag:`areaid.sc`

Source: p026-difftap_dotdash.csv, CSV record 5.

Published figure: 0.360 µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: full.

- Output: Transistor in standard cell width < %d (diff/tap.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4773.

Reading detail: sky130A.tech:4773: Transistor in standard cell width < %d
(diff/tap.2)

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: areaid.sc (81/4), diff (65/20), poly (66/20), tap
(65/44).

Areas involved: areaid.sc.

Device classes involved: sky130_fd_pr__esd_nfet_01v8,
sky130_fd_pr__esd_nfet_g5v0d10v5, sky130_fd_pr__esd_nfet_g5v0d10v5_nvt,
sky130_fd_pr__esd_pfet_g5v0d10v5, sky130_fd_pr__nfet_01v8,
sky130_fd_pr__nfet_01v8_lvt, sky130_fd_pr__nfet_03v3_nvt,
sky130_fd_pr__nfet_05v0_nvt, sky130_fd_pr__nfet_20v0,
sky130_fd_pr__nfet_20v0_iso, sky130_fd_pr__nfet_20v0_nvt,
sky130_fd_pr__nfet_20v0_zvt, sky130_fd_pr__nfet_extenddrain,
sky130_fd_pr__nfet_g11v0d16v0, sky130_fd_pr__nfet_g5v0d10v5,
sky130_fd_pr__nfet_g5v0d16v0, sky130_fd_pr__pfet_01v8,
sky130_fd_pr__pfet_01v8_hvt, sky130_fd_pr__pfet_01v8_lvt,
sky130_fd_pr__pfet_20v0, sky130_fd_pr__pfet_extenddrain,
sky130_fd_pr__pfet_g5v0d10v5, sky130_fd_pr__pfet_g5v0d16v0,
sky130_fd_pr__special_nfet_latch, sky130_fd_pr__special_nfet_pass,
sky130_fd_pr__special_pfet_pass.

Scope: Read the quoted rule for feature alternatives and exceptions.

### difftap.3

Entry: p026-difftap_dotdash.csv:6.

> Spacing of diff to diff, tap to tap, or non-abutting diff to tap

Source: p026-difftap_dotdash.csv, CSV record 6.

Published figure: 0.270 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Diffusion spacing < %d (diff/tap.3). Source:
sky130A/libs.tech/magic/sky130A.tech:4227.

- Output: nFET cannot abut P-diffusion (diff/tap.3). Source:
sky130A/libs.tech/magic/sky130A.tech:4274.

- Output: pFET cannot abut N-diffusion (diff/tap.3). Source:
sky130A/libs.tech/magic/sky130A.tech:4276.

Reading detail: sky130A.tech:4227: Diffusion spacing < %d (diff/tap.3)

Reading detail: sky130A.tech:4274, 4276: nFET cannot abut P-diffusion /
pFET cannot abut N-diffusion (diff/tap.3)

Deck klayout_drc: full.

- Output: difftap.3. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:445.

Reading detail: sky130A_mr.drc:446: difftap.3

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### difftap.9

Entry: p026-difftap_dotdash.csv:12.

> Spacing of (n+) diffusion to N-well outside UHVI

Source: p026-difftap_dotdash.csv, CSV record 12.

Published figure: 0.340 µm.

Published flags: DE, NE, P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: N-Diffusion spacing to N-well < %d (diff/tap.9). Source:
sky130A/libs.tech/magic/sky130A.tech:4242.

Reading detail: sky130A.tech:4242: N-Diffusion spacing to N-well < %d
(diff/tap.9)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), nwell (64/20), tap (65/44), uhvi (74/22).

Device classes involved: sky130_fd_pr__esd_nfet_01v8,
sky130_fd_pr__esd_nfet_g5v0d10v5, sky130_fd_pr__esd_nfet_g5v0d10v5_nvt,
sky130_fd_pr__nfet_01v8, sky130_fd_pr__nfet_01v8_lvt,
sky130_fd_pr__nfet_03v3_nvt, sky130_fd_pr__nfet_05v0_nvt,
sky130_fd_pr__nfet_20v0, sky130_fd_pr__nfet_20v0_iso,
sky130_fd_pr__nfet_20v0_nvt, sky130_fd_pr__nfet_20v0_zvt,
sky130_fd_pr__nfet_extenddrain, sky130_fd_pr__nfet_g11v0d16v0,
sky130_fd_pr__nfet_g5v0d10v5, sky130_fd_pr__nfet_g5v0d16v0,
sky130_fd_pr__special_nfet_latch, sky130_fd_pr__special_nfet_pass.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: n+ diff wholly inside nwell is read as an n-tap, which the
rule (a spacing) does not cover either.

### difftap.10

Entry: p026-difftap_dotdash.csv:13.

> Enclosure of (n+) tap by N-well. Rule exempted inside UHVI.

Source: p026-difftap_dotdash.csv, CSV record 13.

Published figure: 0.180 µm.

Published flags: NE, P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: N-well overlap of N-tap < %d (diff/tap.10). Source:
sky130A/libs.tech/magic/sky130A.tech:4250.

Reading detail: sky130A.tech:4250: N-well overlap of N-tap < %d
(diff/tap.10)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), nwell (64/20), tap (65/44), uhvi (74/22).

Scope: Read the quoted rule for feature alternatives and exceptions.

### difftap.11

Entry: p026-difftap_dotdash.csv:14.

> Spacing of (p+) tap to N-well. Rule exempted inside UHVI.

Source: p026-difftap_dotdash.csv, CSV record 14.

Published figure: 0.130 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: P-tap spacing to N-well < %d (diff/tap.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4246.

Reading detail: sky130A.tech:4246: P-tap spacing to N-well < %d
(diff/tap.11)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), nwell (64/20), tap (65/44), uhvi (74/22).

Scope: Read the quoted rule for feature alternatives and exceptions.

### poly.1a

Entry: p028-poly_dotdash.csv:4.

> Width of poly

Source: p028-poly_dotdash.csv, CSV record 4.

Published figure: 0.150 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: poly width < %d (poly.1a). Source:
sky130A/libs.tech/magic/sky130A.tech:4333.

Reading detail: sky130A.tech:4333: poly width < %d (poly.1a)

Deck klayout_drc: full.

- Output: poly.1a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:487.

Reading detail: sky130A_mr.drc:488: poly.1a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's allpoly includes FET tiles, poly contacts and
resistor poly (xhrpoly, xpc)

### poly.1b

Entry: p028-poly_dotdash.csv:5.

> Min channel length (poly width) for pfet overlapping lvtn (exempt rule
> for dummy_poly in cells listed on Table H3)

Source: p028-poly_dotdash.csv, CSV record 5.

Published figure: 0.350 µm.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: full.

- Output: LVT PMOS gate length < %d (poly.1b). Source:
sky130A/libs.tech/magic/sky130A.tech:4781.

Reading detail: sky130A.tech:4781: LVT PMOS gate length < %d (poly.1b)

Deck klayout_drc: none. Its limits: No poly.1b check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), lvtn (125/44), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### poly.2

Entry: p028-poly_dotdash.csv:6.

> Spacing of poly to poly except for poly.c2 and poly.c3; Exempt cell:
> sr_bltd_eq where it is same as poly.c2

Source: p028-poly_dotdash.csv, CSV record 6.

Published figure: 0.210 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: poly spacing < %d (poly.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4334.

- Output: Distance between precision resistors < %d (poly.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4352.

Reading detail: sky130A.tech:4334: poly spacing < %d (poly.2)

Reading detail: sky130A.tech:4352: Distance between precision resistors <
%d (poly.2)

Deck klayout_drc: full.

- Output: poly.2. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:494.

Reading detail: sky130A_mr.drc:494: poly.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r519 (across COREID) doesn't apply

### poly.3

Entry: p028-poly_dotdash.csv:7.

> Min poly resistor width

Source: p028-poly_dotdash.csv, CSV record 7.

Published figure: 0.330 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: mrp1 resistor width < %d (poly.3). Source:
sky130A/libs.tech/magic/sky130A.tech:4831.

- Output: xhrpoly resistor width < %d (P+ poly.1a). Source:
sky130A/libs.tech/magic/sky130A.tech:4839.

Reading detail: sky130A.tech:4839: xhrpoly resistor width < %d (P+
poly.1a) [0.35, stricter]

Reading detail: sky130A.tech:4831: mrp1 resistor width < %d (poly.3)
[0.33, poly res id outside rpm]

Deck klayout_drc: none. Its limits: No poly-resistor width check; the
output it names 'poly.3' (sky130A_mr.drc:499) is the core poly spacing
poly.c2, 0.16 um inside areaid:ce

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: poly (66/20), poly:res (66/13).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's 'poly.3' misnames poly.c2

Upstream findings: sky-klayout-poly3-name.

### poly.4

Entry: p028-poly_dotdash.csv:8.

> Spacing of poly on field to diff (parallel edges only)

Source: p028-poly_dotdash.csv, CSV record 8.

Published figure: 0.075 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: poly spacing to Diffusion < %d (poly.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4336.

Reading detail: sky130A.tech:4336: poly spacing to Diffusion < %d (poly.4)

Deck klayout_drc: none. Its limits: No poly-to-diff spacing check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic measures every edge, corners included except at FETs
(corner_ok allfets): stricter than 'parallel edges only'

### poly.5

Entry: p028-poly_dotdash.csv:9.

> Spacing of poly on field to tap

Source: p028-poly_dotdash.csv, CSV record 9.

Published figure: 0.055 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: poly spacing to diffusion tap < %d (poly.5). Source:
sky130A/libs.tech/magic/sky130A.tech:4783.

- Output: poly spacing to diffusion tap < %d (poly.5). Source:
sky130A/libs.tech/magic/sky130A.tech:4785.

Reading detail: sky130A.tech:4783: poly spacing to diffusion tap < %d
(poly.5)

Reading detail: sky130A.tech:4785: poly spacing to diffusion tap < %d
(poly.5)

Deck klayout_drc: none. Its limits: No poly-to-tap spacing check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: poly (66/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### poly.6

Entry: p028-poly_dotdash.csv:10.

> Spacing of poly on diff to abutting tap (min source)

Source: p028-poly_dotdash.csv, CSV record 10.

Published figure: 0.300 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Butting P-tap spacing to NMOS gate < %d (poly.6). Source:
sky130A/libs.tech/magic/sky130A.tech:4792.

- Output: Butting N-tap spacing to PMOS gate < %d (poly.6). Source:
sky130A/libs.tech/magic/sky130A.tech:4794.

Reading detail: sky130A.tech:4792: Butting P-tap spacing to NMOS gate < %d
(poly.6)

Reading detail: sky130A.tech:4794: Butting N-tap spacing to PMOS gate < %d
(poly.6)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), poly (66/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### poly.7

Entry: p028-poly_dotdash.csv:11.

> Extension of diff beyond poly (min drain)

Source: p028-poly_dotdash.csv, CSV record 11.

Published figure: 0.250 .

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: N-Diffusion overhang of nFET < %d (poly.7). Source:
sky130A/libs.tech/magic/sky130A.tech:4342.

- Output: P-Diffusion overhang of pmos < %d (poly.7). Source:
sky130A/libs.tech/magic/sky130A.tech:4345.

Reading detail: sky130A.tech:4342: N-Diffusion overhang of nFET < %d
(poly.7)

Reading detail: sky130A.tech:4345: P-Diffusion overhang of pmos < %d
(poly.7)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### poly.8

Entry: p028-poly_dotdash.csv:12.

> Extension of poly beyond diffusion (endcap)

Source: p028-poly_dotdash.csv, CSV record 12.

Published figure: 0.130 .

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: poly overhang of transistor < %d (poly.8). Source:
sky130A/libs.tech/magic/sky130A.tech:4347.

Reading detail: sky130A.tech:4347: poly overhang of transistor < %d
(poly.8)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### poly.9

Entry: p028-poly_dotdash.csv:13.

> Poly resistor spacing to poly or spacing (no overlap) to diff/tap

Source: p028-poly_dotdash.csv, CSV record 13.

Published figure: 0.480 µm.

Evidence: source reading, medium confidence; followed up. Rule fixtures
are referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. By the manual's words, including
neighbouring resistor strips. Generic/generic and precision/precision
pairs fill 0.210 to 0.480 um; mixed pairs fill 0.400 to 0.480 um, leaving
Magic's RPM spacing to it.

Fixture references: sky130A/own_test.py.

Deck magic_drc: partial. Its limits: Generic/generic and
precision/precision resistor strips are held only at 0.210 um, mixed pairs
at 0.400 um. The own deck fills the missing intervals to 0.480 um.

- Output: Distance between precision resistors < %d (poly.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4352.

- Output: xhrpoly/uhrpoly resistor spacing to diffusion < %d (poly.9).
Source: sky130A/libs.tech/magic/sky130A.tech:4842.

- Output: Poly resistor spacing to poly < %d (poly.9). Source:
sky130A/libs.tech/magic/sky130A.tech:4845.

- Output: Poly resistor spacing to poly < %d (poly.9). Source:
sky130A/libs.tech/magic/sky130A.tech:4848.

- Output: Poly resistor spacing to diffusion < %d (poly.9). Source:
sky130A/libs.tech/magic/sky130A.tech:4854.

Reading detail: sky130A.tech:4842: xhrpoly/uhrpoly resistor spacing to
diffusion < %d (poly.9)

Reading detail: sky130A.tech:4845: Poly resistor spacing to poly < %d
(poly.9)

Reading detail: sky130A.tech:4848: Poly resistor spacing to poly < %d
(poly.9)

Reading detail: sky130A.tech:4854: Poly resistor spacing to diffusion < %d
(poly.9)

Reading detail: sky130A.tech:4352: Distance between precision resistors <
%d (poly.2) [0.21]

Deck klayout_drc: none. Its limits: No poly-resistor checks

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: partial. Its limits: Only the gap is coded here; the PDK decks
check the complementary cases named above.

- Output: poly.9. Source: sky130A/sections/resistors.drc:29.

Reading detail: By the manual's words, including neighbouring resistor
strips. Generic/generic and precision/precision pairs fill 0.210 to 0.480
um; mixed pairs fill 0.400 to 0.480 um, leaving Magic's RPM spacing to it.

Reading detail: Fixture method OwnTest.test_poly9 in sky130A/own_test.py.

Layers involved: diff (65/20), poly (66/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: By the manual's words, including neighbouring resistor
strips. Generic/generic and precision/precision pairs fill 0.210 to 0.480
um; mixed pairs fill 0.400 to 0.480 um, leaving Magic's RPM spacing to it.

Upstream findings: sky-magic-resistor-space.

### poly.10

Entry: p028-poly_dotdash.csv:14.

> Poly can't overlap inner corners of diff

Source: p028-poly_dotdash.csv, CSV record 14.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: held by rect_only on FET tiles: poly over an inner corner of
diff makes the gate tile non-rectangular

Deck magic_drc: full.

- Output: No bends in transistors (poly.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4349.

Reading detail: sky130A.tech:4349: No bends in transistors (poly.11)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Message names poly.11

Upstream findings: sky-magic-poly10-name.

### poly.11

Entry: p028-poly_dotdash.csv:15.

> No 90 deg turns of poly on diff

Source: p028-poly_dotdash.csv, CSV record 15.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: No bends in transistors (poly.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4349.

Reading detail: sky130A.tech:4349: No bends in transistors (poly.11)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: sky-magic-poly10-name.

### rpm.1a

Entry: p029-rpm_dotdash.csv:2.

> Min width of rpm

Source: p029-rpm_dotdash.csv, CSV record 2.

Published figure: 1.270 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Width of RPM/URPM < %d (rpm.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4427.

Reading detail: sky130A.tech:4427: Width of RPM/URPM < %d (rpm.1)

Deck klayout_drc: full.

- Output: rpm.1a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:517.

Reading detail: sky130A_mr.drc:518: rpm.1a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's cifwidth runs on rpm_generate (sky130A.tech:1745):
the resistor body and heads grown 0.2, OR the drawn RPM, which `gds
maskhints RPM` records (mask-hints, :1749); without maskhints a lone 0.35
resistor's generated RPM (0.75 wide) would fail. errors.csv files the
check as urpm.1a (r1039), none under rpm.1a

### rpm.2

Entry: p029-rpm_dotdash.csv:13.

> Min spacing of rpm to rpm

Source: p029-rpm_dotdash.csv, CSV record 13.

Published figure: 0.840 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: RPM spacing < %d (rpm.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4428.

Reading detail: sky130A.tech:4428: RPM spacing < %d (rpm.2)

Deck klayout_drc: full.

- Output: rpm.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:521.

Reading detail: sky130A_mr.drc:522: rpm.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's cifspacing runs on rpm_generate (generated OR
drawn RPM). errors.csv files the check as urpm.2 (r1046)

### rpm.6

Entry: p029-rpm_dotdash.csv:17.

> Min spacing, no overlap, of rpm and nsdm

Source: p029-rpm_dotdash.csv, CSV record 17.

Published figure: 0.200 µm.

Evidence: source reading, high confidence; followed up. Rule fixtures are
referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Drawn NSDM spacing and overlap; only
individual error places covered by Magic's 0.325 um check to N+ active are
left to Magic, retaining independent pairs on the same RPM.

Fixture references: sky130A/own_test.py.

Deck magic_drc: partial. Its limits: Checks N+ diffusion and taps within
0.325 um of RPM (rpm_nsd_check, sky130A.tech:1753: rpm.6's 0.2 plus nsdm's
0.125 enclosure of N+ diff), not the drawn nsdm: nsdm nearer than 0.2 to
RPM, or over it, passes when its diffusion is farther

- Output: Distance from precision resistor to N+ diffusion < 0.525um
(rpm.3 + rpm.6 + nsd.5a). Source:
sky130A/libs.tech/magic/sky130A.tech:4371.

Reading detail: sky130A.tech:4371: Distance from precision resistor to N+
diffusion < 0.525um (rpm.3 + rpm.6 + nsd.5a)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: partial. Its limits: Only the gap is coded here; the PDK decks
check the complementary cases named above.

- Output: rpm.6. Source: sky130A/sections/implants.drc:26.

- Output: rpm.6. Source: sky130A/sections/implants.drc:28.

Reading detail: Drawn NSDM spacing and overlap; only individual error
places covered by Magic's 0.325 um check to N+ active are left to Magic,
retaining independent pairs on the same RPM.

Reading detail: Fixture method OwnTest.test_rpm6 in sky130A/own_test.py.

Layers involved: nsdm (93/44), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Drawn NSDM spacing and overlap; only individual error
places covered by Magic's 0.325 um check to N+ active are left to Magic,
retaining independent pairs on the same RPM.

Upstream findings: sky-gap-rpm6-mask.

### rpm.7

Entry: p029-rpm_dotdash.csv:18.

> Min spacing between rpm and poly

Source: p029-rpm_dotdash.csv, CSV record 18.

Published figure: 0.200 µm.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: rpm_poly_check (sky130A.tech:1758) grows the drawn RPM (via
maskhints) by 0.2 and flags any poly but xhrpoly/xpc

Deck magic_drc: full.

- Output: Distance from precision resistor to poly < %d (rpm.7 + rpm.3).
Source: sky130A/libs.tech/magic/sky130A.tech:4354.

- Output: Distance from precision resistor to unrelated poly < 0.4um
(rpm.3 + rpm.7). Source: sky130A/libs.tech/magic/sky130A.tech:4373.

Reading detail: sky130A.tech:4373: Distance from precision resistor to
unrelated poly < 0.4um (rpm.3 + rpm.7)

Reading detail: sky130A.tech:4354: Distance from precision resistor to
poly < %d (rpm.7 + rpm.3)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: poly (66/20), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### rpm.8

Entry: p029-rpm_dotdash.csv:19.

> poly must not straddle rpm

Source: p029-rpm_dotdash.csv, CSV record 19.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: poly inside RPM without poly res id is read as xpc; its
continuation outside RPM is poly within 0.2 of the drawn RPM, which
rpm_poly_check flags under rpm.7's message

Deck magic_drc: full.

- Output: Distance from precision resistor to unrelated poly < 0.4um
(rpm.3 + rpm.7). Source: sky130A/libs.tech/magic/sky130A.tech:4373.

Reading detail: sky130A.tech:4373: Distance from precision resistor to
unrelated poly < 0.4um (rpm.3 + rpm.7)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: poly (66/20), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### n/psd.1

Entry: p032-n_psd_dotdash.csv:2.

> Width of nsdm(psdm)

Source: p032-n_psd_dotdash.csv, CSV record 2.

Published figure: 0.380 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: nsdm and psdm are not kept as layers:
the reader folds them into device types and Magic regenerates implants on
output

Deck klayout_drc: full.

- Output: nsdm.2. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:606.

- Output: psdm.2. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:695.

Reading detail: sky130A_mr.drc:606: nsdm.2 (width in periphery)

Reading detail: sky130A_mr.drc:695: psdm.2 (width in periphery)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: nsdm (93/44), psdm (94/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's names are swapped against the manual: its
nsdm.2/psdm.2 are width (n/psd.1), its nsdm.1/psdm.1 spacing (n/psd.2).

### n/psd.2

Entry: p032-n_psd_dotdash.csv:3.

> Spacing of nsdm(psdm) to nsdm(psdm)

Source: p032-n_psd_dotdash.csv, CSV record 3.

Published figure: 0.380 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: nsdm and psdm are not kept as layers:
the reader folds them into device types and Magic regenerates implants on
output

Deck klayout_drc: full.

- Output: nsdm.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:602.

- Output: psdm.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:691.

Reading detail: sky130A_mr.drc:602: nsdm.1 (spacing in periphery)

Reading detail: sky130A_mr.drc:691: psdm.1 (spacing in periphery)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: nsdm (93/44), psdm (94/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### n/psd.3

Entry: p032-n_psd_dotdash.csv:4.

> Manual merge if less than minimum

Source: p032-n_psd_dotdash.csv, CSV record 4.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: nsdm and psdm are not kept as layers:
the reader folds them into device types and Magic regenerates implants on
output

Deck klayout_drc: full.

- Output: nsdm.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:602.

- Output: psdm.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:691.

Reading detail: sky130A_mr.drc:602, 691: nsdm.1, psdm.1 (spacing)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: nsdm (93/44), psdm (94/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### n/psd.7

Entry: p032-n_psd_dotdash.csv:8.

> Spacing of NSDM/PSDM to opposite implant diff or tap (for non-abutting
> diff/tap edges)

Source: p032-n_psd_dotdash.csv, CSV record 8.

Published figure: 0.130 µm.

Evidence: source reading, high confidence; followed up. Rule fixtures are
referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Drawn implant to opposite-implant active at
0.130 um; shared diff/tap edges are removed by merging active first.

Fixture references: sky130A/own_test.py.

Deck magic_drc: none. Its limits: nsdm and psdm are not kept as layers:
the reader folds them into device types and Magic regenerates implants on
output

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: full.

- Output: n/psd.7. Source: sky130A/sections/implants.drc:8.

Reading detail: Drawn implant to opposite-implant active at 0.130 um;
shared diff/tap edges are removed by merging active first.

Reading detail: Fixture method OwnTest.test_npsd7 in sky130A/own_test.py.

Layers involved: diff (65/20), nsdm (93/44), psdm (94/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Drawn implant to opposite-implant active at 0.130 um;
shared diff/tap edges are removed by merging active first.

Upstream findings: sky-gap-implant7-mask.

### n/psd.8

Entry: p032-n_psd_dotdash.csv:9.

> Nsdm and psdm cannot overlap diff/tap regions of opposite doping

Source: p032-n_psd_dotdash.csv, CSV record 9.

Published flags: DE.

Evidence: source reading, high confidence; followed up. Rule fixtures are
referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Double implant on a P+ tap outside N-well.
Magic catches the reverse N-well tap case as diff/tap.11 and KLayout
catches overlap on diff.

Fixture references: sky130A/own_test.py.

Deck magic_drc: partial. Its limits: A tap under both implants is read as
a P+ tap: this is caught in N-well, but NSDM is discarded on a P+ tap
outside N-well.

- Output: P-tap spacing to N-well < %d (diff/tap.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4246.

Deck klayout_drc: partial. Its limits: nsdm AND psdm over diff only, not
over tap

- Output: nsdm_psdm_overlap. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:725.

Reading detail: sky130A_mr.drc:726: nsdm_psdm_overlap ('nsdm overlaps psdm
over active')

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: partial. Its limits: Only the gap is coded here; the PDK decks
check the complementary cases named above.

- Output: n/psd.8. Source: sky130A/sections/implants.drc:16.

Reading detail: Double implant on a P+ tap outside N-well. Magic catches
the reverse N-well tap case as diff/tap.11 and KLayout catches overlap on
diff.

Reading detail: Fixture method OwnTest.test_npsd8 in sky130A/own_test.py.

Layers involved: diff (65/20), nsdm (93/44), psdm (94/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Double implant on a P+ tap outside N-well. Magic catches
the reverse N-well tap case as diff/tap.11 and KLayout catches overlap on
diff.

Upstream findings: sky-gap-implant8-tap.

### npc.1

Entry: p032-npc_dotdash.csv:2.

> Min width of NPC

Source: p032-npc_dotdash.csv, CSV record 2.

Published figure: 0.270 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: NPC is read only to qualify the resistor
body (sky130A.tech:2356 'ignore NPC', 3121 'and NPC'); its shapes are
never checked, and Magic regenerates NPC on output (sky130A.tech:1126,
1139)

Deck klayout_drc: full.

- Output: npc.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:548.

Reading detail: sky130A_mr.drc:548: npc.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: npc (95/20), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### npc.2

Entry: p032-npc_dotdash.csv:3.

> Min spacing of NPC to NPC

Source: p032-npc_dotdash.csv, CSV record 3.

Published figure: 0.270 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: NPC is read only to qualify the resistor
body (sky130A.tech:2356 'ignore NPC', 3121 'and NPC'); its shapes are
never checked, and Magic regenerates NPC on output (sky130A.tech:1126,
1139)

Deck klayout_drc: full.

- Output: npc.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:549.

Reading detail: sky130A_mr.drc:550: npc.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: npc (95/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### npc.3

Entry: p032-npc_dotdash.csv:4.

> Manual merge if less than minimum

Source: p032-npc_dotdash.csv, CSV record 4.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: NPC is read only to qualify the resistor
body (sky130A.tech:2356 'ignore NPC', 3121 'and NPC'); its shapes are
never checked, and Magic regenerates NPC on output (sky130A.tech:1126,
1139)

Deck klayout_drc: full.

- Output: npc.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:549.

Reading detail: sky130A_mr.drc:550: npc.2 ('should be manually merged if
less than')

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: npc (95/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### npc.5

Entry: p032-npc_dotdash.csv:6.

> Max enclosure of poly overlapping slotted_licon by npcm (merge between
> adjacent short edges of the slotted_licons if space < min)

Source: p032-npc_dotdash.csv, CSV record 6.

Published figure: 0.095 µm.

Evidence: source reading, high confidence; followed up. Rule fixtures are
referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Maximum 0.095 um enclosure on drawn NPC;
merge between adjacent short slot ends only where the remaining NPC gap
would be below 0.270 um.

Fixture references: sky130A/own_test.py.

Deck magic_drc: none. Its limits: generates NPC 0.095 um around the
resistor on output; checks nothing

Reading detail: sky130A.tech:1139: layer NPC xpc,xhrpoly,uhrpoly (grow 95,
output only)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: full.

- Output: npc.5. Source: sky130A/sections/resistors.drc:13.

Reading detail: Maximum 0.095 um enclosure on drawn NPC; merge between
adjacent short slot ends only where the remaining NPC gap would be below
0.270 um.

Reading detail: Fixture method OwnTest.test_npc5 in sky130A/own_test.py.

Layers involved: licon1 (66/44), npc (95/20), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Maximum 0.095 um enclosure on drawn NPC; merge between
adjacent short slot ends only where the remaining NPC gap would be below
0.270 um.

Upstream findings: sky-gap-npc5-maximum.

### licon.1

Entry: p034-licon_dotdash.csv:2.

> Min and max L and W of licon (exempt licons inside prec_resistor)

Source: p034-licon_dotdash.csv, CSV record 2.

Published figure: 0.170 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: Minimum only: contact tiles are areas
(cuts closed and opened into regions, sky130A.tech:3133), so an oversized
or non-square licon passes

- Output: N-diffusion contact width < %d (licon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4442.

- Output: N-tap contact width < %d (licon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4443.

- Output: P-diffusion contact width < %d (licon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4444.

- Output: P-tap contact width < %d (licon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4445.

- Output: poly contact width < %d (licon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4448.

Reading detail: sky130A.tech:4442: N-diffusion contact width < %d
(licon.1)

Reading detail: sky130A.tech:4444: P-diffusion contact width < %d
(licon.1)

Reading detail: sky130A.tech:4443: N-tap contact width < %d (licon.1)

Reading detail: sky130A.tech:4445: P-tap contact width < %d (licon.1)

Reading detail: sky130A.tech:4448: poly contact width < %d (licon.1)

Deck klayout_drc: full.

- Output: licon.1_c. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:744.

- Output: licon.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:754.

Reading detail: sky130A_mr.drc:745: licon.1_c

Reading detail: sky130A_mr.drc:755: licon.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: licon1 (66/44), poly (66/20), poly:res (66/13), psdm
(94/20), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's licon.1 flags every edge != 0.17 of licons
outside prec_resistor; licon.1_c flags non-rectangles

### licon.2

Entry: p034-licon_dotdash.csv:5.

> Spacing of licon to licon

Source: p034-licon_dotdash.csv, CSV record 5.

Published figure: 0.170 µm.

Published flags: P.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's contact model

Deck magic_drc: partial. Its limits: cifinput closes cuts by 0.085 (grow
85 shrink 85, sky130A.tech:3133): cuts nearer than 0.17 that form a 2-D
block merge into one contact tile, so such gaps aren't flagged

- Output: Diffusion contact spacing < %d (licon.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4461.

- Output: Diffusion contact spacing < %d (licon.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4463.

- Output: Diffusion contact spacing < %d (licon.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4465.

- Output: Poly1 contact spacing < %d (licon.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4467.

- Output: poly contact spacing to diffusion < %d (licon.14). Source:
sky130A/libs.tech/magic/sky130A.tech:4469.

Reading detail: sky130A.tech:4461: Diffusion contact spacing < %d
(licon.2)

Reading detail: sky130A.tech:4463: Diffusion contact spacing < %d
(licon.2)

Reading detail: sky130A.tech:4465: Diffusion contact spacing < %d
(licon.2)

Reading detail: sky130A.tech:4467: Poly1 contact spacing < %d (licon.2)

Reading detail: sky130A.tech:4469: poly contact spacing to diffusion < %d
(licon.14)

Deck klayout_drc: full.

- Output: MR_licon.SP.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:749.

Reading detail: sky130A_mr.drc:750: MR_licon.SP.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: licon1 (66/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's output isn't named licon.2

Upstream findings: sky-klayout-licon-spacing-name.

### licon.2c

Entry: p034-licon_dotdash.csv:7.

> Min spacing between two slotted_licon (except for rule licon.2b)

Source: p034-licon_dotdash.csv, CSV record 7.

Published figure: 0.510 µm.

Evidence: source reading, high confidence; followed up. Rule fixtures are
referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Long-to-long and long-to-short slot edges at
0.510 um; short-to-short edges remain licon.2b.

Fixture references: sky130A/own_test.py.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked. Head-to-head spacing 0.21
(sky130A.tech:4352) is looser

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: full.

- Output: licon.2c. Source: sky130A/sections/contacts.drc:23.

Reading detail: Long-to-long and long-to-short slot edges at 0.510 um;
short-to-short edges remain licon.2b.

Reading detail: Fixture method OwnTest.test_licon2c in
sky130A/own_test.py.

Layers involved: licon1 (66/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Long-to-long and long-to-short slot edges at 0.510 um;
short-to-short edges remain licon.2b.

Upstream findings: sky-gap-licon2c-slots.

### licon.3

Entry: p034-licon_dotdash.csv:9.

> Only min. square licons are allowed except die seal ring where licons
> are (licon CD)*L

Source: p034-licon_dotdash.csv, CSV record 9.

Published figure: 0.170 *L .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: Minimum width only; no maximum or
squareness

- Output: N-diffusion contact width < %d (licon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4442.

Reading detail: sky130A.tech:4442: N-diffusion contact width < %d
(licon.1)

Deck klayout_drc: full.

- Output: licon.1_c. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:744.

- Output: licon.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:754.

Reading detail: sky130A_mr.drc:755: licon.1

Reading detail: sky130A_mr.drc:745: licon.1_c

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: licon1 (66/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r713-r715 check only ring licons; KLayout
defines ring licons only under SEAL (sky130A_mr.drc:738) and checks none

### licon.5a

Entry: p034-licon_dotdash.csv:11.

> Enclosure of licon by diff

Source: p034-licon_dotdash.csv, CSV record 11.

Published figure: 0.040 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: N-diffusion overlap of N-diffusion contact < %d (licon.5a).
Source: sky130A/libs.tech/magic/sky130A.tech:4489.

- Output: P-diffusion overlap of P-diffusion contact < %d (licon.5a).
Source: sky130A/libs.tech/magic/sky130A.tech:4491.

Reading detail: sky130A.tech:4489: N-diffusion overlap of N-diffusion
contact < %d (licon.5a)

Reading detail: sky130A.tech:4491: P-diffusion overlap of P-diffusion
contact < %d (licon.5a)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), licon1 (66/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### licon.5b

Entry: p034-licon_dotdash.csv:12.

> Min space between tap_licon and diff-abutting tap edge

Source: p034-licon_dotdash.csv, CSV record 12.

Published figure: 0.060 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Min. space between P-tap contact and butting N diffusion < %d
(licon.5b). Source: sky130A/libs.tech/magic/sky130A.tech:4499.

- Output: Min. space between N-tap contact and butting P diffusion < %d
(licon.5b). Source: sky130A/libs.tech/magic/sky130A.tech:4501.

Reading detail: sky130A.tech:4499: Min. space between P-tap contact and
butting N diffusion < %d (licon.5b)

Reading detail: sky130A.tech:4501: Min. space between N-tap contact and
butting P diffusion < %d (licon.5b)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), licon1 (66/44), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### licon.5c

Entry: p034-licon_dotdash.csv:13.

> Enclosure of licon by diff on one of two adjacent sides

Source: p034-licon_dotdash.csv, CSV record 13.

Published figure: 0.060 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: N-diffusion overlap of N-diffusion contact < %d in one direction
(licon.5c). Source: sky130A/libs.tech/magic/sky130A.tech:4504.

- Output: P-diffusion overlap of P-diffusion contact < %d in one direction
(licon.5c). Source: sky130A/libs.tech/magic/sky130A.tech:4506.

Reading detail: sky130A.tech:4504: N-diffusion overlap of N-diffusion
contact < %d in one direction (licon.5c)

Reading detail: sky130A.tech:4506: P-diffusion overlap of P-diffusion
contact < %d in one direction (licon.5c)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), licon1 (66/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's 'directional' surround requires the figure on at
least one side of every corner (DRCtech.c drcSurround), i.e. one of two
adjacent sides

### licon.6

Entry: p034-licon_dotdash.csv:14.

> Licon cannot straddle tap

Source: p034-licon_dotdash.csv, CSV record 14.

Published flags: P.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: together they hold it, as KLayout's licon.1 forces 0.17
squares and any straddle of one trips Magic's width rule

Deck magic_drc: partial. Its limits: No straddle rule: the part off the
tap is dropped or read as a diff contact, so a 0.17 licon straddling
leaves a tap contact under 0.17 (licon.1) or one touching a diff contact
(licon.5b, licon.2); an oversized licon with >= 0.17 on the tap passes

- Output: N-tap contact width < %d (licon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4443.

- Output: P-tap contact width < %d (licon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4445.

- Output: Min. space between P-tap contact and butting N diffusion < %d
(licon.5b). Source: sky130A/libs.tech/magic/sky130A.tech:4499.

Reading detail: sky130A.tech:4443: N-tap contact width < %d (licon.1)

Reading detail: sky130A.tech:4445: P-tap contact width < %d (licon.1)

Reading detail: sky130A.tech:4499: Min. space between P-tap contact and
butting N diffusion < %d (licon.5b)

Deck klayout_drc: partial. Its limits: No direct straddle check; these
outputs supply only the cut-size premise.

- Output: licon.1_c. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:744.

- Output: MR_licon.SP.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:749.

Reading detail: The cut-size checks supply the square-licon premise used
by the combined reading.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: licon1 (66/44), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: sky-klayout-licon6-name.

### licon.7

Entry: p034-licon_dotdash.csv:15.

> Enclosure of licon by one of two adjacent edges of isolated tap

Source: p034-licon_dotdash.csv, CSV record 15.

Published figure: 0.120 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: N-tap overlap of N-tap contact < %d in one direction (licon.7).
Source: sky130A/libs.tech/magic/sky130A.tech:4514.

- Output: P-tap overlap of P-tap contact < %d in one direction (licon.7).
Source: sky130A/libs.tech/magic/sky130A.tech:4516.

Reading detail: sky130A.tech:4514: N-tap overlap of N-tap contact < %d in
one direction (licon.7)

Reading detail: sky130A.tech:4516: P-tap overlap of P-tap contact < %d in
one direction (licon.7)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: licon1 (66/44), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic counts abutting diffusion as surround, which matches
the manual's 'isolated tap'

### licon.8

Entry: p034-licon_dotdash.csv:16.

> Enclosure of poly_licon by poly

Source: p034-licon_dotdash.csv, CSV record 16.

Published figure: 0.050 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: poly overlap of poly contact < %d (licon.8). Source:
sky130A/libs.tech/magic/sky130A.tech:4547.

Reading detail: sky130A.tech:4547: poly overlap of poly contact < %d
(licon.8)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: licon1 (66/44), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### licon.8a

Entry: p034-licon_dotdash.csv:17.

> Enclosure of poly_licon by poly on one of two adjacent sides

Source: p034-licon_dotdash.csv, CSV record 17.

Published figure: 0.080 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: poly overlap of poly contact < %d in one direction (licon.8a).
Source: sky130A/libs.tech/magic/sky130A.tech:4549.

Reading detail: sky130A.tech:4549: poly overlap of poly contact < %d in
one direction (licon.8a)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: licon1 (66/44), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### licon.9

Entry: p034-licon_dotdash.csv:18.

> Spacing, no overlap, between poly_licon and psdm; In
> SKY130DIA/SKY130TMA/SKY130PIR-10 flows, the rule is checked only between
> (poly_licon outside rpm) and psdm

Source: p034-licon_dotdash.csv, CSV record 18.

Published figure: 0.110 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. Rule fixtures are
referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Drawn PSDM spacing and overlap outside RPM;
only individual error places covered by Magic's P+ active spacing are left
to Magic, retaining independent pairs on the same contact.

Fixture references: sky130A/own_test.py.

Deck magic_drc: partial. Its limits: Checks P+ diffusion 0.235 from the
poly contact (0.11 plus psdm's 0.125 enclosure of P+ diff), not the drawn
psdm, which Magic doesn't read as a layer: psdm over or within 0.11 of a
poly licon passes when its diffusion is farther

- Output: poly contact spacing to P-diffusion < %d (licon.9 + psdm.5a).
Source: sky130A/libs.tech/magic/sky130A.tech:4471.

Reading detail: sky130A.tech:4471: poly contact spacing to P-diffusion <
%d (licon.9 + psdm.5a) [0.235]

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: partial. Its limits: Only the gap is coded here; the PDK decks
check the complementary cases named above.

- Output: licon.9. Source: sky130A/sections/contacts.drc:10.

- Output: licon.9. Source: sky130A/sections/contacts.drc:12.

Reading detail: Drawn PSDM spacing and overlap outside RPM; only
individual error places covered by Magic's P+ active spacing are left to
Magic, retaining independent pairs on the same contact.

Reading detail: Fixture method OwnTest.test_licon9 in sky130A/own_test.py.

Layers involved: licon1 (66/44), poly (66/20), psdm (94/20), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Drawn PSDM spacing and overlap outside RPM; only
individual error places covered by Magic's P+ active spacing are left to
Magic, retaining independent pairs on the same contact.

Upstream findings: sky-gap-licon9-mask.

### licon.10

Entry: p034-licon_dotdash.csv:19.

> Spacing of licon on (tap AND (nwell NOT hvi)) to Var_channel

Source: p034-licon_dotdash.csv, CSV record 19.

Published figure: 0.250 µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: full.

- Output: Diffusion contact to varactor gate < %d (licon.10). Source:
sky130A/libs.tech/magic/sky130A.tech:4484.

Reading detail: sky130A.tech:4484: Diffusion contact to varactor gate < %d
(licon.10)

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), hvi (75/20), licon1 (66/44), nwell (64/20),
poly (66/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### licon.11

Entry: p034-licon_dotdash.csv:20.

> Spacing of licon on diff or tap to poly on diff (except for all FETs
> inside :drc_tag:`areaid.sc` and except s8spf-10r flow for 0.5um phv
> inside cell names "s8fs_gwdlvx4", "s8fs_gwdlvx8", "s8fs_hvrsw_x4",
> "s8fs_hvrsw8", "s8fs_hvrsw264", and "s8fs_hvrsw520" and for 0.15um
> nshort inside cell names "s8fs_rdecdrv", "s8fs_rdec8", "s8fs_rdec32",
> "s8fs_rdec264", "s8fs_rdec520")

Source: p034-licon_dotdash.csv, CSV record 20.

Published figure: 0.055 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Diffusion contact to gate < %d (licon.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4474.

Reading detail: sky130A.tech:4474: Diffusion contact to gate < %d
(licon.11)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: areaid.sc (81/4), diff (65/20), licon1 (66/44), poly
(66/20), tap (65/44).

Areas involved: areaid.sc.

Device classes involved: s8fs_gwdlvx4, s8fs_gwdlvx8, s8fs_hvrsw264,
s8fs_hvrsw520, s8fs_hvrsw8, s8fs_hvrsw_x4, s8fs_rdec264, s8fs_rdec32,
s8fs_rdec520, s8fs_rdec8, s8fs_rdecdrv.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Tap licons are held farther by poly.6 (0.3) and
diff/tap.3; a licon over a gate is touching_illegal

### licon.11a

Entry: p034-licon_dotdash.csv:21.

> Spacing of licon on diff or tap to poly on diff (for all FETs inside
> :drc_tag:`areaid.sc` except 0.15um phighvt)

Source: p034-licon_dotdash.csv, CSV record 21.

Published figure: 0.050 µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: full.

- Output: Diffusion contact to standard cell gate < %d (licon.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4476.

Reading detail: sky130A.tech:4476: Diffusion contact to standard cell gate
< %d (licon.11)

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: areaid.sc (81/4), diff (65/20), licon1 (66/44), poly
(66/20), tap (65/44).

Areas involved: areaid.sc.

Scope: Read the quoted rule for feature alternatives and exceptions.

### licon.11b

Entry: p034-licon_dotdash.csv:22.

> Spacing of licon on diff or tap to poly on diff (for 0.15um phighvt
> inside :drc_tag:`areaid.sc`)

Source: p034-licon_dotdash.csv, CSV record 22.

Published figure: 0.050 µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: full.

- Output: Diffusion contact to standard cell gate < %d (licon.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4476.

Reading detail: sky130A.tech:4476: Diffusion contact to standard cell gate
< %d (licon.11)

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: areaid.sc (81/4), diff (65/20), licon1 (66/44), poly
(66/20), tap (65/44).

Areas involved: areaid.sc.

Scope: Read the quoted rule for feature alternatives and exceptions.

### licon.13

Entry: p034-licon_dotdash.csv:26.

> Spacing (no overlap) of NPC to licon on diff or tap

Source: p034-licon_dotdash.csv, CSV record 26.

Published figure: 0.090 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: NPC isn't read as a layer: 'ignore NPC'
(sky130A.tech:2356) and NPC used only as a condition of xhrpoly
(sky130A.tech:3116)

Deck klayout_drc: full.

- Output: licon.13. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:761.

- Output: licon.13_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:768.

Reading detail: sky130A_mr.drc:762: licon.13

Reading detail: sky130A_mr.drc:769: licon.13_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), licon1 (66/44), npc (95/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### licon.14

Entry: p034-licon_dotdash.csv:27.

> Spacing of poly_licon to diff or tap

Source: p034-licon_dotdash.csv, CSV record 27.

Published figure: 0.190 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: poly contact spacing to diffusion < %d (licon.14). Source:
sky130A/libs.tech/magic/sky130A.tech:4469.

Reading detail: sky130A.tech:4469: poly contact spacing to diffusion < %d
(licon.14)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), licon1 (66/44), poly (66/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### licon.17

Entry: p034-licon_dotdash.csv:30.

> Licons may not overlap both poly and (diff or tap)

Source: p034-licon_dotdash.csv, CSV record 30.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: poly contact spacing to diffusion < %d (licon.14). Source:
sky130A/libs.tech/magic/sky130A.tech:4469.

- Output: Diffusion contact to gate < %d (licon.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4474.

Reading detail: sky130A.tech:4474: Diffusion contact to gate < %d
(licon.11)

Reading detail: sky130A.tech:4469: poly contact spacing to diffusion < %d
(licon.14)

Deck klayout_drc: full.

- Output: licon.17. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:775.

Reading detail: sky130A_mr.drc:776: licon.17

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: diff (65/20), licon1 (66/44), poly (66/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic reads such a licon as a diff/tap contact beside a
FET or poly contact (touching_illegal), so licon.11/licon.14 fire

### ct.1

Entry: p035-ct_dotdash.csv:2.

> Min and max L and W of mcon

Source: p035-ct_dotdash.csv, CSV record 2.

Published figure: 0.170 µm.

Published flags: DNF.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: Minimum only: cuts are read into
contact areas (sky130A.tech:3518), no maximum or squareness

- Output: mcon.width < %d (mcon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4592.

Reading detail: sky130A.tech:4592: mcon.width < %d (mcon.1)

Deck klayout_drc: full.

- Output: ct.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:944.

- Output: ct.1_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:949.

- Output: ct.1_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:953.

Reading detail: sky130A_mr.drc:945: ct.1

Reading detail: sky130A_mr.drc:950: ct.1_a

Reading detail: sky130A_mr.drc:954: ct.1_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: mcon (67/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's message names mcon.1

### ct.2

Entry: p035-ct_dotdash.csv:3.

> Spacing of mcon to mcon

Source: p035-ct_dotdash.csv, CSV record 3.

Published figure: 0.190 µm.

Published flags: DNF.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's contact model

Deck magic_drc: partial. Its limits: cifinput closes mcon cuts by 0.095
(sky130A.tech:3518): cuts nearer than 0.19 that form a 2-D block merge
into one contact tile and aren't flagged

- Output: mcon.spacing < %d (mcon.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4593.

Reading detail: sky130A.tech:4593: mcon.spacing < %d (mcon.2)

Deck klayout_drc: full.

- Output: ct.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:957.

Reading detail: sky130A_mr.drc:958: ct.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: mcon (67/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### ct.3

Entry: p035-ct_dotdash.csv:4.

> Only min. square mcons are allowed except die seal ring where mcons are…

Source: p035-ct_dotdash.csv, CSV record 4.

Published figure: 0.170*L .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: Minimum width only

- Output: mcon.width < %d (mcon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4592.

Reading detail: sky130A.tech:4592: mcon.width < %d (mcon.1)

Deck klayout_drc: full.

- Output: ct.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:944.

- Output: ct.1_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:949.

- Output: ct.1_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:953.

Reading detail: sky130A_mr.drc:945: ct.1

Reading detail: sky130A_mr.drc:950: ct.1_a

Reading detail: sky130A_mr.drc:954: ct.1_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: mcon (67/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's ring checks ct.3/ct.3_a/ct.3_b
(sky130A_mr.drc:963) run only under SEAL, which is off; errors.csv
r781-r783 check only ring mcons

### ct.4

Entry: p035-ct_dotdash.csv:5.

> Mcon must be enclosed by LI by at least …

Source: p035-ct_dotdash.csv, CSV record 5.

Published figure: 0.000 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: mcon is read from MCON alone
(sky130A.tech:3518), not and-ed with LI; the contact type implies li, so
an mcon off li isn't seen

Deck klayout_drc: full.

- Output: ct.4. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:975.

Reading detail: sky130A_mr.drc:975: ct.4

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: li1 (67/20), mcon (67/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### li.1.-

Entry: p035-li_dotdash_dotdash.csv:2.

> Width of LI (except for li.1a)

Source: p035-li_dotdash_dotdash.csv, CSV record 2.

Published figure: 0.170 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Local interconnect width < %d (li.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4560.

Reading detail: sky130A.tech:4560: Local interconnect width < %d (li.1)

Deck klayout_drc: full.

- Output: li.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:893.

Reading detail: sky130A_mr.drc:894: li.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: li1 (67/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r763/r764. Magic reads li pins (67/16) as li
too (sky130A.tech:3503); KLayout reads only 67/20

### li.3.-

Entry: p035-li_dotdash_dotdash.csv:5.

> Spacing of LI to LI (except for li.3a)

Source: p035-li_dotdash_dotdash.csv, CSV record 5.

Published figure: 0.170 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Local interconnect spacing < %d (li.3). Source:
sky130A/libs.tech/magic/sky130A.tech:4563.

Reading detail: sky130A.tech:4563: Local interconnect spacing < %d (li.3)

Deck klayout_drc: full.

- Output: li.3. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:897.

Reading detail: sky130A_mr.drc:898: li.3

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: li1 (67/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r767/r768

### li.5.-

Entry: p035-li_dotdash_dotdash.csv:7.

> Enclosure of licon by one of two adjacent LI sides

Source: p035-li_dotdash_dotdash.csv, CSV record 7.

Published figure: 0.080 µm.

Published flags: P.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: Licons in resistor heads aren't seen
(the head is an xpc contact that implies its own li), so li's enclosure of
the slots is unchecked

- Output: Local interconnect overlap of poly contact < %d in one direction
(li.5). Source: sky130A/libs.tech/magic/sky130A.tech:4575.

- Output: Local interconnect overlap of diffusion contact < %d in one
direction (li.5). Source: sky130A/libs.tech/magic/sky130A.tech:4578.

Reading detail: sky130A.tech:4575: Local interconnect overlap of poly
contact < %d in one direction (li.5)

Reading detail: sky130A.tech:4578: Local interconnect overlap of diffusion
contact < %d in one direction (li.5)

Deck klayout_drc: full.

- Output: li.5. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:906.

Reading detail: sky130A_mr.drc:907: li.5

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: li1 (67/20), licon1 (66/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout flags licons with two adjacent sides under 0.08
(projection enclosure, then corner pairing); errors.csv r771

### li.6.-

Entry: p035-li_dotdash_dotdash.csv:8.

> Min area of LI

Source: p035-li_dotdash_dotdash.csv, CSV record 8.

Published figure: 0.0561 µm².

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Local interconnect minimum area < %a (li.6). Source:
sky130A/libs.tech/magic/sky130A.tech:4452.

- Output: Local interconnect minimum area < %a (li.6). Source:
sky130A/libs.tech/magic/sky130A.tech:4582.

Reading detail: sky130A.tech:4582: Local interconnect minimum area < %a
(li.6)

Reading detail: sky130A.tech:4452: Local interconnect minimum area < %a
(li.6)

Deck klayout_drc: full.

- Output: li.6. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:911.

Reading detail: sky130A_mr.drc:912: li.6

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: li1 (67/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r772/r773

### li.7.-

Entry: p035-li_dotdash_dotdash.csv:9.

> Min LI resistor width (rule exempted within :drc_tag:`areaid.ed`; Inside
> :drc_tag:`areaid.ed`, min width of the li resistor is determined by rule
> li.1)

Source: p035-li_dotdash_dotdash.csv, CSV record 9.

Published figure: 0.290 µm.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: full.

- Output: Local interconnect width < %d (li.7). Source:
sky130A/libs.tech/magic/sky130A.tech:4561.

Reading detail: sky130A.tech:4561: Local interconnect width < %d (li.7)

Deck klayout_drc: full.

- Output: MR_li.WID.4. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:928.

Reading detail: sky130A_mr.drc:929: MR_li.WID.4

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: areaid.ed (81/19), li1 (67/20), li1:res (67/13).

Areas involved: areaid.ed.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's output named 'li.7' (sky130A_mr.drc:917) is the
core li spacing li.c2 (0.14 inside areaid:ce), and 'li.8' is li.c1;
errors.csv r774

### capm.1

Entry: p036-capm_dotdash.csv:2.

> Min width of capm

Source: p036-capm_dotdash.csv, CSV record 2.

Published figure: N/A N/A.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: manual N/A; both decks use 1.0 um, while SkyWater's mask-CD
assumptions (assumptions/02-mins.csv) give CAPMCD 2 um

Deck magic_drc: full.

- Output: MiM cap width < %d (capm.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4891.

Reading detail: sky130A.tech:4891: MiM cap width < %d (capm.1)

Deck klayout_drc: full.

- Output: capm.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:802.

Reading detail: sky130A_mr.drc:803: capm.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: capm (89/44).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do. Magic reads capm only over met3 (mimcap = MET3 and CAPM,
sky130A.tech:3540)

### capm.2a

Entry: p036-capm_dotdash.csv:3.

> Min spacing of capm to capm

Source: p036-capm_dotdash.csv, CSV record 3.

Published figure: N/A N/A.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: manual N/A; both 0.84, matching SkyWater's CAPMCDSP assumption

Deck magic_drc: full.

- Output: MiM cap spacing < %d (capm.2a). Source:
sky130A/libs.tech/magic/sky130A.tech:4892.

Reading detail: sky130A.tech:4892: MiM cap spacing < %d (capm.2a)

Deck klayout_drc: full.

- Output: capm.2a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:806.

Reading detail: sky130A_mr.drc:807: capm.2a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: capm (89/44).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do.

### capm.2b

Entry: p036-capm_dotdash.csv:4.

> Minimum spacing of capacitor bottom_plate to bottom plate

Source: p036-capm_dotdash.csv, CSV record 4.

Published figure: N/A N/A.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: manual N/A; Magic's figure attributed by arithmetic

Deck magic_drc: full.

- Output: MiM cap spacing to unrelated metal3 < %d (capm.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4903.

Reading detail: sky130A.tech:4903: MiM cap spacing to unrelated metal3 <
%d (capm.11)

Deck klayout_drc: full.

- Output: capm.2b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:815.

- Output: capm.2b_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:820.

Reading detail: sky130A_mr.drc:815: capm.2b

Reading detail: sky130A_mr.drc:821: capm.2b_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: capm (89/44), met3 (70/20).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do. Table C3 defines bottom_plate as (capm and metal) sized by
capm.3, excluding caps sharing a plate; KLayout codes exactly that at 1.2.
Magic's 1.34 = 1.2 + 0.14 from capm to another plate's met3 edge
(surround_ok exempts a shared plate) holds the same, under a message
naming capm.11

Upstream findings: sky-magic-capm-name.

### capm.4

Entry: p036-capm_dotdash.csv:6.

> Min enclosure of via2 by capm

Source: p036-capm_dotdash.csv, CSV record 6.

Published figure: N/A N/A.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: manual N/A; both 0.14 (Magic: 0.08 around mimcc, via3 grown
0.06, sky130A.tech:3544)

Deck magic_drc: full.

- Output: MiM cap must surround MiM cap contact by %d (capm.4 - via3.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4895.

Reading detail: sky130A.tech:4895: MiM cap must surround MiM cap contact
by %d (capm.4 - via3.4)

Deck klayout_drc: partial. Its limits: via3 crossing the capm edge isn't
reported (enclosing ignores the outside part)

- Output: capm.4. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:829.

Reading detail: sky130A_mr.drc:830: capm.4

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: capm (89/44), via3 (70/44).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do.

Upstream findings: sky-klayout-mim-enclosures.

### capm.5

Entry: p036-capm_dotdash.csv:7.

> Min spacing between capm and via2

Source: p036-capm_dotdash.csv, CSV record 7.

Published figure: N/A N/A.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: manual N/A; both 0.14 (Magic: 0.08 to via3 grown 0.06,
touching_illegal)

Deck magic_drc: full.

- Output: MiM cap spacing to via3 < %d (capm.5 - via3.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4893.

Reading detail: sky130A.tech:4893: MiM cap spacing to via3 < %d (capm.5 -
via3.4)

Deck klayout_drc: full.

- Output: capm.5. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:833.

Reading detail: sky130A_mr.drc:834: capm.5

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: capm (89/44), via3 (70/44).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do. KLayout's separation likely misses via3 straddling the capm
edge; Magic catches it

### capm.6

Entry: p036-capm_dotdash.csv:8.

> Maximum Aspect Ratio (Length/Width)

Source: p036-capm_dotdash.csv, CSV record 8.

Published figure: N/A N/A.

Evidence: source reading, medium confidence; followed up. Rule fixtures
are referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. The selected maximum ratio is 20 from
assumptions/07-other.csv, MiM_AR, not a published periphery figure. The
output says whose figure it is; the published N/A remains in figure.

Fixture references: sky130A/own_test.py.

Deck magic_drc: none. Its limits: No check

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: full.

- Output: capm.6. Source: sky130A/sections/capacitors.drc:14.

Reading detail: The selected maximum ratio is 20 from
assumptions/07-other.csv, MiM_AR, not a published periphery figure. The
output says whose figure it is; the published N/A remains in figure.

Reading detail: Fixture method OwnTest.test_capm6 in sky130A/own_test.py.

Layers involved: capm (89/44).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The selected maximum ratio is 20 from
assumptions/07-other.csv, MiM_AR, not a published periphery figure. The
output says whose figure it is; the published N/A remains in figure.

### capm.7

Entry: p036-capm_dotdash.csv:9.

> Only rectangular capacitors are allowed

Source: p036-capm_dotdash.csv, CSV record 9.

Published figure: N/A N/A.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: MiM cap must be rectangular (capm.7). Source:
sky130A/libs.tech/magic/sky130A.tech:4897.

Reading detail: sky130A.tech:4897: MiM cap must be rectangular (capm.7)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: capm (89/44).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do. The line lacks its closing quote, but Magic's tokenizer
(utils/tech.c techGetTokens) ends a quoted token at end of line, giving
the 3 arguments rect_only needs; the rule loads and the next rule is
unaffected

Upstream findings: sky-magic-capm-quote.

### capm.8

Entry: p036-capm_dotdash.csv:10.

> Min space, no overlap, between via and capm

Source: p036-capm_dotdash.csv, CSV record 10.

Published figure: N/A N/A.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: manual N/A; Magic 0.14 (0.10 to via2 grown 0.04,
touching_illegal, so no overlap)

Deck magic_drc: full.

- Output: MiM cap spacing to via2 < %d (capm.8 - via2.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4901.

Reading detail: sky130A.tech:4901: MiM cap spacing to via2 < %d (capm.8 -
via2.4)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: capm (89/44), via2 (69/44).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do.

### capm.10

Entry: p036-capm_dotdash.csv:11.

> capm must not straddle nwell, diff, tap, poly, li1 and met1 (Rule
> exempted for capm overlapping capm_2t.dg)

Source: p036-capm_dotdash.csv, CSV record 11.

Published figure: N/A N/A.

Published flags: TC.

Evidence: source reading, medium confidence; followed up. Rule fixtures
are referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. The PDK reference's
capm.and(X).edges.not(capm.edges), including met2 for the decks' reading
one metal up. Published N/A; outputs explicitly name that reading. A shape
inside a plate violates; full coverage of a plate does not.

Fixture references: sky130A/own_test.py.

Deck magic_drc: none. Its limits: No check

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: full.

- Output: capm.10. Source: sky130A/sections/capacitors.drc:7.

Reading detail: The PDK reference's capm.and(X).edges.not(capm.edges),
including met2 for the decks' reading one metal up. Published N/A; outputs
explicitly name that reading. A shape inside a plate violates; full
coverage of a plate does not.

Reading detail: Fixture method OwnTest.test_capm10 in sky130A/own_test.py.

Layers involved: capm (89/44), diff (65/20), li1 (67/20), met1 (68/20),
nwell (64/20), poly (66/20), tap (65/44), met2 (69/20).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The PDK reference's capm.and(X).edges.not(capm.edges),
including met2 for the decks' reading one metal up. Published N/A; outputs
explicitly name that reading. A shape inside a plate violates; full
coverage of a plate does not.

### capm.11

Entry: p036-capm_dotdash.csv:12.

> Min spacing between capm to (met2 not overlapping capm)

Source: p036-capm_dotdash.csv, CSV record 12.

Published figure: N/A N/A.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: manual N/A; the decks disagree: Magic 1.34, KLayout 0.5

Deck magic_drc: full.

- Output: MiM cap spacing to unrelated metal3 < %d (capm.11). Source:
sky130A/libs.tech/magic/sky130A.tech:4903.

Reading detail: sky130A.tech:4903: MiM cap spacing to unrelated metal3 <
%d (capm.11)

Deck klayout_drc: full.

- Output: capm.11. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:837.

Reading detail: sky130A_mr.drc:838: capm.11

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: capm (89/44), met3 (70/20).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do. KLayout's capm.2b_a also keeps unrelated met3 1.2 from the
sized plate, i.e. 1.34 from capm, so both decks end up at 1.34

Upstream findings: sky-klayout-capm11-figure.

### m1.1

Entry: p038-m1_dotdash.csv:3.

> Width of metal1

Source: p038-m1_dotdash.csv, CSV record 3.

Published figure: 0.140 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal1 width < %d (met1.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4601.

Reading detail: sky130A.tech:4601: Metal1 width < %d (met1.1)

Deck klayout_drc: full.

- Output: m1.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:980.

Reading detail: sky130A_mr.drc:980: m1.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Both at 0.14 um (errors.csv r787 0.14).

### m1.2

Entry: p038-m1_dotdash.csv:4.

> Spacing of metal1 to metal1

Source: p038-m1_dotdash.csv, CSV record 4.

Published figure: 0.140 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal1 spacing < %d (met1.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4602.

Reading detail: sky130A.tech:4602: Metal1 spacing < %d (met1.2)

Deck klayout_drc: full.

- Output: m1.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:985.

Reading detail: sky130A_mr.drc:985: m1.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout checks 0.14 um only between non-huge edges
(981-983); edges of huge (>3 um) met1 are checked at 0.28 um by m1.3ab,
stricter. Notches included in both.

### m1.3a

Entry: p038-m1_dotdash.csv:5.

> Min. spacing of features attached to or extending from huge_met1 for a
> distance of up to 0.280 µm to metal1 (rule not checked over non-huge
> met1 features)

Source: p038-m1_dotdash.csv, CSV record 5.

Published figure: 0.280 µm.

Evidence: source reading, medium confidence; followed up. Rule fixtures
are referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Manual scope beyond the PDK halo, including
exactly 3.000 um at the assumptions' inclusive HugeM minimum W and L.
PDK-covered halo pairs, huge-boundary pairs and ordinary spacing remain
with the PDK decks.

Fixture references: sky130A/own_test.py.

Deck magic_drc: partial. Its limits: checks spacing only among met1 lying
within 0.28 um of huge met1 (as errors.csv r790 does); met1 0.28 um or
more from the huge metal but closer than 0.28 um to an attached feature is
outside the halo

- Output: Metal1 > 3um spacing to unrelated m1 < %d (met1.3b). Source:
sky130A/libs.tech/magic/sky130A.tech:4613.

- Output: Spacing of metal1 features attached to and within 0.28um of
large metal1 < %d (met1.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4622.

Reading detail: sky130A.tech:4622: Spacing of metal1 features attached to
and within 0.28um of large metal1 < %d (met1.3a)

Reading detail: sky130A.tech:1784: templayer m1_large_halo (m1_huge grown
0.28, minus m1_huge, and allm1; m1_huge = opening by 3.0 um at 1780)

Reading detail: sky130A.tech:4613: Metal1 > 3um spacing to unrelated m1 <
%d (met1.3b)

Deck klayout_drc: partial. Its limits: only huge edges to any edge
(separation) and huge to huge; two features both attached to huge met1
(e.g. the U-notch between two stubs) are held only to m1.2's 0.14 um

- Output: m1.3ab. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:993.

Reading detail: sky130A_mr.drc:990: m1.3ab

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: partial. Its limits: Only the gap is coded here; the PDK decks
check the complementary cases named above.

- Output: m1.3a. Source: sky130A/sections/huge_metal.drc:32.

Reading detail: Manual scope beyond the PDK halo, including exactly 3.000
um at the assumptions' inclusive HugeM minimum W and L. PDK-covered halo
pairs, huge-boundary pairs and ordinary spacing remain with the PDK decks.

Reading detail: Fixture method OwnTest.test_m1_3a in sky130A/own_test.py.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Manual scope beyond the PDK halo, including exactly 3.000
um at the assumptions' inclusive HugeM minimum W and L. PDK-covered halo
pairs, huge-boundary pairs and ordinary spacing remain with the PDK decks.

Upstream findings: sky-gap-m1-3a-halo, sky-huge-exact-threshold.

### m1.4

Entry: p038-m1_dotdash.csv:7.

> Mcon must be enclosed by Met1 by at least …(Rule exempted for cell names
> documented in rule m1.4a)

Source: p038-m1_dotdash.csv, CSV record 7.

Published figure: 0.030 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal1 overlap of local interconnect contact < %d (met1.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4605.

Reading detail: sky130A.tech:4605: Metal1 overlap of local interconnect
contact < %d (met1.4)

Deck klayout_drc: full.

- Output: 791_m1.4. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1006.

- Output: m1.4. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1010.

Reading detail: sky130A_mr.drc:1006: 791_m1.4

Reading detail: sky130A_mr.drc:1010: m1.4

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: mcon (67/44), met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's mcon tile is the cut itself (3518, no grow), so
its 0.03 um absence_illegal surround measures drawn met1. KLayout's
enclosure output is named 791_m1.4; its m1.4 is r792 (mcon must be
enclosed). KLayout's not_in_cell6 omits s8fpls_pl8, which m1.4a exempts
(irrelevant here).

Upstream findings: sky-klayout-m1-enclosure-name.

### m1.5

Entry: p038-m1_dotdash.csv:9.

> Mcon must be enclosed by Met1 on one of two adjacent sides by at least …

Source: p038-m1_dotdash.csv, CSV record 9.

Published figure: 0.060 µm.

Published flags: P, AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal1 overlap of local interconnect contact < %d in one
direction (met1.5). Source: sky130A/libs.tech/magic/sky130A.tech:4607.

Reading detail: sky130A.tech:4607: Metal1 overlap of local interconnect
contact < %d in one direction (met1.5)

Deck klayout_drc: full.

- Output: m1.5. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1056.

Reading detail: sky130A_mr.drc:1048: m1.5

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: mcon (67/44), met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's 'directional' surround is the
one-of-two-adjacent-sides rule (per corner), with the 0.03 um minimum held
by the separate absence_illegal rule, as Magic's docs require. KLayout:
projection enclosure < 0.06, then corners where two adjacent short edges
meet; guarded by 'if backend_flow = AL', an assignment that is always
true.

### m1.6

Entry: p038-m1_dotdash.csv:10.

> Min metal 1 area

Source: p038-m1_dotdash.csv, CSV record 10.

Published figure: 0.083 µm².

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal1 minimum area < %a (met1.6). Source:
sky130A/libs.tech/magic/sky130A.tech:4603.

Reading detail: sky130A.tech:4603: Metal1 minimum area < %a (met1.6)

Deck klayout_drc: full.

- Output: m1.6. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1035.

Reading detail: sky130A_mr.drc:1035: m1.6

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Both flag area < 0.083 um^2 (r796).

### m1.7

Entry: p038-m1_dotdash.csv:11.

> Min area of metal1 holes

Source: p038-m1_dotdash.csv, CSV record 11.

Published figure: 0.140 µm².

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Min area of metal1 holes > 0.14um^2 (met1.7). Source:
sky130A/libs.tech/magic/sky130A.tech:4619.

Reading detail: sky130A.tech:4619: Min area of metal1 holes > 0.14um^2
(met1.7)

Reading detail: sky130A.tech:1768: templayer m1_small_hole (close 140000
nm^2); 1771: m1_hole_empty

Deck klayout_drc: partial. Its limits: m1.holes measures a hole's whole
area; when a met1 island sits inside the hole, the empty area (r798,
met1HoleEmpty) isn't measured

- Output: m1.7. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1040.

Reading detail: sky130A_mr.drc:1037: m1.7

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's close fills empty regions under 0.14 um^2, so it
checks the empty area, which also covers the whole hole. Reading of
met1Hole vs met1HoleEmpty is inferred from the names. The close area
survives Magic's rescale to a 5 nm grid (CIFTechOutputScale multiplies
then divides it by the same factor).

Upstream findings: sky-klayout-metal-hole.

### via.1a

Entry: p039-via_dotdash.csv:2.

> Min and max L and W of via outside :drc_tag:`areaid.mt`

Source: p039-via_dotdash.csv, CSV record 2.

Published figure: 0.150 µm.

Published flags: AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: only the minimum: the via tile (cut +
0.055 per side) must be 0.26 um wide; a non-square or oversized cut is
read as a larger contact area and passes

- Output: Via1 width < %d (via.1a + 2 * via.4a). Source:
sky130A/libs.tech/magic/sky130A.tech:4630.

Reading detail: sky130A.tech:4630: Via1 width < %d (via.1a + 2 * via.4a)

Reading detail: sky130A.tech:3564: templayer m2cbase VIA1 (cut grown
0.005+0.050 = 0.055 into the via tile); sky130A.tech:3570: layer m2c
(closing 0.06 then opening 0.26 merges 2-D clusters of cuts)

Deck klayout_drc: full.

- Output: via.1a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1075.

- Output: via.1a_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1079.

- Output: via.1a_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1084.

Reading detail: sky130A_mr.drc:1075: via.1a

Reading detail: sky130A_mr.drc:1078: via.1a_a

Reading detail: sky130A_mr.drc:1084: via.1a_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: areaid.mt (81/10), via (68/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout: non_rectangles (r800), width < 0.15 (r801), edges
longer than 0.15 (r802).

### via.2

Entry: p039-via_dotdash.csv:4.

> Spacing of via to via

Source: p039-via_dotdash.csv, CSV record 4.

Published figure: 0.170 µm.

Published flags: AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: cuts closer than 0.17 um in a 2-D
cluster (2x2 or more) merge into one contact area, and cuts 0.11 um apart
or closer merge even in a row; neither is measured. Rows and diagonal
neighbours are (diagonals at least as strictly)

- Output: Via1 spacing < %d (via.2 - 2 * via.4a). Source:
sky130A/libs.tech/magic/sky130A.tech:4631.

Reading detail: sky130A.tech:4631: Via1 spacing < %d (via.2 - 2 * via.4a)

Reading detail: sky130A.tech:3564: templayer m2cbase VIA1 (cut grown
0.005+0.050 = 0.055 into the via tile); sky130A.tech:3570: layer m2c
(closing 0.06 then opening 0.26 merges 2-D clusters of cuts)

Deck klayout_drc: full.

- Output: via.2. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1089.

Reading detail: sky130A_mr.drc:1089: via.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic medium on its own (traced through cifinput's
closing/opening); KLayout's euclidean space at 0.17 um holds the rule.

### via.3

Entry: p039-via_dotdash.csv:5.

> Only min. square vias are allowed except die seal ring where vias are
> (Via CD)*L

Source: p039-via_dotdash.csv, CSV record 5.

Published figure: 0.2*L .

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: doesn't check that a via is square or
minimum size, only its minimum width

- Output: Via1 width < %d (via.1a + 2 * via.4a). Source:
sky130A/libs.tech/magic/sky130A.tech:4630.

Reading detail: sky130A.tech:4630: Via1 width < %d (via.1a + 2 * via.4a)

Reading detail: sky130A.tech:3564: templayer m2cbase VIA1 (cut grown
0.005+0.050 = 0.055 into the via tile); sky130A.tech:3570: layer m2c
(closing 0.06 then opening 0.26 merges 2-D clusters of cuts)

Deck klayout_drc: full.

- Output: via.1a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1075.

- Output: via.1a_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1079.

- Output: via.1a_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1084.

Reading detail: sky130A_mr.drc:1075: via.1a

Reading detail: sky130A_mr.drc:1078: via.1a_a

Reading detail: sky130A_mr.drc:1084: via.1a_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.4a

Entry: p039-via_dotdash.csv:6.

> 0.150 µm Via must be enclosed by Met1 by at least …

Source: p039-via_dotdash.csv, CSV record 6.

Published figure: 0.055 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: the 0.055 um is built into the via
tile and never measured: a short side shows only through the directional
rule's corner check, which catches it for rectangular met1 but not, e.g.,
a notch in met1 reaching inside the tile; a via with no met1 is flagged
under via.5a's message

- Output: Metal1 overlap of Via1 < %d in one direction (via.5a - via.4a).
Source: sky130A/libs.tech/magic/sky130A.tech:4632.

Reading detail: sky130A.tech:3564: templayer m2cbase VIA1 (cut grown
0.005+0.050 = 0.055 into the via tile); sky130A.tech:3570: layer m2c
(closing 0.06 then opening 0.26 merges 2-D clusters of cuts)

Reading detail: sky130A.tech:4632: Metal1 overlap of Via1 < %d in one
direction (via.5a - via.4a)

Deck klayout_drc: full.

- Output: via.4a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1112.

- Output: via.4a_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1117.

Reading detail: sky130A_mr.drc:1109: via.4a

Reading detail: sky130A_mr.drc:1113: via.4a_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met1 (68/20), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout checks enclosure only of vias exactly 0.15 um wide
(rectVIA.drc(width == 0.15), which yields their edges); others are flagged
by via.1a. Magic's part status is medium-confidence (contact model).

### via.5a

Entry: p039-via_dotdash.csv:9.

> 0.150 µm Via must be enclosed by Met1 on one of two adjacent sides by at
> least …

Source: p039-via_dotdash.csv, CSV record 9.

Published figure: 0.085 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal1 overlap of Via1 < %d in one direction (via.5a - via.4a).
Source: sky130A/libs.tech/magic/sky130A.tech:4632.

Reading detail: sky130A.tech:4632: Metal1 overlap of Via1 < %d in one
direction (via.5a - via.4a)

Deck klayout_drc: full.

- Output: via.5a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1127.

Reading detail: sky130A_mr.drc:1119: via.5a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met1 (68/20), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic: 0.03 um beyond the 0.055 um tile, per corner =
0.085 um; assumes drawn met1 fills the tile. KLayout: projection enclosure
< 0.085 then adjacent-edge corners (its variable is misleadingly named
via2_interact).

### m2.1

Entry: p040-m2_dotdash.csv:3.

> Width of metal 2

Source: p040-m2_dotdash.csv, CSV record 3.

Published figure: 0.140 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal2 width < %d (met2.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4644.

Reading detail: sky130A.tech:4644: Metal2 width < %d (met2.1)

Deck klayout_drc: full.

- Output: m2.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1137.

Reading detail: sky130A_mr.drc:1137: m2.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m2.2

Entry: p040-m2_dotdash.csv:4.

> Spacing of metal 2 to metal 2

Source: p040-m2_dotdash.csv, CSV record 4.

Published figure: 0.140 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal2 spacing < %d (met2.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4645.

Reading detail: sky130A.tech:4645: Metal2 spacing < %d (met2.2)

Deck klayout_drc: full.

- Output: m2.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1144.

Reading detail: sky130A_mr.drc:1144: m2.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: As m1.2: KLayout's 0.14 um covers non-huge edges; huge
edges are held to 0.28 um.

### m2.3a

Entry: p040-m2_dotdash.csv:5.

> Min. spacing of features attached to or extending from huge_met2 for a
> distance of up to 0.280 µm to metal2 (rule not checked over non-huge
> met2 features)

Source: p040-m2_dotdash.csv, CSV record 5.

Published figure: 0.280 µm.

Evidence: source reading, medium confidence; followed up. Rule fixtures
are referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Manual scope beyond the PDK halo, including
exactly 3.000 um at the assumptions' inclusive HugeM minimum W and L.
PDK-covered halo pairs, huge-boundary pairs and ordinary spacing remain
with the PDK decks.

Fixture references: sky130A/own_test.py.

Deck magic_drc: partial. Its limits: checks spacing only among met2 within
0.28 um of huge met2 (as r820); met2 0.28 um or more from the huge metal
but closer than 0.28 um to an attached feature is outside the halo

- Output: Metal2 > 3um spacing to unrelated m2 < %d (met2.3b). Source:
sky130A/libs.tech/magic/sky130A.tech:4651.

- Output: Spacing of metal2 features attached to and within 0.28um of
large metal2 < %d (met2.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4660.

Reading detail: sky130A.tech:4660: Spacing of metal2 features attached to
and within 0.28um of large metal2 < %d (met2.3a)

Reading detail: sky130A.tech:1793: templayer m2_large_halo (m2_huge grown
0.28, minus m2_huge, and allm2; m2_huge at 1789)

Reading detail: sky130A.tech:4651: Metal2 > 3um spacing to unrelated m2 <
%d (met2.3b)

Deck klayout_drc: partial. Its limits: only huge edges to any edge and
huge to huge; spacing between features attached to huge met2 is held only
to m2.2's 0.14 um

- Output: m2.3ab. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1152.

Reading detail: sky130A_mr.drc:1149: m2.3ab

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: partial. Its limits: Only the gap is coded here; the PDK decks
check the complementary cases named above.

- Output: m2.3a. Source: sky130A/sections/huge_metal.drc:34.

Reading detail: Manual scope beyond the PDK halo, including exactly 3.000
um at the assumptions' inclusive HugeM minimum W and L. PDK-covered halo
pairs, huge-boundary pairs and ordinary spacing remain with the PDK decks.

Reading detail: Fixture method OwnTest.test_m2_3a in sky130A/own_test.py.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Manual scope beyond the PDK halo, including exactly 3.000
um at the assumptions' inclusive HugeM minimum W and L. PDK-covered halo
pairs, huge-boundary pairs and ordinary spacing remain with the PDK decks.

Upstream findings: sky-gap-m2-3a-halo, sky-huge-exact-threshold.

### m2.4

Entry: p040-m2_dotdash.csv:8.

> Via must be enclosed by Met2 by at least …

Source: p040-m2_dotdash.csv, CSV record 8.

Published figure: 0.055 µm.

Published flags: P, AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: the 0.055 um is built into the via
tile (same tile on the met2 plane) and never measured; caught only through
the directional rule's corner check

- Output: Metal2 overlap of Via1 < %d in one direction (met2.5 - met2.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4634.

Reading detail: sky130A.tech:3564: templayer m2cbase VIA1 (cut grown
0.005+0.050 = 0.055 into the via tile); sky130A.tech:3570: layer m2c
(closing 0.06 then opening 0.26 merges 2-D clusters of cuts)

Reading detail: sky130A.tech:4634: Metal2 overlap of Via1 < %d in one
direction (met2.5 - met2.4)

Deck klayout_drc: full.

- Output: m2.4. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1166.

- Output: m2.4_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1170.

Reading detail: sky130A_mr.drc:1166: m2.4

Reading detail: sky130A_mr.drc:1170: m2.4_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met2 (69/20), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's via_outside_periphery is via.not(areaid_ce),
i.e. the periphery vias, despite its name.

### m2.5

Entry: p040-m2_dotdash.csv:9.

> Via must be enclosed by Met2 on one of two adjacent sides by at least …

Source: p040-m2_dotdash.csv, CSV record 9.

Published figure: 0.085 µm.

Published flags: AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal2 overlap of Via1 < %d in one direction (met2.5 - met2.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4634.

Reading detail: sky130A.tech:4634: Metal2 overlap of Via1 < %d in one
direction (met2.5 - met2.4)

Deck klayout_drc: full.

- Output: m2.5. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1183.

Reading detail: sky130A_mr.drc:1178: m2.5

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met2 (69/20), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic: 0.03 um beyond the 0.055 um tile = 0.085 um, per
corner.

### m2.6

Entry: p040-m2_dotdash.csv:10.

> Min metal2 area

Source: p040-m2_dotdash.csv, CSV record 10.

Published figure: 0.0676 µm².

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal2 minimum area < %a (met2.6). Source:
sky130A/libs.tech/magic/sky130A.tech:4646.

Reading detail: sky130A.tech:4646: Metal2 minimum area < %a (met2.6)

Deck klayout_drc: full.

- Output: m2.6. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1154.

Reading detail: sky130A_mr.drc:1154: m2.6

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Both at 0.0676 um^2.

### m2.7

Entry: p040-m2_dotdash.csv:11.

> Min area of metal2 holes

Source: p040-m2_dotdash.csv, CSV record 11.

Published figure: 0.140 µm².

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Min area of metal2 holes > 0.14um^2 (met2.7). Source:
sky130A/libs.tech/magic/sky130A.tech:4657.

Reading detail: sky130A.tech:4657: Min area of metal2 holes > 0.14um^2
(met2.7)

Reading detail: sky130A.tech:1774: templayer m2_small_hole (close 140000
nm^2); 1777: m2_hole_empty

Deck klayout_drc: partial. Its limits: measures a hole's whole area; the
empty area around a met2 island inside a hole (r826, met2HoleEmpty) isn't
measured

- Output: m2.7. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1158.

Reading detail: sky130A_mr.drc:1155: m2.7

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: As m1.7.

Upstream findings: sky-klayout-metal-hole.

### via2.1a

Entry: p041-via2_dotdash.csv:3.

> Min and max L and W of via2 (except for rule via2.1b/1c/1d/1e/1f)

Source: p041-via2_dotdash.csv, CSV record 3.

Published figure: 0.200 µm.

Published flags: AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: only the minimum: the tile (cut +
0.04 per side) must be 0.28 um wide; non-square or oversized cuts pass as
contact areas

- Output: via2 width < %d (via2.1a + 2 * via2.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4668.

Reading detail: sky130A.tech:4668: via2 width < %d (via2.1a + 2 * via2.4)

Reading detail: sky130A.tech:3591: templayer m3cbase VIA2 (cut grown 0.04
into the via2 tile); sky130A.tech:3594: layer m3c (closing 0.12 then
opening 0.28 merges 2-D clusters of cuts)

Deck klayout_drc: full.

- Output: via2.1a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1201.

- Output: via2.1a_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1205.

- Output: via2.1a_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1212.

Reading detail: sky130A_mr.drc:1201: via2.1a

Reading detail: sky130A_mr.drc:1205: via2.1a_a

Reading detail: sky130A_mr.drc:1209: via2.1a_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: areaid.mt (81/10), via2 (69/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout: non_rectangles (r848), width < 0.2 (r849), edges
of 0.201 um or longer (r850).

### via2.2

Entry: p041-via2_dotdash.csv:9.

> Spacing of via2 to via2

Source: p041-via2_dotdash.csv, CSV record 9.

Published figure: 0.200 µm.

Published flags: AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: via2s closer than 0.2 um in a 2-D
cluster merge into one contact area, and cuts 0.08 um apart or closer
merge even in a row; neither is measured

- Output: via2 spacing < %d (via2.2 - 2 * via2.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4670.

Reading detail: sky130A.tech:4670: via2 spacing < %d (via2.2 - 2 * via2.4)

Reading detail: sky130A.tech:3591: templayer m3cbase VIA2 (cut grown 0.04
into the via2 tile); sky130A.tech:3594: layer m3c (closing 0.12 then
opening 0.28 merges 2-D clusters of cuts)

Deck klayout_drc: full.

- Output: via2.2. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1213.

Reading detail: sky130A_mr.drc:1213: via2.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's status medium on its own.

### via2.3

Entry: p041-via2_dotdash.csv:10.

> Only min. square via2s are allowed except die seal ring where via2s are
> (Via2 CD)*L

Source: p041-via2_dotdash.csv, CSV record 10.

Published figure: 0.2*L .

Published flags: AL.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: doesn't check that a via2 is square
or minimum size

- Output: via2 width < %d (via2.1a + 2 * via2.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4668.

Reading detail: sky130A.tech:4668: via2 width < %d (via2.1a + 2 * via2.4)

Reading detail: sky130A.tech:3591: templayer m3cbase VIA2 (cut grown 0.04
into the via2 tile); sky130A.tech:3594: layer m3c (closing 0.12 then
opening 0.28 merges 2-D clusters of cuts)

Deck klayout_drc: full.

- Output: via2.1a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1201.

- Output: via2.1a_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1205.

- Output: via2.1a_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1212.

Reading detail: sky130A_mr.drc:1201: via2.1a

Reading detail: sky130A_mr.drc:1205: via2.1a_a

Reading detail: sky130A_mr.drc:1209: via2.1a_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's via2.3/_a/_b (1218-1231, ring via2s) run only
under 'if SEAL', off; not needed.

### via2.4

Entry: p041-via2_dotdash.csv:11.

> Via2 must be enclosed by Met2 by at least …

Source: p041-via2_dotdash.csv, CSV record 11.

Published figure: 0.040 µm.

Published flags: AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: the 0.04 um is built into the via2
tile and never measured; caught only through the directional rule's corner
check

- Output: Metal2 overlap of via2 < %d in one direction (via2.4a - via2.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4672.

Reading detail: sky130A.tech:3591: templayer m3cbase VIA2 (cut grown 0.04
into the via2 tile); sky130A.tech:3594: layer m3c (closing 0.12 then
opening 0.28 merges 2-D clusters of cuts)

Reading detail: sky130A.tech:4672: Metal2 overlap of via2 < %d in one
direction (via2.4a - via2.4)

Deck klayout_drc: full.

- Output: via2.4. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1233.

- Output: via2.4_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1237.

Reading detail: sky130A_mr.drc:1233: via2.4

Reading detail: sky130A_mr.drc:1237: via2.4_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met2 (69/20), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.5

Entry: p041-via2_dotdash.csv:13.

> Via2 must be enclosed by Met2 on one of two adjacent sides by at least …

Source: p041-via2_dotdash.csv, CSV record 13.

Published figure: 0.085 µm.

Published flags: AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal2 overlap of via2 < %d in one direction (via2.4a - via2.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4672.

Reading detail: sky130A.tech:4672: Metal2 overlap of via2 < %d in one
direction (via2.4a - via2.4)

Deck klayout_drc: full.

- Output: via2.5. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1244.

Reading detail: sky130A_mr.drc:1239: via2.5

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met2 (69/20), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Both messages misname it: Magic's cites via2.4a (the 1.5
um areaid.mt via2 rule; its 0.045 um is via2.5 - via2.4), KLayout's says
'm3 enclosure' while it checks met2. Magic: 0.045 beyond the 0.04 um tile
= 0.085 um, per corner.

Upstream findings: sky-magic-via2-name, sky-klayout-via2-description.

### m3.1

Entry: p042-m3_dotdash.csv:3.

> Width of metal 3

Source: p042-m3_dotdash.csv, CSV record 3.

Published figure: 0.300 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal3 width < %d (met3.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4682.

Reading detail: sky130A.tech:4682: Metal3 width < %d (met3.1)

Deck klayout_drc: full.

- Output: m3.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1253.

Reading detail: sky130A_mr.drc:1253: m3.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m3.2

Entry: p042-m3_dotdash.csv:4.

> Spacing of metal 3 to metal 3

Source: p042-m3_dotdash.csv, CSV record 4.

Published figure: 0.300 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal3 spacing < %d (met3.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4683.

Reading detail: sky130A.tech:4683: Metal3 spacing < %d (met3.2)

Deck klayout_drc: full.

- Output: m3.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1259.

- Output: m3.3cd. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1267.

Reading detail: sky130A_mr.drc:1259: m3.2 (edges not on huge met3)

Reading detail: sky130A_mr.drc:1267: m3.3cd (pairs with a huge-met3 edge,
at 0.4)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout splits met3 edges into huge and non-huge; every
pair is checked at 0.3 or, with a huge edge, 0.4.

### m3.3c

Entry: p042-m3_dotdash.csv:7.

> Min. spacing of features attached to or extending from huge_met3 for a
> distance of up to 0.400 µm to metal3 (rule not checked over non-huge
> met3 features)

Source: p042-m3_dotdash.csv, CSV record 7.

Published figure: 0.400 µm.

Evidence: source reading, medium confidence; followed up. Rule fixtures
are referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Manual scope beyond the PDK halo, including
exactly 3.000 um at the assumptions' inclusive HugeM minimum W and L.
PDK-covered halo pairs, huge-boundary pairs and ordinary spacing remain
with the PDK decks.

Fixture references: sky130A/own_test.py.

Deck magic_drc: partial. Its limits: checks the halo (met3 within 0.4 um
of huge met3) only against itself, as errors.csv r866 describes ('huge
met3+nearby met3'); an attached feature's first 0.4 um against met3 that
lies farther than 0.4 um from the huge shape (diagonal cases) is held only
at m3.2's 0.3

- Output: Spacing of metal3 features attached to and within 0.40um of
large metal3 < %d (met3.3c). Source:
sky130A/libs.tech/magic/sky130A.tech:4694.

Reading detail: sky130A.tech:4694: Spacing of metal3 features attached to
and within 0.40um of large metal3 < %d (met3.3c)

Reading detail: sky130A.tech:1802: templayer m3_large_halo = met3 within
0.4 um of m3_huge (1798: met3 opened by 1.5 um), less m3_huge

Deck klayout_drc: partial. Its limits: checks at 0.4 only edges that lie
on the huge shape; attached features are non-huge edges, checked at m3.2's
0.3 (two arms of a huge plate 0.35 um apart pass)

- Output: m3.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1259.

- Output: m3.3cd. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1267.

Reading detail: sky130A_mr.drc:1255: huge_m3 = met3 opened by 1.5 um

Reading detail: sky130A_mr.drc:1267: m3.3cd

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: partial. Its limits: Only the gap is coded here; the PDK decks
check the complementary cases named above.

- Output: m3.3c. Source: sky130A/sections/huge_metal.drc:36.

Reading detail: Manual scope beyond the PDK halo, including exactly 3.000
um at the assumptions' inclusive HugeM minimum W and L. PDK-covered halo
pairs, huge-boundary pairs and ordinary spacing remain with the PDK decks.

Reading detail: Fixture method OwnTest.test_m3_3c in sky130A/own_test.py.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Manual scope beyond the PDK halo, including exactly 3.000
um at the assumptions' inclusive HugeM minimum W and L. PDK-covered halo
pairs, huge-boundary pairs and ordinary spacing remain with the PDK decks.

Upstream findings: sky-gap-m3-3c-halo, sky-huge-exact-threshold.

### m3.4

Entry: p042-m3_dotdash.csv:9.

> Via2 must be enclosed by Met3 by at least …

Source: p042-m3_dotdash.csv, CSV record 9.

Published figure: 0.065 µm.

Published flags: AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal3 overlap of via2 < %d (met3.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4674.

Reading detail: sky130A.tech:4674: Metal3 overlap of via2 < %d (met3.4)

Reading detail: sky130A.tech:3591: via2 tile = cut grown by 0.04 (0.04 +
0.025 = 0.065)

Deck klayout_drc: full.

- Output: m3.4. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1275.

- Output: m3.4_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1279.

Reading detail: sky130A_mr.drc:1275: m3.4

Reading detail: sky130A_mr.drc:1279: m3.4_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met3 (70/20), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's rule is absence_illegal, so via2 without met3 is
flagged. KLayout's code sits under 'if backend_flow = AL', an assignment
that is always true (harmless here).

### m3.6

Entry: p042-m3_dotdash.csv:12.

> Min area of metal3

Source: p042-m3_dotdash.csv, CSV record 12.

Published figure: 0.240 µm².

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal3 minimum area < %a (met3.6). Source:
sky130A/libs.tech/magic/sky130A.tech:4684.

Reading detail: sky130A.tech:4684: Metal3 minimum area < %a (met3.6)

Deck klayout_drc: full.

- Output: m3.6. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1281.

Reading detail: sky130A_mr.drc:1281: m3.6

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via3.1

Entry: p042-via3_dotdash.csv:2.

> Min and max L and W of via3 (except for rule via3.1a)

Source: p042-via3_dotdash.csv, CSV record 2.

Published figure: 0.200 µm.

Published flags: AL.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's part rests on its cifinput contact model; KLayout's
checks are direct

Deck magic_drc: partial. Its limits: min size only, on the tile (cut + 2 x
0.06 >= 0.32), and only for cuts the cifinput doesn't merge into an array
tile; no max size and no rectangle check, since Magic redraws the cuts

- Output: via3 width < %d (via3.1 + 2 * via3.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4703.

- Output: MiM cap contact width < %d (via3.1 + 2 * via3.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4908.

Reading detail: sky130A.tech:4703: via3 width < %d (via3.1 + 2 * via3.4)

Reading detail: sky130A.tech:4908: MiM cap contact width < %d (via3.1 + 2
* via3.4)

Reading detail: sky130A.tech:3616: via3 tile = cut grown by 0.06; arrays
merged (3620)

Deck klayout_drc: full.

- Output: via3.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1299.

- Output: via3.1_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1303.

- Output: via3.1_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1310.

Reading detail: sky130A_mr.drc:1299: via3.1

Reading detail: sky130A_mr.drc:1303: via3.1_a

Reading detail: sky130A_mr.drc:1310: via3.1_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic reads a via cut as a contact tile: the cut grown by
0.06 um, then cuts whose grown tiles come within 0.08 um are merged and
kept merged where the result is at least two tiles wide (2x2 arrays and
up); the tile is metal on both planes and Magic redraws the cuts itself.
KLayout's checks match errors.csv r867-r869 (rectangular, 0.2 min, 0.2
max).

### via3.2

Entry: p042-via3_dotdash.csv:4.

> Spacing of via3 to via3

Source: p042-via3_dotdash.csv, CSV record 4.

Published figure: 0.200 µm.

Published flags: AL.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's part rests on its cifinput contact model; KLayout's
check is direct

Deck magic_drc: partial. Its limits: on the tiles (0.08 = 0.2 - 2 x 0.06):
cuts 0.12 um apart or closer merge when grown, and cuts in 2x2 or larger
arrays merge in the cifinput closing, so their spacing isn't seen; on capm
the mimcc closing merges every gap under 0.08, so 4909 can never fire

- Output: via3 spacing < %d (via3.2 - 2 * via3.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4704.

- Output: MiM cap contact spacing < %d (via3.2 - 2 * via3.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4909.

Reading detail: sky130A.tech:4704: via3 spacing < %d (via3.2 - 2 * via3.4)

Reading detail: sky130A.tech:4909: MiM cap contact spacing < %d (via3.2 -
2 * via3.4)

Reading detail: sky130A.tech:3620: via3 cifinput (grow 40 shrink 40 shrink
160 grow 160 or via3base)

Reading detail: sky130A.tech:3544: mimcc cifinput (grow 60 grow 40 shrink
40)

Deck klayout_drc: full.

- Output: via3.2. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1312.

Reading detail: sky130A_mr.drc:1312: via3.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: sky-magic-mim-via-space.

### via3.3

Entry: p042-via3_dotdash.csv:5.

> Only min. square via3s are allowed except die seal ring where via3s are
> (Via3 CD)*L

Source: p042-via3_dotdash.csv, CSV record 5.

Published figure: 0.2*L .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: min size only; no square or max-size
check

- Output: via3 width < %d (via3.1 + 2 * via3.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4703.

Reading detail: sky130A.tech:4703: via3 width < %d (via3.1 + 2 * via3.4)

Deck klayout_drc: full.

- Output: via3.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1299.

- Output: via3.1_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1303.

- Output: via3.1_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1310.

Reading detail: sky130A_mr.drc:1299: via3.1

Reading detail: sky130A_mr.drc:1303: via3.1_a

Reading detail: sky130A_mr.drc:1310: via3.1_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r872-r874 check only ring-shaped via3 in the
seal ring. KLayout has no via3 ring checks even under SEAL (it has them
for via2 and via4); with seal=false a ring-shaped via3 is flagged as
non-rectangular by via3.1.

### via3.4

Entry: p042-via3_dotdash.csv:6.

> Via3 must be enclosed by Met3 by at least …

Source: p042-via3_dotdash.csv, CSV record 6.

Published figure: 0.060 µm.

Published flags: AL.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's part rests on its contact model and on drcSurround's
directional semantics (magic DRCtech.c)

Deck magic_drc: partial. Its limits: no rule of its own: the via3 tile
counts as met3, so met3 short of 0.06 on one side (even a cut overhanging
met3's edge) passes when both neighbouring sides reach via3.5's 0.09; only
met3 short on two adjacent sides is flagged. Via3 on capm: capm.4 + capm.3
give 0.28

- Output: Metal3 overlap of via3 in one direction < %d (via3.5 - via3.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4705.

- Output: MiM cap must surround MiM cap contact by %d (capm.4 - via3.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4895.

- Output: Metal3 must surround MiM cap by %d (capm.3). Source:
sky130A/libs.tech/magic/sky130A.tech:4899.

Reading detail: sky130A.tech:4705: Metal3 overlap of via3 in one direction
< %d (via3.5 - via3.4)

Reading detail: sky130A.tech:3616: via3 tile = cut grown by 0.06, itself
met3 to Magic

Reading detail: sky130A.tech:4895: MiM cap must surround MiM cap contact
by %d (capm.4 - via3.4)

Reading detail: sky130A.tech:4899: Metal3 must surround MiM cap by %d
(capm.3)

Deck klayout_drc: full.

- Output: via3.4. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1316.

- Output: via3.4_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1320.

Reading detail: sky130A_mr.drc:1316: via3.4

Reading detail: sky130A_mr.drc:1320: via3.4_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met3 (70/20), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's checks match errors.csv r875 and r876.

### via3.5

Entry: p042-via3_dotdash.csv:7.

> Via3 must be enclosed by Met3 on one of two adjacent sides by at least …

Source: p042-via3_dotdash.csv, CSV record 7.

Published figure: 0.090 µm.

Published flags: AL.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's directional rule read from DRCtech.c (a side short of
0.03 beyond the 0.06 tile requires 0.03 on the adjacent side)

Deck magic_drc: full.

- Output: Metal3 overlap of via3 in one direction < %d (via3.5 - via3.4).
Source: sky130A/libs.tech/magic/sky130A.tech:4705.

Reading detail: sky130A.tech:4705: Metal3 overlap of via3 in one direction
< %d (via3.5 - via3.4)

Deck klayout_drc: full.

- Output: via3.5. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1330.

Reading detail: sky130A_mr.drc:1331: via3.5

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met3 (70/20), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Via3 on capm has no Magic met3 rule, but met3 encloses it
by >= 0.28 through capm.4 (4895) and capm.3 (4899).

### m4.1

Entry: p044-m4_dotdash.csv:3.

> Min width of met4

Source: p044-m4_dotdash.csv, CSV record 3.

Published figure: 0.300 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal4 width < %d (met4.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4718.

Reading detail: sky130A.tech:4718: Metal4 width < %d (met4.1)

Deck klayout_drc: full.

- Output: m4.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1339.

Reading detail: sky130A_mr.drc:1339: m4.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m4.2

Entry: p044-m4_dotdash.csv:4.

> Min spacing between two met4

Source: p044-m4_dotdash.csv, CSV record 4.

Published figure: 0.300 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal4 spacing < %d (met4.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4719.

Reading detail: sky130A.tech:4719: Metal4 spacing < %d (met4.2)

Deck klayout_drc: full.

- Output: m4.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1345.

- Output: m4.5ab. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1355.

Reading detail: sky130A_mr.drc:1345: m4.2 (edges not on huge met4)

Reading detail: sky130A_mr.drc:1355: m4.5ab (pairs with a huge-met4 edge,
at 0.4)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m4.3

Entry: p044-m4_dotdash.csv:5.

> via3 must be enclosed by met4 by atleast

Source: p044-m4_dotdash.csv, CSV record 5.

Published figure: 0.065 µm.

Published flags: AL.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's part rests on its contact model and directional
semantics

Deck magic_drc: partial. Its limits: full for via3 off capm
(absence_illegal, 0.06 tile + 0.005); via3 on capm (the MiM top-plate
contacts) gets only a directional rule: 0.065 on one of each two adjacent
sides, the others pass down to no enclosure

- Output: Metal4 overlap of via3 < %d (met4.3 - via3.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4707.

- Output: Metal4 overlap of MiM cap contact in one direction < %d (met4.3
- via3.4). Source: sky130A/libs.tech/magic/sky130A.tech:4910.

Reading detail: sky130A.tech:4707: Metal4 overlap of via3 < %d (met4.3 -
via3.4)

Reading detail: sky130A.tech:4910: Metal4 overlap of MiM cap contact in
one direction < %d (met4.3 - via3.4)

Deck klayout_drc: full.

- Output: m4.3. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1363.

- Output: m4.3_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1367.

Reading detail: sky130A_mr.drc:1363: m4.3

Reading detail: sky130A_mr.drc:1367: m4.3_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met4 (71/20), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's checks match errors.csv r880 and r881.

### m4.4a

Entry: p044-m4_dotdash.csv:7.

> Min area of met4

Source: p044-m4_dotdash.csv, CSV record 7.

Published figure: 0.240 µm².

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal4 minimum area < %a (met4.4a). Source:
sky130A/libs.tech/magic/sky130A.tech:4720.

Reading detail: sky130A.tech:4720: Metal4 minimum area < %a (met4.4a)

Deck klayout_drc: full.

- Output: m4.4a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1350.

Reading detail: sky130A_mr.drc:1350: m4.4a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m4.5a

Entry: p044-m4_dotdash.csv:8.

> Min. spacing of features attached to or extending from huge_met4 for a
> distance of up to 0.400 µm to metal4 (rule not checked over non-huge
> met4 features)

Source: p044-m4_dotdash.csv, CSV record 8.

Published figure: 0.400 µm.

Evidence: source reading, medium confidence; followed up. Rule fixtures
are referenced below.

Confidence: Source reading with breaking, meeting and context fixtures
through all configured decks. Manual scope beyond the PDK halo, including
exactly 3.000 um at the assumptions' inclusive HugeM minimum W and L.
PDK-covered halo pairs, huge-boundary pairs and ordinary spacing remain
with the PDK decks.

Fixture references: sky130A/own_test.py.

Deck magic_drc: partial. Its limits: checks the halo only against itself,
as errors.csv r884 describes; an attached feature's first 0.4 um against
met4 farther than 0.4 um from the huge shape is held only at m4.2's 0.3

- Output: Spacing of metal4 features attached to and within 0.40um of
large metal4 < %d (met4.5a). Source:
sky130A/libs.tech/magic/sky130A.tech:4730.

Reading detail: sky130A.tech:4730: Spacing of metal4 features attached to
and within 0.40um of large metal4 < %d (met4.5a)

Reading detail: sky130A.tech:1811: templayer m4_large_halo = met4 within
0.4 um of m4_huge (1807: met4 opened by 1.5 um), less m4_huge

Deck klayout_drc: partial. Its limits: checks at 0.4 only edges that lie
on the huge shape; attached features are checked at m4.2's 0.3

- Output: m4.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1345.

- Output: m4.5ab. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1355.

Reading detail: sky130A_mr.drc:1341: huge_m4 = met4 opened by 1.5 um

Reading detail: sky130A_mr.drc:1355: m4.5ab

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: partial. Its limits: Only the gap is coded here; the PDK decks
check the complementary cases named above.

- Output: m4.5a. Source: sky130A/sections/huge_metal.drc:38.

Reading detail: Manual scope beyond the PDK halo, including exactly 3.000
um at the assumptions' inclusive HugeM minimum W and L. PDK-covered halo
pairs, huge-boundary pairs and ordinary spacing remain with the PDK decks.

Reading detail: Fixture method OwnTest.test_m4_5a in sky130A/own_test.py.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Manual scope beyond the PDK halo, including exactly 3.000
um at the assumptions' inclusive HugeM minimum W and L. PDK-covered halo
pairs, huge-boundary pairs and ordinary spacing remain with the PDK decks.

Upstream findings: sky-gap-m4-5a-halo, sky-huge-exact-threshold.

### m5.1

Entry: p044-m5_dotdash.csv:2.

> Min width of met5

Source: p044-m5_dotdash.csv, CSV record 2.

Published figure: 1.600 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal5 width < %d (met5.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4749.

Reading detail: sky130A.tech:4749: Metal5 width < %d (met5.1)

Deck klayout_drc: full.

- Output: m5.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1427.

Reading detail: sky130A_mr.drc:1427: m5.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met5 (72/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m5.2

Entry: p044-m5_dotdash.csv:3.

> Min spacing between two met5

Source: p044-m5_dotdash.csv, CSV record 3.

Published figure: 1.600 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal5 spacing < %d (met5.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4750.

Reading detail: sky130A.tech:4750: Metal5 spacing < %d (met5.2)

Deck klayout_drc: full.

- Output: m5.2. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1429.

Reading detail: sky130A_mr.drc:1429: m5.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met5 (72/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m5.3

Entry: p044-m5_dotdash.csv:4.

> via4 must be enclosed by met5 by atleast

Source: p044-m5_dotdash.csv, CSV record 4.

Published figure: 0.310 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal5 overlap of via4 < %d (met5.3 - via4.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4740.

Reading detail: sky130A.tech:4740: Metal5 overlap of via4 < %d (met5.3 -
via4.4)

Reading detail: sky130A.tech:3655: via4 tile = cut grown by 0.19 (0.19 +
0.12 = 0.31)

Deck klayout_drc: full.

- Output: m5.3. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1431.

- Output: m5.3_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1435.

Reading detail: sky130A_mr.drc:1431: m5.3

Reading detail: sky130A_mr.drc:1435: m5.3_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met5 (72/20), via4 (71/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's rule is absence_illegal, so via4 without met5 is
flagged.

### m5.4

Entry: p044-m5_dotdash.csv:5.

> Min area of met5 (For all flows except SKY130PIR*/SKY130PF*, the rule is
> exempted for probe pads which are exactly 1.42um by 1.42um)

Source: p044-m5_dotdash.csv, CSV record 5.

Published figure: 4.000 µm².

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: full.

- Output: Metal5 minimum area < %a (met5.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4751.

Reading detail: sky130A.tech:4751: Metal5 minimum area < %a (met5.4)

Deck klayout_drc: full.

- Output: m5.4. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1442.

Reading detail: sky130A_mr.drc:1442: m5.4

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met5 (72/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Neither deck exempts 1.42 um probe pads (stricter: such a
pad, 2.02 um2, fails both). KLayout also flags met5 holes under 0.14 um2
as m5.7 (1446), which has no rule in the manual's met5 table.

### via4.1

Entry: p044-via4_dotdash.csv:2.

> Min and max L and W of via4

Source: p044-via4_dotdash.csv, CSV record 2.

Published figure: 0.800 µm.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's part rests on its cifinput contact model; KLayout's
checks are direct

Deck magic_drc: partial. Its limits: min size only, on the tile (cut + 2 x
0.19 >= 1.18), and only for cuts the cifinput doesn't merge; no max size
and no rectangle check

- Output: via4 width < %d (via4.1 + 2 * via4.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4738.

Reading detail: sky130A.tech:4738: via4 width < %d (via4.1 + 2 * via4.4)

Reading detail: sky130A.tech:3655: via4 tile = cut grown by 0.19; arrays
merged (3659)

Deck klayout_drc: full.

- Output: via4.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1385.

- Output: via4.1_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1389.

- Output: via4.1_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1393.

Reading detail: sky130A_mr.drc:1385: via4.1

Reading detail: sky130A_mr.drc:1389: via4.1_a

Reading detail: sky130A_mr.drc:1394: via4.1_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via4 (71/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic reads a via cut as a contact tile: the cut grown by
0.19 um, then cuts whose grown tiles come within 0.42 um are merged and
kept merged where the result is at least two tiles wide (2x2 arrays and
up); the tile is metal on both planes and Magic redraws the cuts itself.
KLayout's checks match errors.csv r885-r887.

### via4.2

Entry: p044-via4_dotdash.csv:3.

> Spacing of via4 to via4

Source: p044-via4_dotdash.csv, CSV record 3.

Published figure: 0.800 µm.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's part rests on its cifinput contact model; KLayout's
check is direct

Deck magic_drc: partial. Its limits: on the tiles (0.42 = 0.8 - 2 x 0.19):
cuts 0.38 um apart or closer merge when grown, and cuts in 2x2 or larger
arrays merge in the cifinput closing, so their spacing isn't seen

- Output: via4 spacing < %d (via4.2 - 2 * via4.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4739.

Reading detail: sky130A.tech:4739: via4 spacing < %d (via4.2 - 2 * via4.4)

Reading detail: sky130A.tech:3659: via4 cifinput (grow 210 shrink 210
shrink 590 grow 590 or via4base)

Deck klayout_drc: full.

- Output: via4.2. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1401.

Reading detail: sky130A_mr.drc:1401: via4.2

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via4 (71/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via4.3

Entry: p044-via4_dotdash.csv:4.

> Only min. square via4s are allowed except die seal ring where via4s are
> (Via4 CD)*L

Source: p044-via4_dotdash.csv, CSV record 4.

Published figure: 0.8*L .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: min size only; no square or max-size
check

- Output: via4 width < %d (via4.1 + 2 * via4.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4738.

Reading detail: sky130A.tech:4738: via4 width < %d (via4.1 + 2 * via4.4)

Deck klayout_drc: full.

- Output: via4.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1385.

- Output: via4.1_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1389.

- Output: via4.1_b. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1393.

Reading detail: sky130A_mr.drc:1385: via4.1

Reading detail: sky130A_mr.drc:1389: via4.1_a

Reading detail: sky130A_mr.drc:1394: via4.1_b

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: via4 (71/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The ring checks (errors.csv r889-r891; KLayout via4.3,
via4.3_a, via4.3_b at 1404-1414) run only under SEAL, off here, and
concern the seal ring only.

### via4.4

Entry: p044-via4_dotdash.csv:5.

> Via4 must be enclosed by Met4 by at least …

Source: p044-via4_dotdash.csv, CSV record 5.

Published figure: 0.190 µm.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's none rests on its contact model (no surround v4/m4
rule exists); KLayout's check is direct

Deck magic_drc: none. Its limits: no met4 rule for via4: the via4 tile
(cut + 0.19) is itself met4 to Magic, so via4 with met4 short of it, or no
met4 at all, passes; 4738's message cites via4.4 but measures only the
tile

Deck klayout_drc: full.

- Output: via4.4. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1418.

- Output: via4.4_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1422.

Reading detail: sky130A_mr.drc:1418: via4.4

Reading detail: sky130A_mr.drc:1422: via4.4_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Layers involved: met4 (71/20), via4 (71/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's checks match errors.csv r892 and r893.

Upstream findings: sky-magic-via4-enclosure.

## partial

### no_figure

#### poly.X.1

Entry: p028-poly_dotdash.csv:2.

> All FETs would be checked for W/Ls as documented in spec 001-02735
> (Exempt FETs that are pruned; exempt for W/L's inside
> :drc_tag:`areaid.sc` and inside cell name scs8*decap* and listed in the
> MRGA as a decap only W/L)

Source: p028-poly_dotdash.csv, CSV record 2.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: spec 001-02735 isn't public, so what it adds for nshort/pshort
beyond the minimums is unknown

Deck magic_drc: partial. Its limits: No W/L table: only min W 0.42 and min
L 0.15 are held, through diff/tap.2 and poly.1a

- Output: poly width < %d (poly.1a). Source:
sky130A/libs.tech/magic/sky130A.tech:4333.

- Output: Transistor width < %d (diff/tap.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4771.

Reading detail: sky130A.tech:4771: Transistor width < %d (diff/tap.2)
[0.42]

Reading detail: sky130A.tech:4333: poly width < %d (poly.1a) [allpoly
includes FET tiles, so L >= 0.15]

Deck klayout_drc: none. Its limits: No device recognition or W/L check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case unpublished_figure (no_figure): The MRGA's allowed W/L set beyond min
W 0.42 / min L 0.15

Layers involved: areaid.sc (81/4), poly (66/20).

Areas involved: areaid.sc.

Device classes involved: sky130_fd_pr__esd_nfet_01v8,
sky130_fd_pr__esd_nfet_g5v0d10v5, sky130_fd_pr__esd_nfet_g5v0d10v5_nvt,
sky130_fd_pr__esd_pfet_g5v0d10v5, sky130_fd_pr__nfet_01v8,
sky130_fd_pr__nfet_01v8_lvt, sky130_fd_pr__nfet_03v3_nvt,
sky130_fd_pr__nfet_05v0_nvt, sky130_fd_pr__nfet_20v0,
sky130_fd_pr__nfet_20v0_iso, sky130_fd_pr__nfet_20v0_nvt,
sky130_fd_pr__nfet_20v0_zvt, sky130_fd_pr__nfet_extenddrain,
sky130_fd_pr__nfet_g11v0d16v0, sky130_fd_pr__nfet_g5v0d10v5,
sky130_fd_pr__nfet_g5v0d16v0, sky130_fd_pr__pfet_01v8,
sky130_fd_pr__pfet_01v8_hvt, sky130_fd_pr__pfet_01v8_lvt,
sky130_fd_pr__pfet_20v0, sky130_fd_pr__pfet_extenddrain,
sky130_fd_pr__pfet_g5v0d10v5, sky130_fd_pr__pfet_g5v0d16v0,
sky130_fd_pr__special_nfet_latch, sky130_fd_pr__special_nfet_pass,
sky130_fd_pr__special_pfet_pass.

Scope: All FET classes, including LV, LVT/HVT, native, HV, ESD and SRAM
classes named in docs/rules/device-details.rst and its device pages. The
non-public MRGA may contain further internal/RF names; no particular
listed class is a prerequisite.

Interpretation: errors.csv r543-r644: generic 'invalid nfet/pfet' (r543,
r544) plus per-RF/SRAM/HV device W/L lines

### not_coded

#### x.1b

Entry: p018-x_dotdash.csv:3.

> Data for SKY130 layout and mask on all layers except those mentioned in
> 1a must be on a grid of mm (except inside Seal ring)

Source: p018-x_dotdash.csv, CSV record 3.

Published figure: 0.005 mm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: No grid rule: the reader snaps
coordinates finer than 5 nm to the 5 nm grid with a one-time 'Input off
lambda grid ... snapped to grid' warning (CIFScaleCoord), not a DRC error

Reading detail: sky130A.tech:2352: gridlimit 5 (cifinput style sky130)

Deck klayout_drc: partial. Its limits: Grid checks are limited to
areaid.re (81/125), capacitor (82/64), diff (65/20), dnwell (64/18), hvi
(75/20), hvntm (125/20), hvtp (78/44), hvtr (18/20), li1 (67/20), licon1
(66/44), lvtn (125/44), mcon (67/44), met1 (68/20), met2 (69/20), met3
(70/20), met4 (71/20), met5 (72/20), ncm (92/44), npc (95/20), nsdm
(93/44), nsm (61/20), nwell (64/20), pad (76/20), poly (66/20), psdm
(94/20), pwbm (19/44), pwde (124/20), pwell (64/13), rpm (86/20), tap
(65/44), target (76/44), tunm (80/20), uhvi (74/22), vhvi (74/21), via
(68/44), via2 (69/44), via3 (70/44), via4 (71/44). No generic sweep of
other GDS pairs runs.

- Output: dnwell_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1498.

- Output: nwell_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1506.

- Output: pwbm_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1511.

- Output: pwde_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1513.

- Output: hvtp_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1515.

- Output: hvtr_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1517.

- Output: lvtn_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1519.

- Output: ncm_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1521.

- Output: diff_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1523.

- Output: tap_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1524.

- Output: tunm_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1541.

- Output: poly_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1543.

- Output: rpm_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1545.

- Output: npc_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1547.

- Output: nsdm_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1549.

- Output: psdm_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1551.

- Output: licon_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1553.

- Output: li_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1558.

- Output: ct_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1560.

- Output: vpp_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1562.

- Output: m1_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1564.

- Output: via_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1566.

- Output: m2_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1568.

- Output: via2_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1570.

- Output: m3_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1572.

- Output: via3_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1574.

- Output: nsm_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1576.

- Output: m4_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1578.

- Output: via4_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1580.

- Output: m5_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1582.

- Output: pad_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1584.

- Output: mf_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1586.

- Output: hvi_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1588.

- Output: hvntm_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1590.

- Output: vhvi_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1595.

- Output: uhvi_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1597.

- Output: pwell_rs_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1599.

- Output: areaid_re_OFFGRID. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1607.

Reading detail: sky130A_mr.drc:1506-1582: <layer>_OFFGRID ('x.1b : OFFGRID
vertex on <layer>', ongrid(0.005)) for nwell, diff, tap, poly, rpm, npc,
nsdm, psdm, licon, li, mcon, m1-m5, via-via4

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured grid checks miss these
published GDS purposes: LVS prune (84/44), areaid.cd (81/52), areaid.ce
(81/2), areaid.cr (81/51), areaid.de (81/23), areaid.dn (81/50), areaid.dt
(81/11), areaid.ed (81/19), areaid.en (81/57), areaid.en20 (81/58),
areaid.et (81/101), areaid.fe (81/3), areaid.ft (81/12), areaid.hl
(81/63), areaid.ij (81/17), areaid.it (81/84), areaid.ld (81/14),
areaid.le (81/60), areaid.lvt (81/108), areaid.mt (81/10), areaid.ns
(81/15), areaid.op (81/54), areaid.po (81/81), areaid.rd (81/24),
areaid.sc (81/4), areaid.sd (81/70), areaid.sf (81/6), areaid.sl (81/1),
areaid.sl:identifier (81/7), areaid.sr (81/8), areaid.st (81/53),
areaid.ww (81/13), areaid.zr (81/18), cap2m (97/44), capm (89/44), cdnm
(48/0), cfom (23/0), cfom:drawing (22/20), cfom:mask_add (22/21),
cfom:mask_drop (22/22), cfom:waffle_drop (22/24), chvntm (39/0),
chvntm:drawing (38/20), chvtpm (97/0), chvtpm:drawing (88/44),
chvtpm:mask_add (97/43), chvtpm:mask_drop (97/42), chvtrm (98/0), cldntm
(11/0), cli1m (56/0), cli1m:drawing (115/44), cli1m:mask_add (115/43),
cli1m:mask_drop (115/42), clicm1 (43/0), clicm1:mask_add (106/43),
clicm1:mask_drop (106/42), clvom (46/0), clvom:drawing (45/20), clvtnm
(25/0), clvtnm:drawing (25/44), clvtnm:mask_add (25/43), clvtnm:mask_drop
(25/42), cmm1:waffle_drop (62/24), cmm2:waffle_drop (105/52), cmm3 (34/0),
cmm3:waffle_drop (107/24), cmm4 (51/0), cmm4:waffle_drop (112/4), cmm5
(59/0), cmm5:waffle_drop (117/4), cncm (17/0), cncm:drawing (96/44), cnpc
(49/0), cnpc:drawing (44/20), cnsdm (30/0), cnsdm:drawing (29/20),
cnsdm:mask_add (29/21), cnsdm:mask_drop (29/22), cnsm (22/0), cntm (27/0),
cntm:drawing (26/20), cntm:mask_add (26/21), cntm:mask_drop (26/22), cnwm
(21/0), conom (88/0), conom:drawing (87/44), cp1m:mask_add (33/43),
cp1m:mask_drop (33/42), cp1m:waffle_drop (33/24), cpdm (37/0), cpsdm
(32/0), cpsdm:drawing (31/20), cpsdm:mask_add (31/21), cpsdm:mask_drop
(31/22), crpm (96/0), ctm1 (35/0), ctunm (20/0), cviam2 (44/0), cviam3
(50/0), cviam3:drawing (112/20), cviam4 (58/0), cviam4:drawing (117/20),
diff:boundary (65/4), diff:cut (65/14), diff:high_voltage (65/8),
diff:label (65/6), diff:net (65/23), diff:pin (65/16), diff:res (65/13),
fom (22/23), inductor (82/24), inductor:label (82/25), inductor:terminal1
(82/26), inductor:terminal2 (82/27), inductor:terminal3 (82/28), ldntm
(11/44), li1:block (67/10), li1:cut (67/14), li1:label (67/5), li1:net
(67/23), li1:pin (67/16), li1:pin (67/0) (67/0), li1:probe (67/25),
li1:res (67/13), li1:short (67/15), mcon:boundary (67/60), met1:block
(68/10), met1:cut (68/14), met1:label (68/5), met1:net (68/23), met1:pin
(68/16), met1:pin (68/0) (68/0), met1:probe (68/25), met1:short (68/15),
met2:block (69/10), met2:cut (69/14), met2:label (69/5), met2:net (69/23),
met2:pin (69/16), met2:pin (69/0) (69/0), met2:probe (69/25), met2:short
(69/15), met3:block (70/10), met3:cut (70/14), met3:label (70/5), met3:net
(70/23), met3:pin (70/16), met3:pin (70/0) (70/0), met3:probe (70/25),
met3:short (70/15), met4:block (71/10), met4:cut (71/14), met4:fuse
(71/17), met4:label (71/5), met4:net (71/23), met4:pin (71/16), met4:pin
(71/0) (71/0), met4:probe (71/25), met4:short (71/15), met5:block (72/10),
met5:cut (72/14), met5:label (72/5), met5:net (72/23), met5:pin (72/16),
met5:pin (72/0) (72/0), met5:probe (72/25), met5:short (72/15), npn
(82/20), nwell:label (64/5), nwell:pin (64/16), nwell:pin (64/0) (64/0),
pad:label (76/5), pad:pin (76/16), pad:pin (76/0) (76/0), padCenter
(81/20), pnp (82/44), poly:boundary (66/4), poly:cut (66/14), poly:gate
(66/9), poly:label (66/5), poly:model (66/83), poly:net (66/23), poly:pin
(66/16), poly:pin (66/0) (66/0), poly:probe (66/25), poly:res (66/13),
poly:short (66/15), prBndry (235/4), pwell:label (64/59), pwell:pin
(122/16), pwell:pin (122/0) (122/0), pwelliso (44/5), pwelliso:pin
(44/16), tap:boundary (65/60), tap:label (65/5), text (83/44), urpm
(79/20), via2:boundary (69/60), via3:boundary (70/60), via4:boundary
(71/60), via:boundary (68/60). Other unlisted GDS pairs are not checked
either. Magic snaps input coordinates instead of reporting a grid
violation.

Layers involved: LVS prune (84/44), areaid.cd (81/52), areaid.ce (81/2),
areaid.cr (81/51), areaid.de (81/23), areaid.dn (81/50), areaid.dt
(81/11), areaid.ed (81/19), areaid.en (81/57), areaid.en20 (81/58),
areaid.et (81/101), areaid.fe (81/3), areaid.ft (81/12), areaid.hl
(81/63), areaid.ij (81/17), areaid.it (81/84), areaid.ld (81/14),
areaid.le (81/60), areaid.lvt (81/108), areaid.mt (81/10), areaid.ns
(81/15), areaid.op (81/54), areaid.po (81/81), areaid.rd (81/24),
areaid.re (81/125), areaid.sc (81/4), areaid.sd (81/70), areaid.sf (81/6),
areaid.sl (81/1), areaid.sl:identifier (81/7), areaid.sr (81/8), areaid.st
(81/53), areaid.ww (81/13), areaid.zr (81/18), cap2m (97/44), capacitor
(82/64), capm (89/44), cdnm (48/0), cfom (23/0), cfom:drawing (22/20),
cfom:mask_add (22/21), cfom:mask_drop (22/22), cfom:waffle_drop (22/24),
chvntm (39/0), chvntm:drawing (38/20), chvtpm (97/0), chvtpm:drawing
(88/44), chvtpm:mask_add (97/43), chvtpm:mask_drop (97/42), chvtrm (98/0),
cldntm (11/0), cli1m (56/0), cli1m:drawing (115/44), cli1m:mask_add
(115/43), cli1m:mask_drop (115/42), clicm1 (43/0), clicm1:mask_add
(106/43), clicm1:mask_drop (106/42), clvom (46/0), clvom:drawing (45/20),
clvtnm (25/0), clvtnm:drawing (25/44), clvtnm:mask_add (25/43),
clvtnm:mask_drop (25/42), cmm1:waffle_drop (62/24), cmm2:waffle_drop
(105/52), cmm3 (34/0), cmm3:waffle_drop (107/24), cmm4 (51/0),
cmm4:waffle_drop (112/4), cmm5 (59/0), cmm5:waffle_drop (117/4), cncm
(17/0), cncm:drawing (96/44), cnpc (49/0), cnpc:drawing (44/20), cnsdm
(30/0), cnsdm:drawing (29/20), cnsdm:mask_add (29/21), cnsdm:mask_drop
(29/22), cnsm (22/0), cntm (27/0), cntm:drawing (26/20), cntm:mask_add
(26/21), cntm:mask_drop (26/22), cnwm (21/0), conom (88/0), conom:drawing
(87/44), cp1m:mask_add (33/43), cp1m:mask_drop (33/42), cp1m:waffle_drop
(33/24), cpdm (37/0), cpsdm (32/0), cpsdm:drawing (31/20), cpsdm:mask_add
(31/21), cpsdm:mask_drop (31/22), crpm (96/0), ctm1 (35/0), ctunm (20/0),
cviam2 (44/0), cviam3 (50/0), cviam3:drawing (112/20), cviam4 (58/0),
cviam4:drawing (117/20), diff (65/20), diff:boundary (65/4), diff:cut
(65/14), diff:high_voltage (65/8), diff:label (65/6), diff:net (65/23),
diff:pin (65/16), diff:res (65/13), dnwell (64/18), fom (22/23), hvi
(75/20), hvntm (125/20), hvtp (78/44), hvtr (18/20), inductor (82/24),
inductor:label (82/25), inductor:terminal1 (82/26), inductor:terminal2
(82/27), inductor:terminal3 (82/28), ldntm (11/44), li1 (67/20), li1:block
(67/10), li1:cut (67/14), li1:label (67/5), li1:net (67/23), li1:pin
(67/16), li1:pin (67/0) (67/0), li1:probe (67/25), li1:res (67/13),
li1:short (67/15), licon1 (66/44), lvtn (125/44), mcon (67/44),
mcon:boundary (67/60), met1 (68/20), met1:block (68/10), met1:cut (68/14),
met1:label (68/5), met1:net (68/23), met1:pin (68/16), met1:pin (68/0)
(68/0), met1:probe (68/25), met1:short (68/15), met2 (69/20), met2:block
(69/10), met2:cut (69/14), met2:label (69/5), met2:net (69/23), met2:pin
(69/16), met2:pin (69/0) (69/0), met2:probe (69/25), met2:short (69/15),
met3 (70/20), met3:block (70/10), met3:cut (70/14), met3:label (70/5),
met3:net (70/23), met3:pin (70/16), met3:pin (70/0) (70/0), met3:probe
(70/25), met3:short (70/15), met4 (71/20), met4:block (71/10), met4:cut
(71/14), met4:fuse (71/17), met4:label (71/5), met4:net (71/23), met4:pin
(71/16), met4:pin (71/0) (71/0), met4:probe (71/25), met4:short (71/15),
met5 (72/20), met5:block (72/10), met5:cut (72/14), met5:label (72/5),
met5:net (72/23), met5:pin (72/16), met5:pin (72/0) (72/0), met5:probe
(72/25), met5:short (72/15), ncm (92/44), npc (95/20), npn (82/20), nsdm
(93/44), nsm (61/20), nwell (64/20), nwell:label (64/5), nwell:pin
(64/16), nwell:pin (64/0) (64/0), pad (76/20), pad:label (76/5), pad:pin
(76/16), pad:pin (76/0) (76/0), padCenter (81/20), pnp (82/44), poly
(66/20), poly:boundary (66/4), poly:cut (66/14), poly:gate (66/9),
poly:label (66/5), poly:model (66/83), poly:net (66/23), poly:pin (66/16),
poly:pin (66/0) (66/0), poly:probe (66/25), poly:res (66/13), poly:short
(66/15), prBndry (235/4), psdm (94/20), pwbm (19/44), pwde (124/20), pwell
(64/13), pwell:label (64/59), pwell:pin (122/16), pwell:pin (122/0)
(122/0), pwelliso (44/5), pwelliso:pin (44/16), rpm (86/20), tap (65/44),
tap:boundary (65/60), tap:label (65/5), target (76/44), text (83/44), tunm
(80/20), uhvi (74/22), urpm (79/20), vhvi (74/21), via (68/44), via2
(69/44), via2:boundary (69/60), via3 (70/44), via3:boundary (70/60), via4
(71/44), via4:boundary (71/60), via:boundary (68/60).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Value 0.005 um (the manual prints mm). The grid check
handles cell variants, so off-grid placements are caught. errors.csv names
capm by its mask, CTM1mk.

#### x.2

Entry: p018-x_dotdash.csv:6.

> Angles permitted on: tap (except inside :drc_tag:`areaid.en`), poly
> (except for ESD flare gates or gated_npn), li1(periphery), licon1, capm,
> mcon, via, via2. Anchors are exempted.

Source: p018-x_dotdash.csv, CSV record 6.

Published figure: n x 90 deg.

Evidence: source reading, medium confidence; not followed up. No rule
fixtures confirm this verdict.

Confidence: Magic has no rule on the cuts and how it reads a
non-rectangular cut was not traced; the cuts rest on KLayout

Deck magic_drc: partial. Its limits: no angles rule for licon, mcon, via
or via2 (cuts become contact tiles)

- Output: Only 90 degree angles permitted on diff and tap (x.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4314.

- Output: Only 90 degree angles permitted on poly (x.2). Source:
sky130A/libs.tech/magic/sky130A.tech:4380.

- Output: Only 90 degree angles permitted on local interconnect (x.2).
Source: sky130A/libs.tech/magic/sky130A.tech:4584.

- Output: MiM cap must be rectangular (capm.7). Source:
sky130A/libs.tech/magic/sky130A.tech:4897.

Reading detail: sky130A.tech:4314: Only 90 degree angles permitted on diff
and tap (x.2)

Reading detail: sky130A.tech:4380: Only 90 degree angles permitted on poly
(x.2)

Reading detail: sky130A.tech:4584: Only 90 degree angles permitted on
local interconnect (x.2)

Reading detail: sky130A.tech:4897: MiM cap must be rectangular (capm.7)

Deck klayout_drc: partial. Its limits: with_angle(lo..hi) on a polygon
layer selects corners whose interior angle lies in [lo, hi), not edges by
direction: tap and poly chamfers or rotated shapes pass; li is checked
only for corners under 45 deg, though periphery li1 must be Manhattan;
capm has no angle or rectangle check. The cuts are fully held by their
non_rectangles checks.

- Output: licon.1_c. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:744.

- Output: ct.1. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:944.

- Output: via.1a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1075.

- Output: via2.1a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1201.

- Output: tap_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1536.

- Output: poly_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1544.

- Output: licon_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1554.

- Output: li_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1559.

- Output: ct_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1561.

- Output: via_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1567.

- Output: via2_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1571.

Reading detail: sky130A_mr.drc:1536, 1544, 1555, 1561, 1567, 1571:
tap_angle, poly_angle, licon_angle, ct_angle, via_angle, via2_angle
('x.2', with_angle(0..90))

Reading detail: sky130A_mr.drc:1559: li_angle ('x.3a', with_angle(0..45))

Reading detail: sky130A_mr.drc:745, 945, 1076, 1202: licon.1_c, ct.1,
via.1a, via2.1a (non_rectangles)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case resistor_cuts (not_coded): Non-Manhattan licon1 (66/44) inside
precision resistors is exempted from KLayout cut-rectangle checks. Magic
reconstructs the cuts and has no direct angle check on licon1, mcon
(67/44), via (68/44) or via2 (69/44); the combined reading does not
confirm every resistor-cut angle.

Layers involved: areaid.en (81/57), capm (89/44), diff (65/20), li1
(67/20), licon1 (66/44), mcon (67/44), poly (66/20), tap (65/44), via
(68/44), via2 (69/44).

Areas involved: areaid.en.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Magic's rect_only line 4897 lacks its closing quote.

Upstream findings: sky-klayout-angles, sky-klayout-li-angle.

#### x.2

Entry: p018-x_dotdash.csv:7.

> Angles permitted on: via3 and via4. Anchors are exempted.

Source: p018-x_dotdash.csv, CSV record 7.

Published figure: n x 90 deg.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no angles or rect_only rule on via3/via4
(contact tiles)

Deck klayout_drc: partial. Its limits: The via3/via4 rectangle checks
exclude cuts in areaid.mt (81/10); the corner-based angle checks alone
cannot reject every non-Manhattan cut there.

- Output: via3.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1299.

- Output: via4.1. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1385.

- Output: via3_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1575.

- Output: via4_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1581.

Reading detail: sky130A_mr.drc:1300: via3.1 (non_rectangles)

Reading detail: sky130A_mr.drc:1386: via4.1 (non_rectangles)

Reading detail: sky130A_mr.drc:1575, 1581: via3_angle, via4_angle
(corner-based)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case module_cut_angles (not_coded): Non-Manhattan via3 (70/44) or via4
(71/44) in areaid.mt (81/10) can evade these rectangle/angle outputs.
moduleCut.1 rejects the area marker separately; it is not a check of cut
angles.

Layers involved: areaid.mt (81/10), via3 (70/44), via4 (71/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The corner checks alone would be partial; the rectangle
checks (which exempt only areaid.mt) make it full.

Upstream findings: sky-klayout-angles, sky-klayout-li-angle.

#### x.2c

Entry: p018-x_dotdash.csv:9.

> 45 degree angles allowed on diff, tap inside UHVI

Source: p018-x_dotdash.csv, CSV record 9.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: partial. Its limits: corner-based; selects areaid.en AND
uhvi

- Output: diff_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1532.

- Output: tap_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1540.

Reading detail: sky130A_mr.drc:1532, 1540: diff_angle, tap_angle ('x.2c',
with_angle(0..45))

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The corner-based check selects
areaid.en AND uhvi; it does not check all edge directions.

Layers involved: diff (65/20), tap (65/44), uhvi (74/22).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.3

Entry: p018-x_dotdash.csv:10.

> Angles permitted on all other layers and in the seal ring for all the
> layers

Source: p018-x_dotdash.csv, CSV record 10.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: met1-met5 only: no angles rule on
nwell, and nsdm, psdm, npc and rpm are not Magic layers (implants are
folded into device types; npc and rpm only qualify the resistor body);
poly res id 66/13 neither

- Output: Only 45 and 90 degree angles permitted on metal1 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4610.

- Output: Only 45 and 90 degree angles permitted on metal2 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4648.

- Output: Only 45 and 90 degree angles permitted on metal3 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4686.

- Output: Only 45 and 90 degree angles permitted on metal4 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4722.

- Output: Only 45 and 90 degree angles permitted on metal5 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4753.

Reading detail: sky130A.tech:4610: Only 45 and 90 degree angles permitted
on metal1 (x.3a)

Reading detail: sky130A.tech:4648, 4686, 4722, 4753: the same for metal2,
metal3, metal4, metal5

Deck klayout_drc: partial. Its limits: The angle declarations read
selected inputs (capacitor (82/64), diff (65/20), dnwell (64/18), hvi
(75/20), hvntm (125/20), hvtp (78/44), hvtr (18/20), li1 (67/20), licon1
(66/44), lvtn (125/44), mcon (67/44), met1 (68/20), met2 (69/20), met3
(70/20), met4 (71/20), met5 (72/20), ncm (92/44), npc (95/20), nsdm
(93/44), nsm (61/20), nwell (64/20), pad (76/20), poly (66/20), psdm
(94/20), pwbm (19/44), pwde (124/20), pwell (64/13), rpm (86/20), tap
(65/44), target (76/44), tunm (80/20), uhvi (74/22), vhvi (74/21), via
(68/44), via2 (69/44), via3 (70/44), via4 (71/44)). with_angle selects
corners; rotated rectangles whose corners satisfy the limit can still have
non-45-degree edges. No all-purpose GDS angle sweep runs. KLayout has no
angle declaration for these additional published purposes: LVS prune
(84/44), areaid.cd (81/52), areaid.ce (81/2), areaid.cr (81/51), areaid.de
(81/23), areaid.dn (81/50), areaid.dt (81/11), areaid.ed (81/19),
areaid.en (81/57), areaid.en20 (81/58), areaid.et (81/101), areaid.fe
(81/3), areaid.ft (81/12), areaid.hl (81/63), areaid.ij (81/17), areaid.it
(81/84), areaid.ld (81/14), areaid.le (81/60), areaid.lvt (81/108),
areaid.mt (81/10), areaid.ns (81/15), areaid.op (81/54), areaid.po
(81/81), areaid.rd (81/24), areaid.re (81/125), areaid.sc (81/4),
areaid.sd (81/70), areaid.sf (81/6), areaid.sl (81/1),
areaid.sl:identifier (81/7), areaid.sr (81/8), areaid.st (81/53),
areaid.ww (81/13), areaid.zr (81/18), cap2m (97/44), capm (89/44), cdnm
(48/0), cfom (23/0), cfom:drawing (22/20), cfom:mask_add (22/21),
cfom:mask_drop (22/22), cfom:waffle_drop (22/24), chvntm (39/0),
chvntm:drawing (38/20), chvtpm (97/0), chvtpm:drawing (88/44),
chvtpm:mask_add (97/43), chvtpm:mask_drop (97/42), chvtrm (98/0), cldntm
(11/0), cli1m (56/0), cli1m:drawing (115/44), cli1m:mask_add (115/43),
cli1m:mask_drop (115/42), clicm1 (43/0), clicm1:mask_add (106/43),
clicm1:mask_drop (106/42), clvom (46/0), clvom:drawing (45/20), clvtnm
(25/0), clvtnm:drawing (25/44), clvtnm:mask_add (25/43), clvtnm:mask_drop
(25/42), cmm1 (36/0), cmm1:waffle_drop (62/24), cmm2 (41/0),
cmm2:waffle_drop (105/52), cmm3 (34/0), cmm3:waffle_drop (107/24), cmm4
(51/0), cmm4:waffle_drop (112/4), cmm5 (59/0), cmm5:waffle_drop (117/4),
cncm (17/0), cncm:drawing (96/44), cnpc (49/0), cnpc:drawing (44/20),
cnsdm (30/0), cnsdm:drawing (29/20), cnsdm:mask_add (29/21),
cnsdm:mask_drop (29/22), cnsm (22/0), cntm (27/0), cntm:drawing (26/20),
cntm:mask_add (26/21), cntm:mask_drop (26/22), cnwm (21/0), conom (88/0),
conom:drawing (87/44), cp1m (28/0), cp1m:mask_add (33/43), cp1m:mask_drop
(33/42), cp1m:waffle_drop (33/24), cpdm (37/0), cpsdm (32/0),
cpsdm:drawing (31/20), cpsdm:mask_add (31/21), cpsdm:mask_drop (31/22),
crpm (96/0), ctm1 (35/0), ctunm (20/0), cviam (40/0), cviam2 (44/0),
cviam3 (50/0), cviam3:drawing (112/20), cviam4 (58/0), cviam4:drawing
(117/20), diff:boundary (65/4), diff:cut (65/14), diff:high_voltage
(65/8), diff:label (65/6), diff:net (65/23), diff:pin (65/16), diff:res
(65/13), fom (22/23), inductor (82/24), inductor:label (82/25),
inductor:terminal1 (82/26), inductor:terminal2 (82/27), inductor:terminal3
(82/28), ldntm (11/44), li1:block (67/10), li1:cut (67/14), li1:label
(67/5), li1:net (67/23), li1:pin (67/16), li1:pin (67/0) (67/0), li1:probe
(67/25), li1:res (67/13), li1:short (67/15), mcon:boundary (67/60),
met1:block (68/10), met1:cut (68/14), met1:label (68/5), met1:net (68/23),
met1:pin (68/16), met1:pin (68/0) (68/0), met1:probe (68/25), met1:short
(68/15), met2:block (69/10), met2:cut (69/14), met2:label (69/5), met2:net
(69/23), met2:pin (69/16), met2:pin (69/0) (69/0), met2:probe (69/25),
met2:short (69/15), met3:block (70/10), met3:cut (70/14), met3:label
(70/5), met3:net (70/23), met3:pin (70/16), met3:pin (70/0) (70/0),
met3:probe (70/25), met3:short (70/15), met4:block (71/10), met4:cut
(71/14), met4:fuse (71/17), met4:label (71/5), met4:net (71/23), met4:pin
(71/16), met4:pin (71/0) (71/0), met4:probe (71/25), met4:short (71/15),
met5:block (72/10), met5:cut (72/14), met5:label (72/5), met5:net (72/23),
met5:pin (72/16), met5:pin (72/0) (72/0), met5:probe (72/25), met5:short
(72/15), npn (82/20), nwell:label (64/5), nwell:pin (64/16), nwell:pin
(64/0) (64/0), pad:label (76/5), pad:pin (76/16), pad:pin (76/0) (76/0),
padCenter (81/20), pnp (82/44), poly:boundary (66/4), poly:cut (66/14),
poly:gate (66/9), poly:label (66/5), poly:model (66/83), poly:net (66/23),
poly:pin (66/16), poly:pin (66/0) (66/0), poly:probe (66/25), poly:res
(66/13), poly:short (66/15), prBndry (235/4), pwell:label (64/59),
pwell:pin (122/16), pwell:pin (122/0) (122/0), pwelliso (44/5),
pwelliso:pin (44/16), tap:boundary (65/60), tap:label (65/5), text
(83/44), urpm (79/20), via2:boundary (69/60), via3:boundary (70/60),
via4:boundary (71/60), via:boundary (68/60).

- Output: dnwell_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1502.

- Output: nwell_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1507.

- Output: pwbm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1512.

- Output: pwde_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1514.

- Output: hvtp_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1516.

- Output: hvtr_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1518.

- Output: lvtn_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1520.

- Output: ncm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1522.

- Output: tunm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1542.

- Output: rpm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1546.

- Output: npc_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1548.

- Output: nsdm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1550.

- Output: psdm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1552.

- Output: li_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1559.

- Output: vpp_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1563.

- Output: m1_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1565.

- Output: m2_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1569.

- Output: m3_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1573.

- Output: nsm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1577.

- Output: m4_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1579.

- Output: m5_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1583.

- Output: pad_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1585.

- Output: hvi_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1589.

- Output: hvntm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1591.

- Output: vhvi_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1596.

- Output: uhvi_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1598.

- Output: pwell_rs_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1603.

Reading detail: sky130A_mr.drc:1507-1583: <layer>_angle ('x.3a : non 45
degree angle <layer>', with_angle(0..45)) for nwell, rpm, npc, nsdm, psdm,
m1-m5

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Non-45-degree edges with no sharp
corner can pass on nwell (64/20), nsdm (93/44), psdm (94/20), npc (95/20)
and rpm (86/20). Poly resistor-purpose geometry (66/13) has no direct
angle check. Magic checks imported active/poly/LI/metal types; the
combined reading does not confirm an all-purpose check of the other
published masks and markers.

Layers involved: LVS prune (84/44), areaid.cd (81/52), areaid.ce (81/2),
areaid.cr (81/51), areaid.de (81/23), areaid.dn (81/50), areaid.dt
(81/11), areaid.ed (81/19), areaid.en (81/57), areaid.en20 (81/58),
areaid.et (81/101), areaid.fe (81/3), areaid.ft (81/12), areaid.hl
(81/63), areaid.ij (81/17), areaid.it (81/84), areaid.ld (81/14),
areaid.le (81/60), areaid.lvt (81/108), areaid.mt (81/10), areaid.ns
(81/15), areaid.op (81/54), areaid.po (81/81), areaid.rd (81/24),
areaid.re (81/125), areaid.sc (81/4), areaid.sd (81/70), areaid.sf (81/6),
areaid.sl (81/1), areaid.sl:identifier (81/7), areaid.sr (81/8), areaid.st
(81/53), areaid.ww (81/13), areaid.zr (81/18), cap2m (97/44), capacitor
(82/64), capm (89/44), cdnm (48/0), cfom (23/0), cfom:drawing (22/20),
cfom:mask_add (22/21), cfom:mask_drop (22/22), cfom:waffle_drop (22/24),
chvntm (39/0), chvntm:drawing (38/20), chvtpm (97/0), chvtpm:drawing
(88/44), chvtpm:mask_add (97/43), chvtpm:mask_drop (97/42), chvtrm (98/0),
cldntm (11/0), cli1m (56/0), cli1m:drawing (115/44), cli1m:mask_add
(115/43), cli1m:mask_drop (115/42), clicm1 (43/0), clicm1:mask_add
(106/43), clicm1:mask_drop (106/42), clvom (46/0), clvom:drawing (45/20),
clvtnm (25/0), clvtnm:drawing (25/44), clvtnm:mask_add (25/43),
clvtnm:mask_drop (25/42), cmm1 (36/0), cmm1:waffle_drop (62/24), cmm2
(41/0), cmm2:waffle_drop (105/52), cmm3 (34/0), cmm3:waffle_drop (107/24),
cmm4 (51/0), cmm4:waffle_drop (112/4), cmm5 (59/0), cmm5:waffle_drop
(117/4), cncm (17/0), cncm:drawing (96/44), cnpc (49/0), cnpc:drawing
(44/20), cnsdm (30/0), cnsdm:drawing (29/20), cnsdm:mask_add (29/21),
cnsdm:mask_drop (29/22), cnsm (22/0), cntm (27/0), cntm:drawing (26/20),
cntm:mask_add (26/21), cntm:mask_drop (26/22), cnwm (21/0), conom (88/0),
conom:drawing (87/44), cp1m (28/0), cp1m:mask_add (33/43), cp1m:mask_drop
(33/42), cp1m:waffle_drop (33/24), cpdm (37/0), cpsdm (32/0),
cpsdm:drawing (31/20), cpsdm:mask_add (31/21), cpsdm:mask_drop (31/22),
crpm (96/0), ctm1 (35/0), ctunm (20/0), cviam (40/0), cviam2 (44/0),
cviam3 (50/0), cviam3:drawing (112/20), cviam4 (58/0), cviam4:drawing
(117/20), diff (65/20), diff:boundary (65/4), diff:cut (65/14),
diff:high_voltage (65/8), diff:label (65/6), diff:net (65/23), diff:pin
(65/16), diff:res (65/13), dnwell (64/18), fom (22/23), hvi (75/20), hvntm
(125/20), hvtp (78/44), hvtr (18/20), inductor (82/24), inductor:label
(82/25), inductor:terminal1 (82/26), inductor:terminal2 (82/27),
inductor:terminal3 (82/28), ldntm (11/44), li1 (67/20), li1:block (67/10),
li1:cut (67/14), li1:label (67/5), li1:net (67/23), li1:pin (67/16),
li1:pin (67/0) (67/0), li1:probe (67/25), li1:res (67/13), li1:short
(67/15), licon1 (66/44), lvtn (125/44), mcon (67/44), mcon:boundary
(67/60), met1 (68/20), met1:block (68/10), met1:cut (68/14), met1:label
(68/5), met1:net (68/23), met1:pin (68/16), met1:pin (68/0) (68/0),
met1:probe (68/25), met1:short (68/15), met2 (69/20), met2:block (69/10),
met2:cut (69/14), met2:label (69/5), met2:net (69/23), met2:pin (69/16),
met2:pin (69/0) (69/0), met2:probe (69/25), met2:short (69/15), met3
(70/20), met3:block (70/10), met3:cut (70/14), met3:label (70/5), met3:net
(70/23), met3:pin (70/16), met3:pin (70/0) (70/0), met3:probe (70/25),
met3:short (70/15), met4 (71/20), met4:block (71/10), met4:cut (71/14),
met4:fuse (71/17), met4:label (71/5), met4:net (71/23), met4:pin (71/16),
met4:pin (71/0) (71/0), met4:probe (71/25), met4:short (71/15), met5
(72/20), met5:block (72/10), met5:cut (72/14), met5:label (72/5), met5:net
(72/23), met5:pin (72/16), met5:pin (72/0) (72/0), met5:probe (72/25),
met5:short (72/15), ncm (92/44), npc (95/20), npn (82/20), nsdm (93/44),
nsm (61/20), nwell (64/20), nwell:label (64/5), nwell:pin (64/16),
nwell:pin (64/0) (64/0), pad (76/20), pad:label (76/5), pad:pin (76/16),
pad:pin (76/0) (76/0), padCenter (81/20), pnp (82/44), poly (66/20),
poly:boundary (66/4), poly:cut (66/14), poly:gate (66/9), poly:label
(66/5), poly:model (66/83), poly:net (66/23), poly:pin (66/16), poly:pin
(66/0) (66/0), poly:probe (66/25), poly:res (66/13), poly:short (66/15),
prBndry (235/4), psdm (94/20), pwbm (19/44), pwde (124/20), pwell (64/13),
pwell:label (64/59), pwell:pin (122/16), pwell:pin (122/0) (122/0),
pwelliso (44/5), pwelliso:pin (44/16), rpm (86/20), tap (65/44),
tap:boundary (65/60), tap:label (65/5), target (76/44), text (83/44), tunm
(80/20), uhvi (74/22), urpm (79/20), vhvi (74/21), via (68/44), via2
(69/44), via2:boundary (69/60), via3 (70/44), via3:boundary (70/60), via4
(71/44), via4:boundary (71/60), via:boundary (68/60).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Judged as x.3a.

#### x.3a

Entry: p018-x_dotdash.csv:11.

> Angles permitted on all other layers except WLCSP layers (pmm, rdl,
> pmm2, ubm and bump)

Source: p018-x_dotdash.csv, CSV record 11.

Published figure: n x 45 deg.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: met1-met5 only: no angles rule on
nwell, and nsdm, psdm, npc and rpm are not Magic layers (implants are
folded into device types; npc and rpm only qualify the resistor body);
poly res id 66/13 neither

- Output: Only 45 and 90 degree angles permitted on metal1 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4610.

- Output: Only 45 and 90 degree angles permitted on metal2 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4648.

- Output: Only 45 and 90 degree angles permitted on metal3 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4686.

- Output: Only 45 and 90 degree angles permitted on metal4 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4722.

- Output: Only 45 and 90 degree angles permitted on metal5 (x.3a). Source:
sky130A/libs.tech/magic/sky130A.tech:4753.

Reading detail: sky130A.tech:4610: Only 45 and 90 degree angles permitted
on metal1 (x.3a)

Reading detail: sky130A.tech:4648, 4686, 4722, 4753: the same for metal2,
metal3, metal4, metal5

Deck klayout_drc: partial. Its limits: The angle declarations read
selected inputs (capacitor (82/64), diff (65/20), dnwell (64/18), hvi
(75/20), hvntm (125/20), hvtp (78/44), hvtr (18/20), li1 (67/20), licon1
(66/44), lvtn (125/44), mcon (67/44), met1 (68/20), met2 (69/20), met3
(70/20), met4 (71/20), met5 (72/20), ncm (92/44), npc (95/20), nsdm
(93/44), nsm (61/20), nwell (64/20), pad (76/20), poly (66/20), psdm
(94/20), pwbm (19/44), pwde (124/20), pwell (64/13), rpm (86/20), tap
(65/44), target (76/44), tunm (80/20), uhvi (74/22), vhvi (74/21), via
(68/44), via2 (69/44), via3 (70/44), via4 (71/44)). with_angle selects
corners; rotated rectangles whose corners satisfy the limit can still have
non-45-degree edges. No all-purpose GDS angle sweep runs. KLayout has no
angle declaration for these additional published purposes: LVS prune
(84/44), areaid.cd (81/52), areaid.ce (81/2), areaid.cr (81/51), areaid.de
(81/23), areaid.dn (81/50), areaid.dt (81/11), areaid.ed (81/19),
areaid.en (81/57), areaid.en20 (81/58), areaid.et (81/101), areaid.fe
(81/3), areaid.ft (81/12), areaid.hl (81/63), areaid.ij (81/17), areaid.it
(81/84), areaid.ld (81/14), areaid.le (81/60), areaid.lvt (81/108),
areaid.mt (81/10), areaid.ns (81/15), areaid.op (81/54), areaid.po
(81/81), areaid.rd (81/24), areaid.re (81/125), areaid.sc (81/4),
areaid.sd (81/70), areaid.sf (81/6), areaid.sl (81/1),
areaid.sl:identifier (81/7), areaid.sr (81/8), areaid.st (81/53),
areaid.ww (81/13), areaid.zr (81/18), cap2m (97/44), capm (89/44), cdnm
(48/0), cfom (23/0), cfom:drawing (22/20), cfom:mask_add (22/21),
cfom:mask_drop (22/22), cfom:waffle_drop (22/24), chvntm (39/0),
chvntm:drawing (38/20), chvtpm (97/0), chvtpm:drawing (88/44),
chvtpm:mask_add (97/43), chvtpm:mask_drop (97/42), chvtrm (98/0), cldntm
(11/0), cli1m (56/0), cli1m:drawing (115/44), cli1m:mask_add (115/43),
cli1m:mask_drop (115/42), clicm1 (43/0), clicm1:mask_add (106/43),
clicm1:mask_drop (106/42), clvom (46/0), clvom:drawing (45/20), clvtnm
(25/0), clvtnm:drawing (25/44), clvtnm:mask_add (25/43), clvtnm:mask_drop
(25/42), cmm1 (36/0), cmm1:waffle_drop (62/24), cmm2 (41/0),
cmm2:waffle_drop (105/52), cmm3 (34/0), cmm3:waffle_drop (107/24), cmm4
(51/0), cmm4:waffle_drop (112/4), cmm5 (59/0), cmm5:waffle_drop (117/4),
cncm (17/0), cncm:drawing (96/44), cnpc (49/0), cnpc:drawing (44/20),
cnsdm (30/0), cnsdm:drawing (29/20), cnsdm:mask_add (29/21),
cnsdm:mask_drop (29/22), cnsm (22/0), cntm (27/0), cntm:drawing (26/20),
cntm:mask_add (26/21), cntm:mask_drop (26/22), cnwm (21/0), conom (88/0),
conom:drawing (87/44), cp1m (28/0), cp1m:mask_add (33/43), cp1m:mask_drop
(33/42), cp1m:waffle_drop (33/24), cpdm (37/0), cpsdm (32/0),
cpsdm:drawing (31/20), cpsdm:mask_add (31/21), cpsdm:mask_drop (31/22),
crpm (96/0), ctm1 (35/0), ctunm (20/0), cviam (40/0), cviam2 (44/0),
cviam3 (50/0), cviam3:drawing (112/20), cviam4 (58/0), cviam4:drawing
(117/20), diff:boundary (65/4), diff:cut (65/14), diff:high_voltage
(65/8), diff:label (65/6), diff:net (65/23), diff:pin (65/16), diff:res
(65/13), fom (22/23), inductor (82/24), inductor:label (82/25),
inductor:terminal1 (82/26), inductor:terminal2 (82/27), inductor:terminal3
(82/28), ldntm (11/44), li1:block (67/10), li1:cut (67/14), li1:label
(67/5), li1:net (67/23), li1:pin (67/16), li1:pin (67/0) (67/0), li1:probe
(67/25), li1:res (67/13), li1:short (67/15), mcon:boundary (67/60),
met1:block (68/10), met1:cut (68/14), met1:label (68/5), met1:net (68/23),
met1:pin (68/16), met1:pin (68/0) (68/0), met1:probe (68/25), met1:short
(68/15), met2:block (69/10), met2:cut (69/14), met2:label (69/5), met2:net
(69/23), met2:pin (69/16), met2:pin (69/0) (69/0), met2:probe (69/25),
met2:short (69/15), met3:block (70/10), met3:cut (70/14), met3:label
(70/5), met3:net (70/23), met3:pin (70/16), met3:pin (70/0) (70/0),
met3:probe (70/25), met3:short (70/15), met4:block (71/10), met4:cut
(71/14), met4:fuse (71/17), met4:label (71/5), met4:net (71/23), met4:pin
(71/16), met4:pin (71/0) (71/0), met4:probe (71/25), met4:short (71/15),
met5:block (72/10), met5:cut (72/14), met5:label (72/5), met5:net (72/23),
met5:pin (72/16), met5:pin (72/0) (72/0), met5:probe (72/25), met5:short
(72/15), npn (82/20), nwell:label (64/5), nwell:pin (64/16), nwell:pin
(64/0) (64/0), pad:label (76/5), pad:pin (76/16), pad:pin (76/0) (76/0),
padCenter (81/20), pnp (82/44), poly:boundary (66/4), poly:cut (66/14),
poly:gate (66/9), poly:label (66/5), poly:model (66/83), poly:net (66/23),
poly:pin (66/16), poly:pin (66/0) (66/0), poly:probe (66/25), poly:res
(66/13), poly:short (66/15), prBndry (235/4), pwell:label (64/59),
pwell:pin (122/16), pwell:pin (122/0) (122/0), pwelliso (44/5),
pwelliso:pin (44/16), tap:boundary (65/60), tap:label (65/5), text
(83/44), urpm (79/20), via2:boundary (69/60), via3:boundary (70/60),
via4:boundary (71/60), via:boundary (68/60).

- Output: dnwell_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1502.

- Output: nwell_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1507.

- Output: pwbm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1512.

- Output: pwde_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1514.

- Output: hvtp_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1516.

- Output: hvtr_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1518.

- Output: lvtn_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1520.

- Output: ncm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1522.

- Output: tunm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1542.

- Output: rpm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1546.

- Output: npc_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1548.

- Output: nsdm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1550.

- Output: psdm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1552.

- Output: li_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1559.

- Output: vpp_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1563.

- Output: m1_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1565.

- Output: m2_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1569.

- Output: m3_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1573.

- Output: nsm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1577.

- Output: m4_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1579.

- Output: m5_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1583.

- Output: pad_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1585.

- Output: hvi_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1589.

- Output: hvntm_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1591.

- Output: vhvi_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1596.

- Output: uhvi_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1598.

- Output: pwell_rs_angle. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1603.

Reading detail: sky130A_mr.drc:1507-1583: <layer>_angle ('x.3a : non 45
degree angle <layer>', with_angle(0..45)) for nwell, rpm, npc, nsdm, psdm,
m1-m5

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Non-45-degree edges with no sharp
corner can pass on nwell (64/20), nsdm (93/44), psdm (94/20), npc (95/20)
and rpm (86/20). Poly resistor-purpose geometry (66/13) has no direct
angle check. Magic checks imported active/poly/LI/metal types; the
combined reading does not confirm an all-purpose check of the other
published masks and markers.

Layers involved: LVS prune (84/44), areaid.cd (81/52), areaid.ce (81/2),
areaid.cr (81/51), areaid.de (81/23), areaid.dn (81/50), areaid.dt
(81/11), areaid.ed (81/19), areaid.en (81/57), areaid.en20 (81/58),
areaid.et (81/101), areaid.fe (81/3), areaid.ft (81/12), areaid.hl
(81/63), areaid.ij (81/17), areaid.it (81/84), areaid.ld (81/14),
areaid.le (81/60), areaid.lvt (81/108), areaid.mt (81/10), areaid.ns
(81/15), areaid.op (81/54), areaid.po (81/81), areaid.rd (81/24),
areaid.re (81/125), areaid.sc (81/4), areaid.sd (81/70), areaid.sf (81/6),
areaid.sl (81/1), areaid.sl:identifier (81/7), areaid.sr (81/8), areaid.st
(81/53), areaid.ww (81/13), areaid.zr (81/18), cap2m (97/44), capacitor
(82/64), capm (89/44), cdnm (48/0), cfom (23/0), cfom:drawing (22/20),
cfom:mask_add (22/21), cfom:mask_drop (22/22), cfom:waffle_drop (22/24),
chvntm (39/0), chvntm:drawing (38/20), chvtpm (97/0), chvtpm:drawing
(88/44), chvtpm:mask_add (97/43), chvtpm:mask_drop (97/42), chvtrm (98/0),
cldntm (11/0), cli1m (56/0), cli1m:drawing (115/44), cli1m:mask_add
(115/43), cli1m:mask_drop (115/42), clicm1 (43/0), clicm1:mask_add
(106/43), clicm1:mask_drop (106/42), clvom (46/0), clvom:drawing (45/20),
clvtnm (25/0), clvtnm:drawing (25/44), clvtnm:mask_add (25/43),
clvtnm:mask_drop (25/42), cmm1 (36/0), cmm1:waffle_drop (62/24), cmm2
(41/0), cmm2:waffle_drop (105/52), cmm3 (34/0), cmm3:waffle_drop (107/24),
cmm4 (51/0), cmm4:waffle_drop (112/4), cmm5 (59/0), cmm5:waffle_drop
(117/4), cncm (17/0), cncm:drawing (96/44), cnpc (49/0), cnpc:drawing
(44/20), cnsdm (30/0), cnsdm:drawing (29/20), cnsdm:mask_add (29/21),
cnsdm:mask_drop (29/22), cnsm (22/0), cntm (27/0), cntm:drawing (26/20),
cntm:mask_add (26/21), cntm:mask_drop (26/22), cnwm (21/0), conom (88/0),
conom:drawing (87/44), cp1m (28/0), cp1m:mask_add (33/43), cp1m:mask_drop
(33/42), cp1m:waffle_drop (33/24), cpdm (37/0), cpsdm (32/0),
cpsdm:drawing (31/20), cpsdm:mask_add (31/21), cpsdm:mask_drop (31/22),
crpm (96/0), ctm1 (35/0), ctunm (20/0), cviam (40/0), cviam2 (44/0),
cviam3 (50/0), cviam3:drawing (112/20), cviam4 (58/0), cviam4:drawing
(117/20), diff (65/20), diff:boundary (65/4), diff:cut (65/14),
diff:high_voltage (65/8), diff:label (65/6), diff:net (65/23), diff:pin
(65/16), diff:res (65/13), dnwell (64/18), fom (22/23), hvi (75/20), hvntm
(125/20), hvtp (78/44), hvtr (18/20), inductor (82/24), inductor:label
(82/25), inductor:terminal1 (82/26), inductor:terminal2 (82/27),
inductor:terminal3 (82/28), ldntm (11/44), li1 (67/20), li1:block (67/10),
li1:cut (67/14), li1:label (67/5), li1:net (67/23), li1:pin (67/16),
li1:pin (67/0) (67/0), li1:probe (67/25), li1:res (67/13), li1:short
(67/15), licon1 (66/44), lvtn (125/44), mcon (67/44), mcon:boundary
(67/60), met1 (68/20), met1:block (68/10), met1:cut (68/14), met1:label
(68/5), met1:net (68/23), met1:pin (68/16), met1:pin (68/0) (68/0),
met1:probe (68/25), met1:short (68/15), met2 (69/20), met2:block (69/10),
met2:cut (69/14), met2:label (69/5), met2:net (69/23), met2:pin (69/16),
met2:pin (69/0) (69/0), met2:probe (69/25), met2:short (69/15), met3
(70/20), met3:block (70/10), met3:cut (70/14), met3:label (70/5), met3:net
(70/23), met3:pin (70/16), met3:pin (70/0) (70/0), met3:probe (70/25),
met3:short (70/15), met4 (71/20), met4:block (71/10), met4:cut (71/14),
met4:fuse (71/17), met4:label (71/5), met4:net (71/23), met4:pin (71/16),
met4:pin (71/0) (71/0), met4:probe (71/25), met4:short (71/15), met5
(72/20), met5:block (72/10), met5:cut (72/14), met5:label (72/5), met5:net
(72/23), met5:pin (72/16), met5:pin (72/0) (72/0), met5:probe (72/25),
met5:short (72/15), ncm (92/44), npc (95/20), npn (82/20), nsdm (93/44),
nsm (61/20), nwell (64/20), nwell:label (64/5), nwell:pin (64/16),
nwell:pin (64/0) (64/0), pad (76/20), pad:label (76/5), pad:pin (76/16),
pad:pin (76/0) (76/0), padCenter (81/20), pnp (82/44), poly (66/20),
poly:boundary (66/4), poly:cut (66/14), poly:gate (66/9), poly:label
(66/5), poly:model (66/83), poly:net (66/23), poly:pin (66/16), poly:pin
(66/0) (66/0), poly:probe (66/25), poly:res (66/13), poly:short (66/15),
prBndry (235/4), psdm (94/20), pwbm (19/44), pwde (124/20), pwell (64/13),
pwell:label (64/59), pwell:pin (122/16), pwell:pin (122/0) (122/0),
pwelliso (44/5), pwelliso:pin (44/16), rpm (86/20), tap (65/44),
tap:boundary (65/60), tap:label (65/5), target (76/44), text (83/44), tunm
(80/20), uhvi (74/22), urpm (79/20), vhvi (74/21), via (68/44), via2
(69/44), via2:boundary (69/60), via3 (70/44), via3:boundary (70/60), via4
(71/44), via4:boundary (71/60), via:boundary (68/60).

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: sky-klayout-angles.

#### nwell.7

Entry: p021-nwell_dotdash.csv:10.

> Min spacing between nwell and deep nwell on separate nets Spacing
> between nwell and deep nwell on the same net is set by the sum of the
> rules nwell.2 and nwell.5. By default, DRC run on a cell checks for the
> separate-net spacing, when nwell and deep nwell nets are separate within
> the cell hierarchy and are joined in the upper hierarchy. To allow net
> names to be joined and make the same-net rule applicable in this case,
> the "joinNets" switch should be turned on. waffle_chip

Source: p021-nwell_dotdash.csv, CSV record 10.

Published figure: 4.500 µm.

Published flags: TC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: partial. Its limits: Uses one figure without
distinguishing same-net and different-net membership.

- Output: Deep N-well spacing to N-well < %d (nwell.7). Source:
sky130A/libs.tech/magic/sky130A.tech:4173.

Reading detail: sky130A.tech:4173: Deep N-well spacing to N-well < %d
(nwell.7)

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case net_membership (not_coded): The configured check uses one spacing
figure without deriving whether nwell and deep nwell belong to the same
net or different nets. This membership can be derived from GDS
connectivity; the deck does not code that distinction.

Layers involved: dnwell (64/18), nwell (64/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### difftap.4

Entry: p026-difftap_dotdash.csv:7.

> Min tap bound by one diffusion

Source: p026-difftap_dotdash.csv, CSV record 7.

Published figure: 0.290 .

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: rests on how the reader types diff and tap by implant

Deck magic_drc: partial. Its limits: only opposite-doped butting (p-tap on
n-diff, n-tap on p-diff) is checked; a tap butted to a diff of its own
doping is not

- Output: Butting tap length < %d (diff/tap.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4224.

- Output: Butting tap length < %d (diff/tap.4). Source:
sky130A/libs.tech/magic/sky130A.tech:4225.

Reading detail: sky130A.tech:4224: Butting tap length < %d (diff/tap.4)

Reading detail: sky130A.tech:4225: (same, n-tap on p-diff)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): A tap butted to a same-doped diff

Layers involved: diff (65/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### difftap.5

Entry: p026-difftap_dotdash.csv:8.

> Min tap bound by two diffusions

Source: p026-difftap_dotdash.csv, CSV record 8.

Published figure: 0.400 .

Published flags: P.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: rests on how the reader types diff and tap by implant

Deck magic_drc: partial. Its limits: only a tap between two opposite-doped
diffs; the message calls the tap width NSDM/PSDM width

- Output: NSDM width < %d (diff/tap.5). Source:
sky130A/libs.tech/magic/sky130A.tech:4299.

- Output: PSDM width < %d (diff/tap.5). Source:
sky130A/libs.tech/magic/sky130A.tech:4300.

Reading detail: sky130A.tech:4299: NSDM width < %d (diff/tap.5)

Reading detail: sky130A.tech:4300: PSDM width < %d (diff/tap.5)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): A tap between two same-doped diffs

Layers involved: diff (65/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### difftap.6

Entry: p026-difftap_dotdash.csv:9.

> Diff and tap are not allowed to extend beyond their abutting edge

Source: p026-difftap_dotdash.csv, CSV record 9.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: edge4way corner semantics read from Magic's DRCbasic.c (corner
types tested on the first-layer side), not run

Deck magic_drc: partial. Its limits: these 0.125 um corner rules flag a
diff or tap continuing past the end of an opposite-doped butting edge;
same-doped abutments are not checked; messages cite n/psd.5

- Output: N-Diffusion to P-tap spacing < %d across butted junction
(psd.5b). Source: sky130A/libs.tech/magic/sky130A.tech:4280.

Reading detail: sky130A.tech:4280-4287: N-Diffusion to P-tap / P-Diffusion
to N-tap spacing < %d across butted junction (psd.5a, psd.5b, nsd.5a,
nsd.5b)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Same-doped diff/tap abutments

Layers involved: diff (65/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: sky-magic-tap-enclosure.

#### difftap.7

Entry: p026-difftap_dotdash.csv:10.

> Spacing of diff/tap abutting edge to a non-conciding diff or tap edge

Source: p026-difftap_dotdash.csv, CSV record 10.

Published figure: 0.130 µm.

Published flags: NE.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: edge4way corner semantics read from Magic's DRCbasic.c, not
run

Deck magic_drc: partial. Its limits: figure 0.125 um, looser than the
manual and errors.csv (0.13 um): an offset of exactly 0.125 um passes;
same-doped abutments not checked

- Output: N-Diffusion to P-tap spacing < %d across butted junction
(psd.5b). Source: sky130A/libs.tech/magic/sky130A.tech:4280.

Reading detail: sky130A.tech:4280-4287: N-Diffusion to P-tap / P-Diffusion
to N-tap spacing < %d across butted junction (psd.5a, psd.5b, nsd.5a,
nsd.5b)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Offsets from 0.125 um to under 0.13
um, and same-doped abutments

Layers involved: diff (65/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: sky-magic-tap-enclosure.

#### difftap.8

Entry: p026-difftap_dotdash.csv:11.

> Enclosure of (p+) diffusion by N-well. Rule exempted inside UHVI.

Source: p026-difftap_dotdash.csv, CSV record 11.

Published figure: 0.180 µm.

Published flags: DE, NE, P.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: follows from the cifinput recipes; whether SkyWater's own
enclosure check flags p+ diff wholly outside nwell is not stated

Deck magic_drc: partial. Its limits: p+ diff (65/20) lying wholly outside
nwell is read as a p-tap (psdarea; pfetexpand is never defined, so its
and-not is empty) and is not flagged; a pfet gate always passes, as the
reader grows nwell 0.18 um around it

- Output: N-well overlap of P-Diffusion < %d (diff/tap.8). Source:
sky130A/libs.tech/magic/sky130A.tech:4254.

Reading detail: sky130A.tech:4254: N-well overlap of P-Diffusion < %d
(diff/tap.8)

Reading detail: sky130A.tech:2823: templayer psdarea ... and-not
pfetexpand

Reading detail: sky130A.tech:2647: layer nwell pfetarea ... grow 180

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): p+ diff entirely outside nwell (Magic
reads it as a p-tap)

Layers involved: diff (65/20), nwell (64/20), tap (65/44), uhvi (74/22).

Device classes involved: sky130_fd_pr__esd_pfet_g5v0d10v5,
sky130_fd_pr__pfet_01v8, sky130_fd_pr__pfet_01v8_hvt,
sky130_fd_pr__pfet_01v8_lvt, sky130_fd_pr__pfet_20v0,
sky130_fd_pr__pfet_extenddrain, sky130_fd_pr__pfet_g5v0d10v5,
sky130_fd_pr__pfet_g5v0d16v0, sky130_fd_pr__special_pfet_pass.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: A pfet drawn without nwell is still caught, as "P-tap
spacing to N-well (diff/tap.11)" (sky130A.tech:4246): its source/drain
read as p-tap touch the generated nwell.

Upstream findings: sky-magic-undefined-pfetexpand.

#### rpm.1b

Entry: p029-rpm_dotdash.csv:3.

> Min/Max prec_resistor width xhrpoly_0p35

Source: p029-rpm_dotdash.csv, CSV record 3.

Published figure: 0.350 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: Minimum only: a body wider than 0.35
passes (the tech file's note at :4838 says the discrete widths aren't
checked); the message misnames the rule 'P+ poly.1a'

- Output: xhrpoly resistor width < %d (P+ poly.1a). Source:
sky130A/libs.tech/magic/sky130A.tech:4839.

Reading detail: sky130A.tech:4839: xhrpoly resistor width < %d (P+
poly.1a)

Deck klayout_drc: none. Its limits: No resistor width check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The maximum (width exactly 0.35 um)
isn't checked

Layers involved: poly (66/20), poly:res (66/13), psdm (94/20), rpm
(86/20).

Device classes involved: sky130_fd_pr__res_high_po_0p35.

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: sky-magic-rpm-name.

#### rpm.9

Entry: p029-rpm_dotdash.csv:20.

> Min space, no overlap, between prec_resistor and hvntm

Source: p029-rpm_dotdash.csv, CSV record 20.

Published figure: 0.185 µm.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: partial. Its limits: Checks MV N+ diffusion, not hvntm

- Output: Distance from precision resistor to MV N+ device < 0.585um
(rpm.3 + rpm.9 + hvntm.3). Source:
sky130A/libs.tech/magic/sky130A.tech:4375.

Reading detail: sky130A.tech:4375: Distance from precision resistor to MV
N+ device < 0.585um (rpm.3 + rpm.9 + hvntm.3)

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Drawn hvntm unchecked

Layers involved: hvntm (125/20), poly (66/20), poly:res (66/13), psdm
(94/20), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### n/psd.9

Entry: p032-n_psd_dotdash.csv:10.

> Diff and tap must be enclosed by their corresponding implant layers.
> Rule exempted for - diff inside "advSeal_6um* OR cuPillarAdvSeal_6um*"
> pcell for SKY130P*/SP8P*/SKY130DI-5R-CSMC flows - diff rings around the
> die at min total L>1000 um and W=0.3 um - gated_npn -
> :drc_tag:`areaid.zer`.

Source: p032-n_psd_dotdash.csv, CSV record 10.

Published flags: DE.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: follows from the cifinput recipes, not run

Deck magic_drc: partial. Its limits: no direct check: diff without implant
is read as p-diff, so outside nwell it fails the nwell enclosure (as
diff/tap.8) but inside nwell it passes; tap without implant inherits a
nearby tap's doping or is dropped

- Output: N-well overlap of P-Diffusion < %d (diff/tap.8). Source:
sky130A/libs.tech/magic/sky130A.tech:4254.

Reading detail: sky130A.tech:2686: layer pdiff DIFF,... and-not NSDM

Reading detail: sky130A.tech:4254: N-well overlap of P-Diffusion < %d
(diff/tap.8)

Reading detail: sky130A.tech:3006, 3014: untyped tap takes the doping of
an implanted tap within 0.5 um

Deck klayout_drc: none. Its limits: no implant-coverage check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Diff inside nwell, and tap, not
covered by its implant

Layers involved: diff (65/20), nsdm (93/44), poly (66/20), psdm (94/20),
tap (65/44).

Areas involved: areaid.zer.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### licon.4

Entry: p034-licon_dotdash.csv:10.

> Licon1 must overlap li1 and (poly or diff or tap)

Source: p034-licon_dotdash.csv, CSV record 10.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Magic's contact model; LVS may notice the missing connection

Deck magic_drc: partial. Its limits: No rule: cifinput builds contacts
only from CONT under LI on poly/diff/tap (sky130A.tech:3133, :3219); a
licon wholly without li, or wholly off poly/diff/tap, becomes
barecont/barelicont, is copied up and dropped (:3856, :3868). One partly
covered leaves a contact tile under 0.17, which licon.1's width rules flag

- Output: N-diffusion contact width < %d (licon.1). Source:
sky130A/libs.tech/magic/sky130A.tech:4442.

Reading detail: sky130A.tech:4442: N-diffusion contact width < %d
(licon.1)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): A licon with no li over it, or no
poly/diff/tap under it, passes both decks

Layers involved: diff (65/20), li1 (67/20), licon1 (66/44), poly (66/20),
tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### licon.18

Entry: p034-licon_dotdash.csv:31.

> Npc must enclose poly_licon

Source: p034-licon_dotdash.csv, CSV record 31.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: NPC is ignored as an input layer
(sky130A.tech:2356); it is only a condition of xhrpoly recognition at line
3116. No drawn-NPC enclosure check runs.

Deck klayout_drc: partial. Its limits: The active licon.6 outputs check
poly licons only inside areaid.ce (81/2), at 0.045 um enclosure. Poly
licons outside that core area are not checked by these outputs.

- Output: licon.6. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:784.

- Output: licon.6. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:788.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): NPC enclosure of poly licons outside
areaid.ce (81/2) is not checked. The core-only licon.6 outputs do not
establish enclosure in the periphery.

Layers involved: areaid.ce (81/2), licon1 (66/44), npc (95/20), poly
(66/20).

Areas involved: areaid.ce.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### capm.3

Entry: p036-capm_dotdash.csv:5.

> Minimum enclosure of capm (top_plate) by met2

Source: p036-capm_dotdash.csv, CSV record 5.

Published figure: N/A N/A.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: partial. Its limits: Magic reads capm only where it
overlaps met3 (sky130A.tech:3540): capm crossing a met3 edge is flagged,
capm with no met3 under it vanishes

- Output: Metal3 must surround MiM cap by %d (capm.3). Source:
sky130A/libs.tech/magic/sky130A.tech:4899.

Reading detail: sky130A.tech:4899: Metal3 must surround MiM cap by %d
(capm.3)

Deck klayout_drc: partial. Its limits: enclosing doesn't report capm
extending outside met3 (KLayout's documented behaviour) and there is no
capm.not(m3)

- Output: capm.3. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:825.

Reading detail: sky130A_mr.drc:826: capm.3

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Capm with no met3 under it is
unchecked

Layers involved: capm (89/44), met3 (70/20).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do. The unterminated quote on the line before
(sky130A.tech:4897, capm.7) doesn't swallow this rule: Magic's tokenizer
reads one physical line at a time

Upstream findings: sky-klayout-mim-enclosures.

#### m1.3b

Entry: p038-m1_dotdash.csv:6.

> Min. spacing of huge_met1 to metal1 excluding features checked by m1.3a

Source: p038-m1_dotdash.csv, CSV record 6.

Published figure: 0.280 µm.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Source shows both PDK huge extractions lose exactly 3.000 um;
the inclusive manual reading exposes that remaining case.

Deck magic_drc: partial. Its limits: The strict 1.500 um opening excludes
exactly 3.000 um, which the manual minimum W and L 3 is read as including.

- Output: Metal1 > 3um spacing to unrelated m1 < %d (met1.3b). Source:
sky130A/libs.tech/magic/sky130A.tech:4613.

- Output: Metal1 > 3um spacing to unrelated m1 < %d (met1.3b). Source:
sky130A/libs.tech/magic/sky130A.tech:4615.

Reading detail: sky130A.tech:4613: Metal1 > 3um spacing to unrelated m1 <
%d (met1.3b)

Reading detail: sky130A.tech:4615: Metal1 > 3um spacing to unrelated m1 <
%d (met1.3b)

Deck klayout_drc: partial. Its limits: The strict 1.500 um opening
excludes exactly 3.000 um, which the manual minimum W and L 3 is read as
including.

- Output: m1.3ab. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:993.

Reading detail: sky130A_mr.drc:990: m1.3ab

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case exact_huge_threshold (not_coded): At the assumptions' inclusive HugeM
minimum W and L, exactly 3.000 um is huge. Both PDK decks lose that
boundary; the own deck fills the attached-feature rule only, not direct
huge-boundary spacing.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: HugeM minimum W and L 3 um is read as inclusive. The
attached-feature boundary is checked by the own deck, but this separate
direct-spacing rule remains unchecked at exactly 3.000 um.

Upstream findings: sky-huge-exact-threshold.

#### m1.4a

Entry: p038-m1_dotdash.csv:8.

> Mcon must be enclosed by Met1 by at least (for cell names
> "s8cell_ee_plus_sseln_a", "s8cell_ee_plus_sseln_b",
> "s8cell_ee_plus_sselp_a", "s8cell_ee_plus_sselp_b", "s8fpls_pl8", and
> "s8fs_cmux4_fm")

Source: p038-m1_dotdash.csv, CSV record 8.

Published figure: 0.005 µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: partial. Its limits: m1.4a_a is in_cell6_m1.not(m1),
met1 minus met1, always empty: the must-be-enclosed check (r794) is
vacuous

- Output: m1.4a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1025.

- Output: m1.4a_a. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1030.

Reading detail: sky130A_mr.drc:1025: m1.4a

Reading detail: sky130A_mr.drc:1030: m1.4a_a

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): not coded m1.4a_a is
in_cell6_m1.not(m1), met1 minus met1, always empty: the must-be-enclosed
check (r794) is vacuous

Layers involved: mcon (67/44), met1 (68/20).

Device classes involved: s8cell_ee_plus_sseln_a, s8cell_ee_plus_sseln_b,
s8cell_ee_plus_sselp_a, s8cell_ee_plus_sselp_b, s8fpls_pl8, s8fs_cmux4_fm.

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: sky-klayout-m1-dead-code.

#### m2.3b

Entry: p040-m2_dotdash.csv:6.

> Min. spacing of huge_met2 to metal2 excluding features checked by m2.3a

Source: p040-m2_dotdash.csv, CSV record 6.

Published figure: 0.280 µm.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Source shows both PDK huge extractions lose exactly 3.000 um;
the inclusive manual reading exposes that remaining case.

Deck magic_drc: partial. Its limits: The strict 1.500 um opening excludes
exactly 3.000 um, which the manual minimum W and L 3 is read as including.

- Output: Metal2 > 3um spacing to unrelated m2 < %d (met2.3b). Source:
sky130A/libs.tech/magic/sky130A.tech:4651.

- Output: Metal2 > 3um spacing to unrelated m2 < %d (met2.3b). Source:
sky130A/libs.tech/magic/sky130A.tech:4653.

Reading detail: sky130A.tech:4651: Metal2 > 3um spacing to unrelated m2 <
%d (met2.3b)

Reading detail: sky130A.tech:4653: Metal2 > 3um spacing to unrelated m2 <
%d (met2.3b)

Deck klayout_drc: partial. Its limits: The strict 1.500 um opening
excludes exactly 3.000 um, which the manual minimum W and L 3 is read as
including.

- Output: m2.3ab. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1152.

Reading detail: sky130A_mr.drc:1149: m2.3ab

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case exact_huge_threshold (not_coded): At the assumptions' inclusive HugeM
minimum W and L, exactly 3.000 um is huge. Both PDK decks lose that
boundary; the own deck fills the attached-feature rule only, not direct
huge-boundary spacing.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: HugeM minimum W and L 3 um is read as inclusive. The
attached-feature boundary is checked by the own deck, but this separate
direct-spacing rule remains unchecked at exactly 3.000 um.

Upstream findings: sky-huge-exact-threshold.

#### m3.3d

Entry: p042-m3_dotdash.csv:8.

> Min. spacing of huge_met3 to metal3 excluding features checked by m3.3a

Source: p042-m3_dotdash.csv, CSV record 8.

Published figure: 0.400 µm.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Source shows both PDK huge extractions lose exactly 3.000 um;
the inclusive manual reading exposes that remaining case.

Deck magic_drc: partial. Its limits: The strict 1.500 um opening excludes
exactly 3.000 um, which the manual minimum W and L 3 is read as including.

- Output: Metal3 > 3um spacing to unrelated m3 < %d (met3.3d). Source:
sky130A/libs.tech/magic/sky130A.tech:4689.

Reading detail: sky130A.tech:4689: Metal3 > 3um spacing to unrelated m3 <
%d (met3.3d)

Deck klayout_drc: partial. Its limits: The strict 1.500 um opening
excludes exactly 3.000 um, which the manual minimum W and L 3 is read as
including.

- Output: m3.3cd. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1267.

Reading detail: sky130A_mr.drc:1267: m3.3cd

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case exact_huge_threshold (not_coded): At the assumptions' inclusive HugeM
minimum W and L, exactly 3.000 um is huge. Both PDK decks lose that
boundary; the own deck fills the attached-feature rule only, not direct
huge-boundary spacing.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: HugeM minimum W and L 3 um is read as inclusive. The
attached-feature boundary is checked by the own deck, but this separate
direct-spacing rule remains unchecked at exactly 3.000 um.

Upstream findings: sky-huge-exact-threshold.

#### m4.5b

Entry: p044-m4_dotdash.csv:9.

> Min. spacing of huge_met4 to metal4 excluding features checked by m4.5a

Source: p044-m4_dotdash.csv, CSV record 9.

Published figure: 0.400 µm.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: Source shows both PDK huge extractions lose exactly 3.000 um;
the inclusive manual reading exposes that remaining case.

Deck magic_drc: partial. Its limits: The strict 1.500 um opening excludes
exactly 3.000 um, which the manual minimum W and L 3 is read as including.

- Output: Metal4 > 3um spacing to unrelated m4 < %d (met4.5b). Source:
sky130A/libs.tech/magic/sky130A.tech:4725.

Reading detail: sky130A.tech:4725: Metal4 > 3um spacing to unrelated m4 <
%d (met4.5b)

Deck klayout_drc: partial. Its limits: The strict 1.500 um opening
excludes exactly 3.000 um, which the manual minimum W and L 3 is read as
including.

- Output: m4.5ab. Source:
sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1355.

Reading detail: sky130A_mr.drc:1355: m4.5ab

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case exact_huge_threshold (not_coded): At the assumptions' inclusive HugeM
minimum W and L, exactly 3.000 um is huge. Both PDK decks lose that
boundary; the own deck fills the attached-feature rule only, not direct
huge-boundary spacing.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: HugeM minimum W and L 3 um is read as inclusive. The
attached-feature boundary is checked by the own deck, but this separate
direct-spacing rule remains unchecked at exactly 3.000 um.

Upstream findings: sky-huge-exact-threshold.

## none

### not_geometric

#### x.4

Entry: p018-x_dotdash.csv:12.

> Electrical DR cover layout guidelines for electromigration

Source: p018-x_dotdash.csv, CSV record 12.

Published flags: NC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case operating_data (not_geometric): The rule needs operating current or
other electrical data absent from GDS.

No feature prerequisite: This general electrical-design guideline needs
operating currents and limits, not a particular GDS layer, area or device
class.

### whole_chip

#### x.\n12a\n12b\n12c

Entry: p018-x_dotdash.csv:23.

> To comply with the minimum spacing requirement for layer X in the frame:
> - Spacing of :drc_tag:`areaid.mt` to any non-ID layer - Enclosure of any
> non-ID layer by :drc_tag:`areaid.mt` - Rules exempted for cells with
> name "*_buildspace"

Source: p018-x_dotdash.csv, CSV record 23.

Published flags: F.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.mt (81/10).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.12d

Entry: p018-x_dotdash.csv:24.

> Spacing of :drc_tag:`areaid.mt` to huge_metX (Exempt met3.dg)

Source: p018-x_dotdash.csv, CSV record 24.

Published figure: N/A N/A.

Published flags: F.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.mt (81/10), met1 (68/20), met2 (69/20), met3
(70/20), met4 (71/20), met5 (72/20).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.12d

Entry: p018-x_dotdash.csv:25.

> Spacing of :drc_tag:`areaid.mt` to huge_metX (Exempt met5.dg)

Source: p018-x_dotdash.csv, CSV record 25.

Published flags: F.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.mt (81/10), met1 (68/20), met2 (69/20), met3
(70/20), met4 (71/20), met5 (72/20).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.12e

Entry: p018-x_dotdash.csv:26.

> Enclosure of huge_metX by :drc_tag:`areaid.mt` (Exempt met3.dg)

Source: p018-x_dotdash.csv, CSV record 26.

Published figure: N/A N/A.

Published flags: F.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.mt (81/10), met1 (68/20), met2 (69/20), met3
(70/20), met4 (71/20), met5 (72/20).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.12e

Entry: p018-x_dotdash.csv:27.

> Enclosure of huge_metX by :drc_tag:`areaid.mt` (Exempt met5.dg)

Source: p018-x_dotdash.csv, CSV record 27.

Published flags: F.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.mt (81/10), met1 (68/20), met2 (69/20), met3
(70/20), met4 (71/20), met5 (72/20).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.19

Entry: p018-x_dotdash.csv:35.

> Lower left corner of the seal ring should be at origin i.e (0,0)

Source: p018-x_dotdash.csv, CSV record 35.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.sl (81/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.23a

Entry: p018-x_dotdash.csv:39.

> :drc_tag:`areaid.sl` must not overlap diff

Source: p018-x_dotdash.csv, CSV record 39.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.sl (81/1), diff (65/20).

Areas involved: areaid.sl.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.23b

Entry: p018-x_dotdash.csv:40.

> diff cannot straddle :drc_tag:`areaid.sl`

Source: p018-x_dotdash.csv, CSV record 40.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.sl (81/1), diff (65/20).

Areas involved: areaid.sl.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.23c

Entry: p018-x_dotdash.csv:41.

> :drc_tag:`areaid.sl` must not overlap tap, poly, li1 and metX

Source: p018-x_dotdash.csv, CSV record 41.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.sl (81/1), li1 (67/20), met1 (68/20), met2
(69/20), met3 (70/20), met4 (71/20), met5 (72/20), poly (66/20), tap
(65/44).

Areas involved: areaid.sl.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.23d

Entry: p018-x_dotdash.csv:42.

> :drc_tag:`areaid.sl` must not overlap tap, poly

Source: p018-x_dotdash.csv, CSV record 42.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.sl (81/1), poly (66/20), tap (65/44).

Areas involved: areaid.sl.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.23e

Entry: p018-x_dotdash.csv:43.

> areaid:sl must not overlap li1 and metX for pcell "advSeal_6um"

Source: p018-x_dotdash.csv, CSV record 43.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.sl (81/1), li1 (67/20), met1 (68/20), met2
(69/20), met3 (70/20), met4 (71/20), met5 (72/20).

Areas involved: areaid.sl.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.26

Entry: p018-x_dotdash.csv:47.

> "advSeal_6um" pcell must overlap diff

Source: p018-x_dotdash.csv, CSV record 47.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.sl (81/1), diff (65/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.28

Entry: p018-x_dotdash.csv:49.

> Min width of :drc_tag:`areaid.sl`

Source: p018-x_dotdash.csv, CSV record 49.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case chip_context (whole_chip): The configured decks do not check this
whole-chip requirement.

Layers involved: areaid.sl (81/1).

Areas involved: areaid.sl.

Scope: Read the quoted rule for feature alternatives and exceptions.

### flagged

#### x.7

Entry: p018-x_dotdash.csv:15.

> Mask layer line and space checks must be done on all layers (checked
> with s.x rules)

Source: p018-x_dotdash.csv, CSV record 15.

Published flags: NC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): The configured decks do not code this
published flag or guideline. Published flags: NC.

Layers involved: cdnm (48/0), cfom (23/0), chvntm (39/0), chvtpm (97/0),
chvtrm (98/0), cldntm (11/0), cli1m (56/0), clicm1 (43/0), clvom (46/0),
clvtnm (25/0), cmm1 (36/0), cmm2 (41/0), cmm3 (34/0), cmm4 (51/0), cmm5
(59/0), cncm (17/0), cnpc (49/0), cnsdm (30/0), cnsm (22/0), cntm (27/0),
cnwm (21/0), conom (88/0), cp1m (28/0), cpdm (37/0), cpsdm (32/0), crpm
(96/0), ctm1 (35/0), ctunm (20/0), cviam (40/0), cviam2 (44/0), cviam3
(50/0), cviam4 (58/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.8

Entry: p018-x_dotdash.csv:16.

> Use of areaid "core" layer ("coreid") must be approved by technology

Source: p018-x_dotdash.csv, CSV record 16.

Published flags: NC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): The configured decks do not code this
published flag or guideline. Published flags: NC.

Areas involved: coreid.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.15b

Entry: p018-x_dotdash.csv:31.

> Rule X.15a exempted for cpmm.dg inside cellnames "PadPLfp", "padPLhp",
> "padPLstg" and "padPLwlbi" (for the SKY130di-5r-gsmc flow)

Source: p018-x_dotdash.csv, CSV record 31.

Published flags: EXEMPT.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): The configured decks do not code this
published flag or guideline. Published flags: EXEMPT.

Layers involved: pad (76/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.18

Entry: p018-x_dotdash.csv:34.

> | Use redundant mcon, via, via2, via3 and via4 (Locations where
> additional vias/contacts can be added to existing single vias/contacts
> will be identified by this rule). | Single via under
> :drc_tag:`areaid.core` and :drc_tag:`areaid.standarc` are excluded from
> the single via check

Source: p018-x_dotdash.csv, CSV record 34.

Published flags: RR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): The configured decks do not code this
published flag or guideline. Published flags: RR.

Layers involved: mcon (67/44), via (68/44), via2 (69/44), via3 (70/44),
via4 (71/44).

Areas involved: areaid.core, areaid.standarc.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.23f

Entry: p018-x_dotdash.csv:44.

> areaid:SubstrateCut (:drc_tag:`areaid.st`, local_sub) must not straddle
> p+ tap

Source: p018-x_dotdash.csv, CSV record 44.

Published flags: RR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): The configured decks do not code this
published flag or guideline. Published flags: RR.

Layers involved: areaid.st (81/53), tap (65/44).

Areas involved: areaid.SubstrateCut, areaid.st.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.27

Entry: p018-x_dotdash.csv:48.

> | If the sealring is present, then partnum is required. To exempt the
> requirement, place text.dg saying "partnum_not_necessary". |
> "partnum*block" pcell should be used instead of "partnum*" pcells

Source: p018-x_dotdash.csv, CSV record 48.

Published figure: N/A N/A.

Published flags: RR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): The configured decks do not code this
published flag or guideline. Published flags: RR.

Layers involved: areaid.sl (81/1), text (83/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### difftap.12

Entry: p026-difftap_dotdash.csv:15.

> ESD_nwell_tap is considered shorted to the abutting diff

Source: p026-difftap_dotdash.csv, CSV record 15.

Published flags: NC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): The configured decks do not code this
published flag or guideline. Published flags: NC.

Layers involved: diff (65/20), nwell (64/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### licon.12

Entry: p034-licon_dotdash.csv:25.

> Max SD width without licon

Source: p034-licon_dotdash.csv, CSV record 25.

Published figure: 5.700 µm.

Published flags: NC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): The configured decks do not code this
published flag or guideline. Published flags: NC.

Layers involved: diff (65/20), licon1 (66/44), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### li.2.-

Entry: p035-li_dotdash_dotdash.csv:4.

> Max ratio of length to width of LI without licon or mcon

Source: p035-li_dotdash_dotdash.csv, CSV record 4.

Published figure: 10.000 µm.

Published flags: NC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): The configured decks do not code this
published flag or guideline. Published flags: NC.

Layers involved: li1 (67/20), licon1 (66/44), mcon (67/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m1.pd.1

Entry: p038-m1_dotdash.csv:12.

> Min MM1_oxide_Pattern_density

Source: p038-m1_dotdash.csv, CSV record 12.

Published figure: 0.7 \-.

Published flags: RR, AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): not coded Published flags: RR, AL.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m1.pd.2a

Entry: p038-m1_dotdash.csv:13.

> Rule m1.pd.1 has to be checked by dividing the chip into square regions
> of width and length equal to …

Source: p038-m1_dotdash.csv, CSV record 13.

Published figure: 700 µm.

Published flags: A, AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): not coded Published flags: A, AL.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m1.pd.2b

Entry: p038-m1_dotdash.csv:14.

> Rule m1.pd.1 has to be checked by dividing the chip into steps of …

Source: p038-m1_dotdash.csv, CSV record 14.

Published figure: 70 .

Published flags: A, AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): not coded Published flags: A, AL.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m2.3c

Entry: p040-m2_dotdash.csv:7.

> Min spacing between floating_met2 with AR_met2_A >= 0.05 and AR_met2_B
> =< 0.032, outside areaid:sc must be greater than

Source: p040-m2_dotdash.csv, CSV record 7.

Published figure: 0.145 µm.

Published flags: RR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded; FLOATING_MET's m2.x (1159)
is a different check and is off

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): not coded not coded; FLOATING_MET's
m2.x (1159) is a different check and is off Published flags: RR.

Layers involved: areaid.sc (81/4), met2 (69/20), via (68/44), via2
(69/44).

Areas involved: areaid.sc.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m2.pd.1

Entry: p040-m2_dotdash.csv:12.

> Min MM2_oxide_Pattern_density

Source: p040-m2_dotdash.csv, CSV record 12.

Published figure: 0.7 \-.

Published flags: RR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): not coded Published flags: RR.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m2.pd.2a

Entry: p040-m2_dotdash.csv:13.

> Rule m2.pd.1 has to be checked by dividing the chip into square regions
> of width and length equal to …

Source: p040-m2_dotdash.csv, CSV record 13.

Published figure: 700 µm.

Published flags: A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): not coded Published flags: A.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m2.pd.2b

Entry: p040-m2_dotdash.csv:14.

> Rule m2.pd.1 has to be checked by dividing the chip into steps of …

Source: p040-m2_dotdash.csv, CSV record 14.

Published figure: 70 .

Published flags: A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): not coded Published flags: A.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m3.pd.1

Entry: p042-m3_dotdash.csv:14.

> Min MM3_oxide_Pattern_density

Source: p042-m3_dotdash.csv, CSV record 14.

Published figure: 0.7 \-.

Published flags: RR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density check

Deck klayout_drc: none. Its limits: no density check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): no density check Published flags: RR.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m3.pd.2a

Entry: p042-m3_dotdash.csv:15.

> Rule m3.pd.1 has to be checked by dividing the chip into square regions
> of width and length equal to …

Source: p042-m3_dotdash.csv, CSV record 15.

Published figure: 700 µm.

Published flags: A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density check

Deck klayout_drc: none. Its limits: no density check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): no density check Published flags: A.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m3.pd.2b

Entry: p042-m3_dotdash.csv:16.

> Rule m3.pd.1 has to be checked by dividing the chip into steps of …

Source: p042-m3_dotdash.csv, CSV record 16.

Published figure: 70 .

Published flags: A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density check

Deck klayout_drc: none. Its limits: no density check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): no density check Published flags: A.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m4.pd.1

Entry: p044-m4_dotdash.csv:11.

> Min MM4_oxide_Pattern_density

Source: p044-m4_dotdash.csv, CSV record 11.

Published figure: 0.7 \-.

Published flags: RR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density check

Deck klayout_drc: none. Its limits: no density check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): no density check Published flags: RR.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m4.pd.2a

Entry: p044-m4_dotdash.csv:12.

> Rule m4.pd.1 has to be checked by dividing the chip into square regions
> of width and length equal to …

Source: p044-m4_dotdash.csv, CSV record 12.

Published figure: 700 µm.

Published flags: A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density check

Deck klayout_drc: none. Its limits: no density check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): no density check Published flags: A.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m4.pd.2b

Entry: p044-m4_dotdash.csv:13.

> Rule m4.pd.1 has to be checked by dividing the chip into steps of …

Source: p044-m4_dotdash.csv, CSV record 13.

Published figure: 70 .

Published flags: A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density check

Deck klayout_drc: none. Its limits: no density check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case published_guidance (flagged): no density check Published flags: A.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### other_check

#### x.11

Entry: p018-x_dotdash.csv:20.

> Metal fuses are drawn in met2

Source: p018-x_dotdash.csv, CSV record 20.

Published figure: N/A N/A.

Published flags: LVS.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case connectivity (other_check): This is a connectivity or
device-recognition requirement for LVS or ERC; these DRC decks do not
check it.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.11

Entry: p018-x_dotdash.csv:21.

> Metal fuses are drawn in met3

Source: p018-x_dotdash.csv, CSV record 21.

Published figure: N/A N/A.

Published flags: LVS.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case connectivity (other_check): This is a connectivity or
device-recognition requirement for LVS or ERC; these DRC decks do not
check it.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.11

Entry: p018-x_dotdash.csv:22.

> Metal fuses are drawn in met4

Source: p018-x_dotdash.csv, CSV record 22.

Published flags: LVS.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case connectivity (other_check): This is a connectivity or
device-recognition requirement for LVS or ERC; these DRC decks do not
check it.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### via2.X.1

Entry: p041-via2_dotdash.csv:2.

> Via2 connects met2 to met3 in the SKY130T*/SKY130P*/SP8Q/SP8P* flow and
> met2/capm to met3 in the SKY130DI* flow.

Source: p041-via2_dotdash.csv, CSV record 2.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: nothing to check

Deck klayout_drc: none. Its limits: nothing to check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case connectivity (other_check): nothing to check

Layers involved: capm (89/44), met2 (69/20), met3 (70/20), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### no_figure

#### x.20

Entry: p018-x_dotdash.csv:36.

> Min spacing between pins on the same layer (center to center); Check
> enabled by switch "IP_block"

Source: p018-x_dotdash.csv, CSV record 36.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case unpublished_figure (no_figure): The required figure or allowed list
is not published in these sources.

Layers involved: diff:pin (65/16), li1:pin (67/16), met1:pin (68/16),
met2:pin (69/16), met3:pin (70/16), met4:pin (71/16), met5:pin (72/16),
poly:pin (66/16).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### capm.12

Entry: p036-capm_dotdash.csv:13.

> Max area of capm (um^2)

Source: p036-capm_dotdash.csv, CSV record 13.

Published figure: N/A N/A.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: No check

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case unpublished_figure (no_figure): Maximum capm area unchecked

Layers involved: capm (89/44).

Device classes involved: sky130_fd_pr__cap_mim_m3_1.

Scope: MiM on met3 in this variant; the quoted manual describes the met2
flow.

Interpretation: The manual gives N/A for the met2 MiM flow. This reading
translates met2 to met3, via2 to via3 and via to via2 for this variant, as
the decks do. Manual N/A

### not_coded

#### x.1a

Entry: p018-x_dotdash.csv:2.

> p1m.md (OPC), DECA and AMKOR layers (pi1.dg, pmm.dg, rdl.dg, pi2.dg,
> ubm.dg, bump.dg) and mask data for p1m, met1, via, met2 must be on a
> grid of mm

Source: p018-x_dotdash.csv, CSV record 2.

Published figure: 0.001 mm.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: cmm1 (36/0), cmm2 (41/0), cp1m (28/0), cviam (40/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Value 0.001 um (the manual prints mm). KLayout checks
drawn met1/via/met2 on 0.005 um under x.1b.

#### x.2a

Entry: p018-x_dotdash.csv:8.

> Analog circuits identified by :drc_tag:`areaid.analog` to use
> rectangular diff and tap geometries only; that are not to be merged into
> more complex shapes (T's or L's)

Source: p018-x_dotdash.csv, CSV record 8.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: diff (65/20), tap (65/44).

Areas involved: areaid.analog.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.5

Entry: p018-x_dotdash.csv:13.

> All "pin"polygons must be within the "drawing" polygons of the layer

Source: p018-x_dotdash.csv, CSV record 13.

Published flags: AL.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: pin shapes are read as part of their
layer, so a pin outside its drawing becomes drawn metal instead of an
error; it can even hide a drawing shape's width or spacing error

Reading detail: sky130A.tech:3503: layer locali LI,LITXT,LIPIN

Reading detail: sky130A.tech:3526: layer m1 MET1,MET1TXT,MET1PIN (likewise
m2-m5, poly, diff)

Deck klayout_drc: none. Its limits: pin purposes are never read (layers
are fetched as xx/20)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Pins outside their drawing shapes go
unflagged

Layers involved: diff (65/20), diff:pin (65/16), li1 (67/20), li1:pin
(67/16), met1 (68/20), met1:pin (68/16), met2 (69/20), met2:pin (69/16),
met3 (70/20), met3:pin (70/16), met4 (71/20), met4:pin (71/16), met5
(72/20), met5:pin (72/16), poly (66/20), poly:pin (66/16).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.9

Entry: p018-x_dotdash.csv:17.

> Shapes on maskAdd or maskDrop layers ("serifs") are allowed in core
> only. Exempted are: - cfom md/mp inside "advSeal_6um* OR
> cuPillarAdvSeal_6um*" pcell - diff rings around the die at min total
> L>1000 um and W=0.3 um, and PMM/PDMM inside areaid:sl

Source: p018-x_dotdash.csv, CSV record 17.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: areaid.sl (81/1), cfom (23/0), cfom:mask_add (22/21),
cfom:mask_drop (22/22), chvtpm:mask_add (97/43), chvtpm:mask_drop (97/42),
cli1m:mask_add (115/43), cli1m:mask_drop (115/42), clicm1:mask_add
(106/43), clicm1:mask_drop (106/42), clvtnm:mask_add (25/43),
clvtnm:mask_drop (25/42), cnsdm:mask_add (29/21), cnsdm:mask_drop (29/22),
cntm:mask_add (26/21), cntm:mask_drop (26/22), cp1m:mask_add (33/43),
cp1m:mask_drop (33/42), cpsdm:mask_add (31/21), cpsdm:mask_drop (31/22),
diff (65/20).

Areas involved: areaid.sl.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.9

Entry: p018-x_dotdash.csv:18.

> Shapes on maskAdd or maskDrop layers ("serifs") are allowed in core
> only. PMM/PDMM inside areaid:sl are excluded.

Source: p018-x_dotdash.csv, CSV record 18.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: areaid.sl (81/1), cfom:mask_add (22/21), cfom:mask_drop
(22/22), chvtpm:mask_add (97/43), chvtpm:mask_drop (97/42), cli1m:mask_add
(115/43), cli1m:mask_drop (115/42), clicm1:mask_add (106/43),
clicm1:mask_drop (106/42), clvtnm:mask_add (25/43), clvtnm:mask_drop
(25/42), cnsdm:mask_add (29/21), cnsdm:mask_drop (29/22), cntm:mask_add
(26/21), cntm:mask_drop (26/22), cp1m:mask_add (33/43), cp1m:mask_drop
(33/42), cpsdm:mask_add (31/21), cpsdm:mask_drop (31/22).

Areas involved: areaid.sl.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.10

Entry: p018-x_dotdash.csv:19.

> Res purpose layer for (diff, poly) cannot overlap licon1

Source: p018-x_dotdash.csv, CSV record 19.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: the drop on read follows from the cifinput recipes, not run

Deck magic_drc: none. Its limits: a licon on poly under 66/13 inside rpm
matches no contact recipe and is dropped on read; the head is modelled as
one contact type, xpc

Reading detail: sky130A.tech:3219: templayer pcbase ... and-not RPM,URPM

Reading detail: sky130A.tech:3856: templayer barelicont ... and-not POLY

Deck klayout_drc: none. Its limits: no check that 66/13 (or 65/13) avoids
licon

Reading detail: sky130A_mr.drc:748: poly_rs used only to exempt precision
resistors from licon checks

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): A licon overlapping 66/13 (or diff
res id) is flagged by neither deck

Layers involved: diff (65/20), diff:res (65/13), licon1 (66/44), poly
(66/20), poly:res (66/13).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.13

Entry: p018-x_dotdash.csv:28.

> Spacing between features located across areaid:ce is checked by …

Source: p018-x_dotdash.csv, CSV record 28.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: areaid.ce (81/2).

Areas involved: areaid.ce.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.14

Entry: p018-x_dotdash.csv:29.

> Width of features straddling areaid:ce is checked by …

Source: p018-x_dotdash.csv, CSV record 29.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: areaid.ce (81/2).

Areas involved: areaid.ce.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.15a

Entry: p018-x_dotdash.csv:30.

> Drawn compatible, mask, and waffle-drop layers are allowed only inside
> areaid:mt (i.e., etest modules), or inside areaid:sl (i.e., between the
> outer and inner areaid:sl edges, but not in the die) or inside areaid:ft
> (i.e., frame, blankings). Exception: FOM/P1M/Metal waffle drop are
> allowed inside the die

Source: p018-x_dotdash.csv, CSV record 30.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: areaid.ft (81/12), areaid.mt (81/10), areaid.sl (81/1),
cdnm (48/0), cfom (23/0), cfom:mask_add (22/21), cfom:mask_drop (22/22),
cfom:waffle_drop (22/24), chvntm (39/0), chvtpm (97/0), chvtpm:mask_add
(97/43), chvtpm:mask_drop (97/42), chvtrm (98/0), cldntm (11/0), cli1m
(56/0), cli1m:mask_add (115/43), cli1m:mask_drop (115/42), clicm1 (43/0),
clicm1:mask_add (106/43), clicm1:mask_drop (106/42), clvom (46/0), clvtnm
(25/0), clvtnm:mask_add (25/43), clvtnm:mask_drop (25/42), cmm1 (36/0),
cmm1:waffle_drop (62/24), cmm2 (41/0), cmm2:waffle_drop (105/52), cmm3
(34/0), cmm3:waffle_drop (107/24), cmm4 (51/0), cmm4:waffle_drop (112/4),
cmm5 (59/0), cmm5:waffle_drop (117/4), cncm (17/0), cnpc (49/0), cnsdm
(30/0), cnsdm:mask_add (29/21), cnsdm:mask_drop (29/22), cnsm (22/0), cntm
(27/0), cntm:mask_add (26/21), cntm:mask_drop (26/22), cnwm (21/0), conom
(88/0), cp1m (28/0), cp1m:mask_add (33/43), cp1m:mask_drop (33/42),
cp1m:waffle_drop (33/24), cpdm (37/0), cpsdm (32/0), cpsdm:mask_add
(31/21), cpsdm:mask_drop (31/22), crpm (96/0), ctm1 (35/0), ctunm (20/0),
cviam (40/0), cviam2 (44/0), cviam3 (50/0), cviam4 (58/0), fom (22/23).

Areas involved: areaid.ft, areaid.mt, areaid.sl.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout reads cfom (22/20, line 263) but never checks it.

#### x.17

Entry: p018-x_dotdash.csv:33.

> All labels must be within the "drawing" polygons of the layer; This
> check is enabled by using switch "floating_labels"; Identifies floating
> labels which appear as warnings in LVS. Using this check would enable
> cleaner LVS run; Not a gate for tapeout

Source: p018-x_dotdash.csv, CSV record 33.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: diff (65/20), poly (66/20), text (83/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.21

Entry: p018-x_dotdash.csv:37.

> prunde.dg is allowed only inside :drc_tag:`areaid.mt` or
> :drc_tag:`areaid.sc`

Source: p018-x_dotdash.csv, CSV record 37.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: LVS prune (84/44), areaid.mt (81/10), areaid.sc (81/4).

Areas involved: areaid.mt, areaid.sc.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout reads lvs_prune but never checks it.

#### x.22

Entry: p018-x_dotdash.csv:38.

> | No floating interconnects (poly, li1, met1-met5) or capm allowed; Rule
> flags interconnects with no path to poly, difftap or metal pins. Exempt
> floating layers can be excluded using poly_float, li1_float, m1_float,
> m2_float, m3_float, m4_float and m5_float text labels. Also flags an
> error if these text labels are placed on connected layers (not floating)
> and if the labels are not over the appropriate metal layer. | If
> floating interconnects need to be connected at a higher level (Parent IP
> or Full chip), such floating interconnects can be exempted using
> poly_tie, li1_tie, m1_tie, m2_tie, m3_tie, m4_tie and m5_tie text
> labels. | It is the responsibility of the IP owner and chip/product
> owner to communicate and agree to the node each of these texted lines is
> connected to, if there is any risk to how a line is tied, and to what
> node. | Only metals outside :drc_tag:`areaid.stdcell` are checked. | The
> following are exempt from x.22 violations: _techCD_ , inductor.dg,
> modulecut, capacitors and s8blerf The 'notPublicCell' switch will
> deactivate this rule

Source: p018-x_dotdash.csv, CSV record 38.

Published flags: RC.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none. Its limits: The floating-metal code (m1.x through
m5.x) runs only under FLOATING_MET, which this configuration leaves off.
It tests metal touching no via, not complete paths to devices or pins, and
has no corresponding poly, li1 or capm check.

Reading detail: sky130A_mr.drc:1041, 1159, 1268, 1356, 1436: m1.x-m5.x
("floating met..."), inside if FLOATING_MET

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Floating poly, li, met1-met5 and capm
are flagged by neither deck

Layers involved: capm (89/44), inductor (82/24), li1 (67/20), met1
(68/20), met2 (69/20), met3 (70/20), met4 (71/20), met5 (72/20), poly
(66/20), text (83/44).

Areas involved: areaid.stdcell.

Device classes involved: s8blerf.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: LVS may still show a floating piece as an extra net.

#### x.24

Entry: p018-x_dotdash.csv:45.

> condiode label must be in iso_pwell

Source: p018-x_dotdash.csv, CSV record 45.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: dnwell (64/18), nwell (64/20), text (83/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.25

Entry: p018-x_dotdash.csv:46.

> pnp.dg must be only within cell name "s8rf_pnp", "s8rf_pnp5x" or
> "s8tesd_iref_pnp", "stk14ecx_*"

Source: p018-x_dotdash.csv, CSV record 46.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: pnp (82/44).

Device classes involved: s8rf_pnp, s8rf_pnp5x, s8tesd_iref_pnp.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### x.29

Entry: p018-x_dotdash.csv:50.

> nfet must be enclosed by dnwell. Rule is checked when switch
> nfet_in_dnwell is turned on.

Source: p018-x_dotdash.csv, CSV record 50.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: diff (65/20), dnwell (64/18), nsdm (93/44), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### nwell.5a

Entry: p021-nwell_dotdash.csv:7.

> min enclosure of nwell by dnwell inside UHVI

Source: p021-nwell_dotdash.csv, CSV record 7.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: dnwell (64/18), nwell (64/20), uhvi (74/22).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### nwell.5b

Entry: p021-nwell_dotdash.csv:8.

> nwell inside UHVI must not be on the same net as nwell outside UHVI

Source: p021-nwell_dotdash.csv, CSV record 8.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: nwell (64/20), uhvi (74/22).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### difftap.2a

Entry: p026-difftap_dotdash.csv:4.

> Minimum channel width (Diff And Poly) for cell names
> "s8cell_ee_plus_sseln_a", "s8cell_ee_plus_sseln_b",
> "s8cell_ee_plus_sselp_a", "s8cell_ee_plus_sselp_b" , "s8fpls_pl8",
> "s8fpls_rdrv4" , "s8fpls_rdrv4f" and "s8fpls_rdrv8"

Source: p026-difftap_dotdash.csv, CSV record 4.

Published figure: NA µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: diff (65/20), poly (66/20), tap (65/44).

Device classes involved: s8cell_ee_plus_sseln_a, s8cell_ee_plus_sseln_b,
s8cell_ee_plus_sselp_a, s8cell_ee_plus_sselp_b, s8fpls_pl8, s8fpls_rdrv4,
s8fpls_rdrv4f, s8fpls_rdrv8.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### difftap.13

Entry: p026-difftap_dotdash.csv:16.

> Diffusion or the RF FETS in Table H5 is defined by Ldiff and Wdiff.

Source: p026-difftap_dotdash.csv, CSV record 16.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: diff (65/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### poly.X.1a

Entry: p028-poly_dotdash.csv:3.

> Min & max dummy_poly L is equal to min L allowed for corresponding
> device type (exempt rule for dummy_poly in cells listed on Table H3)

Source: p028-poly_dotdash.csv, CSV record 3.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Dummy-poly L unchecked

Layers involved: poly (66/20), text (83/44).

Device classes involved: sky130_fd_pr__esd_nfet_01v8,
sky130_fd_pr__esd_nfet_g5v0d10v5, sky130_fd_pr__esd_nfet_g5v0d10v5_nvt,
sky130_fd_pr__esd_pfet_g5v0d10v5, sky130_fd_pr__nfet_01v8,
sky130_fd_pr__nfet_01v8_lvt, sky130_fd_pr__nfet_03v3_nvt,
sky130_fd_pr__nfet_05v0_nvt, sky130_fd_pr__nfet_20v0,
sky130_fd_pr__nfet_20v0_iso, sky130_fd_pr__nfet_20v0_nvt,
sky130_fd_pr__nfet_20v0_zvt, sky130_fd_pr__nfet_extenddrain,
sky130_fd_pr__nfet_g11v0d16v0, sky130_fd_pr__nfet_g5v0d10v5,
sky130_fd_pr__nfet_g5v0d16v0, sky130_fd_pr__pfet_01v8,
sky130_fd_pr__pfet_01v8_hvt, sky130_fd_pr__pfet_01v8_lvt,
sky130_fd_pr__pfet_20v0, sky130_fd_pr__pfet_extenddrain,
sky130_fd_pr__pfet_g5v0d10v5, sky130_fd_pr__pfet_g5v0d16v0,
sky130_fd_pr__special_nfet_latch, sky130_fd_pr__special_nfet_pass,
sky130_fd_pr__special_pfet_pass.

Scope: Dummy poly identified by a dummy_poly label on text.dg (Table C3).

Interpretation: errors.csv r538-r542 check only the minimum

#### poly.12

Entry: p028-poly_dotdash.csv:16.

> (Poly NOT (nwell NOT hvi)) may not overlap tap; Rule exempted for cell
> name "s8fgvr_n_fg2" and gated_npn and inside UHVI.

Source: p028-poly_dotdash.csv, CSV record 16.

Published flags: P.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: incidental errors not traced

Deck magic_drc: none. Its limits: No rule: cifinput reads poly on tap
outside nwell as neither poly (polyarea is and-not TAP,
sky130A.tech:3083), nor tap (psd/nsd are and-not POLY), nor varactor
(needs NWELL, sky130A.tech:3931), so the overlap is an empty hole; only
incidental poly.5/poly.2 errors around the hole may fire

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Poly on tap outside nwell isn't
checked as such

Layers involved: diff (65/20), hvi (75/20), nwell (64/20), poly (66/20),
tap (65/44), uhvi (74/22).

Device classes involved: s8fgvr_n_fg2.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### poly.15

Entry: p028-poly_dotdash.csv:17.

> Poly must not overlap diff:rs

Source: p028-poly_dotdash.csv, CSV record 17.

Evidence: source reading, medium confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: No rule names it

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): No rule names it

Layers involved: diff (65/20), diff:res (65/13), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### poly.16

Entry: p028-poly_dotdash.csv:18.

> Inside RF FETs defined in Table H5, poly cannot overlap poly across
> multiple adjacent instances

Source: p028-poly_dotdash.csv, CSV record 18.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.1c

Entry: p029-rpm_dotdash.csv:4.

> Min/Max prec_resistor width xhrpoly_0p69

Source: p029-rpm_dotdash.csv, CSV record 4.

Published figure: 0.690 µm.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: No discrete-width check; its 0.35
minimum (sky130A.tech:4839) is rpm.1b's

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Discrete width unchecked

Layers involved: poly (66/20), poly:res (66/13), psdm (94/20), rpm
(86/20).

Device classes involved: sky130_fd_pr__res_high_po_0p69.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.1d

Entry: p029-rpm_dotdash.csv:5.

> Min/Max prec_resistor width xhrpoly_1p41

Source: p029-rpm_dotdash.csv, CSV record 5.

Published figure: 1.410 µm.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: No discrete-width check; its 0.35
minimum (sky130A.tech:4839) is rpm.1b's

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Discrete width unchecked

Layers involved: poly (66/20), poly:res (66/13), psdm (94/20), rpm
(86/20).

Device classes involved: sky130_fd_pr__res_high_po_1p41.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.1e

Entry: p029-rpm_dotdash.csv:6.

> Min/Max prec_resistor width xhrpoly_2p85

Source: p029-rpm_dotdash.csv, CSV record 6.

Published figure: 2.850 µm.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: No discrete-width check; its 0.35
minimum (sky130A.tech:4839) is rpm.1b's

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Discrete width unchecked

Layers involved: poly (66/20), poly:res (66/13), psdm (94/20), rpm
(86/20).

Device classes involved: sky130_fd_pr__res_high_po_2p85.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.1f

Entry: p029-rpm_dotdash.csv:7.

> Min/Max prec_resistor width xhrpoly_5p73

Source: p029-rpm_dotdash.csv, CSV record 7.

Published figure: 5.730 µm.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: No discrete-width check; its 0.35
minimum (sky130A.tech:4839) is rpm.1b's

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Discrete width unchecked

Layers involved: poly (66/20), poly:res (66/13), psdm (94/20), rpm
(86/20).

Device classes involved: sky130_fd_pr__res_high_po_5p73.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.1g

Entry: p029-rpm_dotdash.csv:8.

> Only 1 licon is allowed in xhrpoly_0p35 prec_resistor_terminal

Source: p029-rpm_dotdash.csv, CSV record 8.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked; licons aren't counted

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): One licon per xhrpoly_0p35 terminal
is unchecked

Layers involved: li1 (67/20), licon1 (66/44), poly (66/20), poly:res
(66/13), psdm (94/20), rpm (86/20).

Device classes involved: sky130_fd_pr__res_high_po_0p35.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.1h

Entry: p029-rpm_dotdash.csv:9.

> Only 1 licon is allowed in xhrpoly_0p69 prec_resistor_terminal

Source: p029-rpm_dotdash.csv, CSV record 9.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Licon count unchecked

Layers involved: li1 (67/20), licon1 (66/44), poly (66/20), poly:res
(66/13), psdm (94/20), rpm (86/20).

Device classes involved: sky130_fd_pr__res_high_po_0p69.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.1i

Entry: p029-rpm_dotdash.csv:10.

> Only 2 licons are allowed in xhrpoly_1p41 prec_resistor_terminal

Source: p029-rpm_dotdash.csv, CSV record 10.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Licon count unchecked

Layers involved: li1 (67/20), licon1 (66/44), poly (66/20), poly:res
(66/13), psdm (94/20), rpm (86/20).

Device classes involved: sky130_fd_pr__res_high_po_1p41.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.1j

Entry: p029-rpm_dotdash.csv:11.

> Only 4 licons are allowed in xhrpoly_2p85 prec_resistor_terminal

Source: p029-rpm_dotdash.csv, CSV record 11.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Licon count unchecked

Layers involved: li1 (67/20), licon1 (66/44), poly (66/20), poly:res
(66/13), psdm (94/20), rpm (86/20).

Device classes involved: sky130_fd_pr__res_high_po_2p85.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.1k

Entry: p029-rpm_dotdash.csv:12.

> Only 8 licons are allowed in xhrpoly_5p73 prec_resistor_terminal

Source: p029-rpm_dotdash.csv, CSV record 12.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Licon count unchecked

Layers involved: li1 (67/20), licon1 (66/44), poly (66/20), poly:res
(66/13), psdm (94/20), rpm (86/20).

Device classes involved: sky130_fd_pr__res_high_po_5p73.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.3

Entry: p029-rpm_dotdash.csv:14.

> rpm must enclose prec_resistor by atleast

Source: p029-rpm_dotdash.csv, CSV record 14.

Published figure: 0.200 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: No enclosure check: rpm_generate
(sky130A.tech:1745) adds the 0.2 margin itself and ORs the drawn RPM, so a
drawn RPM closer than 0.2 to the resistor passes. Rules citing rpm.3
(:4354, :4371, :4373) only use its figure to derive spacings from the
resistor

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): RPM's 0.2 um enclosure of the
resistor is unchecked

Layers involved: poly (66/20), poly:res (66/13), psdm (94/20), rpm
(86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv files the 0.2 enclosure as urpm.3 (r1047) and
'must be enclosed' as rpm.3 (r1048). Poly res id outside RPM is read as
mrp1, so LVS would notice a resistor left outside

#### rpm.4

Entry: p029-rpm_dotdash.csv:15.

> prec_resistor must be enclosed by psdm by atleast

Source: p029-rpm_dotdash.csv, CSV record 15.

Published figure: 0.110 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: No PSDM check: xhrpoly is read only
where PSDM covers the body (sky130A.tech:3116), so missing psdm drops the
body (an LVS failure) and a short enclosure passes

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): psdm's 0.11 um enclosure of the
resistor is unchecked

Layers involved: poly (66/20), poly:res (66/13), psdm (94/20), rpm
(86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.5

Entry: p029-rpm_dotdash.csv:16.

> prec_resistor must be enclosed by npc by atleast

Source: p029-rpm_dotdash.csv, CSV record 16.

Published figure: 0.095 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: NPC isn't read as a layer: 'ignore NPC'
(sky130A.tech:2356) and NPC used only as a condition of xhrpoly
(sky130A.tech:3116): missing npc drops the body (an LVS failure); a short
enclosure passes

Deck klayout_drc: none. Its limits: Only npc.1/npc.2 width and spacing

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): npc's 0.095 um enclosure of the
resistor is unchecked

Layers involved: npc (95/20), poly (66/20), poly:res (66/13), psdm
(94/20), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### rpm.10

Entry: p029-rpm_dotdash.csv:21.

> Min spacing of rpm to pwbm

Source: p029-rpm_dotdash.csv, CSV record 21.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: pwbm (19/44), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Manual N/A; errors.csv r1059 gives 2 um

#### rpm.11

Entry: p029-rpm_dotdash.csv:22.

> | rpm should not overlap or straddle pwbm except cells |
> s8usbpdv2_csa_top | s8usbpdv2_20vconn_sw_300ma_ovp_ngate_unit |
> s8usbpdv2_20vconn_sw_300ma_ovp | s8usbpdv2_20sbu_sw_300ma_ovp

Source: p029-rpm_dotdash.csv, CSV record 22.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: diff (65/20), poly (66/20), pwbm (19/44), rpm (86/20).

Device classes involved: s8usbpdv2_20sbu_sw_300ma_ovp,
s8usbpdv2_20vconn_sw_300ma_ovp, s8usbpdv2_20vconn_sw_300ma_ovp_ngate_unit,
s8usbpdv2_csa_top.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### n/psd.5a

Entry: p032-n_psd_dotdash.csv:5.

> Enclosure of diff by nsdm(psdm), except for butting edge

Source: p032-n_psd_dotdash.csv, CSV record 5.

Published figure: 0.125 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: the drawn implant extent is not read;
the rules citing psd.5a/nsd.5a check diff and tap corners at butted
junctions (difftap.6/7), not the implant

Reading detail: sky130A.tech:4280-4287: N-Diffusion to P-tap / P-Diffusion
to N-tap spacing < %d across butted junction (psd.5a, psd.5b, nsd.5a,
nsd.5b)

Deck klayout_drc: none. Its limits: no implant enclosure check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Drawn nsdm/psdm enclosure of diff by
0.125 um

Layers involved: diff (65/20), nsdm (93/44), psdm (94/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### n/psd.5b

Entry: p032-n_psd_dotdash.csv:6.

> Enclosure of tap by nsdm(psdm), except for butting edge

Source: p032-n_psd_dotdash.csv, CSV record 6.

Published figure: 0.125 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: the drawn implant extent is not read

Reading detail: sky130A.tech:4280-4287: N-Diffusion to P-tap / P-Diffusion
to N-tap spacing < %d across butted junction (psd.5a, psd.5b, nsd.5a,
nsd.5b)

Deck klayout_drc: none. Its limits: no implant enclosure check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Drawn nsdm/psdm enclosure of tap by
0.125 um

Layers involved: nsdm (93/44), psdm (94/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### n/psd.6

Entry: p032-n_psd_dotdash.csv:7.

> Enclosure of diff/tap butting edge by nsdm (psdm)

Source: p032-n_psd_dotdash.csv, CSV record 7.

Published figure: 0.000 µm.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: errors.csv gives no check for it; read as "each implant covers
its diff or tap up to the butting edge"

Deck magic_drc: none. Its limits: the drawn implant extent is not read

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Each drawn implant reaching the
diff/tap butting edge

Layers involved: diff (65/20), nsdm (93/44), psdm (94/20), tap (65/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### n/psd.10a

Entry: p032-n_psd_dotdash.csv:11.

> Min area of Nsdm

Source: p032-n_psd_dotdash.csv, CSV record 11.

Published figure: 0.265 µm².

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: sky130A.tech:4311 checks N-tap area,
0.07011 um^2, as a proxy for the NSDM that Magic generates: (sqrt(0.265) -
2*0.125)^2. It does not measure drawn nsdm (93/44) area.

Reading detail: sky130A.tech:4311: N-tap minimum area < 0.07011um^2
(nsd.10b)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Drawn nsdm area (0.265 um^2)

Layers involved: nsdm (93/44), psdm (94/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### n/psd.10b

Entry: p032-n_psd_dotdash.csv:12.

> Min area of Psdm

Source: p032-n_psd_dotdash.csv, CSV record 12.

Published figure: 0.255 µm².

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: tap-area proxy as for n/psd.10a, derived
from nsdm's 0.265 rather than psdm's 0.255; drawn psdm area not checked

Reading detail: sky130A.tech:4312: P-tap minimum area < 0.07011um^2
(psd.10b)

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Drawn psdm area (0.255 um^2)

Layers involved: nsdm (93/44), psdm (94/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### n/psd.11

Entry: p032-n_psd_dotdash.csv:13.

> Min area of n/psdmHoles

Source: p032-n_psd_dotdash.csv, CSV record 13.

Published figure: 0.265 µm².

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: nsdm and psdm are not kept as layers:
the reader folds them into device types and Magic regenerates implants on
output

Deck klayout_drc: none. Its limits: no check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Area of holes in nsdm/psdm (0.265
um^2)

Layers involved: nsdm (93/44), psdm (94/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### npc.4

Entry: p032-npc_dotdash.csv:5.

> Spacing (no overlap) of NPC to Gate

Source: p032-npc_dotdash.csv, CSV record 5.

Published figure: 0.090 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: sky130A.tech:4469 holds a poly contact
0.19 um from diffusion. That leaves the NPC Magic generates around the
contact 0.09 um from a gate; it does not check drawn npc (95/20).

Reading detail: sky130A.tech:4469: poly contact spacing to diffusion < %d
(licon.14)

Deck klayout_drc: none. Its limits: no check

Reading detail: sky130A_mr.drc:762: licon.13 is licon-on-diff to npc, not
npc to gate

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Drawn npc spacing of 0.09 um to
gates, and npc over a gate

Layers involved: diff (65/20), npc (95/20), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### licon.1b

Entry: p034-licon_dotdash.csv:3.

> Min and max width of licon inside prec_resistor

Source: p034-licon_dotdash.csv, CSV record 3.

Published figure: 0.190 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked. It checks the head instead: width >= 0.35
'licon.1b + 2 * li.5' (sky130A.tech:4450)

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Slot width (exactly 0.19 um) is
unchecked

Layers involved: licon1 (66/44), poly (66/20), poly:res (66/13), psdm
(94/20), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv files the checks as 'licon.1b/c' (r738-r742)

#### licon.1c

Entry: p034-licon_dotdash.csv:4.

> Min and max length of licon inside prec_resistor

Source: p034-licon_dotdash.csv, CSV record 4.

Published figure: 2.000 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked. It checks the head instead: length >= 2.16
'licon.1c + li.5' (sky130A.tech:4350) and area >= 0.7 um^2 'licon.1c'
(:4451)

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Slot length (exactly 2.0 um) is
unchecked

Layers involved: licon1 (66/44), poly (66/20), poly:res (66/13), psdm
(94/20), rpm (86/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv files the checks as 'licon.1b/c' (r738-r742)

#### licon.2b

Entry: p034-licon_dotdash.csv:6.

> Min spacing between two slotted_licon (when the both the edges are
> 0.19um in length)

Source: p034-licon_dotdash.csv, CSV record 6.

Published figure: 0.350 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked. Heads (xpc) are kept 0.21 apart
(sky130A.tech:4352), which holds 0.35 between slots only if each slot sits
0.07 inside its head

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Slot-to-slot spacing (0.35 um) is
unchecked

Layers involved: licon1 (66/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r743

#### licon.2d

Entry: p034-licon_dotdash.csv:8.

> Min spacing between a slotted_licon and 0.17um square licon

Source: p034-licon_dotdash.csv, CSV record 8.

Published figure: 0.510 µm.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: Magic's cifinput doesn't read licons
inside RPM (pcbase is and-not RPM, sky130A.tech:3219); it reads the whole
resistor head as an xpc contact (xpolyterm, sky130A.tech:3074), so the
slot itself is never checked. Heads keep 0.48 from other poly and
diffusion, contacts included (sky130A.tech:4842-4854, poly.9), which holds
0.51 only if the slot sits >= 0.03 inside its head

Deck klayout_drc: none. Its limits: licons inside prec_resistor
((rpm|urpm) & psdm & poly interacting poly_rs) are exempted from licon.1
and MR_licon.SP.1; nothing checks slots

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Slot to square-licon spacing (0.51
um) is unchecked

Layers involved: licon1 (66/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r745

#### licon.11c

Entry: p034-licon_dotdash.csv:23.

> Spacing of licon on diff or tap to poly on diff (for 0.5um phv inside
> cell names "s8fs_gwdlvx4", "s8fs_gwdlvx8", "s8fs_hvrsw_x4",
> "s8fs_hvrsw8", "s8fs_hvrsw264", and "s8fs_hvrsw520")

Source: p034-licon_dotdash.csv, CSV record 23.

Published figure: 0.040 µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: diff (65/20), licon1 (66/44), poly (66/20), tap (65/44).

Device classes involved: s8fs_gwdlvx4, s8fs_gwdlvx8, s8fs_hvrsw264,
s8fs_hvrsw520, s8fs_hvrsw8, s8fs_hvrsw_x4.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### licon.11d

Entry: p034-licon_dotdash.csv:24.

> Spacing of licon on diff or tap to poly on diff (for 0.15um nshort
> inside cell names "s8fs_rdecdrv", "s8fs_rdec8", "s8fs_rdec32",
> "s8fs_rdec264", "s8fs_rdec520")

Source: p034-licon_dotdash.csv, CSV record 24.

Published figure: 0.045 µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: diff (65/20), licon1 (66/44), poly (66/20), tap (65/44).

Device classes involved: s8fs_rdec264, s8fs_rdec32, s8fs_rdec520,
s8fs_rdec8, s8fs_rdecdrv.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### licon.15

Entry: p034-licon_dotdash.csv:28.

> poly_licon must be enclosed by npc by…

Source: p034-licon_dotdash.csv, CSV record 28.

Published figure: 0.100 µm.

Published flags: P.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck magic_drc: none. Its limits: NPC isn't read as a layer: 'ignore NPC'
(sky130A.tech:2356) and NPC used only as a condition of xhrpoly
(sky130A.tech:3116)

Deck klayout_drc: none. Its limits: Its 'licon.6' (sky130A_mr.drc:785,
:789) checks npc around poly licons only inside areaid:ce, at 0.045

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): npc's 0.1 um enclosure of poly licons
is unchecked

Layers involved: licon1 (66/44), npc (95/20), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### licon.16

Entry: p034-licon_dotdash.csv:29.

> | Every source_diff and every tap must enclose at least one licon1,
> including the diff/tap straddling areaid:ce. | Rule exempted inside
> UHVI.

Source: p034-licon_dotdash.csv, CSV record 29.

Published flags: P.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Confidence: from Magic 8.3.685's source, not run

Deck magic_drc: none. Its limits: The check can't fire: tap_with_licon
(sky130A.tech:1718) bloats from allpactivetap/allnactivetap, aliases that
include the tap types themselves (*psd = psd + psc), and bloat-all paints
its seed tiles (CIFgen.c cifBloatAllFunc), so every tap counts as
contacted and tap_missing_licon is always empty. Source diffusion isn't
checked at all

Reading detail: sky130A.tech:4317: All taps must be contacted (licon.16)

Deck klayout_drc: none. Its limits: No check

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): That every tap and every source
diffusion holds a licon

Layers involved: areaid.ce (81/2), diff (65/20), licon1 (66/44), poly
(66/20), tap (65/44), uhvi (74/22).

Areas involved: areaid.ce.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Deck bug in sky130A.tech: the seed should be the tap
contacts (psc, nsc), as nwell_with_tap's is

Upstream findings: sky-magic-licon16.

#### licon.19

Entry: p034-licon_dotdash.csv:32.

> poly of the HV varactor must not interact with licon

Source: p034-licon_dotdash.csv, CSV record 32.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: licon1 (66/44), poly (66/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### li.1a.-

Entry: p035-li_dotdash_dotdash.csv:3.

> Width of LI inside of cells with name s8rf2_xcmvpp_hd5_*

Source: p035-li_dotdash_dotdash.csv, CSV record 3.

Published figure: 0.140 µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: li1 (67/20).

Device classes involved: s8rf2_xcmvpp_hd5_*.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r766

#### li.3a.-

Entry: p035-li_dotdash_dotdash.csv:6.

> Spacing of LI to LI inside cells with names s8rf2_xcmvpp_hd5_*

Source: p035-li_dotdash_dotdash.csv, CSV record 6.

Published figure: 0.140 µm.

Published flags: P.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: li1 (67/20).

Device classes involved: s8rf2_xcmvpp_hd5_*.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r769

#### m1.-

Entry: p038-m1_dotdash.csv:2.

> | Algorithm should flag errors, for met1, if ANY of the following is
> true: | An entire 700x700 window is covered by cmm1 waffleDrop, and metX
> PD < 70% for same window. | 80-100% of 700x700 window is covered by cmm1
> waffleDrop, and metX PD < 65% for same window. | 60-80% of 700x700
> window is covered by cmm1 waffleDrop, and metX PD < 60% for same window.
> | 50-60% of 700x700 window is covered by cmm1 waffleDrop, and metX PD <
> 50% for same window. | 40-50% of 700x700 window is covered by cmm1
> waffleDrop, and metX PD < 40% for same window. | 30-40% of 700x700
> window is covered by cmm1 waffleDrop, and metX PD < 30% for same window.
> | Exclude cells whose area is below 40Kum2. NOTE: Required for IP,
> Recommended for Chip-level.

Source: p038-m1_dotdash.csv, CSV record 2.

Published flags: RC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density rule

Deck klayout_drc: none. Its limits: no density rule

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case waffle_density (not_coded): The geometric density windows on met1 and
its cmm1 waffle-drop layer are not coded. The RC flag requires the rule at
the IP level; a whole chip is not a prerequisite.

Layers involved: cmm1:waffle_drop (62/24), met1 (68/20).

Scope: The geometric density windows read the cmm1 waffle-drop purpose.
Required for IP; recommended at chip level. Cells below 40,000 um^2 are
exempt.

Interpretation: Neither deck codes it.

#### via.1b

Entry: p039-via_dotdash.csv:3.

> Three sizes of square Vias allowed inside areaid:mt: 0.150um, 0.230um
> and 0.280um

Source: p039-via_dotdash.csv, CSV record 3.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic doesn't model areaid.mt

Deck klayout_drc: none. Its limits: not coded; sky130A_mr.drc:1457:
moduleCut.1 flags any areaid.mt, so the case can't arise

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Magic doesn't model areaid.mt not
coded; sky130A_mr.drc:1457: moduleCut.1 flags any areaid.mt, so the case
can't arise

Layers involved: areaid.mt (81/10), via (68/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### via.4b

Entry: p039-via_dotdash.csv:7.

> Inside :drc_tag:`areaid.mt`, 0.230 µm Via must be enclosed by met1 by
> atleast

Source: p039-via_dotdash.csv, CSV record 7.

Published figure: 0.030 µm.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic doesn't model areaid.mt

Deck klayout_drc: none. Its limits: not coded; sky130A_mr.drc:1457:
moduleCut.1 flags any areaid.mt, so the case can't arise

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Magic doesn't model areaid.mt not
coded; sky130A_mr.drc:1457: moduleCut.1 flags any areaid.mt, so the case
can't arise

Layers involved: areaid.mt (81/10), met1 (68/20), via (68/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### via.4c

Entry: p039-via_dotdash.csv:8.

> Inside :drc_tag:`areaid.mt`, 0.280 µm Via must be enclosed by met1 by
> atleast

Source: p039-via_dotdash.csv, CSV record 8.

Published figure: 0.000 µm.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic doesn't model areaid.mt

Deck klayout_drc: none. Its limits: not coded; sky130A_mr.drc:1457:
moduleCut.1 flags any areaid.mt, so the case can't arise

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Magic doesn't model areaid.mt not
coded; sky130A_mr.drc:1457: moduleCut.1 flags any areaid.mt, so the case
can't arise

Layers involved: areaid.mt (81/10), met1 (68/20), via (68/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### via.5b

Entry: p039-via_dotdash.csv:10.

> Inside :drc_tag:`areaid.mt`, 0.230 µm Via must be enclosed by met1 on
> one of two adjacent sides by at least …

Source: p039-via_dotdash.csv, CSV record 10.

Published figure: 0.060 µm.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic doesn't model areaid.mt

Deck klayout_drc: none. Its limits: not coded; sky130A_mr.drc:1457:
moduleCut.1 flags any areaid.mt, so the case can't arise

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Magic doesn't model areaid.mt not
coded; sky130A_mr.drc:1457: moduleCut.1 flags any areaid.mt, so the case
can't arise

Layers involved: areaid.mt (81/10), met1 (68/20), via (68/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### via.5c

Entry: p039-via_dotdash.csv:11.

> Inside :drc_tag:`areaid.mt`, 0.280 µm Via must be enclosed by met1 on
> one of two adjacent sides by at least …

Source: p039-via_dotdash.csv, CSV record 11.

Published figure: 0.000 µm.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic doesn't model areaid.mt

Deck klayout_drc: none. Its limits: not coded; sky130A_mr.drc:1457:
moduleCut.1 flags any areaid.mt, so the case can't arise

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Magic doesn't model areaid.mt not
coded; sky130A_mr.drc:1457: moduleCut.1 flags any areaid.mt, so the case
can't arise

Layers involved: areaid.mt (81/10), met1 (68/20), via (68/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m2.-

Entry: p040-m2_dotdash.csv:2.

> | Algorithm should flag errors, for met2, if ANY of the following is
> true: | An entire 700x700 window is covered by cmm2 waffleDrop, and metX
> PD < 70% for same window. | 80-100% of 700x700 window is covered by cmm2
> waffleDrop, and metX PD < 65% for same window. | 60-80% of 700x700
> window is covered by cmm2 waffleDrop, and metX PD < 60% for same window.
> | 50-60% of 700x700 window is covered by cmm2 waffleDrop, and metX PD <
> 50% for same window. | 40-50% of 700x700 window is covered by cmm2
> waffleDrop, and metX PD < 40% for same window. | 30-40% of 700x700
> window is covered by cmm2 waffleDrop, and metX PD < 30% for same window.
> | Exclude cells whose area is below 40Kum2. Required for IP, Recommended
> for Chip-level.

Source: p040-m2_dotdash.csv, CSV record 2.

Published flags: RC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density rule

Deck klayout_drc: none. Its limits: no density rule

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case waffle_density (not_coded): The geometric density windows on met2 and
its cmm2 waffle-drop layer are not coded. The RC flag requires the rule at
the IP level; a whole chip is not a prerequisite.

Layers involved: cmm2:waffle_drop (105/52), met2 (69/20).

Scope: The geometric density windows read the cmm2 waffle-drop purpose.
Required for IP; recommended at chip level. Cells below 40,000 um^2 are
exempt.

Interpretation: Neither deck codes it.

#### via2.1d

Entry: p041-via2_dotdash.csv:6.

> Four sizes of square Vias allowed inside areaid:mt: 0.2um, 0.280um, 1.2
> um and 1.5 um

Source: p041-via2_dotdash.csv, CSV record 6.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: Magic doesn't model areaid.mt

Deck klayout_drc: none. Its limits: not coded; sky130A_mr.drc:1457:
moduleCut.1 flags any areaid.mt, so the case can't arise

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): Magic doesn't model areaid.mt not
coded; sky130A_mr.drc:1457: moduleCut.1 flags any areaid.mt, so the case
can't arise

Layers involved: areaid.mt (81/10), via2 (69/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv r847.

#### via2.4a

Entry: p041-via2_dotdash.csv:12.

> Inside :drc_tag:`areaid.mt`, 1.5 µm Via2 must be enclosed by met2 by
> atleast

Source: p041-via2_dotdash.csv, CSV record 12.

Published figure: 0.140 µm.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded; 4672's message cites via2.4a
but checks via2.5

Deck klayout_drc: none. Its limits: not coded; sky130A_mr.drc:1457:
moduleCut.1 flags any areaid.mt, so the case can't arise

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): not coded; 4672's message cites
via2.4a but checks via2.5 not coded; sky130A_mr.drc:1457: moduleCut.1
flags any areaid.mt, so the case can't arise

Layers involved: areaid.mt (81/10), met2 (69/20), via2 (69/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m3.-

Entry: p042-m3_dotdash.csv:2.

> | Algorithm should flag errors, for met3, if ANY of the following is
> true: | An entire 700x700 window is covered by cmm3 waffleDrop, and metX
> PD < 70% for same window. | 80-100% of 700x700 window is covered by cmm3
> waffleDrop, and metX PD < 65% for same window. | 60-80% of 700x700
> window is covered by cmm3 waffleDrop, and metX PD < 60% for same window.
> | 50-60% of 700x700 window is covered by cmm3 waffleDrop, and metX PD <
> 50% for same window. | 40-50% of 700x700 window is covered by cmm3
> waffleDrop, and metX PD < 40% for same window. | 30-40% of 700x700
> window is covered by cmm3 waffleDrop, and metX PD < 30% for same window.
> | Exclude cells whose area is below 40Kum2. NOTE: Required for IP,
> Recommended for Chip-level.

Source: p042-m3_dotdash.csv, CSV record 2.

Published flags: RC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density check in the DRC style

Deck klayout_drc: none. Its limits: no density check in sky130A_mr.drc

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case waffle_density (not_coded): The geometric density windows on met3 and
its cmm3 waffle-drop layer are not coded. The RC flag requires the rule at
the IP level; a whole chip is not a prerequisite.

Layers involved: cmm3:waffle_drop (107/24), met3 (70/20).

Scope: The geometric density windows read the cmm3 waffle-drop purpose.
Required for IP; recommended at chip level. Cells below 40,000 um^2 are
exempt.

#### via3.1a

Entry: p042-via3_dotdash.csv:3.

> Two sizes of square via3 allowed inside :drc_tag:`areaid.mt`: 0.200um
> and 0.800um

Source: p042-via3_dotdash.csv, CSV record 3.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded; via3 in areaid.mt is left
out of via3.1, and areaid.mt itself is flagged as moduleCut.1

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case remaining_geometry (not_coded): not coded not coded; via3 in
areaid.mt is left out of via3.1, and areaid.mt itself is flagged as
moduleCut.1

Layers involved: areaid.mt (81/10), via3 (70/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### m4.-

Entry: p044-m4_dotdash.csv:2.

> | Algorithm should flag errors, for met4, if ANY of the following is
> true: | An entire 700x700 window is covered by cmm4 waffleDrop, and metX
> PD < 70% for same window. | 80-100% of 700x700 window is covered by cmm4
> waffleDrop, and metX PD < 65% for same window. | 60-80% of 700x700
> window is covered by cmm4 waffleDrop, and metX PD < 60% for same window.
> | 50-60% of 700x700 window is covered by cmm4 waffleDrop, and metX PD <
> 50% for same window. | 40-50% of 700x700 window is covered by cmm4
> waffleDrop, and metX PD < 40% for same window. | 30-40% of 700x700
> window is covered by cmm4 waffleDrop, and metX PD < 30% for same window.
> | Exclude cells whose area is below 40Kum2. Required for IP, Recommended
> for Chip-level.

Source: p044-m4_dotdash.csv, CSV record 2.

Published flags: RC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no density check in the DRC style

Deck klayout_drc: none. Its limits: no density check in sky130A_mr.drc

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: none.

Case waffle_density (not_coded): The geometric density windows on met4 and
its cmm4 waffle-drop layer are not coded. The RC flag requires the rule at
the IP level; a whole chip is not a prerequisite.

Layers involved: cmm4:waffle_drop (112/4), met4 (71/20).

Scope: The geometric density windows read the cmm4 waffle-drop purpose.
Required for IP; recommended at chip level. Cells below 40,000 um^2 are
exempt.

## not_applicable

### ct.irdrop.1

Entry: p035-ct_dotdash.csv:6.

> For 1 <= n <= 10 contacts on the same connector, mcon area pre- and
> post- Cu conversion must differ by no more than…

Source: p035-ct_dotdash.csv, CSV record 6.

Published figure: 0.2 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### ct.irdrop.2

Entry: p035-ct_dotdash.csv:7.

> For 11 <= n <= 100 contacts on the same connector, mcon area pre- and
> post- Cu conversion must differ by no more than…

Source: p035-ct_dotdash.csv, CSV record 7.

Published figure: 0.3 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### ct.irdrop.3

Entry: p035-ct_dotdash.csv:8.

> For n > 100 contacts on the same connector, mcon area pre- and post- Cu
> conversion must differ by no more than…

Source: p035-ct_dotdash.csv, CSV record 8.

Published figure: 0.7 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none.

Deck klayout_drc: none.

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m1.11

Entry: p038-m1_dotdash.csv:15.

> Max width of metal1after slotting

Source: p038-m1_dotdash.csv, CSV record 15.

Published figure: 4.000 µm.

Published flags: CU, NC.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m1.12

Entry: p038-m1_dotdash.csv:16.

> Add slots and remove vias and contacts if met1 wider than…..

Source: p038-m1_dotdash.csv, CSV record 16.

Published figure: 3.200 .

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m1.13

Entry: p038-m1_dotdash.csv:17.

> Max pattern density (PD) of met1

Source: p038-m1_dotdash.csv, CSV record 17.

Published figure: 0.77 \-.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m1.14

Entry: p038-m1_dotdash.csv:18.

> Met1 PD window size

Source: p038-m1_dotdash.csv, CSV record 18.

Published figure: 50.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m1.14a

Entry: p038-m1_dotdash.csv:19.

> Met1 PD window step

Source: p038-m1_dotdash.csv, CSV record 19.

Published figure: 25.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m1.15

Entry: p038-m1_dotdash.csv:20.

> Mcon must be enclosed by met1 on one of two adjacent sides by at least …

Source: p038-m1_dotdash.csv, CSV record 20.

Published figure: 0.030 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), met1 (68/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.11

Entry: p039-via_dotdash.csv:12.

> Min and max L and W of via outside :drc_tag:`areaid.mt`

Source: p039-via_dotdash.csv, CSV record 12.

Published figure: 0.180 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: areaid.mt (81/10), via (68/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.12

Entry: p039-via_dotdash.csv:13.

> Min spacing between vias

Source: p039-via_dotdash.csv, CSV record 13.

Published figure: 0.130 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.13

Entry: p039-via_dotdash.csv:14.

> Max of 5 vias within …

Source: p039-via_dotdash.csv, CSV record 14.

Published figure: 0.350 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.14

Entry: p039-via_dotdash.csv:15.

> 0.180 µm Via must be enclosed by parallel edges of Met1 by at least …

Source: p039-via_dotdash.csv, CSV record 15.

Published figure: 0.040 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met1 (68/20), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.irdrop.1

Entry: p039-via_dotdash.csv:16.

> For 1 <= n <= 2 vias on the same connector, mcon area pre- and post- Cu
> conversion must differ by no more than…

Source: p039-via_dotdash.csv, CSV record 16.

Published figure: 0.0 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.irdrop.2

Entry: p039-via_dotdash.csv:17.

> For 3 <= n <= 15 vias on the same connector, mcon area pre- and post- Cu
> conversion must differ by no more than…

Source: p039-via_dotdash.csv, CSV record 17.

Published figure: 0.6 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.irdrop.3

Entry: p039-via_dotdash.csv:18.

> For 16 <= n <= 30 vias on the same connector, mcon area pre- and post-
> Cu conversion must differ by no more than…

Source: p039-via_dotdash.csv, CSV record 18.

Published figure: 0.8 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.irdrop.4

Entry: p039-via_dotdash.csv:19.

> For n > 30 vias on the same connector, mcon area pre- and post- Cu
> conversion must differ by no more than…

Source: p039-via_dotdash.csv, CSV record 19.

Published figure: 0.9 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via.14a

Entry: p039-via_dotdash.csv:20.

> 0.180 µm Via must be enclosed by 45 deg edges of Met1 by at least …

Source: p039-via_dotdash.csv, CSV record 20.

Published figure: 0.037 deg µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met1 (68/20), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m2.11

Entry: p040-m2_dotdash.csv:15.

> Max width of metal2

Source: p040-m2_dotdash.csv, CSV record 15.

Published figure: 4.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m2.12

Entry: p040-m2_dotdash.csv:16.

> Add slots and remove vias and contacts if met2 wider than…..

Source: p040-m2_dotdash.csv, CSV record 16.

Published figure: 3.200 .

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m2.13

Entry: p040-m2_dotdash.csv:17.

> Max pattern density (PD) of metal2

Source: p040-m2_dotdash.csv, CSV record 17.

Published figure: 0.77 \-.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m2.14

Entry: p040-m2_dotdash.csv:18.

> Met2 PD window size

Source: p040-m2_dotdash.csv, CSV record 18.

Published figure: 50.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m2.14a

Entry: p040-m2_dotdash.csv:19.

> Met2 PD window step

Source: p040-m2_dotdash.csv, CSV record 19.

Published figure: 25.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met2 (69/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m2.15

Entry: p040-m2_dotdash.csv:20.

> Via must be enclosed by met2 by at least…

Source: p040-m2_dotdash.csv, CSV record 20.

Published figure: 0.040 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met2 (69/20), via (68/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.1b

Entry: p041-via2_dotdash.csv:4.

> Three sizes of square Vias allowed inside areaid:mt: 0.280um, 1.2 um and
> 1.5 um

Source: p041-via2_dotdash.csv, CSV record 4.

Published figure: N/A N/A.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: value N/A in this flow; areaid.mt only

Layers involved: areaid.mt (81/10), via2 (69/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.1c

Entry: p041-via2_dotdash.csv:5.

> Two sizes of square Vias allowed inside areaid:mt: 1.2 um and 1.5 um

Source: p041-via2_dotdash.csv, CSV record 5.

Published figure: N/A N/A.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: value N/A in this flow; areaid.mt only

Layers involved: areaid.mt (81/10), via2 (69/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.1e

Entry: p041-via2_dotdash.csv:7.

> Three sizes of square Vias allowed inside areaid:mt: 0.8um, 1.2 um and
> 1.5 um

Source: p041-via2_dotdash.csv, CSV record 7.

Published figure: N/A N/A.

Published flags: AL.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: value N/A in this flow; areaid.mt only

Layers involved: areaid.mt (81/10), via2 (69/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.1f

Entry: p041-via2_dotdash.csv:8.

> Two sizes of square Vias allowed outside areaid:mt: 0.8um and 1.2 um

Source: p041-via2_dotdash.csv, CSV record 8.

Published figure: N/A N/A.

Published flags: AL.

Evidence: source reading, medium confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: value N/A in this flow (0.8/1.2 um via2s belong to another
process variant)

Layers involved: areaid.mt (81/10), via2 (69/44).

Areas involved: areaid.mt.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Read literally it would allow 0.8 and 1.2 um via2s outside
areaid.mt, against via2.1a; its N/A value marks it as not for this flow.
Both decks hold every via2 to 0.2 um (KLayout fully).

### via2.11

Entry: p041-via2_dotdash.csv:14.

> Min and max L and W of via2

Source: p041-via2_dotdash.csv, CSV record 14.

Published figure: 0.210 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.12

Entry: p041-via2_dotdash.csv:15.

> Min spacing between via2's

Source: p041-via2_dotdash.csv, CSV record 15.

Published figure: 0.180 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.13

Entry: p041-via2_dotdash.csv:16.

> Min spacing between via2 rows

Source: p041-via2_dotdash.csv, CSV record 16.

Published figure: 0.200 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.14

Entry: p041-via2_dotdash.csv:17.

> Via2 must be enclosed by met2 by atleast

Source: p041-via2_dotdash.csv, CSV record 17.

Published figure: 0.035 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met2 (69/20), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.irdrop.1

Entry: p041-via2_dotdash.csv:18.

> For 1 <= n <= 2 via2's on the same connector, mcon area pre- and post-
> Cu conversion must differ by no more than…

Source: p041-via2_dotdash.csv, CSV record 18.

Published figure: 0.0 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.irdrop.2

Entry: p041-via2_dotdash.csv:19.

> For 3 <= n <= 4 via2's on the same connector, mcon area pre- and post-
> Cu conversion must differ by no more than…

Source: p041-via2_dotdash.csv, CSV record 19.

Published figure: 0.6 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.irdrop.3

Entry: p041-via2_dotdash.csv:20.

> For 5 <= n <= 30 via2's on the same connector, mcon area pre- and post-
> Cu conversion must differ by no more than…

Source: p041-via2_dotdash.csv, CSV record 20.

Published figure: 0.79 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via2.irdrop.4

Entry: p041-via2_dotdash.csv:21.

> For n > 30 via2's on the same connector, mcon area pre- and post- Cu
> conversion must differ by no more than…

Source: p041-via2_dotdash.csv, CSV record 21.

Published figure: 0.9 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: no CU rules

Deck klayout_drc: none. Its limits: no CU code in the deck (CU = false,
backend_flow = AL)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m3.3a

Entry: p042-m3_dotdash.csv:5.

> Min. spacing of features attached to or extending from huge_met3 for a
> distance of up to 0.480 um to metal3 (rule not checked over non-huge
> met3 features)

Source: p042-m3_dotdash.csv, CSV record 5.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded as such; m3.3c is

Deck klayout_drc: none. Its limits: not coded as such; m3.3c is (m3.3cd)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: value N/A in the manual; m3.3c carries the figure

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv names no check for it. m3.3a's text says 0.480
um where m3.3c says 0.400 um.

### m3.3b

Entry: p042-m3_dotdash.csv:6.

> Min. spacing of huge_met3 to metal3 excluding features checked by m3.3a

Source: p042-m3_dotdash.csv, CSV record 6.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded as such; m3.3d is

Deck klayout_drc: none. Its limits: not coded as such; m3.3d is (m3.3cd)

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: value N/A in the manual; m3.3d carries the figure

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: errors.csv names no check for it. m3.3a's text says 0.480
um where m3.3c says 0.400 um. m3.3b and m3.3d both say 'excluding features
checked by m3.3a'; m3.3d presumably means m3.3c.

### m3.5

Entry: p042-m3_dotdash.csv:10.

> Via2 must be enclosed by Met3 on one of two adjacent sides by at least …

Source: p042-m3_dotdash.csv, CSV record 10.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: value N/A in the manual: no one-side met3 enclosure of via2 in
this flow

Layers involved: met3 (70/20), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout's via2.5 output (sky130A_mr.drc:1245) says 'min.
m3 enclosure of via2' but measures met2, which is what the manual's via2.5
asks.

### m3.5a

Entry: p042-m3_dotdash.csv:11.

> Via2 must be enclosed by Met3 on all sides by at least …(Rule not
> checked on a layout when it satisfies both rules m3.4 and m3.5)

Source: p042-m3_dotdash.csv, CSV record 11.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: value N/A in the manual

Layers involved: met3 (70/20), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m3.7

Entry: p042-m3_dotdash.csv:13.

> Min area of metal3 holes

Source: p042-m3_dotdash.csv, CSV record 13.

Published figure: 0.200 µm².

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: full.

- Output: m3.7. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1285.

Reading detail: sky130A_mr.drc:1285: m3.7

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout codes it anyway, outside any CU switch: met3 holes
under 0.2 um2 are flagged.

### m3.11

Entry: p042-m3_dotdash.csv:17.

> Max width of metal3

Source: p042-m3_dotdash.csv, CSV record 17.

Published figure: 4.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m3.12

Entry: p042-m3_dotdash.csv:18.

> Add slots and remove vias and contacts if wider than…..

Source: p042-m3_dotdash.csv, CSV record 18.

Published figure: 3.200 .

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m3.13

Entry: p042-m3_dotdash.csv:19.

> Max pattern density (PD) of metal3

Source: p042-m3_dotdash.csv, CSV record 19.

Published figure: 0.77 \-.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m3.14

Entry: p042-m3_dotdash.csv:20.

> Met3 PD window size

Source: p042-m3_dotdash.csv, CSV record 20.

Published figure: 50.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m3.14a

Entry: p042-m3_dotdash.csv:21.

> Met3 PD window step

Source: p042-m3_dotdash.csv, CSV record 21.

Published figure: 25.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met3 (70/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m3.15

Entry: p042-m3_dotdash.csv:22.

> Via2 must be enclosed by met3 by at least…

Source: p042-m3_dotdash.csv, CSV record 22.

Published figure: 0.060 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met3 (70/20), via2 (69/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The Al rule m3.4 (0.065) is coded by both.

### via3.11

Entry: p042-via3_dotdash.csv:8.

> Min and max L and W of via3

Source: p042-via3_dotdash.csv, CSV record 8.

Published figure: 0.210 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via3.12

Entry: p042-via3_dotdash.csv:9.

> Min spacing between via2's

Source: p042-via3_dotdash.csv, CSV record 9.

Published figure: 0.180 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: via2 (69/44), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Its description says via2's; the manual means via3.

### via3.13

Entry: p042-via3_dotdash.csv:10.

> Via3 must be enclosed by Met3 by at least …

Source: p042-via3_dotdash.csv, CSV record 10.

Published figure: 0.055 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met3 (70/20), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via3.14

Entry: p042-via3_dotdash.csv:11.

> Min spacing between via3 rows

Source: p042-via3_dotdash.csv, CSV record 11.

Published figure: 0.350 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via3.irdrop.1

Entry: p042-via3_dotdash.csv:12.

> For 1 <= n <= 2 via3's on the same connector, mcon area pre- and post-
> Cu conversion must differ by no more than…

Source: p042-via3_dotdash.csv, CSV record 12.

Published figure: 0.0 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via3.irdrop.2

Entry: p042-via3_dotdash.csv:13.

> For 3 <= n <= 15 via3's on the same connector, mcon area pre- and post-
> Cu conversion must differ by no more than…

Source: p042-via3_dotdash.csv, CSV record 13.

Published figure: 0.6 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via3.irdrop.3

Entry: p042-via3_dotdash.csv:14.

> For 16 <= n <= 30 via3's on the same connector, mcon area pre- and post-
> Cu conversion must differ by no more than…

Source: p042-via3_dotdash.csv, CSV record 14.

Published figure: 0.8 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via3.irdrop.4

Entry: p042-via3_dotdash.csv:15.

> For n > 30 via3's on the same connector, mcon area pre- and post- Cu
> conversion must differ by no more than…

Source: p042-via3_dotdash.csv, CSV record 15.

Published figure: 0.9 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m4.4

Entry: p044-m4_dotdash.csv:6.

> Min area of met4 (rule exempted for probe pads which are exactly 1.42um
> by 1.42um)

Source: p044-m4_dotdash.csv, CSV record 6.

Published figure: N/A N/A.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded as such; m4.4a is

Deck klayout_drc: none. Its limits: not coded as such; m4.4a is

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: value N/A in the manual; m4.4a carries the figure

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Neither deck exempts 1.42 um probe pads from m4.4a
(stricter).

### m4.7

Entry: p044-m4_dotdash.csv:10.

> Min area of meta4 holes

Source: p044-m4_dotdash.csv, CSV record 10.

Published figure: 0.200 µm².

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: full.

- Output: m4.7. Source: sky130A/libs.tech/klayout/drc/sky130A_mr.drc:1372.

Reading detail: sky130A_mr.drc:1372: m4.7

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout codes it anyway, outside any CU switch: met4 holes
under 0.2 um2 are flagged.

### m4.11

Entry: p044-m4_dotdash.csv:14.

> Max width of metal4

Source: p044-m4_dotdash.csv, CSV record 14.

Published figure: 10.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m4.12

Entry: p044-m4_dotdash.csv:15.

> Add slots and remove vias and contacts if wider than…..

Source: p044-m4_dotdash.csv, CSV record 15.

Published figure: 10.000 .

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m4.13

Entry: p044-m4_dotdash.csv:16.

> Max pattern density (PD) of metal4; met4 overlapping pdm areas are
> excluded from the check

Source: p044-m4_dotdash.csv, CSV record 16.

Published figure: 0.77 \-.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m4.14

Entry: p044-m4_dotdash.csv:17.

> Met4 PD window size

Source: p044-m4_dotdash.csv, CSV record 17.

Published figure: 50.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m4.14a

Entry: p044-m4_dotdash.csv:18.

> Met4 PD window step

Source: p044-m4_dotdash.csv, CSV record 18.

Published figure: 25.000 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met4 (71/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### m4.15

Entry: p044-m4_dotdash.csv:19.

> Via3 must be enclosed by met4 by at least…

Source: p044-m4_dotdash.csv, CSV record 19.

Published figure: 0.060 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met4 (71/20), via3 (70/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The Al rule m4.3 (0.065) is coded by both.

### m4.16

Entry: p044-m4_dotdash.csv:20.

> Min enclosure of pad by met4

Source: p044-m4_dotdash.csv, CSV record 20.

Published figure: 0.850 µm.

Published flags: CU.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: met4 (71/20), pad (76/20).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via4.irdrop.1

Entry: p044-via4_dotdash.csv:6.

> For 1 <= n <= 4 via4's on the same connector, mcon area pre- and post-
> Cu conversion must differ by no more than…

Source: p044-via4_dotdash.csv, CSV record 6.

Published figure: 0.0 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via4 (71/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via4.irdrop.2

Entry: p044-via4_dotdash.csv:7.

> For 5 <= n <= 10 via4's on the same connector, mcon area pre- and post-
> Cu conversion must differ by no more than…

Source: p044-via4_dotdash.csv, CSV record 7.

Published figure: 0.2 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via4 (71/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via4.irdrop.3

Entry: p044-via4_dotdash.csv:8.

> For 11 <= n <= 100 via4's on the same connector, mcon area pre- and
> post- Cu conversion must differ by no more than…

Source: p044-via4_dotdash.csv, CSV record 8.

Published figure: 0.5 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via4 (71/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

### via4.irdrop.4

Entry: p044-via4_dotdash.csv:9.

> For n > 100 via4's on the same connector, mcon area pre- and post- Cu
> conversion must differ by no more than…

Source: p044-via4_dotdash.csv, CSV record 9.

Published figure: 0.8 µm.

Published flags: CU, IR.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck magic_drc: none. Its limits: not coded

Deck klayout_drc: none. Its limits: not coded

Deck magic_antenna: none. Its limits: This periphery-table reading
identifies no antenna output for this rule.

Deck own: not_applicable.

Variant: Copper-only rule; this variant has an aluminium back end.

Layers involved: mcon (67/44), via4 (71/44).

Scope: Read the quoted rule for feature alternatives and exceptions.

## Not yet read

### denmos

#### denmos.1

Entry: p050-denmos_dotdash.csv:2.

> Min width of de_nFet_gate

Source: p050-denmos_dotdash.csv, CSV record 2.

Published figure: 1.055 µm.

#### denmos.2

Entry: p050-denmos_dotdash.csv:3.

> Min width of de_nFet_source not overlapping poly

Source: p050-denmos_dotdash.csv, CSV record 3.

Published figure: 0.280 µm.

#### denmos.3

Entry: p050-denmos_dotdash.csv:4.

> Min width of de_nFet_source overlapping poly

Source: p050-denmos_dotdash.csv, CSV record 4.

Published figure: 0.925 µm.

#### denmos.4

Entry: p050-denmos_dotdash.csv:5.

> Min width of the de_nFet_drain

Source: p050-denmos_dotdash.csv, CSV record 5.

Published figure: 0.170 µm.

#### denmos.5

Entry: p050-denmos_dotdash.csv:6.

> Min/Max extension of de_nFet_source over nwell

Source: p050-denmos_dotdash.csv, CSV record 6.

Published figure: 0.225 .

#### denmos.6

Entry: p050-denmos_dotdash.csv:7.

> Min/Max spacing between de_nFet_drain and de_nFet_source

Source: p050-denmos_dotdash.csv, CSV record 7.

Published figure: 1.585 µm.

#### denmos.7

Entry: p050-denmos_dotdash.csv:8.

> Min channel width for de_nFet_gate

Source: p050-denmos_dotdash.csv, CSV record 8.

Published figure: 5.000 µm.

#### denmos.8

Entry: p050-denmos_dotdash.csv:9.

> 90 degree angles are not permitted for nwell overlapping de_nFET_drain

Source: p050-denmos_dotdash.csv, CSV record 9.

#### denmos.9a

Entry: p050-denmos_dotdash.csv:10.

> All bevels on nwell are 45 degree, 0.43 µm from corners

Source: p050-denmos_dotdash.csv, CSV record 10.

Published figure: (not given) µm.

Published flags: NC.

#### denmos.9b

Entry: p050-denmos_dotdash.csv:11.

> All bevels on de_nFet_drain are 45 degree, 0.05 µm from corners

Source: p050-denmos_dotdash.csv, CSV record 11.

Published figure: (not given) µm.

Published flags: NC.

#### denmos.10

Entry: p050-denmos_dotdash.csv:12.

> Min enclosure of de_nFet_drain by nwell

Source: p050-denmos_dotdash.csv, CSV record 12.

Published figure: 0.660 µm.

#### denmos.11

Entry: p050-denmos_dotdash.csv:13.

> Min spacing between p+ tap and (nwell overlapping de_nFet_drain)

Source: p050-denmos_dotdash.csv, CSV record 13.

Published figure: 0.860 µm.

#### denmos.12

Entry: p050-denmos_dotdash.csv:14.

> Min spacing between nwells overlapping de_nFET_drain

Source: p050-denmos_dotdash.csv, CSV record 14.

Published figure: 2.400 µm.

#### denmos.13

Entry: p050-denmos_dotdash.csv:15.

> de_nFet_source must be enclosed by nsdm by

Source: p050-denmos_dotdash.csv, CSV record 15.

Published figure: 0.130 µm.

#### denmos.14

Entry: p050-denmos_dotdash.csv:16.

> nvhv FETs must be enclosed by :drc_tag:`areaid.mt`

Source: p050-denmos_dotdash.csv, CSV record 16.

Published figure: N/A N/A.

### depmos

#### depmos.1

Entry: p051-depmos_dotdash.csv:2.

> Min width of de_pFet_gate

Source: p051-depmos_dotdash.csv, CSV record 2.

Published figure: 1.050 µm.

#### depmos.2

Entry: p051-depmos_dotdash.csv:3.

> Min width of de_pFet_source not overlapping poly

Source: p051-depmos_dotdash.csv, CSV record 3.

Published figure: 0.280 µm.

#### depmos.3

Entry: p051-depmos_dotdash.csv:4.

> Min width of de_pFet_source overlapping poly

Source: p051-depmos_dotdash.csv, CSV record 4.

Published figure: 0.920 µm.

#### depmos.4

Entry: p051-depmos_dotdash.csv:5.

> Min width of the de_pFet_drain

Source: p051-depmos_dotdash.csv, CSV record 5.

Published figure: 0.170 µm.

#### depmos.5

Entry: p051-depmos_dotdash.csv:6.

> Min/Max extension of de_pFet_source beyond nwell

Source: p051-depmos_dotdash.csv, CSV record 6.

Published figure: 0.260 .

#### depmos.6

Entry: p051-depmos_dotdash.csv:7.

> Min/Max spacing between de_pFet_drain and de_pFet_source

Source: p051-depmos_dotdash.csv, CSV record 7.

Published figure: 1.190 µm.

#### depmos.7

Entry: p051-depmos_dotdash.csv:8.

> Min channel width for de_pFet_gate

Source: p051-depmos_dotdash.csv, CSV record 8.

Published figure: 5.000 µm.

#### depmos.8

Entry: p051-depmos_dotdash.csv:9.

> 90 degree angles are not permitted for nwell hole overlapping
> de_pFET_drain

Source: p051-depmos_dotdash.csv, CSV record 9.

#### depmos.9a

Entry: p051-depmos_dotdash.csv:10.

> All bevels on nwell hole are 45 degree, 0.43 µm from corners

Source: p051-depmos_dotdash.csv, CSV record 10.

Published figure: (not given) µm.

Published flags: NC.

#### depmos.9b

Entry: p051-depmos_dotdash.csv:11.

> All bevels on de_pFet_drain are 45 degree, 0.05 µm from corners

Source: p051-depmos_dotdash.csv, CSV record 11.

Published figure: (not given) µm.

Published flags: NC.

#### depmos.10

Entry: p051-depmos_dotdash.csv:12.

> Min enclosure of de_pFet_drain by nwell hole

Source: p051-depmos_dotdash.csv, CSV record 12.

Published figure: 0.860 µm.

#### depmos.11

Entry: p051-depmos_dotdash.csv:13.

> Min spacing between n+ tap and (nwell hole enclosing de_pFET_drain)

Source: p051-depmos_dotdash.csv, CSV record 13.

Published figure: 0.660 µm.

#### depmos.12

Entry: p051-depmos_dotdash.csv:14.

> de_pFet_source must be enclosed by psdm by

Source: p051-depmos_dotdash.csv, CSV record 14.

Published figure: 0.130 µm.

#### depmos.13

Entry: p051-depmos_dotdash.csv:15.

> pvhv fets( except those with W/L = 5.0/0.66) must be enclosed by
> :drc_tag:`areaid.mt`

Source: p051-depmos_dotdash.csv, CSV record 15.

Published figure: N/A N/A.

### dnwell

#### dnwell.2

Entry: p020-dnwell_dotdash.csv:2.

> Min width of deep nwell

Source: p020-dnwell_dotdash.csv, CSV record 2.

Published figure: 3.000 µm.

#### dnwell.3

Entry: p020-dnwell_dotdash.csv:3.

> Min spacing between deep nwells. Rule exempt inside UHVI.

Source: p020-dnwell_dotdash.csv, CSV record 3.

Published figure: 6.300 µm.

#### dnwell.3a

Entry: p020-dnwell_dotdash.csv:4.

> Min spacing between deep nwells on same net inside UHVI.

Source: p020-dnwell_dotdash.csv, CSV record 4.

Published figure: N/A N/A.

#### dnwell.3b

Entry: p020-dnwell_dotdash.csv:5.

> Min spacing between deep-nwells inside UHVI and deep-nwell outside UHVI

Source: p020-dnwell_dotdash.csv, CSV record 5.

Published figure: N/A N/A.

#### dnwell.3c

Entry: p020-dnwell_dotdash.csv:6.

> Min spacing between deep-nwells inside UHVI and nwell outsideUHVI

Source: p020-dnwell_dotdash.csv, CSV record 6.

Published figure: N/A N/A.

#### dnwell.3d

Entry: p020-dnwell_dotdash.csv:7.

> Min spacing between deep-nwells inside UHVI on different nets

Source: p020-dnwell_dotdash.csv, CSV record 7.

Published figure: N/A N/A.

#### dnwell.4

Entry: p020-dnwell_dotdash.csv:8.

> Dnwell can not overlap pnp:dg

Source: p020-dnwell_dotdash.csv, CSV record 8.

#### dnwell.5

Entry: p020-dnwell_dotdash.csv:9.

> P+_diff can not straddle Dnwell

Source: p020-dnwell_dotdash.csv, CSV record 9.

#### dnwell.6

Entry: p020-dnwell_dotdash.csv:10.

> RF NMOS must be enclosed by deep nwell (RF FETs are listed in
> $DESIGN/config/tech/model_set/calibre/fixed_layout_model_map of
> corresponding techs)

Source: p020-dnwell_dotdash.csv, CSV record 10.

#### dnwell.7

Entry: p020-dnwell_dotdash.csv:11.

> Dnwell can not straddle areaid:substratecut

Source: p020-dnwell_dotdash.csv, CSV record 11.

### extd

#### extd.1

Entry: p052-extd_dotdash.csv:2.

> Difftap cannot straddle areaid:en

Source: p052-extd_dotdash.csv, CSV record 2.

#### extd.2

Entry: p052-extd_dotdash.csv:3.

> DiffTap must have 2 or 3 coincident edges with areaid:en if enclosed by
> areaid:en

Source: p052-extd_dotdash.csv, CSV record 3.

#### extd.3

Entry: p052-extd_dotdash.csv:4.

> Poly must not be entirely overlapping difftap in areaid:en

Source: p052-extd_dotdash.csv, CSV record 4.

#### extd.4

Entry: p052-extd_dotdash.csv:5.

> Only cell name "s8rf_n20vhv1*" is a valid cell name for n20vhv1 device
> (Check in LVS as invalid device)

Source: p052-extd_dotdash.csv, CSV record 5.

Published figure: N/A N/A.

#### extd.5

Entry: p052-extd_dotdash.csv:6.

> Only cell name "s8rf_n20vhviso1" is a valid cell name for n20vhviso1
> device (Check in LVS as invalid device)

Source: p052-extd_dotdash.csv, CSV record 6.

Published figure: N/A N/A.

#### extd.6

Entry: p052-extd_dotdash.csv:7.

> Only cell name "s8rf_p20vhv1" is a valid cell name for p20vhv1 device
> (Check in LVS as invalid device)

Source: p052-extd_dotdash.csv, CSV record 7.

Published figure: N/A N/A.

#### extd.7

Entry: p052-extd_dotdash.csv:8.

> Only cell name "s8rf_n20nativevhv1*" is a valid cell name for
> n20nativevhv1 device (Check in LVS as invalid device)

Source: p052-extd_dotdash.csv, CSV record 8.

Published figure: N/A N/A.

#### extd.8

Entry: p052-extd_dotdash.csv:9.

> Only cell name "s8rf_n20zvtvhv1*" is a valid cell name for n20zvtvhv1
> device (Check in LVS as invalid device)

Source: p052-extd_dotdash.csv, CSV record 9.

Published figure: N/A N/A.

### hv

#### hv.X.1

Entry: p054-hv_dotdash_dotdash.csv:2.

> High voltage source/drain regions must be tagged by diff:hv

Source: p054-hv_dotdash_dotdash.csv, CSV record 2.

#### hv.X.3

Entry: p054-hv_dotdash_dotdash.csv:3.

> High voltage poly can be drawn over multiple diff regions that are ALL
> reverse-biased by at least 300 mV (existence of reverse-bias is not
> checked by the CAD flow). It can also be drawn over multiple diffs when
> all sources and all drain are shorted together. In these case, the high
> voltage poly can be tagged with the text:dg label with a value “hv_bb”.
> Exceptions to this use of the hv_bb label must be approved by
> technology. Under certain bias conditions, high voltage poly tagged with
> hv_bb can cross an nwell boundary. The poly of the drain extended device
> crosses nwell by construction and can be tagged with the "hv_bb" label.
> Use of the hv_bb label on high voltage poly crossing an nwell boundary
> must be approved by technology. All high voltage poly tagged with hv_bb
> will not be checked to hv.poly.1, hv.poly.2, hv.poly.3 and hv.poly.4.

Source: p054-hv_dotdash_dotdash.csv, CSV record 3.

#### hv.X.4

Entry: p054-hv_dotdash_dotdash.csv:4.

> Any piece of layout that is shorted to hv_source/drain becomes a high
> voltage feature.

Source: p054-hv_dotdash_dotdash.csv, CSV record 4.

#### hv.X.5

Entry: p054-hv_dotdash_dotdash.csv:5.

> In cases where an hv poly gate abuts only low voltage source and drain,
> the poly gate can be tagged with the text:dg label with a value "hv_lv".
> In this case, the "hv_lv" tagged poly gate and its extensions will not
> be checked to hv.poly.6, but is checked by rules in the poly.-.-
> section. The use of the hv_lv label must be approved by technology.

Source: p054-hv_dotdash_dotdash.csv, CSV record 5.

#### hv.X.6

Entry: p054-hv_dotdash_dotdash.csv:6.

> Nwell biased at voltages >= 7.2V must be tagged with text "shv_nwell"

Source: p054-hv_dotdash_dotdash.csv, CSV record 6.

Published flags: NC.

#### hv.nwell.1

Entry: p054-hv_dotdash_dotdash.csv:7.

> Min spacing of nwell tagged with text "shv_nwell" to any nwell on
> different nets

Source: p054-hv_dotdash_dotdash.csv, CSV record 7.

Published figure: 2.500 µm.

#### hv.diff.1a

Entry: p054-hv_dotdash_dotdash.csv:8.

> Minimum hv_source/drain spacing to diff for edges of hv_source/drain and
> diff not butting tap

Source: p054-hv_dotdash_dotdash.csv, CSV record 8.

Published figure: 0.300 µm.

#### hv.diff.1b

Entry: p054-hv_dotdash_dotdash.csv:9.

> Minimum spacing of (n+/p+ diff resistors and diodes) connected to
> hv_source/drain to diff

Source: p054-hv_dotdash_dotdash.csv, CSV record 9.

Published figure: 0.300 µm.

#### hv.diff.2

Entry: p054-hv_dotdash_dotdash.csv:10.

> Minimum spacing of nwell connected to hv_source/drain to n+ diff

Source: p054-hv_dotdash_dotdash.csv, CSV record 10.

Published figure: 0.430 µm.

Published flags: DE.

#### hv.diff.3a

Entry: p054-hv_dotdash_dotdash.csv:11.

> Minimum n+ hv_source/drain spacing to nwell

Source: p054-hv_dotdash_dotdash.csv, CSV record 11.

Published figure: 0.550 µm.

#### hv.diff.3b

Entry: p054-hv_dotdash_dotdash.csv:12.

> Minimum spacing of (n+ diff resistors and diodes) connected to
> hv_source/drain to nwell

Source: p054-hv_dotdash_dotdash.csv, CSV record 12.

Published figure: 0.550 µm.

#### hv.poly.1

Entry: p054-hv_dotdash_dotdash.csv:13.

> Hv poly feature hvPoly (including hv poly resistors) can be drawn over
> only one diff region and is not allowed to cross nwell boundary except
> (1) as allowed in rule .X.3 and (2) nwell hole boundary in depmos

Source: p054-hv_dotdash_dotdash.csv, CSV record 13.

#### hv.poly.2

Entry: p054-hv_dotdash_dotdash.csv:14.

> Min spacing of hvPoly (including hv poly resistor) on field to diff
> (diff butting hvPoly are excluded)

Source: p054-hv_dotdash_dotdash.csv, CSV record 14.

Published figure: 0.300 µm.

#### hv.poly.3

Entry: p054-hv_dotdash_dotdash.csv:15.

> Min spacing of hvPoly (including hv poly resistor) on field to n-well
> (exempt poly stradding nwell in a denmos/depmos)

Source: p054-hv_dotdash_dotdash.csv, CSV record 15.

Published figure: 0.550 µm.

#### hv.poly.4

Entry: p054-hv_dotdash_dotdash.csv:16.

> Enclosure of hvPoly (including hv poly resistor) on field by n-well
> (exempt poly stradding nwell in a denmos/depmos)

Source: p054-hv_dotdash_dotdash.csv, CSV record 16.

Published figure: 0.300 µm.

#### hv.poly.6a

Entry: p054-hv_dotdash_dotdash.csv:17.

> Min extension of poly beyond hvFET_gate (exempt poly extending beyond
> diff along the S/D direction in a denmos/depmos)

Source: p054-hv_dotdash_dotdash.csv, CSV record 17.

Published figure: 0.160 .

#### hv.poly.6b

Entry: p054-hv_dotdash_dotdash.csv:18.

> Extension of hv poly beyond FET_gate (including hvFET_gate; exempt poly
> extending beyond diff along the S/D direction in a denmos/depmos)

Source: p054-hv_dotdash_dotdash.csv, CSV record 18.

Published figure: 0.160 .

#### hv.poly.7

Entry: p054-hv_dotdash_dotdash.csv:19.

> Minimum overlap of hv poly ring_FET and diff

Source: p054-hv_dotdash_dotdash.csv, CSV record 19.

#### hv.poly.8

Entry: p054-hv_dotdash_dotdash.csv:20.

> Any poly gate abutting hv_source/drain becomes a hvFET_gate

Source: p054-hv_dotdash_dotdash.csv, CSV record 20.

### hvdifftap

#### hvdifftap.14

Entry: p048-hvdifftap_dotdash.csv:2.

> Min width of diff inside Hvi, except HV Pdiff resistors (difftap.14a)

Source: p048-hvdifftap_dotdash.csv, CSV record 2.

Published figure: 0.290 µm.

Published flags: P.

#### hvdifftap.14a

Entry: p048-hvdifftap_dotdash.csv:3.

> Min width of diff inside Hvi, HV Pdiff resistors only

Source: p048-hvdifftap_dotdash.csv, CSV record 3.

Published figure: 0.150 µm.

Published flags: P.

#### hvdifftap.15a

Entry: p048-hvdifftap_dotdash.csv:4.

> Min space of Hdiff to Hdiff

Source: p048-hvdifftap_dotdash.csv, CSV record 4.

Published figure: 0.300 µm.

Published flags: P.

#### hvdifftap.15b

Entry: p048-hvdifftap_dotdash.csv:5.

> Min space of n+diff to non-abutting p+tap inside Hvi

Source: p048-hvdifftap_dotdash.csv, CSV record 5.

Published figure: 0.370 µm.

Published flags: P.

#### hvdifftap.16

Entry: p048-hvdifftap_dotdash.csv:6.

> Min width tap butting diff on one or two sides inside Hvi (rule exempted
> inside UHVI)

Source: p048-hvdifftap_dotdash.csv, CSV record 6.

Published figure: 0.700 µm.

#### hvdifftap.17

Entry: p048-hvdifftap_dotdash.csv:7.

> P+ Hdiff or Pdiff inside areaid:hvnwell must be enclosed by Hv_nwell by
> at least ….[Rule exempted inside UHVI]

Source: p048-hvdifftap_dotdash.csv, CSV record 7.

Published figure: 0.330 µm.

Published flags: DE, NE.

#### hvdifftap.18

Entry: p048-hvdifftap_dotdash.csv:8.

> Spacing of N+ diff to HV_nwell (rule exempted inside UHVI)

Source: p048-hvdifftap_dotdash.csv, CSV record 8.

Published figure: 0.430 µm.

Published flags: DE, NE.

#### hvdifftap.19

Entry: p048-hvdifftap_dotdash.csv:9.

> N+ Htap must be enclosed by Hv_nwell by at least …Rule exempted inside
> UHVI.

Source: p048-hvdifftap_dotdash.csv, CSV record 9.

Published figure: 0.330 µm.

Published flags: NE.

#### hvdifftap.20

Entry: p048-hvdifftap_dotdash.csv:10.

> Spacing of P+ tap to HV_nwell (Exempted for p+tap butting pwell.rs; rule
> exempted inside UHVI)

Source: p048-hvdifftap_dotdash.csv, CSV record 10.

Published figure: 0.430 µm.

#### hvdifftap.21

Entry: p048-hvdifftap_dotdash.csv:11.

> Diff or tap cannot straddle Hvi

Source: p048-hvdifftap_dotdash.csv, CSV record 11.

Published flags: P.

#### hvdifftap.22

Entry: p048-hvdifftap_dotdash.csv:12.

> Min enclosure of Hdiff or Htap by Hvi. Rule exempted inside UHVI.

Source: p048-hvdifftap_dotdash.csv, CSV record 12.

Published figure: 0.180 µm.

Published flags: P.

#### hvdifftap.23

Entry: p048-hvdifftap_dotdash.csv:13.

> Space between diff or tap outside Hvi and Hvi

Source: p048-hvdifftap_dotdash.csv, CSV record 13.

Published figure: 0.180 µm.

Published flags: P.

#### hvdifftap.24

Entry: p048-hvdifftap_dotdash.csv:14.

> Spacing of nwell to N+ Hdiff (rule exempted inside UHVI)

Source: p048-hvdifftap_dotdash.csv, CSV record 14.

Published figure: 0.430 µm.

Published flags: DE, NE.

#### hvdifftap.25

Entry: p048-hvdifftap_dotdash.csv:15.

> Min space of N+ Hdiff inside HVI across non-abutting P+_tap

Source: p048-hvdifftap_dotdash.csv, CSV record 15.

Published figure: 1.070 µm.

Published flags: NC.

#### hvdifftap.26

Entry: p048-hvdifftap_dotdash.csv:16.

> Min spacing between pwbm to difftap outside UHVI

Source: p048-hvdifftap_dotdash.csv, CSV record 16.

Published figure: N/A N/A.

### hvi

#### hvi.1

Entry: p047-hvi_dotdash.csv:2.

> Min width of Hvi

Source: p047-hvi_dotdash.csv, CSV record 2.

Published figure: 0.600 µm.

Published flags: P.

#### hvi.2a

Entry: p047-hvi_dotdash.csv:3.

> Min spacing of Hvi to Hvi

Source: p047-hvi_dotdash.csv, CSV record 3.

Published figure: 0.700 µm.

Published flags: P.

#### hvi.2b

Entry: p047-hvi_dotdash.csv:4.

> Manual merge if space is below minimum

Source: p047-hvi_dotdash.csv, CSV record 4.

#### hvi.4

Entry: p047-hvi_dotdash.csv:5.

> Hvi must not overlap tunm

Source: p047-hvi_dotdash.csv, CSV record 5.

#### hvi.5

Entry: p047-hvi_dotdash.csv:6.

> Min space between hvi and nwell (exclude coincident edges)

Source: p047-hvi_dotdash.csv, CSV record 6.

Published figure: 0.700 µm.

### hvntm

#### hvntm.X.1

Entry: p049-hvntm_dotdash.csv:2.

> Hvntm can be drawn inside HVI. Drawn layer will be OR-ed with the CL and
> rechecked for CLDRC

Source: p049-hvntm_dotdash.csv, CSV record 2.

#### hvntm.1

Entry: p049-hvntm_dotdash.csv:3.

> Width of hvntm

Source: p049-hvntm_dotdash.csv, CSV record 3.

Published figure: 0.700 µm.

Published flags: P.

#### hvntm.2

Entry: p049-hvntm_dotdash.csv:4.

> Spacing of hvntm to hvntm

Source: p049-hvntm_dotdash.csv, CSV record 4.

Published figure: 0.700 µm.

Published flags: P.

#### hvntm.3

Entry: p049-hvntm_dotdash.csv:5.

> Min. enclosure of (n+_diff inside Hvi) but not overlapping
> :drc_tag:`areaid.ce` by hvntm

Source: p049-hvntm_dotdash.csv, CSV record 5.

Published figure: 0.185 µm.

Published flags: P.

#### hvntm.4

Entry: p049-hvntm_dotdash.csv:6.

> Space, no overlap, between n+_diff outside Hvi and hvntm

Source: p049-hvntm_dotdash.csv, CSV record 6.

Published figure: 0.185 µm.

Published flags: P.

#### hvntm.5

Entry: p049-hvntm_dotdash.csv:7.

> Space, no overlap, between p+_diff and hvntm

Source: p049-hvntm_dotdash.csv, CSV record 7.

Published figure: 0.185 µm.

Published flags: P, DE.

#### hvntm.6a

Entry: p049-hvntm_dotdash.csv:8.

> Space, no overlap, between p+_tap and hvntm (except along the
> diff-butting edge)

Source: p049-hvntm_dotdash.csv, CSV record 8.

Published figure: 0.185 µm.

Published flags: P.

#### hvntm.6b

Entry: p049-hvntm_dotdash.csv:9.

> Space, no overlap, between p+_tap and hvntm along the diff-butting edge

Source: p049-hvntm_dotdash.csv, CSV record 9.

Published figure: 0.000 µm.

Published flags: P.

#### hvntm.7

Entry: p049-hvntm_dotdash.csv:10.

> hvntm must enclose ESD_nwell_tap inside hvi by atleast

Source: p049-hvntm_dotdash.csv, CSV record 10.

Published figure: 0.000 .

Published flags: P.

#### hvntm.9

Entry: p049-hvntm_dotdash.csv:11.

> Hvntm must not overlap :drc_tag:`areaid.ce`

Source: p049-hvntm_dotdash.csv, CSV record 11.

#### hvntm.10

Entry: p049-hvntm_dotdash.csv:12.

> Hvntm must overlap hvi

Source: p049-hvntm_dotdash.csv, CSV record 12.

### hvnwell

#### hvnwell.8

Entry: p047-hvnwell_dotdash.csv:2.

> Min space between HV_nwell and any nwell on different nets

Source: p047-hvnwell_dotdash.csv, CSV record 2.

Published figure: 2.000 µm.

#### hvnwell.9

Entry: p047-hvnwell_dotdash.csv:3.

> (Nwell overlapping hvi) must be enclosed by hvi

Source: p047-hvnwell_dotdash.csv, CSV record 3.

#### hvnwell.10

Entry: p047-hvnwell_dotdash.csv:4.

> LVnwell and HnWell should not be on the same net (for the purposes of
> this check, short the connectivity through resistors); Exempt HnWell
> with li nets tagged "lv_net" using text.dg and Hnwell connected to nwell
> overlapping :drc_tag:`areaid.hl`

Source: p047-hvnwell_dotdash.csv, CSV record 4.

Published flags: TC.

#### hvnwell.11

Entry: p047-hvnwell_dotdash.csv:5.

> Nwell connected to the nets mentioned in the "Power_Net_Hv" field of the
> latcup GUI must be enclosed by hvi (exempt nwell inside
> :drc_tag:`areaid.hl`). Also for the purposes of this check, short the
> connectivity through resistors. The rule will be checked in the latchup
> run and exempted for cells "s8tsg5_tx_ibias_gen" and
> "s8bbcnv_psoc3p_top_18", "rainier_top, indus_top*", "rainier_top,
> manas_top, ccg3_top"

Source: p047-hvnwell_dotdash.csv, CSV record 5.

### hvpoly

#### hvpoly.13

Entry: p049-hvpoly_dotdash.csv:2.

> Min width of poly over diff inside Hvi

Source: p049-hvpoly_dotdash.csv, CSV record 2.

Published figure: 0.500 µm.

Published flags: P.

#### hvpoly.14

Entry: p049-hvpoly_dotdash.csv:3.

> (poly and diff) cannot straddle Hvi

Source: p049-hvpoly_dotdash.csv, CSV record 3.

### hvtp

#### hvtp.1

Entry: p023-hvtp_dotdash.csv:2.

> Min width of hvtp

Source: p023-hvtp_dotdash.csv, CSV record 2.

Published figure: 0.380 µm.

#### hvtp.2

Entry: p023-hvtp_dotdash.csv:3.

> Min spacing between hvtp to hvtp

Source: p023-hvtp_dotdash.csv, CSV record 3.

Published figure: 0.380 µm.

#### hvtp.3

Entry: p023-hvtp_dotdash.csv:4.

> Min enclosure of pfet by hvtp

Source: p023-hvtp_dotdash.csv, CSV record 4.

Published figure: 0.180 µm.

Published flags: P.

#### hvtp.4

Entry: p023-hvtp_dotdash.csv:5.

> Min spacing between pfet and hvtp

Source: p023-hvtp_dotdash.csv, CSV record 5.

Published figure: 0.180 µm.

Published flags: P.

#### hvtp.5

Entry: p023-hvtp_dotdash.csv:6.

> Min area of hvtp

Source: p023-hvtp_dotdash.csv, CSV record 6.

Published figure: 0.265 µm².

#### hvtp.6

Entry: p023-hvtp_dotdash.csv:7.

> Min area of hvtp Holes

Source: p023-hvtp_dotdash.csv, CSV record 7.

Published figure: 0.265 µm².

### hvtr

#### hvtr.1

Entry: p024-hvtr_dotdash.csv:2.

> Min width of hvtr

Source: p024-hvtr_dotdash.csv, CSV record 2.

Published figure: 0.380 µm.

#### hvtr.2

Entry: p024-hvtr_dotdash.csv:3.

> Min spacing between hvtp to hvtr

Source: p024-hvtr_dotdash.csv, CSV record 3.

Published figure: 0.380 µm.

#### hvtr.3

Entry: p024-hvtr_dotdash.csv:4.

> Min enclosure of pfet by hvtr

Source: p024-hvtr_dotdash.csv, CSV record 4.

Published figure: 0.180 µm.

Published flags: P.

### indm

#### indm.1

Entry: p043-indm_dotdash.csv:2.

> Min width of top_indmMetal

Source: p043-indm_dotdash.csv, CSV record 2.

Published figure: N/A N/A.

#### indm.2

Entry: p043-indm_dotdash.csv:3.

> Min spacing between two top_indmMetal

Source: p043-indm_dotdash.csv, CSV record 3.

Published figure: N/A N/A.

#### indm.3

Entry: p043-indm_dotdash.csv:4.

> top_padVia must be enclosed by top_indmMetal by atleast

Source: p043-indm_dotdash.csv, CSV record 4.

Published figure: N/A N/A.

#### indm.4

Entry: p043-indm_dotdash.csv:5.

> Min area of top_indmMetal

Source: p043-indm_dotdash.csv, CSV record 5.

Published figure: N/A N/A.

### lvtn

#### lvtn.1a

Entry: p024-lvtn_dotdash.csv:2.

> Min width of lvtn

Source: p024-lvtn_dotdash.csv, CSV record 2.

Published figure: 0.380 µm.

#### lvtn.2

Entry: p024-lvtn_dotdash.csv:3.

> Min space lvtn to lvtn

Source: p024-lvtn_dotdash.csv, CSV record 3.

Published figure: 0.380 µm.

#### lvtn.3a

Entry: p024-lvtn_dotdash.csv:4.

> Min spacing of lvtn to gate. Rule exempted inside UHVI.

Source: p024-lvtn_dotdash.csv, CSV record 4.

Published figure: 0.180 µm.

Published flags: P.

#### lvtn.3b

Entry: p024-lvtn_dotdash.csv:5.

> Min spacing of lvtn to pfet along the S/D direction

Source: p024-lvtn_dotdash.csv, CSV record 5.

Published figure: 0.235 µm.

Published flags: P.

#### lvtn.4b

Entry: p024-lvtn_dotdash.csv:6.

> Min enclosure of gate by lvtn. Rule exempted inside UHVI.

Source: p024-lvtn_dotdash.csv, CSV record 6.

Published figure: 0.180 µm.

Published flags: P.

#### lvtn.9

Entry: p024-lvtn_dotdash.csv:7.

> Min spacing, no overlap, between lvtn and hvtp

Source: p024-lvtn_dotdash.csv, CSV record 7.

Published figure: 0.380 µm.

#### lvtn.10

Entry: p024-lvtn_dotdash.csv:8.

> Min enclosure of lvtn by (nwell not overlapping Var_channel) (exclude
> coincident edges)

Source: p024-lvtn_dotdash.csv, CSV record 8.

Published figure: 0.380 µm.

#### lvtn.12

Entry: p024-lvtn_dotdash.csv:9.

> Min spacing between lvtn and (nwell inside :drc_tag:`areaid.ce`)

Source: p024-lvtn_dotdash.csv, CSV record 9.

Published figure: 0.380 µm.

#### lvtn.13

Entry: p024-lvtn_dotdash.csv:10.

> Min area of lvtn

Source: p024-lvtn_dotdash.csv, CSV record 10.

Published figure: 0.265 µm².

#### lvtn.14

Entry: p024-lvtn_dotdash.csv:11.

> Min area of lvtn Holes

Source: p024-lvtn_dotdash.csv, CSV record 11.

Published figure: 0.265 µm².

### mf

#### mf.1

Entry: p046-mf_dotdash.csv:2.

> Min. and max width of fuse

Source: p046-mf_dotdash.csv, CSV record 2.

Published figure: 0.800 µm.

#### mf.2

Entry: p046-mf_dotdash.csv:3.

> Length of fuse

Source: p046-mf_dotdash.csv, CSV record 3.

Published figure: 7.200 µm.

#### mf.3

Entry: p046-mf_dotdash.csv:4.

> Spacing between centers of adjacent fuses

Source: p046-mf_dotdash.csv, CSV record 4.

Published figure: 2.760 µm.

#### mf.4

Entry: p046-mf_dotdash.csv:5.

> Spacing between center of fuse and fuse_metal (fuse shields are
> exempted)

Source: p046-mf_dotdash.csv, CSV record 5.

Published figure: 3.300 µm.

#### mf.5

Entry: p046-mf_dotdash.csv:6.

> Max. extension of fuse_metal beyond fuse boundary

Source: p046-mf_dotdash.csv, CSV record 6.

Published figure: 0.830 .

#### mf.6

Entry: p046-mf_dotdash.csv:7.

> Spacing (no overlapping) between fuse center and Metal1

Source: p046-mf_dotdash.csv, CSV record 7.

Published figure: 3.300 µm.

#### mf.7

Entry: p046-mf_dotdash.csv:8.

> Spacing (no overlapping) between fuse center and LI

Source: p046-mf_dotdash.csv, CSV record 8.

Published figure: 3.300 µm.

#### mf.8

Entry: p046-mf_dotdash.csv:9.

> Spacing (no overlapping) between fuse center and poly

Source: p046-mf_dotdash.csv, CSV record 9.

Published figure: 2.660 µm.

#### mf.9

Entry: p046-mf_dotdash.csv:10.

> Spacing (no overlapping) between fuse center and tap

Source: p046-mf_dotdash.csv, CSV record 10.

Published figure: 2.640 µm.

#### mf.10

Entry: p046-mf_dotdash.csv:11.

> Spacing (no overlapping) between fuse center and diff

Source: p046-mf_dotdash.csv, CSV record 11.

Published figure: 3.250 µm.

#### mf.11

Entry: p046-mf_dotdash.csv:12.

> Spacing (no overlapping) between fuse center and nwell

Source: p046-mf_dotdash.csv, CSV record 12.

Published figure: 3.320 µm.

#### mf.12

Entry: p046-mf_dotdash.csv:13.

> Size of fuse_shield

Source: p046-mf_dotdash.csv, CSV record 13.

Published figure: 0.5x2.4 µm.

#### mf.13

Entry: p046-mf_dotdash.csv:14.

> Min. spacing of center of fuse to fuse_shield

Source: p046-mf_dotdash.csv, CSV record 14.

Published figure: 2.200 µm.

#### mf.14

Entry: p046-mf_dotdash.csv:15.

> Max. spacing of center of fuse to fuse_shield

Source: p046-mf_dotdash.csv, CSV record 15.

Published figure: 3.300 µm.

#### mf.15

Entry: p046-mf_dotdash.csv:16.

> Fuse_shields are only placed between periphery metal (i.e., without
> fuse:dg) and non-isolated edges of fuse as defined by mf.16

Source: p046-mf_dotdash.csv, CSV record 16.

#### mf.16

Entry: p046-mf_dotdash.csv:17.

> The edge of a fuse is considered non-isolated if wider than or equal to
> mf.2 and spaced to fuse_metal by less than …

Source: p046-mf_dotdash.csv, CSV record 17.

Published figure: 4.000 .

#### mf.17

Entry: p046-mf_dotdash.csv:18.

> Offset between fuse_shields center and fuse center

Source: p046-mf_dotdash.csv, CSV record 18.

Published figure: 0.000 .

Published flags: NC.

#### mf.18

Entry: p046-mf_dotdash.csv:19.

> Min and max space between fuse_shield and fuse_metal (opposite edges).
> Rule checked within 1 gridpoint.

Source: p046-mf_dotdash.csv, CSV record 19.

Published figure: 0.600 µm.

#### mf.19

Entry: p046-mf_dotdash.csv:20.

> Spacing (no overlapping) between fuse center and Metal2

Source: p046-mf_dotdash.csv, CSV record 20.

Published figure: 3.300 µm.

#### mf.20

Entry: p046-mf_dotdash.csv:21.

> Only one fuse per metal line allowed

Source: p046-mf_dotdash.csv, CSV record 21.

#### mf.21

Entry: p046-mf_dotdash.csv:22.

> Min spacing , no overlap, between metal3 and fuse center

Source: p046-mf_dotdash.csv, CSV record 22.

Published figure: 3.300 µm.

#### mf.22

Entry: p046-mf_dotdash.csv:23.

> Min spacing between fuse_contact to fuse_contact

Source: p046-mf_dotdash.csv, CSV record 23.

Published figure: 1.960 µm.

#### mf.23

Entry: p046-mf_dotdash.csv:24.

> Spacing (no overlapping) between fuse center and Metal4

Source: p046-mf_dotdash.csv, CSV record 24.

Published figure: N/A N/A.

#### mf.24

Entry: p046-mf_dotdash.csv:25.

> Spacing (no overlapping) between fuse center and Metal5

Source: p046-mf_dotdash.csv, CSV record 25.

Published figure: 3.300 µm.

### ncm

#### ncm.X.2

Entry: p025-ncm_dotdash.csv:2.

> Ncm overlapping areaid:ce is checked for core rules only

Source: p025-ncm_dotdash.csv, CSV record 2.

#### ncm.X.3

Entry: p025-ncm_dotdash.csv:3.

> Ncm overlapping core cannot overlap N+diff in periphery

Source: p025-ncm_dotdash.csv, CSV record 3.

Published flags: TC.

#### ncm.1

Entry: p025-ncm_dotdash.csv:4.

> Width of ncm

Source: p025-ncm_dotdash.csv, CSV record 4.

Published figure: 0.380 µm.

#### ncm.2a

Entry: p025-ncm_dotdash.csv:5.

> Spacing of ncm to ncm

Source: p025-ncm_dotdash.csv, CSV record 5.

Published figure: 0.380 µm.

#### ncm.2b

Entry: p025-ncm_dotdash.csv:6.

> Manual merge ncm if space is below minimum

Source: p025-ncm_dotdash.csv, CSV record 6.

#### ncm.3

Entry: p025-ncm_dotdash.csv:7.

> Min enclosure of P+diff by Ncm

Source: p025-ncm_dotdash.csv, CSV record 7.

Published figure: 0.180 µm.

Published flags: P.

#### ncm.4

Entry: p025-ncm_dotdash.csv:8.

> Min enclosure of P+diff within (areaid:ed AndNot areaid:de) by Ncm

Source: p025-ncm_dotdash.csv, CSV record 8.

Published figure: 0.180 µm.

Published flags: P.

#### ncm.5

Entry: p025-ncm_dotdash.csv:9.

> Min space, no overlap, between ncm and (LVTN_gate) OR (diff containing
> lvtn)

Source: p025-ncm_dotdash.csv, CSV record 9.

Published figure: 0.230 µm.

Published flags: P.

#### ncm.6

Entry: p025-ncm_dotdash.csv:10.

> Min space, no overlap, between ncm and nfet

Source: p025-ncm_dotdash.csv, CSV record 10.

Published figure: 0.200 µm.

Published flags: P.

#### ncm.7

Entry: p025-ncm_dotdash.csv:11.

> Min area of ncm

Source: p025-ncm_dotdash.csv, CSV record 11.

Published figure: 0.265 µm².

#### ncm.8

Entry: p025-ncm_dotdash.csv:12.

> Min area of ncm Holes

Source: p025-ncm_dotdash.csv, CSV record 12.

Published figure: 0.265 µm².

### nsm

#### nsm.1

Entry: p043-nsm_dotdash.csv:2.

> Min. width of nsm

Source: p043-nsm_dotdash.csv, CSV record 2.

Published figure: 3.000 µm.

#### nsm.2

Entry: p043-nsm_dotdash.csv:3.

> Min. spacing of nsm to nsm

Source: p043-nsm_dotdash.csv, CSV record 3.

Published figure: 4.000 µm.

#### nsm.3

Entry: p043-nsm_dotdash.csv:4.

> Min spacing, no overlap, between NSM_keepout to diff.dg, tap.dg, fom.dy,
> cfom.dg, cfom.mk, poly.dg, p1m.mk, li1.dg, cli1m.mk, metX.dg (X=1 to 5)
> and cmmX.mk (X=1 to 5). Exempt the following from the check: (a) cell
> name "nikon*" and (b) diff ring inside :drc_tag:`areaid.sl`

Source: p043-nsm_dotdash.csv, CSV record 4.

Published figure: 1.000 µm.

Published flags: AL.

#### nsm.3a

Entry: p043-nsm_dotdash.csv:5.

> Min enclosure of diff.dg, tap.dg, fom.dy, cfom.dg, cfom.mk, poly.dg,
> p1m.mk, li1.dg, cli1m.mk, metX.dg (X=1 to 5) and cmmX.mk (X=1 to 5) by
> :drc_tag:`areaid.ft`. Exempt the following from the check: (a) cell name
> "s8Fab_crntic*" (b) blankings in the frame (rule uses
> :drc_tag:`areaid.dt` for exemption)

Source: p043-nsm_dotdash.csv, CSV record 5.

Published figure: 3.000 µm.

#### nsm.3b

Entry: p043-nsm_dotdash.csv:6.

> Min spacing between :drc_tag:`areaid.dt` to diff.dg, tap.dg, fom.dy,
> cfom.dg, cfom.mk, poly.dg, p1m.mk, li1.dg, cli1m.mk, metX.dg (X=1 to 5)
> and cmmX.mk (X=1 to 5). Exempt the following from the check: (a)
> blankings in the frame (rule uses :drc_tag:`areaid.dt` for exemption)

Source: p043-nsm_dotdash.csv, CSV record 6.

Published figure: 3.000 µm.

### pad

#### pad.2

Entry: p045-pad_dotdash.csv:2.

> Min spacing of pad:dg to pad:dg

Source: p045-pad_dotdash.csv, CSV record 2.

Published figure: 1.270 µm.

#### pad.3

Entry: p045-pad_dotdash.csv:3.

> Max area of hugePad NOT top_metal

Source: p045-pad_dotdash.csv, CSV record 3.

Published figure: 30000 µm².

### photo

#### photo.1

Entry: p031-photo_dotdash.csv:2.

> Rules dnwell.3 and nwell.5 are exempted for photoDiode

Source: p031-photo_dotdash.csv, CSV record 2.

#### photo.2

Entry: p031-photo_dotdash.csv:3.

> Min/Max width of photoDiode

Source: p031-photo_dotdash.csv, CSV record 3.

Published figure: 3.000 µm.

#### photo.3

Entry: p031-photo_dotdash.csv:4.

> Min spacing between photoDiode

Source: p031-photo_dotdash.csv, CSV record 4.

Published figure: 5.000 µm.

#### photo.4

Entry: p031-photo_dotdash.csv:5.

> Min spacing between photoDiode and deep nwell

Source: p031-photo_dotdash.csv, CSV record 5.

Published figure: 5.300 µm.

#### photo.5

Entry: p031-photo_dotdash.csv:6.

> photoDiode edges must be coincident with :drc_tag:`areaid.po`

Source: p031-photo_dotdash.csv, CSV record 6.

#### photo.6

Entry: p031-photo_dotdash.csv:7.

> photoDiode must be enclosed by dnwell ring

Source: p031-photo_dotdash.csv, CSV record 7.

#### photo.7

Entry: p031-photo_dotdash.csv:8.

> photoDiode must be enclosed by p+ tap ring

Source: p031-photo_dotdash.csv, CSV record 8.

#### photo.8

Entry: p031-photo_dotdash.csv:9.

> Min/Max width of nwell inside photoDiode

Source: p031-photo_dotdash.csv, CSV record 9.

Published figure: 0.840 µm.

#### photo.9

Entry: p031-photo_dotdash.csv:10.

> Min/Max enclosure of nwell by photoDiode

Source: p031-photo_dotdash.csv, CSV record 10.

Published figure: 1.080 µm.

#### photo.10

Entry: p031-photo_dotdash.csv:11.

> Min/Max width of tap inside photoDiode

Source: p031-photo_dotdash.csv, CSV record 11.

Published figure: 0.410 µm.

#### photo.11

Entry: p031-photo_dotdash.csv:12.

> Min/Max enclosure of tap by nwell inside photoDiode

Source: p031-photo_dotdash.csv, CSV record 12.

Published figure: 0.215 µm.

### pwbm

#### pwbm.1

Entry: p022-pwbm_dotdash.csv:2.

> Min width of pwbm.dg

Source: p022-pwbm_dotdash.csv, CSV record 2.

Published figure: N/A N/A.

#### pwbm.2

Entry: p022-pwbm_dotdash.csv:3.

> Min spacing between two pwbm.dg inside UHVI

Source: p022-pwbm_dotdash.csv, CSV record 3.

Published figure: N/A N/A.

#### pwbm.3

Entry: p022-pwbm_dotdash.csv:4.

> Min enclosure of dnwell:dg by pwbm.dg inside UHVI (exempt pwbm hole
> inside dnwell)

Source: p022-pwbm_dotdash.csv, CSV record 4.

Published figure: N/A N/A.

#### pwbm.4

Entry: p022-pwbm_dotdash.csv:5.

> dnwell inside UHVI must be enclosed by pwbm (exempt pwbm hole inside
> dnwell)

Source: p022-pwbm_dotdash.csv, CSV record 5.

Published figure: N/A N/A.

#### pwbm.5

Entry: p022-pwbm_dotdash.csv:6.

> Min Space between two pwbm holes inside UHVI

Source: p022-pwbm_dotdash.csv, CSV record 6.

Published figure: N/A N/A.

### pwdem

#### pwdem.1

Entry: p022-pwdem_dotdash.csv:2.

> Min width of pwdem.dg

Source: p022-pwdem_dotdash.csv, CSV record 2.

Published figure: N/A N/A.

#### pwdem.2

Entry: p022-pwdem_dotdash.csv:3.

> Min spacing between two pwdem.dg inside UHVI on same net

Source: p022-pwdem_dotdash.csv, CSV record 3.

Published figure: N/A N/A.

#### pwdem.3

Entry: p022-pwdem_dotdash.csv:4.

> Min enclosure of pwdem:dg by pwbm.dg inside UHVI

Source: p022-pwdem_dotdash.csv, CSV record 4.

Published figure: N/A N/A.

#### pwdem.4

Entry: p022-pwdem_dotdash.csv:5.

> pwdem.dg must be enclosed by UHVI

Source: p022-pwdem_dotdash.csv, CSV record 5.

Published figure: N/A N/A.

#### pwdem.5

Entry: p022-pwdem_dotdash.csv:6.

> pwdem.dg inside UHVI must be enclosed by deep nwell

Source: p022-pwdem_dotdash.csv, CSV record 6.

Published figure: N/A N/A.

#### pwdem.6

Entry: p022-pwdem_dotdash.csv:7.

> Min enclosure of pwdem:dg by deep nwell inside UHVI

Source: p022-pwdem_dotdash.csv, CSV record 7.

Published figure: N/A N/A.

### pwres

#### pwres.1.-

Entry: p056-pwres_dotdash_dotdash.csv:2.

> Pwell resistor has to be enclosed by the res layer

Source: p056-pwres_dotdash_dotdash.csv, CSV record 2.

Published flags: NC.

#### pwres.2.-

Entry: p056-pwres_dotdash_dotdash.csv:3.

> Min/Max width of pwell resistor

Source: p056-pwres_dotdash_dotdash.csv, CSV record 3.

Published figure: 2.650 µm.

#### pwres.3.-

Entry: p056-pwres_dotdash_dotdash.csv:4.

> Min length of pwell resistor

Source: p056-pwres_dotdash_dotdash.csv, CSV record 4.

Published figure: 26.500 µm.

#### pwres.4.-

Entry: p056-pwres_dotdash_dotdash.csv:5.

> Max length of pwell resistor

Source: p056-pwres_dotdash_dotdash.csv, CSV record 5.

Published figure: 265.00 µm.

#### pwres.5.-

Entry: p056-pwres_dotdash_dotdash.csv:6.

> Min/Max spacing of tap inside the pwell resistor to nwell

Source: p056-pwres_dotdash_dotdash.csv, CSV record 6.

Published figure: 0.220 µm.

#### pwres.6.-

Entry: p056-pwres_dotdash_dotdash.csv:7.

> Min/Max width of tap inside the pwell resistor

Source: p056-pwres_dotdash_dotdash.csv, CSV record 7.

Published figure: 0.530 µm.

#### pwres.7a.-

Entry: p056-pwres_dotdash_dotdash.csv:8.

> Every pwres_terminal must enclose 12 licon1

Source: p056-pwres_dotdash_dotdash.csv, CSV record 8.

#### pwres.7b.-

Entry: p056-pwres_dotdash_dotdash.csv:9.

> Every pwres_terminal must enclose 12 mcons if routed through metal1

Source: p056-pwres_dotdash_dotdash.csv, CSV record 9.

#### pwres.8.-

Entry: p056-pwres_dotdash_dotdash.csv:10.

> Diff or poly is not allowed in the pwell resistor.

Source: p056-pwres_dotdash_dotdash.csv, CSV record 10.

#### pwres.9.-

Entry: p056-pwres_dotdash_dotdash.csv:11.

> Nwell surrounding the pwell resistor must have a full ring of contacted
> tap strapped with metal.

Source: p056-pwres_dotdash_dotdash.csv, CSV record 11.

#### pwres.10.-

Entry: p056-pwres_dotdash_dotdash.csv:12.

> The res layer must abut pwres_terminal on opposite and parallel edges

Source: p056-pwres_dotdash_dotdash.csv, CSV record 12.

#### pwres.11.-

Entry: p056-pwres_dotdash_dotdash.csv:13.

> The res layer must abut nwell on opposite and parallel edges not checked
> in Rule pwres.10

Source: p056-pwres_dotdash_dotdash.csv, CSV record 13.

### rdl

#### rdl.1

Entry: p045-rdl_dotdash.csv:2.

> Min width of rdl

Source: p045-rdl_dotdash.csv, CSV record 2.

Published figure: 10 µm.

#### rdl.2

Entry: p045-rdl_dotdash.csv:3.

> Min spacing between two rdl

Source: p045-rdl_dotdash.csv, CSV record 3.

Published figure: 10 µm.

#### rdl.3

Entry: p045-rdl_dotdash.csv:4.

> Min enclosure of pad by rdl, except rdl interacting with bump

Source: p045-rdl_dotdash.csv, CSV record 4.

Published figure: 10.750 µm.

#### rdl.4

Entry: p045-rdl_dotdash.csv:5.

> Min spacing between rdl and outer edge of the seal ring

Source: p045-rdl_dotdash.csv, CSV record 5.

Published figure: 15.000 µm.

#### rdl.5

Entry: p045-rdl_dotdash.csv:6.

> (rdl OR ccu1m.mk) must not overlap :drc_tag:`areaid.ft`. Exempt the
> following from the check: (a) blankings in the frame (rule uses
> :drc_tag:`areaid.dt` for exemption)

Source: p045-rdl_dotdash.csv, CSV record 6.

#### rdl.6

Entry: p045-rdl_dotdash.csv:7.

> Min spacing of rdl to pad, except rdl interacting with bump

Source: p045-rdl_dotdash.csv, CSV record 7.

Published figure: 19.660 µm.

### rfdiode

#### rfdiode.1.-

Entry: p057-rfdiode_dotdash_dotdash.csv:2.

> Only 90 degrees allowed for :drc_tag:`areaid.re`

Source: p057-rfdiode_dotdash_dotdash.csv, CSV record 2.

#### rfdiode.2.-

Entry: p057-rfdiode_dotdash_dotdash.csv:3.

> :drc_tag:`areaid.re` must be coincident with nwell for the rf nwell
> diode

Source: p057-rfdiode_dotdash_dotdash.csv, CSV record 3.

#### rfdiode.3.-

Entry: p057-rfdiode_dotdash_dotdash.csv:4.

> :drc_tag:`areaid.re` must be coincident with innwer edge of the nwell
> ring for the rf pwell-deep nwell diode Allowed PNP layout Layout: pnppar
> Allowed NPN layout Layout: npnpar1x1

Source: p057-rfdiode_dotdash_dotdash.csv, CSV record 4.

### tunm

#### tunm.1

Entry: p027-tunm_dotdash.csv:2.

> Min width of tunm

Source: p027-tunm_dotdash.csv, CSV record 2.

Published figure: 0.410 µm.

#### tunm.2

Entry: p027-tunm_dotdash.csv:3.

> Min spacing of tunm to tunm

Source: p027-tunm_dotdash.csv, CSV record 3.

Published figure: 0.500 µm.

#### tunm.3

Entry: p027-tunm_dotdash.csv:4.

> Extension of tunm beyond (poly and diff)

Source: p027-tunm_dotdash.csv, CSV record 4.

Published figure: 0.095 .

#### tunm.4

Entry: p027-tunm_dotdash.csv:5.

> Min spacing of tunm to (poly and diff) outside tunm

Source: p027-tunm_dotdash.csv, CSV record 5.

Published figure: 0.095 µm.

#### tunm.5

Entry: p027-tunm_dotdash.csv:6.

> (poly and diff) may not straddle tunm

Source: p027-tunm_dotdash.csv, CSV record 6.

#### tunm.6a

Entry: p027-tunm_dotdash.csv:7.

> Tunm outside deep n-well is not allowed

Source: p027-tunm_dotdash.csv, CSV record 7.

Published flags: TC.

#### tunm.7

Entry: p027-tunm_dotdash.csv:8.

> Min tunm area

Source: p027-tunm_dotdash.csv, CSV record 8.

Published figure: 0.672 µm².

#### tunm.8

Entry: p027-tunm_dotdash.csv:9.

> tunm must be enclosed by :drc_tag:`areaid.ce`

Source: p027-tunm_dotdash.csv, CSV record 9.

### uhvi

#### uhvi.1.-

Entry: p055-uhvi_dotdash_dotdash.csv:2.

> diff/tap can not straddle UHVI

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 2.

Published figure: N/A N/A.

#### uhvi.2.-

Entry: p055-uhvi_dotdash_dotdash.csv:3.

> poly can not straddle UHVI

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 3.

Published figure: N/A N/A.

#### uhvi.3.-

Entry: p055-uhvi_dotdash_dotdash.csv:4.

> pwbm.dg must be enclosed by UHVI (exempt inside :drc_tag:`areaid.lw`)

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 4.

Published figure: N/A N/A.

#### uhvi.4.-

Entry: p055-uhvi_dotdash_dotdash.csv:5.

> dnw.dg can not straddle UHVI

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 5.

Published figure: N/A N/A.

#### uhvi.5.-

Entry: p055-uhvi_dotdash_dotdash.csv:6.

> UHVI must enclose :drc_tag:`areaid.ext`

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 6.

Published figure: N/A N/A.

#### uhvi.6.-

Entry: p055-uhvi_dotdash_dotdash.csv:7.

> UHVI must enclose dnwell

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 7.

Published figure: N/A N/A.

#### uhvi.7.-

Entry: p055-uhvi_dotdash_dotdash.csv:8.

> natfet.dg must be enclosed by UHVI layer by at least

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 8.

Published figure: N/A N/A.

#### uhvi.8.-

Entry: p055-uhvi_dotdash_dotdash.csv:9.

> Minimum width of natfet.dg

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 9.

Published figure: N/A N/A.

#### uhvi.9.-

Entry: p055-uhvi_dotdash_dotdash.csv:10.

> Minimum Space spacing of natfet.dg

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 10.

Published figure: N/A N/A.

#### uhvi.10.-

Entry: p055-uhvi_dotdash_dotdash.csv:11.

> natfet.dg layer is not allowed

Source: p055-uhvi_dotdash_dotdash.csv, CSV record 11.

Published figure: N/A N/A.

### ulvt-

#### ulvt-.1

Entry: p055-ulvt-_dotdash.csv:2.

> :drc_tag:`areaid.low_vt` must enclose dnw for the UHV dnw-psub diode
> texted "condiodeHvPsub"

Source: p055-ulvt-_dotdash.csv, CSV record 2.

Published figure: NA .

#### ulvt-.2

Entry: p055-ulvt-_dotdash.csv:3.

> :drc_tag:`areaid.low_vt` must enclose pwbm.dg for the UHV dnw-psub diode
> texted "condiodeHvPsub"

Source: p055-ulvt-_dotdash.csv, CSV record 3.

Published figure: NA .

#### ulvt-.3

Entry: p055-ulvt-_dotdash.csv:4.

> :drc_tag:`areaid.low_vt` can not straddle UHVI

Source: p055-ulvt-_dotdash.csv, CSV record 4.

Published figure: NA .

### varac

#### varac.1

Entry: p030-varac_dotdash.csv:2.

> Min channel length (poly width) of Var_channel

Source: p030-varac_dotdash.csv, CSV record 2.

Published figure: 0.180 µm.

#### varac.2

Entry: p030-varac_dotdash.csv:3.

> Min channel width (tap width) of Var_channel

Source: p030-varac_dotdash.csv, CSV record 3.

Published figure: 1.000 µm.

#### varac.3

Entry: p030-varac_dotdash.csv:4.

> Min spacing between hvtp to Var_channel

Source: p030-varac_dotdash.csv, CSV record 4.

Published figure: 0.180 µm.

#### varac.4

Entry: p030-varac_dotdash.csv:5.

> Min spacing of licon on tap to Var_channel

Source: p030-varac_dotdash.csv, CSV record 5.

Published figure: 0.250 µm.

#### varac.5

Entry: p030-varac_dotdash.csv:6.

> Min enclosure of poly overlapping Var_channel by nwell

Source: p030-varac_dotdash.csv, CSV record 6.

Published figure: 0.150 µm.

#### varac.6

Entry: p030-varac_dotdash.csv:7.

> Min spacing between VaracTap and difftap

Source: p030-varac_dotdash.csv, CSV record 7.

Published figure: 0.270 µm.

#### varac.7

Entry: p030-varac_dotdash.csv:8.

> Nwell overlapping Var_channel must not overlap P+ diff

Source: p030-varac_dotdash.csv, CSV record 8.

#### varac.8

Entry: p030-varac_dotdash.csv:9.

> Min enclosure of Var_channel by hvtp

Source: p030-varac_dotdash.csv, CSV record 9.

Published figure: 0.255 µm.

### vhvi

#### vhvi.vhv.1

Entry: p055-vhvi_dotdash_dotdash.csv:2.

> Terminals operating at nominal 12V (maximum 16V) bias must be tagged as
> Very-High-Voltage (VHV) using vhvi:dg layer

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 2.

Published flags: NC.

#### vhvi.vhv.2

Entry: p055-vhvi_dotdash_dotdash.csv:3.

> A source or drain of a drain-extended device can be tagged by vhvi:dg. A
> device with either source or drain (not both) tagged with vhvi:dg serves
> as a VHV propagation stopper

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 3.

Published flags: NC.

#### vhvi.vhv.3

Entry: p055-vhvi_dotdash_dotdash.csv:4.

> Any feature connected to VHVSourceDrain becomes a very-high-voltage
> feature

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 4.

Published flags: NC.

#### vhvi.vhv.4

Entry: p055-vhvi_dotdash_dotdash.csv:5.

> Any feature connected to VHVPoly becomes a very-high-voltage feature

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 5.

Published flags: NC.

#### vhvi.vhv.5

Entry: p055-vhvi_dotdash_dotdash.csv:6.

> Diffusion that is not a part of a drain-extended device (i.e., diff not
> areaid:en) must not be on the same net as VHVSourceDrain. Only diffusion
> inside :drc_tag:`areaid.ed` and LV diffusion tagged with vhvi:dg are
> exempted.

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 6.

#### vhvi.vhv.6

Entry: p055-vhvi_dotdash_dotdash.csv:7.

> Poly resistor can act as a VHV propagation stopper. For this, it should
> be tagged with text "vhv_block"

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 7.

Published flags: NC.

#### vhvi.1.-

Entry: p055-vhvi_dotdash_dotdash.csv:8.

> Min width of vhvi:dg

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 8.

Published figure: 0.020 µm.

#### vhvi.2.-

Entry: p055-vhvi_dotdash_dotdash.csv:9.

> Vhvi:dg cannot overlap areaid:ce

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 9.

#### vhvi.3.-

Entry: p055-vhvi_dotdash_dotdash.csv:10.

> VHVGate must overlap hvi:dg

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 10.

#### vhvi.4.-

Entry: p055-vhvi_dotdash_dotdash.csv:11.

> Poly connected to the same net as a VHVSourceDrain must be tagged with
> vhvi:dg layer

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 11.

#### vhvi.5.-

Entry: p055-vhvi_dotdash_dotdash.csv:12.

> Vhvi:dg cannot straddle VHVSourceDrain

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 12.

#### vhvi.6.-

Entry: p055-vhvi_dotdash_dotdash.csv:13.

> Vhvi:dg overlapping VHVSourceDrain must not overlap poly

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 13.

#### vhvi.7.-

Entry: p055-vhvi_dotdash_dotdash.csv:14.

> Vhvi:dg cannot straddle VHVPoly

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 14.

#### vhvi.8.-

Entry: p055-vhvi_dotdash_dotdash.csv:15.

> Min space between nwell tagged with vhvi:dg and deep nwell, nwell, or
> n+diff on a separate net (except for n+diff overlapping nwell tagged
> with vhvi:dg).

Source: p055-vhvi_dotdash_dotdash.csv, CSV record 15.

Published figure: 11.240 µm.

### vpp

#### vpp.1

Entry: p037-vpp_dotdash.csv:2.

> Min width of capacitor:dg

Source: p037-vpp_dotdash.csv, CSV record 2.

Published figure: 1.430 µm.

#### vpp.1b

Entry: p037-vpp_dotdash.csv:3.

> Max width of capacitor:dg; Rule not applicable for vpp_with_Met3Shield
> and vpp_with_LiShield and vpp_over_MOSCAP and vpp_with_Met5 and
> vpp_with_noLi

Source: p037-vpp_dotdash.csv, CSV record 3.

Published figure: 11.350 µm.

#### vpp.1c

Entry: p037-vpp_dotdash.csv:4.

> Min/Max width of cell name "s8rf_xcmvpp1p8x1p8_m3shield "

Source: p037-vpp_dotdash.csv, CSV record 4.

Published figure: 3.880 µm.

#### vpp.3

Entry: p037-vpp_dotdash.csv:5.

> capacitor:dg must not overlap (tap or diff or poly); (one exception:
> Poly is allowed to overlap vpp_with_Met3Shield and
> vpp_with_Met5PolyShield); (not applicable for vpp_over_Moscap or
> "s8rf2_xcmvppx4_2xnhvnative10x4" or vpp_with_LiShield)

Source: p037-vpp_dotdash.csv, CSV record 5.

#### vpp.4

Entry: p037-vpp_dotdash.csv:6.

> capacitor:dg must not straddle (nwell or dnwell)

Source: p037-vpp_dotdash.csv, CSV record 6.

#### vpp.5

Entry: p037-vpp_dotdash.csv:7.

> Min spacing between (capacitor:dg edge and (poly or li1 or met1 or
> met2)) to (poly or li1 or met1 or met2) on separate nets (Exempt area of
> the error shape less than 2.25 µm² and run length less than 2.0um); Rule
> not applicable for vpp_with_Met3Shield and vpp_with_LiShield and
> vpp_over_MOSCAP and vpp_with_Met5 and vpp_with_noLi

Source: p037-vpp_dotdash.csv, CSV record 7.

Published figure: 1.500 µm.

#### vpp.5a

Entry: p037-vpp_dotdash.csv:8.

> Max pattern density of met3.dg over capacitor.dg (not applicable for
> vpp_with_Met3Shield and vpp_with_LiShield and vpp_over_MOSCAP and
> vpp_with_Met5)

Source: p037-vpp_dotdash.csv, CSV record 8.

Published figure: 0.25 \-.

#### vpp.5b

Entry: p037-vpp_dotdash.csv:9.

> Max pattern density of met4.dg over capacitor.dg (not applicable for
> vpp_with_Met3Shield and vpp_with_Met5 and vpp_over_MOSCAP)

Source: p037-vpp_dotdash.csv, CSV record 9.

Published figure: 0.3 \-.

#### vpp.5c

Entry: p037-vpp_dotdash.csv:10.

> Max pattern density of met5.dg over capacitor.dg (not applicable for
> vpp_with_Met3Shield and vpp_with_Met5 and vpp_over_MOSCAP and
> vpp_with_noLi); (one exception: rules does apply to cell
> "s8rf2_xcmvpp11p5x11p7_m1m4" and "s8rf2_xcmvpp_hd5_atlas*")

Source: p037-vpp_dotdash.csv, CSV record 10.

Published figure: 0.4 \-.

#### vpp.8

Entry: p037-vpp_dotdash.csv:11.

> Min enclosure of capacitor:dg by nwell

Source: p037-vpp_dotdash.csv, CSV record 11.

Published figure: 1.500 µm.

#### vpp.9

Entry: p037-vpp_dotdash.csv:12.

> Min spacing of capacitor:dg to nwell (not applicable for
> vpp_over_MOSCAP)

Source: p037-vpp_dotdash.csv, CSV record 12.

Published figure: 1.500 µm.

#### vpp.10

Entry: p037-vpp_dotdash.csv:13.

> vpp capacitors must not overlap; Rule checks for capacitor.dg
> overlapping more than one pwell pin

Source: p037-vpp_dotdash.csv, CSV record 13.

#### vpp.11

Entry: p037-vpp_dotdash.csv:14.

> Min pattern density of (poly and diff) over capacitor.dg;
> (vpp_over_Moscap only)

Source: p037-vpp_dotdash.csv, CSV record 14.

Published figure: 0.87 \-.

#### vpp.12a

Entry: p037-vpp_dotdash.csv:15.

> Number of met4 shapes inside capacitor.dg of cell
> "s8rf2_xcmvpp8p6x7p9_m3_lim5shield" must overlap with size 2.01 x 2.01
> (no other met4 shapes allowed)

Source: p037-vpp_dotdash.csv, CSV record 15.

Published figure: 9.00 µm.

#### vpp.12b

Entry: p037-vpp_dotdash.csv:16.

> Number of met4 shapes inside capacitor.dg of cell
> "s8rf2_xcmvpp11p5x11p7_m3_lim5shield" must overlap with size 2.01 x 2.01
> (no other met4 shapes allowed)

Source: p037-vpp_dotdash.csv, CSV record 16.

Published figure: 16.00 µm.

#### vpp.12c

Entry: p037-vpp_dotdash.csv:17.

> Number of met4 shapes inside capacitor.dg of cell
> "s8rf2_xcmvpp4p4x4p6_m3_lim5shield" must overlap with size 1.5 x 1.5 (no
> other met4 shapes allowed)

Source: p037-vpp_dotdash.csv, CSV record 17.

Published figure: 4.00 µm.

#### vpp.13

Entry: p037-vpp_dotdash.csv:18.

> Min space of met1 to met1inside VPP capacitor

Source: p037-vpp_dotdash.csv, CSV record 18.

Published figure: 0.160 µm.

Published flags: CU.

#### vpp.14

Entry: p037-vpp_dotdash.csv:19.

> Min space of met2 to met2 inside VPP capacitor

Source: p037-vpp_dotdash.csv, CSV record 19.

Published figure: 0.160 µm.

Published flags: CU.
