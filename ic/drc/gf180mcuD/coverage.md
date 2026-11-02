# gf180mcuD rule coverage

| Coverage | Entries |
|---|---:|
| full | 153 |
| partial | 44 |
| none | 19 |
| not_applicable | 0 |
| Not yet read | 0 |

Inventory: 216 entries. 216 read table entries. Other table IDs and prose
await the next reading; their count is not established here.

Manual: google/gf180mcu-pdk, de3240d7 (design manual a897aa30).

Table directory in the manual:
docs/physical_verification/design_manual/tables_clear/.

Coverage describes the configured decks together. Full means the reading
found every case checked at the published figure or stricter; partial
means some case or figure is missed; none means no check was identified.
Not applicable is reserved for rules no GDS of this variant can break. A
layer or device absent from one layout does not make its rules
inapplicable to the variant.

These verdicts come from reading sources. Resolving an output name does
not prove that its code detects a violation or checks a whole rule. No
rule fixtures have confirmed these readings. Followed up distinguishes
readings investigated further; scopes left unconfirmed during review await
follow-up. It is not fixture evidence. Feature inventories describe scope,
not a Boolean test of applicability. Users answer exceptions by rule in
their own data and decide their own completeness.

Counts below count entries with a case of each reason. An entry with
several reasons appears under each, so these totals need not sum to the
coverage counts. Repeated published IDs retain separate source-place keys.
The manuals' full inventory is not checked yet.

| Reason | Partial | None |
|---|---:|---:|
| not_geometric | 0 | 4 |
| needs_annotations | 0 | 0 |
| whole_chip | 0 | 3 |
| flagged | 0 | 6 |
| other_check | 2 | 4 |
| no_figure | 0 | 0 |
| not_coded | 42 | 2 |

## full

### NW.1a

Entry: 13_Nwell31.csv:3:NW.1a.

> Min. Nwell Width (This is only for litho purpose on the generated area)

Source: 13_Nwell31.csv, CSV record 3.

Published figure: 0.86 | 0.86 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NW.1a_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:37.

- Output: NW.1a_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:44.

Reading detail: rule_decks/nwell.rb:37: NW.1a_LV

Layers involved: Dualgate (55/0), Nwell (21/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The NW.1a_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### NW.1b

Entry: 13_Nwell31.csv:4:NW.1b.

> Min. Nwell Width as a resistor (Outside DNWELL only)

Source: 13_Nwell31.csv, CSV record 4.

Published figure: 2 | 2 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NW.1b_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:53.

- Output: NW.1b_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:61.

Reading detail: rule_decks/nwell.rb:53: NW.1b_LV

Layers involved: DNWELL (12/0), Dualgate (55/0), Nwell (21/0), RES_MK
(110/5), V5_XTOR (112/1).

Device classes involved: nwell.

Scope: The resistor model is named nwell in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv and
sm141064.spice.

Interpretation: The deck takes the Nwell under any RES_MK that interacts
an Nwell without lying inside it for an Nwell resistor (nw_res_mk): a poly
resistor whose RES_MK straddles an Nwell edge would get this 2 um width
check on the Nwell under it. The NW.1b_MV source block runs with
decks=all,-density under variant D. The MV inputs use Dualgate (55/0);
V5_XTOR (112/1) distinguishes 5 V from 6 V gates where the figures differ.

Upstream findings: gf180-nwell-resistor.

### NW.2b

Entry: 13_Nwell31.csv:6:NW.2b.

> Min. Nwell Space (Outside DNWELL) [Different potential]

Source: 13_Nwell31.csv, CSV record 6.

Published figure: 1.4 | 1.7 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NW.2b_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:89.

- Output: NW.2b_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:96.

Reading detail: rule_decks/nwell.rb:89: NW.2b_LV

Layers involved: DNWELL (12/0), Dualgate (55/0), Nwell (21/0), V5_XTOR
(112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: nets.space(1.4, props_ne); an Nwell with no tap is its own
net. The NW.2b_MV source block runs with decks=all,-density under variant
D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1) distinguishes 5 V
from 6 V gates where the figures differ.

### NW.3

Entry: 13_Nwell31.csv:7:NW.3.

> Min. Nwell to DNWELL space

Source: 13_Nwell31.csv, CSV record 7.

Published figure: 3.1 | 3.1 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NW.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:102.

Reading detail: rule_decks/nwell.rb:102: NW.3

Layers involved: DNWELL (12/0), Nwell (21/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NW.4

Entry: 13_Nwell31.csv:8:NW.4.

> Min. Nwell to LVPWELL space

Source: 13_Nwell31.csv, CSV record 8.

Published figure: 0 | 0 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NW.4. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:108.

Reading detail: rule_decks/nwell.rb:108: NW.4

Layers involved: LVPWELL (204/0), Nwell (21/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NW.5

Entry: 13_Nwell31.csv:9:NW.5.

> Min. DNWELL enclose Nwell

Source: 13_Nwell31.csv, CSV record 9.

Published figure: 0.5 | 0.5 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NW.5_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:116.

- Output: NW.5_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:127.

Reading detail: rule_decks/nwell.rb:116: NW.5_LV

Layers involved: DNWELL (12/0), Dualgate (55/0), Nwell (21/0), V5_XTOR
(112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The NW.5_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### NW.6

Entry: 13_Nwell31.csv:10:NW.6.

> Nwell resistors can only exist outside DNWELL

Source: 13_Nwell31.csv, CSV record 10.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NW.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:136.

Reading detail: rule_decks/nwell.rb:136: NW.6

Layers involved: DNWELL (12/0), Nwell (21/0).

Device classes involved: nwell.

Scope: The resistor model is named nwell in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv and
sm141064.spice.

Upstream findings: gf180-nwell-resistor.

### DF.1c

Entry: 14_COMP33_1.csv:5:DF.1c.

> Min. COMP Width for MOSCAP

Source: 14_COMP33_1.csv, CSV record 5.

Published figure: 1 | 1 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: DF.1c. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:64.

Reading detail: rule_decks/comp.rb:64: DF.1c

Layers involved: COMP (22/0), MOS_CAP_MK (166/5).

Scope: Read the quoted rule for feature alternatives and exceptions.

### DF.2a

Entry: 14_COMP33_1.csv:6:DF.2a.

> Min Channel Width

Source: 14_COMP33_1.csv, CSV record 6.

Published figure: 0.22 | 0.3 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.2a_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:79.

- Output: DF.2a_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:96.

Reading detail: rule_decks/comp.rb:79: DF.2a_LV

Layers involved: COMP (22/0), Dualgate (55/0), Poly2 (30/0), V5_XTOR
(112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Length of the COMP-minus-Poly2 edges shared with a gate
(the gate's source/drain sides). The DF.2a_MV source block runs with
decks=all,-density under variant D. The MV inputs use Dualgate (55/0);
V5_XTOR (112/1) distinguishes 5 V from 6 V gates where the figures differ.

### DF.2b

Entry: 14_COMP33_1.csv:7:DF.2b.

> Max. COMP width for all cases except those used for capacitors, marked
> by “MOS_CAP_MK” layer.

Source: 14_COMP33_1.csv, CSV record 7.

Published figure: 100 | 100 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:112.

Reading detail: rule_decks/comp.rb:112: DF.2b

Layers involved: COMP (22/0), MOS_CAP_MK (166/5).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: COMP sized -50 then +50 um: what survives is wider than
100 um.

### DF.3b

Entry: 14_COMP33_1.csv:9:DF.3b.

> Min./Max. NCOMP Space to PCOMP in the same well for butted COMP (MOSCAP
> butting is not allowed)

Source: 14_COMP33_1.csv, CSV record 9.

Published figure: 0 | 0 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.3a_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:128.

- Output: DF.3b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:165.

- Output: NP.3d. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:107.

- Output: PP.3d. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:105.

Reading detail: rule_decks/comp.rb:165: DF.3b

Reading detail: rule_decks/comp.rb:128: DF.3a_LV

Reading detail: rule_decks/nplus.rb:107: NP.3d

Reading detail: rule_decks/pplus.rb:105: PP.3d

Layers involved: COMP (22/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: DF.3b's own output flags only COMP that is both N and P
implanted inside a well (an N tap overlapping PCOMP) and butted COMP under
MOS_CAP_MK. The 0 min/max holds because any NCOMP-PCOMP gap under 0.28 is
a DF.3a space error; butting across a well edge is caught by
DF.4c/DF.4d/DF.16/DF.17. comp.rb:145-173 implements DF.3b without voltage
filtering; the same output covers the 3.3 V and 5/6 V columns, both zero
spacing. There is no separate DF.3b_MV output.

### DF.3c

Entry: 14_COMP33_1.csv:10:DF.3c.

> Min. COMP Space in BJT area (area marked by DRC_BJT layer)

Source: 14_COMP33_1.csv, CSV record 10.

Published figure: 0.32 | NA .

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: DF.3c_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:184.

- Output: DF.3c_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:199.

Reading detail: rule_decks/comp.rb:184: DF.3c_LV

Layers involved: COMP (22/0), DRC_BJT (127/5), Dualgate (55/0), V5_XTOR
(112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.3c_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ. The MV table
figure is NA. DF.3c_MV reports unassessed BJT geometry rather than
enforcing a numeric spacing; the full verdict refers to the published LV
figure, not an assessed MV spacing.

### DF.4a

Entry: 14_COMP33_1.csv:11:DF.4a.

> Min. (LVPWELL Space to NCOMP well tap) inside DNWELL

Source: 14_COMP33_1.csv, CSV record 11.

Published figure: 0.12 | 0.16 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: DF.4a_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:215.

- Output: DF.4a_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:230.

Reading detail: rule_decks/comp.rb:215: DF.4a_LV

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), LVPWELL
(204/0), Nplus (32/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.4a_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### DF.4b

Entry: 14_COMP33_1.csv:12:DF.4b.

> Min. DNWELL overlap of NCOMP well tap

Source: 14_COMP33_1.csv, CSV record 12.

Published figure: 0.62 | 0.66 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: DF.4b_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:245.

- Output: DF.4b_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:260.

Reading detail: rule_decks/comp.rb:245: DF.4b_LV

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), Nplus
(32/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.4b_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### DF.4e

Entry: 14_COMP33_1.csv:15:DF.4e.

> Min. DNWELL overlap of PCOMP

Source: 14_COMP33_1.csv, CSV record 15.

Published figure: 0.93 | 1.1 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: DF.4e_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:355.

- Output: DF.4e_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:370.

Reading detail: rule_decks/comp.rb:355: DF.4e_LV

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), Pplus
(31/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.4e_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### DF.5

Entry: 14_COMP33_1.csv:16:DF.5.

> Min. (LVPWELL overlap of PCOMP well tap) inside DNWELL

Source: 14_COMP33_1.csv, CSV record 16.

Published figure: 0.12 | 0.16 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: DF.5_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:384.

- Output: DF.5_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:397.

Reading detail: rule_decks/comp.rb:384: DF.5_LV

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), LVPWELL
(204/0), Pplus (31/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.5_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### DF.9

Entry: 14_COMP33_1.csv:20:DF.9.

> Min. COMP area (um2)

Source: 14_COMP33_1.csv, CSV record 20.

Published figure: 0.2025 | 0.2025 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.9. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:512.

Reading detail: rule_decks/comp.rb:512: DF.9

Layers involved: COMP (22/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### DF.10

Entry: 14_COMP33_1.csv:21:DF.10.

> Min. field area (um2)

Source: 14_COMP33_1.csv, CSV record 21.

Published figure: 0.26 | 0.26 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.10. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:525.

Reading detail: rule_decks/comp.rb:525: DF.10

Layers involved: COMP (22/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Holes of COMP.

### DF.12

Entry: 14_COMP33_1.csv:23:DF.12.

> COMP not covered by Nplus or Pplus is forbidden (except those COMP under
> marking).

Source: 14_COMP33_1.csv, CSV record 23.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.12. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:553.

Reading detail: rule_decks/comp.rb:553: DF.12

Layers involved: COMP (22/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### DF.14

Entry: 14_COMP33_1.csv:25:DF.14.

> Max distance of substrate tap (PCOMP outside Nwell) from (NCOMP outside
> Nwell)

Source: 14_COMP33_1.csv, CSV record 25.

Published figure: 20 | 15 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.14_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:626.

- Output: DF.14_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:646.

Reading detail: rule_decks/comp.rb:626: DF.14_LV

Layers involved: COMP (22/0), Dualgate (55/0), Nplus (32/0), Nwell (21/0),
Pplus (31/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: diamond_limit sizing (inscribed, never over-reaching) as a
prefilter, then an exact Euclidean separation of 20 um decides. The
DF.14_MV source block runs with decks=all,-density under variant D. The MV
inputs use Dualgate (55/0); V5_XTOR (112/1) distinguishes 5 V from 6 V
gates where the figures differ.

### DF.17

Entry: 14_COMP33_2.csv:4:DF.17.

> Min. space from (Nwell Outside DNWELL) to (PCOMP outside Nwell and
> DNWELL)

Source: 14_COMP33_2.csv, CSV record 4.

Published figure: 0.12 | 0.16 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.17_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:727.

- Output: DF.17_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:749.

Reading detail: rule_decks/comp.rb:727: DF.17_LV

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), Nwell
(21/0), Pplus (31/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.17_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### DF.18

Entry: 14_COMP33_2.csv:5:DF.18.

> Min. DNWELL space to (PCOMP outside Nwell and DNWELL)

Source: 14_COMP33_2.csv, CSV record 5.

Published figure: 2.5 | 2.5 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: DF.18. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:768.

Reading detail: rule_decks/comp.rb:768: DF.18

Layers involved: COMP (22/0), DNWELL (12/0), Nwell (21/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### DF.19

Entry: 14_COMP33_2.csv:6:DF.19.

> Min. DNWELL space to (NCOMP outside Nwell and DNWELL)

Source: 14_COMP33_2.csv, CSV record 6.

Published figure: 3.2 | 3.28 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: DF.19_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:785.

- Output: DF.19_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:804.

Reading detail: rule_decks/comp.rb:785: DF.19_LV

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), Nplus
(32/0), Nwell (21/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.19_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### PL.1a

Entry: 16_Poly2_42.csv:4:PL.1a.

> Interconnect Width (inside PLFUSE)

Source: 16_Poly2_42.csv, CSV record 4.

Published figure: 0.18 | 0.18 | 0.18 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: PL.1a_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:51.

- Output: PL.1a_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:57.

Reading detail: rule_decks/poly2.rb:51: PL.1a_LV

Layers involved: Dualgate (55/0), PLFUSE (125/5), Poly2 (30/0), V5_XTOR
(112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The PL.1a_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### PL.2

Entry: 16_Poly2_42.csv:5:PL.2.

> Gate Width (Channel Length) 1

Source: 16_Poly2_42.csv, CSV record 5.

Published figure: 0.28 | 0.6/0.5 | 0.7/0.55 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PL.2_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:65.

- Output: PL.2_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:77.

Reading detail: rule_decks/poly2.rb:65: PL.2_LV

Layers involved: COMP (22/0), Dualgate (55/0), Poly2 (30/0), V5_XTOR
(112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Width between the gate's edges strictly inside COMP
(inside_part excludes borders, so the channel-width sides aren't
measured). The PL.2_MV source block runs with decks=all,-density under
variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### PL.3a

Entry: 16_Poly2_42.csv:6:PL.3a.

> Space on COMP Space on Field

Source: 16_Poly2_42.csv, CSV record 6.

Published figure: 0.24 0.24 | 0.24 0.24 | 0.24 0.24 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PL.3a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:87.

Reading detail: rule_decks/poly2.rb:87: PL.3a

Layers involved: COMP (22/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: One space check over gates OR field Poly2 (Poly2 on COMP
under RES_MK is left out; none drawn).

### PL.7

Entry: 16_Poly2_42.csv:12:PL.7.

> 45 deg bent gate width

Source: 16_Poly2_42.csv, CSV record 12.

Published figure: 0.3 | 0.7 | 0.7 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PL.7_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:151.

- Output: PL.7_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:163.

Reading detail: rule_decks/poly2.rb:151: PL.7_LV

Layers involved: COMP (22/0), Dualgate (55/0), Poly2 (30/0), V5_XTOR
(112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The PL.7_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

### PL.9

Entry: 16_Poly2_42.csv:14:PL.9.

> Poly2 inter connect connecting 3.3V and 5V/6V areas (area inside and
> outside Dualgate) are not allowed. They shall be done though metal lines
> only.

Source: 16_Poly2_42.csv, CSV record 14.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: PL.9. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:173.

Reading detail: rule_decks/poly2.rb:173: PL.9

Layers involved: Dualgate (55/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PL.11

Entry: 16_Poly2_42.csv:16:PL.11.

> V5_Xtor must enclose 5V device

Source: 16_Poly2_42.csv, CSV record 16.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: PL.11. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:184.

Reading detail: rule_decks/poly2.rb:184: PL.11

Layers involved: Dualgate (55/0), Poly2 (30/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PL.12

Entry: 16_Poly2_42.csv:17:PL.12.

> V5_Xtor enclose 5V Comp

Source: 16_Poly2_42.csv, CSV record 17.

Published figure: NA | 0 | NA um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: PL.12. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:194.

Reading detail: rule_decks/poly2.rb:194: PL.12

Layers involved: COMP (22/0), Dualgate (55/0), Poly2 (30/0), V5_XTOR
(112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.1

Entry: 17_Nplus_44.csv:3:NP.1.

> Width

Source: 17_Nplus_44.csv, CSV record 3.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:44.

Reading detail: rule_decks/nplus.rb:44: NP.1

Layers involved: Nplus (32/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.2

Entry: 17_Nplus_44.csv:4:NP.2.

> Space

Source: 17_Nplus_44.csv, CSV record 4.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.2. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:50.

Reading detail: rule_decks/nplus.rb:50: NP.2

Layers involved: Nplus (32/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.3b.I

Entry: 17_Nplus_44.csv:6:NP.3b.I.

> Space to PCOMP: For Inside DNWELL, inside LVPWELL: I\) For PCOMP overlap
> by LVPWELL < 0.43μm II\) For PCOMP overlap by LVPWELL >= 0.43μm

Source: 17_Nplus_44.csv, CSV record 6, NP.3b.I.

Published figure: 0.16 0.08 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NP.3bi. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:69.

Reading detail: rule_decks/nplus.rb:69: NP.3bi

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.3b.II

Entry: 17_Nplus_44.csv:6:NP.3b.II.

> Space to PCOMP: For Inside DNWELL, inside LVPWELL: I\) For PCOMP overlap
> by LVPWELL < 0.43μm II\) For PCOMP overlap by LVPWELL >= 0.43μm

Source: 17_Nplus_44.csv, CSV record 6, NP.3b.II.

Published figure: 0.16 0.08 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NP.3bii. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:79.

Reading detail: rule_decks/nplus.rb:79: NP.3bii

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.3d

Entry: 17_Nplus_44.csv:8:NP.3d.

> Min/max space to a butted PCOMP

Source: 17_Nplus_44.csv, CSV record 8.

Published figure: 0 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.12. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:553.

- Output: NP.3d. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:107.

Reading detail: rule_decks/nplus.rb:107: NP.3d

Reading detail: rule_decks/comp.rb:553: DF.12

Layers involved: COMP (22/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Flags COMP under both implants; a gap between Nplus and a
butted PCOMP leaves COMP without implant (DF.12).

### NP.3e

Entry: 17_Nplus_44.csv:9:NP.3e.

> Space to related PCOMP edge adjacent to a butting edge

Source: 17_Nplus_44.csv, CSV record 9.

Published figure: 0 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.3e. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:113.

Reading detail: rule_decks/nplus.rb:113: NP.3e

Layers involved: COMP (22/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Nplus over PCOMP; the same region as NP.3d's (COMP AND
Nplus AND Pplus).

### NP.4a

Entry: 17_Nplus_44.csv:10:NP.4a.

> Space to related P-channel gate at a butting edge parallel to gate

Source: 17_Nplus_44.csv, CSV record 10.

Published figure: 0.32 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.4a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:119.

Reading detail: rule_decks/nplus.rb:119: NP.4a

Layers involved: COMP (22/0), Nplus (32/0), Poly2 (30/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Butting edges (Nplus edges on PCOMP edges) to P-gate
edges, projection metric (the rule is about the parallel distance).

### NP.4b

Entry: 17_Nplus_44.csv:11:NP.4b.

> Within 0.32μm of channel, space to P-channel gate extension
> perpendicular to the direction of Poly2

Source: 17_Nplus_44.csv, CSV record 11.

Published figure: 0.22 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.4b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:127.

Reading detail: rule_decks/nplus.rb:127: NP.4b

Layers involved: COMP (22/0), Nplus (32/0), Poly2 (30/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Nplus edges against the Poly2 side edges within 0.32 um of
a P-gate, projection metric.

### NP.5a

Entry: 17_Nplus_44.csv:12:NP.5a.

> Overlap of N-channel gate

Source: 17_Nplus_44.csv, CSV record 12.

Published figure: 0.23 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.5a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:137.

Reading detail: rule_decks/nplus.rb:137: NP.5a

Layers involved: COMP (22/0), Nplus (32/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.5b

Entry: 17_Nplus_44.csv:13:NP.5b.

> Extension beyond COMP for the COMP (1) inside LVPWELL (2) outside Nwell
> and DNWELL

Source: 17_Nplus_44.csv, CSV record 13.

Published figure: 0.16 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.5b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:148.

Reading detail: rule_decks/nplus.rb:148: NP.5b

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Nwell (21/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: NCOMP edges against non-butting Nplus edges outside Nwell,
projection metric (an extension is directional). nplus.rb:144 logs
'Executing rule PP.5b' for it.

Upstream findings: gf180-nplus-log.

### NP.5c.I

Entry: 17_Nplus_44.csv:14:NP.5c.I.

> Extension beyond COMP: For Inside DNWELL: I\) For Nplus < 0.43μm from
> LVPWELL edge for Nwell or DNWELL tap inside DNWELL II\) For Nplus >=
> 0.43μm from LVPWELL edge for Nwell or DNWELL tap inside DNWELL

Source: 17_Nplus_44.csv, CSV record 14, NP.5c.I.

Published figure: 0.16 0.02 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NP.5ci. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:160.

Reading detail: rule_decks/nplus.rb:160: NP.5ci

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Nwell (21/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.5c.II

Entry: 17_Nplus_44.csv:14:NP.5c.II.

> Extension beyond COMP: For Inside DNWELL: I\) For Nplus < 0.43μm from
> LVPWELL edge for Nwell or DNWELL tap inside DNWELL II\) For Nplus >=
> 0.43μm from LVPWELL edge for Nwell or DNWELL tap inside DNWELL

Source: 17_Nplus_44.csv, CSV record 14, NP.5c.II.

Published figure: 0.16 0.02 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NP.5cii. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:172.

Reading detail: rule_decks/nplus.rb:172: NP.5cii

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Nwell (21/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.5d.II

Entry: 17_Nplus_44.csv:15:NP.5d.II.

> Extension beyond COMP: For Outside DNWELL, inside Nwell: I\) For Nwell
> overlap of Nplus < 0.43μm II\) For Nwell overlap of Nplus >= 0.43μm

Source: 17_Nplus_44.csv, CSV record 15, NP.5d.II.

Published figure: 0.16 0.02 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.5dii. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:199.

Reading detail: rule_decks/nplus.rb:199: NP.5dii

Layers involved: COMP (22/0), DNWELL (12/0), Nplus (32/0), Nwell (21/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.6

Entry: 17_Nplus_44.csv:16:NP.6.

> Overlap with NCOMP butted to PCOMP

Source: 17_Nplus_44.csv, CSV record 16.

Published figure: 0.22 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:210.

Reading detail: rule_decks/nplus.rb:210: NP.6

Layers involved: COMP (22/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: COMP enclosing the butted PCOMP, projection; .polygons()
without enlargement drops the zero-distance pairs of the PCOMP's edges on
the COMP's, deliberately.

### NP.7

Entry: 17_Nplus_44.csv:17:NP.7.

> Space to unrelated unsalicided Poly2

Source: 17_Nplus_44.csv, CSV record 17.

Published figure: 0.18 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:216.

Reading detail: rule_decks/nplus.rb:216: NP.7

Layers involved: Nplus (32/0), Poly2 (30/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Against all Poly2 AND SAB (stricter than 'unrelated').

### NP.8a

Entry: 17_Nplus_44.csv:18:NP.8a.

> Minimum Nplus area

Source: 17_Nplus_44.csv, CSV record 18.

Published figure: 0.35 μm2 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.8a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:222.

Reading detail: rule_decks/nplus.rb:222: NP.8a

Layers involved: Nplus (32/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.8b

Entry: 17_Nplus_44.csv:19:NP.8b.

> Minimum area enclosed by Nplus

Source: 17_Nplus_44.csv, CSV record 19.

Published figure: 0.35 μm2 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.8b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:228.

Reading detail: rule_decks/nplus.rb:228: NP.8b

Layers involved: Nplus (32/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.9

Entry: 17_Nplus_44.csv:20:NP.9.

> Overlap of unsalicided Poly2

Source: 17_Nplus_44.csv, CSV record 20.

Published figure: 0.18 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: NP.9. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:236.

Reading detail: rule_decks/nplus.rb:236: NP.9

Layers involved: Nplus (32/0), Poly2 (30/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### NP.11

Entry: 17_Nplus_44.csv:22:NP.11.

> Butting Nplus and PCOMP is forbidden within 0.43μm of Nwell edge (for
> outside DNWELL) and of LVPWELL edge (for inside DNWELL case).

Source: 17_Nplus_44.csv, CSV record 22.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.11. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:255.

Reading detail: rule_decks/nplus.rb:255: NP.11

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Nwell (21/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Flags butting edges in the 0.429 um band outside the
Nwell; inside it, DF.4c keeps PCOMP and so its butting edges 0.43 um from
the edge.

### NP.12

Entry: 17_Nplus_44.csv:23:NP.12.

> Overlap with P-channel poly2 gate extension is forbidden within 0.32μm
> of P-channel gate

Source: 17_Nplus_44.csv, CSV record 23.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.12. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:271.

Reading detail: rule_decks/nplus.rb:271: NP.12

Layers involved: COMP (22/0), Nplus (32/0), Poly2 (30/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Nplus interacting (touching counts) the Poly2 within 0.32
um of a P-gate.

### PP.1

Entry: 18_Pplus_48.csv:3:PP.1.

> Width

Source: 18_Pplus_48.csv, CSV record 3.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:44.

Reading detail: rule_decks/pplus.rb:44: PP.1

Layers involved: Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.2

Entry: 18_Pplus_48.csv:4:PP.2.

> Space

Source: 18_Pplus_48.csv, CSV record 4.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.2. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:50.

Reading detail: rule_decks/pplus.rb:50: PP.2

Layers involved: Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.3b.I

Entry: 18_Pplus_48.csv:6:PP.3b.I.

> Space to NCOMP: For Inside DNWELL. I\) NCOMP space to LVPWELL >= 0.43μm
> II\) NCOMP space to LVPWELL< 0.43μm

Source: 18_Pplus_48.csv, CSV record 6, PP.3b.I.

Published figure: 0.08 0.16 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: PP.3bi. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:67.

Reading detail: rule_decks/pplus.rb:67: PP.3bi

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.3b.II

Entry: 18_Pplus_48.csv:6:PP.3b.II.

> Space to NCOMP: For Inside DNWELL. I\) NCOMP space to LVPWELL >= 0.43μm
> II\) NCOMP space to LVPWELL< 0.43μm

Source: 18_Pplus_48.csv, CSV record 6, PP.3b.II.

Published figure: 0.08 0.16 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: PP.3bii. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:77.

Reading detail: rule_decks/pplus.rb:77: PP.3bii

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.3d

Entry: 18_Pplus_48.csv:8:PP.3d.

> Min/max space to a butted NCOMP

Source: 18_Pplus_48.csv, CSV record 8.

Published figure: 0 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DF.12. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:553.

- Output: PP.3d. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:105.

Reading detail: rule_decks/pplus.rb:105: PP.3d

Reading detail: rule_decks/comp.rb:553: DF.12

Layers involved: COMP (22/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.3e

Entry: 18_Pplus_48.csv:9:PP.3e.

> Space to NCOMP edge adjacent to a butting edge

Source: 18_Pplus_48.csv, CSV record 9.

Published figure: 0 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.3e. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:111.

Reading detail: rule_decks/pplus.rb:111: PP.3e

Layers involved: COMP (22/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Pplus over NCOMP; same region as PP.3d's.

### PP.4a

Entry: 18_Pplus_48.csv:10:PP.4a.

> Space related to N-channel gate at a butting edge parallel to gate

Source: 18_Pplus_48.csv, CSV record 10.

Published figure: 0.32 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.4a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:117.

Reading detail: rule_decks/pplus.rb:117: PP.4a

Layers involved: COMP (22/0), Nplus (32/0), Poly2 (30/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Projection metric (parallel distance).

### PP.4b

Entry: 18_Pplus_48.csv:11:PP.4b.

> Within 0.32μm of channel, space to N-channel gate extension
> perpendicular to the direction of Poly2

Source: 18_Pplus_48.csv, CSV record 11.

Published figure: 0.22 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.4b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:125.

Reading detail: rule_decks/pplus.rb:125: PP.4b

Layers involved: COMP (22/0), Nplus (32/0), Poly2 (30/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.5a

Entry: 18_Pplus_48.csv:12:PP.5a.

> Overlap of P-channel gate

Source: 18_Pplus_48.csv, CSV record 12.

Published figure: 0.23 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.5a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:135.

Reading detail: rule_decks/pplus.rb:135: PP.5a

Layers involved: COMP (22/0), Poly2 (30/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.5b

Entry: 18_Pplus_48.csv:13:PP.5b.

> Extension beyond COMP for COMP (1) Inside NWELL (2) outside LVPWELL but
> inside DNWELL.

Source: 18_Pplus_48.csv, CSV record 13.

Published figure: 0.16 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.5b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:146.

Reading detail: rule_decks/pplus.rb:146: PP.5b

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nwell
(21/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Projection metric (directional extension).

### PP.5c.I

Entry: 18_Pplus_48.csv:14:PP.5c.I.

> Extension beyond COMP: For Inside DNWELL, inside LVPWELL: I\) For
> LVPWELL overlap of Pplus >= 0.43μm for LVPWELL tap II\) For LVPWELL
> overlap of Pplus < 0.43um for the LVPWELL tap

Source: 18_Pplus_48.csv, CSV record 14, PP.5c.I.

Published figure: 0.02 0.16 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: PP.5ci. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:158.

Reading detail: rule_decks/pplus.rb:158: PP.5ci

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Pplus
(31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.5c.II

Entry: 18_Pplus_48.csv:14:PP.5c.II.

> Extension beyond COMP: For Inside DNWELL, inside LVPWELL: I\) For
> LVPWELL overlap of Pplus >= 0.43μm for LVPWELL tap II\) For LVPWELL
> overlap of Pplus < 0.43um for the LVPWELL tap

Source: 18_Pplus_48.csv, CSV record 14, PP.5c.II.

Published figure: 0.02 0.16 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: PP.5cii. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:171.

Reading detail: rule_decks/pplus.rb:171: PP.5cii

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Pplus
(31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.5d.I

Entry: 18_Pplus_48.csv:15:PP.5d.I.

> Extension beyond COMP: For Outside DNWELL I\) For Pplus to NWELL space
> >= 0.43μm for Pfield or LVPWELL tap II\) For Pplus to NWELL space <
> 0.43μm for Pfield or LVPWELL tap

Source: 18_Pplus_48.csv, CSV record 15, PP.5d.I.

Published figure: 0.02 0.16 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.5di. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:186.

Reading detail: rule_decks/pplus.rb:186: PP.5di

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nwell
(21/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.6

Entry: 18_Pplus_48.csv:16:PP.6.

> Overlap with PCOMP butted to NCOMP

Source: 18_Pplus_48.csv, CSV record 16.

Published figure: 0.22 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:208.

Reading detail: rule_decks/pplus.rb:208: PP.6

Layers involved: COMP (22/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: As NP.6.

### PP.7

Entry: 18_Pplus_48.csv:17:PP.7.

> Space to unrelated unsalicided Poly2

Source: 18_Pplus_48.csv, CSV record 17.

Published figure: 0.18 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:214.

Reading detail: rule_decks/pplus.rb:214: PP.7

Layers involved: Poly2 (30/0), Pplus (31/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Against all Poly2 AND SAB.

### PP.8a

Entry: 18_Pplus_48.csv:18:PP.8a.

> Minimum Pplus area

Source: 18_Pplus_48.csv, CSV record 18.

Published figure: 0.35 μm2 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.8a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:220.

Reading detail: rule_decks/pplus.rb:220: PP.8a

Layers involved: Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.8b

Entry: 18_Pplus_48.csv:19:PP.8b.

> Minimum area enclosed by Pplus

Source: 18_Pplus_48.csv, CSV record 19.

Published figure: 0.35 μm2 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.8b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:226.

Reading detail: rule_decks/pplus.rb:226: PP.8b

Layers involved: Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PP.9

Entry: 18_Pplus_48.csv:20:PP.9.

> Overlap of unsalicided Poly2

Source: 18_Pplus_48.csv, CSV record 20.

Published figure: 0.18 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.9. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:234.

Reading detail: rule_decks/pplus.rb:234: PP.9

Layers involved: Poly2 (30/0), Pplus (31/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Leaves out Poly2 touching RESISTOR (HRES, whose body has
no Pplus); PRES.5's 0.3 is stricter.

### PP.11

Entry: 18_Pplus_48.csv:22:PP.11.

> Butting Pplus and NCOMP is forbidden within 0.43μm of Nwell edge (for
> outside DNWELL) and of LVPWELL edge (for inside DNWELL case).

Source: 18_Pplus_48.csv, CSV record 22.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.11. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:253.

Reading detail: rule_decks/pplus.rb:253: PP.11

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Nwell (21/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Band inside the Nwell; outside it DF.16 keeps NCOMP, and
so the butting edge, 0.43 um away.

### PP.12

Entry: 18_Pplus_48.csv:23:PP.12.

> Overlap with N-channel Poly2 gate extension is forbidden within 0.32μm
> of N-channel gate

Source: 18_Pplus_48.csv, CSV record 23.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PP.12. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:268.

Reading detail: rule_decks/pplus.rb:268: PP.12

Layers involved: COMP (22/0), Nplus (32/0), Poly2 (30/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.1

Entry: 19_SAB_52.csv:3:SB.1.

> Width

Source: 19_SAB_52.csv, CSV record 3.

Published figure: 0.42 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:39.

Reading detail: rule_decks/sab.rb:39: SB.1

Layers involved: SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.2

Entry: 19_SAB_52.csv:4:SB.2.

> Space

Source: 19_SAB_52.csv, CSV record 4.

Published figure: 0.42 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.2. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:45.

Reading detail: rule_decks/sab.rb:45: SB.2

Layers involved: SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.3

Entry: 19_SAB_52.csv:5:SB.3.

> Space from salicide block to unrelated COMP

Source: 19_SAB_52.csv, CSV record 5.

Published figure: 0.22 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:52.

Reading detail: rule_decks/sab.rb:52: SB.3

Layers involved: COMP (22/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.4

Entry: 19_SAB_52.csv:6:SB.4.

> Space from salicide block to contact

Source: 19_SAB_52.csv, CSV record 6.

Published figure: 0.15 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.4. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:59.

Reading detail: rule_decks/sab.rb:59: SB.4

Layers involved: Contact (33/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.5b

Entry: 19_SAB_52.csv:8:SB.5b.

> Space from salicide block to unrelated Poly2 on COMP

Source: 19_SAB_52.csv, CSV record 8.

Published figure: 0.28 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.5b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:73.

Reading detail: rule_decks/sab.rb:73: SB.5b

Layers involved: COMP (22/0), Poly2 (30/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.6

Entry: 19_SAB_52.csv:9:SB.6.

> Salicide block extension beyond related COMP

Source: 19_SAB_52.csv, CSV record 9.

Published figure: 0.22 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: SB.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:79.

Reading detail: rule_decks/sab.rb:79: SB.6

Layers involved: COMP (22/0), SAB (49/0).

Scope: SAB on COMP.

### SB.8

Entry: 19_SAB_52.csv:11:SB.8.

> Non-salicided contacts are forbidden

Source: 19_SAB_52.csv, CSV record 11.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.8. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:91.

Reading detail: rule_decks/sab.rb:91: SB.8

Layers involved: Contact (33/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.10

Entry: 19_SAB_52.csv:13:SB.10.

> Poly2 extension beyond related salicide block

Source: 19_SAB_52.csv, CSV record 13.

Published figure: 0.22 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.10. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:103.

Reading detail: rule_decks/sab.rb:103: SB.10

Layers involved: Poly2 (30/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.12

Entry: 19_SAB_52.csv:15:SB.12.

> Overlap with Poly2 outside ESD_MK

Source: 19_SAB_52.csv, CSV record 15.

Published figure: 0.22 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.12. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:116.

Reading detail: rule_decks/sab.rb:116: SB.12

Layers involved: ESD_MK (24/5), Poly2 (30/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Overlap width of SAB and the Poly2 it touches; .polygons()
drops only touching (zero) overlaps, which SB.5a's space check meets
instead.

### SB.13

Entry: 19_SAB_52.csv:16:SB.13.

> Min. area

Source: 19_SAB_52.csv, CSV record 16.

Published figure: 2.0 μm2 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.13. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:123.

Reading detail: rule_decks/sab.rb:123: SB.13

Layers involved: SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.14a

Entry: 19_SAB_52.csv:17:SB.14a.

> Space from unsalicided Nplus Poly2 to unsalicided Pplus Poly2
> (Unsalicided Nplus Poly2 must not fall within a square of 0.56μm x
> 0.56μm at unsalicided Pplus Poly2 corners)

Source: 19_SAB_52.csv, CSV record 17.

Published figure: 0.56 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: SB.14a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:133.

Reading detail: rule_decks/sab.rb:133: SB.14a

Layers involved: Nplus (32/0), Poly2 (30/0), Pplus (31/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.14b

Entry: 19_SAB_52.csv:18:SB.14b.

> Space from unsalicided Nplus Poly2 to P-channel gate (Unsalicided Nplus
> Poly2 must not fall within a square of 0.56μm x 0.56μm at P-channel gate
> corners)

Source: 19_SAB_52.csv, CSV record 18.

Published figure: 0.56 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: SB.14b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:144.

Reading detail: rule_decks/sab.rb:144: SB.14b

Layers involved: COMP (22/0), Nplus (32/0), Poly2 (30/0), Pplus (31/0),
SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### SB.15a

Entry: 19_SAB_52.csv:19:SB.15a.

> Space from unsalicided Poly2 to unrelated Nplus/Pplus

Source: 19_SAB_52.csv, CSV record 19.

Published figure: 0.18 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: NP.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:216.

- Output: PP.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:214.

- Output: SB.15a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:153.

Reading detail: rule_decks/sab.rb:153: SB.15a

Reading detail: rule_decks/nplus.rb:216: NP.7

Reading detail: rule_decks/pplus.rb:214: PP.7

Layers involved: Nplus (32/0), Poly2 (30/0), Pplus (31/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: SB.15a itself leaves out any implant overlapping some
unsalicided Poly2 (e.g. another resistor's head Pplus), but NP.7/PP.7
check every Nplus/Pplus to Poly2 AND SAB at 0.18.

### SB.15b

Entry: 19_SAB_52.csv:20:SB.15b.

> Space from unsalicided Poly2 to unrelated Nplus/Pplus along Poly2 line

Source: 19_SAB_52.csv, CSV record 20.

Published figure: 0.32 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.15b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:163.

Reading detail: rule_decks/sab.rb:163: SB.15b

Layers involved: Nplus (32/0), Poly2 (30/0), Pplus (31/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Implants that interact a SAB-touching Poly2, against that
Poly2 AND SAB; the message drops 'along Poly2 line'.

### SB.16

Entry: 19_SAB_52.csv:21:SB.16.

> SAB layer cannot exist on 3.3V and 5V/6V CMOS transistors' Poly and COMP
> area of the core circuit (Excluding the transistors used for ESD
> purpose). It can only exist on CMOS transistors marked by LVS_IO,
> OTP_MK, ESD_MK layers.

Source: 19_SAB_52.csv, CSV record 21.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: SB.16. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:174.

Reading detail: rule_decks/sab.rb:174: SB.16

Layers involved: COMP (22/0), ESD (24/0), ESD_MK (24/5), LVS_IO (119/5),
Nplus (32/0), OTP_MK (173/5), Poly2 (30/0), Pplus (31/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: SAB interacting (touching counts) any gate outside
LVS_IO/ESD_MK.

### CO.1

Entry: 21_Contact_56.csv:3:CO.1.

> Min/max contact size

Source: 21_Contact_56.csv, CSV record 3.

Published figure: 0.22 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:25.

Reading detail: rule_decks/contact.rb:25: CO.1

Layers involved: Contact (33/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### CO.2a

Entry: 21_Contact_56.csv:4:CO.2a.

> Space

Source: 21_Contact_56.csv, CSV record 4.

Published figure: 0.25 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:32.

Reading detail: rule_decks/contact.rb:32: CO.2a

Layers involved: Contact (33/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### CO.3

Entry: 21_Contact_56.csv:6:CO.3.

> Poly2 overlap of contact

Source: 21_Contact_56.csv, CSV record 6.

Published figure: 0.07 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:66.

Reading detail: rule_decks/contact.rb:66: CO.3

Layers involved: Contact (33/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### CO.4

Entry: 21_Contact_56.csv:7:CO.4.

> COMP overlap of contact

Source: 21_Contact_56.csv, CSV record 7.

Published figure: 0.07 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.4. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:81.

Reading detail: rule_decks/contact.rb:81: CO.4

Layers involved: COMP (22/0), Contact (33/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### CO.5a

Entry: 21_Contact_56.csv:8:CO.5a.

> Nplus overlap of contact on COMP (Only for contacts to butted Nplus and
> Pplus COMP areas)

Source: 21_Contact_56.csv, CSV record 8.

Published figure: 0.1 .

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.5a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:96.

Reading detail: rule_decks/contact.rb:96: CO.5a

Layers involved: COMP (22/0), Contact (33/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Stricter: the contact is enclosed by the butted NCOMP by
0.1, so also 0.1 from the outer COMP edge, where CO.4 asks 0.07.

### CO.5b

Entry: 21_Contact_56.csv:9:CO.5b.

> Pplus overlap of contact on COMP (Only for contacts to butted Nplus and
> Pplus COMP areas)

Source: 21_Contact_56.csv, CSV record 9.

Published figure: 0.1 .

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.5b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:111.

Reading detail: rule_decks/contact.rb:111: CO.5b

Layers involved: COMP (22/0), Contact (33/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Stricter, as CO.5a.

### CO.6

Entry: 21_Contact_56.csv:10:CO.6.

> Metal1 overlap of contact I\) Metal1 (< 0.34μm) end-of-line overlap (1)
> II\) If Metal1 overlaps contact by < 0.04μm on one side, adjacent metal1
> edges overlap III\) Minimum Metal1 overlap of contact on all sides for
> minimum contact resistance variation* (guideline)

Source: 21_Contact_56.csv, CSV record 10.

Published figure: 0.005 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:125.

Reading detail: rule_decks/contact.rb:125: CO.6

Layers involved: Contact (33/0), Metal1 (34/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### CO.6.I

Entry: 21_Contact_56.csv:10:CO.6.I.

> Metal1 overlap of contact I\) Metal1 (< 0.34μm) end-of-line overlap (1)
> II\) If Metal1 overlaps contact by < 0.04μm on one side, adjacent metal1
> edges overlap III\) Minimum Metal1 overlap of contact on all sides for
> minimum contact resistance variation* (guideline)

Source: 21_Contact_56.csv, CSV record 10, CO.6.I.

Published figure: 0.005 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.6a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:145.

Reading detail: rule_decks/contact.rb:145: CO.6a

Layers involved: Contact (33/0), Metal1 (34/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Lines <= 0.34 um (stricter by 1 dbu) with sides >= 0.24
um; output named CO.6a.

### CO.6.II

Entry: 21_Contact_56.csv:10:CO.6.II.

> Metal1 overlap of contact I\) Metal1 (< 0.34μm) end-of-line overlap (1)
> II\) If Metal1 overlaps contact by < 0.04μm on one side, adjacent metal1
> edges overlap III\) Minimum Metal1 overlap of contact on all sides for
> minimum contact resistance variation* (guideline)

Source: 21_Contact_56.csv, CSV record 10, CO.6.II.

Published figure: 0.005 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.6b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:175.

Reading detail: rule_decks/contact.rb:175: CO.6b

Layers involved: Contact (33/0), Metal1 (34/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Output named CO.6b.

### CO.7

Entry: 21_Contact_56.csv:11:CO.7.

> Space from COMP contact to Poly2 on COMP

Source: 21_Contact_56.csv, CSV record 11.

Published figure: 0.15 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:196.

Reading detail: rule_decks/contact.rb:196: CO.7

Layers involved: COMP (22/0), Contact (33/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### CO.8

Entry: 21_Contact_56.csv:12:CO.8.

> Space from Poly2 contact to COMP

Source: 21_Contact_56.csv, CSV record 12.

Published figure: 0.17 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.8. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:205.

Reading detail: rule_decks/contact.rb:205: CO.8

Layers involved: COMP (22/0), Contact (33/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### CO.9

Entry: 21_Contact_56.csv:13:CO.9.

> Contact on NCOMP to PCOMP butting edge is forbidden (contact must not
> straddle butting edge)

Source: 21_Contact_56.csv, CSV record 13.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.9. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:215.

Reading detail: rule_decks/contact.rb:215: CO.9

Layers involved: COMP (22/0), Contact (33/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Edge AND treats the anti-parallel NCOMP/PCOMP edges at a
butting edge as coincident.

### CO.10

Entry: 21_Contact_56.csv:14:CO.10.

> Contact on Poly2 gate over COMP is forbidden.

Source: 21_Contact_56.csv, CSV record 14.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.10. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:225.

Reading detail: rule_decks/contact.rb:225: CO.10

Layers involved: COMP (22/0), Contact (33/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### CO.11

Entry: 21_Contact_56.csv:15:CO.11.

> Contact on field oxide is forbidden.

Source: 21_Contact_56.csv, CSV record 15.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: CO.11. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:235.

Reading detail: rule_decks/contact.rb:235: CO.11

Layers involved: COMP (22/0), Contact (33/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### Mn.1

Entry: 22_Metaln_58.csv:3:Mn.1.

> Width

Source: 22_Metaln_58.csv, CSV record 3.

Published figure: 0.23 (n = 1) 0.28 (2 <= n <= 5) um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: M1.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:37.

- Output: M2.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:37.

- Output: M3.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:37.

- Output: M4.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:37.

- Output: M1.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:43.

- Output: M2.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:43.

- Output: M3.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:43.

- Output: M4.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:43.

Reading detail: rule_decks/metal.rb:37: M1.1

Reading detail: rule_decks/metal.rb:43: M2.1, M3.1, M4.1

Layers involved: Metal1 (34/0), Metal2 (36/0), Metal3 (42/0), Metal4
(46/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: On gf180mcuD (5LM) n = 1..4: metal.rb runs a level only
when metal_level > n; Metal5 is the top metal and must meet the MetalTop
rules (03_met_levels8_2).

### Mn.2a

Entry: 22_Metaln_58.csv:4:Mn.2a.

> Space

Source: 22_Metaln_58.csv, CSV record 4.

Published figure: 0.23 (n = 1) 0.28 (2 <= n <= 5) um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: M1.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:49.

- Output: M2.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:49.

- Output: M3.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:49.

- Output: M4.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:49.

Reading detail: rule_decks/metal.rb:49: M1.2a .. M4.2a

Layers involved: Metal1 (34/0), Metal2 (36/0), Metal3 (42/0), Metal4
(46/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: On gf180mcuD (5LM) n = 1..4: metal.rb runs a level only
when metal_level > n; Metal5 is the top metal and must meet the MetalTop
rules (03_met_levels8_2).

### Mn.2b

Entry: 22_Metaln_58.csv:5:Mn.2b.

> Space to wide Metaln (length & width > 10μm)

Source: 22_Metaln_58.csv, CSV record 5.

Published figure: 0.3 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: M1.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:60.

- Output: M2.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:60.

- Output: M3.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:60.

- Output: M4.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:60.

Reading detail: rule_decks/metal.rb:60: M1.2b .. M4.2b

Layers involved: Metal1 (34/0), Metal2 (36/0), Metal3 (42/0), Metal4
(46/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Wide metal = where a square over 10 um fits (anisotropic
shrink and grow by 5 um).

### Mn.3

Entry: 22_Metaln_58.csv:6:Mn.3.

> Minimum Metaln area

Source: 22_Metaln_58.csv, CSV record 6.

Published figure: 0.1444 um2 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: M1.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:66.

- Output: M2.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:66.

- Output: M3.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:66.

- Output: M4.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metal.rb:66.

Reading detail: rule_decks/metal.rb:66: M1.3 .. M4.3

Layers involved: Metal1 (34/0), Metal2 (36/0), Metal3 (42/0), Metal4
(46/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### Vn.1

Entry: 23_Vian_59.csv:3:Vn.1.

> Min/max Vian size (1 <= n <= 5)

Source: 23_Vian_59.csv, CSV record 3.

Published figure: 0.26 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: V1.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:27.

- Output: V2.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:27.

- Output: V3.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:27.

- Output: V4.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:27.

Reading detail: rule_decks/via.rb:27: V1.1 .. V4.1

Layers involved: Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: On gf180mcuD n = 1..4 (Via4 lands on Metal4 or on the MIM
top plate and meets Metal5).

### Vn.2a

Entry: 23_Vian_59.csv:4:Vn.2a.

> Space (1 <= n <= 5)

Source: 23_Vian_59.csv, CSV record 4.

Published figure: 0.26 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: V1.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:35.

- Output: V2.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:35.

- Output: V3.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:35.

- Output: V4.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:35.

Reading detail: rule_decks/via.rb:35: V1.2a .. V4.2a

Layers involved: Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### Vn.3

Entry: 23_Vian_59.csv:6:Vn.3.

> Metaln (where n=1 to 5) overlap of Vian i. Metaln (< 0.34μm) end-of-line
> overlap (1) ii. If Metaln overlap Vian by < 0.04μm on one side, adjacent
> Metaln edges overlap iii. Minimum Metaln overlap of Vian on all sides
> for minimum Vian resistance variation (guideline)*

Source: 23_Vian_59.csv, CSV record 6.

Published figure: 0.00 (n = 1) 0.01 (2 <= n <= 5) 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: V1.3a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:73.

- Output: V2.3b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:86.

- Output: V3.3b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:86.

- Output: V4.3b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:86.

Reading detail: rule_decks/via.rb:73: V1.3a

Reading detail: rule_decks/via.rb:86: V2.3b .. V4.3b

Layers involved: Metal1 (34/0), Metal2 (36/0), Metal3 (42/0), Metal4
(46/0), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Output letters don't follow the manual's parts:
V1.3a/V2.3b are the main overlap.

Upstream findings: gf180-via-keywords.

### Vn.3.i

Entry: 23_Vian_59.csv:6:Vn.3.i.

> Metaln (where n=1 to 5) overlap of Vian i. Metaln (< 0.34μm) end-of-line
> overlap (1) ii. If Metaln overlap Vian by < 0.04μm on one side, adjacent
> Metaln edges overlap iii. Minimum Metaln overlap of Vian on all sides
> for minimum Vian resistance variation (guideline)*

Source: 23_Vian_59.csv, CSV record 6, Vn.3.i.

Published figure: 0.00 (n = 1) 0.01 (2 <= n <= 5) 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: V1.3c. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:104.

- Output: V2.3c. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:104.

- Output: V3.3c. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:104.

- Output: V4.3c. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:104.

Reading detail: rule_decks/via.rb:104: V1.3c .. V4.3c

Layers involved: Metal1 (34/0), Metal2 (36/0), Metal3 (42/0), Metal4
(46/0), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Lines <= 0.34 um with sides >= 0.28 um (note 1).

### Vn.3.ii

Entry: 23_Vian_59.csv:6:Vn.3.ii.

> Metaln (where n=1 to 5) overlap of Vian i. Metaln (< 0.34μm) end-of-line
> overlap (1) ii. If Metaln overlap Vian by < 0.04μm on one side, adjacent
> Metaln edges overlap iii. Minimum Metaln overlap of Vian on all sides
> for minimum Vian resistance variation (guideline)*

Source: 23_Vian_59.csv, CSV record 6, Vn.3.ii.

Published figure: 0.00 (n = 1) 0.01 (2 <= n <= 5) 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: V1.3d. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:127.

- Output: V2.3d. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:127.

- Output: V3.3d. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:127.

- Output: V4.3d. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:127.

Reading detail: rule_decks/via.rb:127: V1.3d .. V4.3d

Layers involved: Metal1 (34/0), Metal2 (36/0), Metal3 (42/0), Metal4
(46/0), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: l1 goes through .polygons() and drops a zero overlap on
the adjacent edge, but such an edge is itself under 0.04, so the
two-adjacent-sides term (l2) flags the via.

### Vn.4

Entry: 23_Vian_59.csv:7:Vn.4.

> Metal [n+1] overlap of Vian i. Metal [n+1] (< 0.34μm) end-of-line
> overlap1 ii. If Metal [n+1] overlap Vian by < 0.04μm on one side,
> adjacent Metal [n+1] edges overlap iii. Minimum Metal[n+1] overlap of
> Vian on all sides for minimum Vian resistance variation (guideline)*

Source: 23_Vian_59.csv, CSV record 7.

Published figure: 0.01 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: V1.4a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:148.

- Output: V2.4a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:148.

- Output: V3.4a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:148.

- Output: V4.4a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:148.

Reading detail: rule_decks/via.rb:148: V1.4a .. V4.4a

Layers involved: Metal2 (36/0), Metal3 (42/0), Metal4 (46/0), Metal5
(81/0), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### Vn.4.i

Entry: 23_Vian_59.csv:7:Vn.4.i.

> Metal [n+1] overlap of Vian i. Metal [n+1] (< 0.34μm) end-of-line
> overlap1 ii. If Metal [n+1] overlap Vian by < 0.04μm on one side,
> adjacent Metal [n+1] edges overlap iii. Minimum Metal[n+1] overlap of
> Vian on all sides for minimum Vian resistance variation (guideline)*

Source: 23_Vian_59.csv, CSV record 7, Vn.4.i.

Published figure: 0.01 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: V1.4b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:165.

- Output: V2.4b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:165.

- Output: V3.4b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:165.

- Output: V4.4b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:165.

Reading detail: rule_decks/via.rb:165: V1.4b .. V4.4b

Layers involved: Metal2 (36/0), Metal3 (42/0), Metal4 (46/0), Metal5
(81/0), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### Vn.4.ii

Entry: 23_Vian_59.csv:7:Vn.4.ii.

> Metal [n+1] overlap of Vian i. Metal [n+1] (< 0.34μm) end-of-line
> overlap1 ii. If Metal [n+1] overlap Vian by < 0.04μm on one side,
> adjacent Metal [n+1] edges overlap iii. Minimum Metal[n+1] overlap of
> Vian on all sides for minimum Vian resistance variation (guideline)*

Source: 23_Vian_59.csv, CSV record 7, Vn.4.ii.

Published figure: 0.01 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: V1.4c. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:186.

- Output: V2.4c. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:186.

- Output: V3.4c. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:186.

- Output: V4.4c. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:186.

Reading detail: rule_decks/via.rb:186: V1.4c .. V4.4c

Layers involved: Metal2 (36/0), Metal3 (42/0), Metal4 (46/0), Metal5
(81/0), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### MT.1

Entry: 24_MetalTop_61.csv:3:MT.1.

> Width

Source: 24_MetalTop_61.csv, CSV record 3.

Published figure: 0.36/0.44* um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MT.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metaltop.rb:64.

Reading detail: rule_decks/metaltop.rb:64: MT.1

Layers involved: Metal5 (81/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Metal5 (81/0) on 5LM; metal_top 11K takes the 9K/11K
branch (the starred figures).

### MT.2a

Entry: 24_MetalTop_61.csv:4:MT.2a.

> Space

Source: 24_MetalTop_61.csv, CSV record 4.

Published figure: 0.38/0.46* um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MT.2a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metaltop.rb:70.

Reading detail: rule_decks/metaltop.rb:70: MT.2a

Layers involved: Metal5 (81/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Metal5 (81/0) on 5LM; metal_top 11K takes the 9K/11K
branch (the starred figures).

### MT.4

Entry: 24_MetalTop_61.csv:7:MT.4.

> Minimum MetalTop area

Source: 24_MetalTop_61.csv, CSV record 7.

Published figure: 0.5625μm2 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MT.4. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metaltop.rb:84.

Reading detail: rule_decks/metaltop.rb:84: MT.4

Layers involved: Metal5 (81/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### PRES.1

Entry: 33_ANALOG_DEVICE1_80.csv:2:PRES.1.

> Minimum width of Poly2 resistor

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 2.

Published figure: 0.8 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PRES.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:35.

Reading detail: rule_decks/pres.rb:35: PRES.1

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: PRES is found as Poly2 AND Pplus touching SAB and RES_MK,
not touching RESISTOR.

### PRES.2

Entry: 33_ANALOG_DEVICE1_80.csv:3:PRES.2.

> Minimum space between Poly2 resistors

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 3.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PRES.2. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:41.

Reading detail: rule_decks/pres.rb:41: PRES.2

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: isolated(): between different PRES only.

### PRES.3

Entry: 33_ANALOG_DEVICE1_80.csv:4:PRES.3.

> Minimum space from Poly2 resistor to COMP

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 4.

Published figure: 0.6 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PRES.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:49.

Reading detail: rule_decks/pres.rb:49: PRES.3

Layers involved: COMP (22/0), Poly2 (30/0), Pplus (31/0), RES_MK (110/5),
SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### PRES.5

Entry: 33_ANALOG_DEVICE1_80.csv:6:PRES.5.

> Minimum Plus implant overlap of Poly2 resistor

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 6.

Published figure: 0.3 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PRES.5. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:65.

Reading detail: rule_decks/pres.rb:65: PRES.5

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout 0.30.12's DRC default zero-distance mode
(IncludeZeroDistanceWhenTouching) reports coincident edges, so an inner
shape touching the outer one's edge is flagged too (the Pplus edge cutting
a resistor's Poly2).

### PRES.7

Entry: 33_ANALOG_DEVICE1_80.csv:8:PRES.7.

> Space from salicide block to contact on Poly2 resistor

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 8.

Published figure: 0.22 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PRES.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:81.

Reading detail: rule_decks/pres.rb:81: PRES.7

Layers involved: Contact (33/0), Poly2 (30/0), Pplus (31/0), RES_MK
(110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### PRES.9b

Entry: 33_ANALOG_DEVICE1_80.csv:10:PRES.9b.

> Pplus Poly2 resistor shall be covered by RES_MK marking. RES_MK length
> shall be coincide with resistor length (Defined by SAB length) and width
> covering the width of Poly2. If the size of single RES_MK mark layer is
> greater than 15000um2 and both side (X and Y) are greater than 80um.
> then the minimum spacing to adjacent RES_MK layer

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 10, PRES.9b.

Published figure: 20 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: PRES.9b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:107.

Reading detail: rule_decks/pres.rb:107: PRES.9b

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Stricter: any edge over 80 um of a mark over 15000 um2,
not both sides. Same code as HRES.12b and LRES.9b, on every RES_MK.

### LRES.1

Entry: 33_ANALOG_DEVICE2_82.csv:2:LRES.1.

> Minimum width of Poly2 resistor

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 2.

Published figure: 0.8 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: LRES.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/lres.rb:37.

Reading detail: rule_decks/lres.rb:37: LRES.1

Layers involved: Nplus (32/0), Poly2 (30/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### LRES.2

Entry: 33_ANALOG_DEVICE2_82.csv:3:LRES.2.

> Minimum space between Poly2 resistors

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 3.

Published figure: 0.4 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: LRES.2. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/lres.rb:43.

Reading detail: rule_decks/lres.rb:43: LRES.2

Layers involved: Nplus (32/0), Poly2 (30/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### LRES.3

Entry: 33_ANALOG_DEVICE2_82.csv:4:LRES.3.

> Minimum space from Poly2 resistor to COMP

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 4.

Published figure: 0.6 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: LRES.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/lres.rb:49.

Reading detail: rule_decks/lres.rb:49: LRES.3

Layers involved: COMP (22/0), Nplus (32/0), Poly2 (30/0), RES_MK (110/5),
SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### LRES.4

Entry: 33_ANALOG_DEVICE2_82.csv:5:LRES.4.

> Minimum space from Poly2 resistor to unrelated Poly2

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 5.

Published figure: 0.6 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: LRES.4. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/lres.rb:55.

Reading detail: rule_decks/lres.rb:55: LRES.4

Layers involved: Nplus (32/0), Poly2 (30/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### LRES.5

Entry: 33_ANALOG_DEVICE2_82.csv:6:LRES.5.

> Minimum Nplus implant overlap of Poly2 resistor

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 6.

Published figure: 0.3 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: LRES.5. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/lres.rb:63.

Reading detail: rule_decks/lres.rb:63: LRES.5

Layers involved: Nplus (32/0), Poly2 (30/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### LRES.6

Entry: 33_ANALOG_DEVICE2_82.csv:7:LRES.6.

> Minimum salicide block overlap of Poly2 resistor in width direction

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 7.

Published figure: 0.28 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: LRES.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/lres.rb:71.

Reading detail: rule_decks/lres.rb:71: LRES.6

Layers involved: Nplus (32/0), Poly2 (30/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### LRES.7

Entry: 33_ANALOG_DEVICE2_82.csv:8:LRES.7.

> Space from salicide block to contact on Poly2 resistor

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 8.

Published figure: 0.22 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: LRES.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/lres.rb:80.

Reading detail: rule_decks/lres.rb:80: LRES.7

Layers involved: Contact (33/0), Nplus (32/0), Poly2 (30/0), RES_MK
(110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### LRES.9a

Entry: 33_ANALOG_DEVICE2_82.csv:10:LRES.9a.

> Nplus Poly2 resistor shall be covered by RES_MK marking. RES_MK length
> shall be coincide with resistor length (Defined by SAB length) and width
> covering the width of Poly2. If the size of single RES_MK mark layer is
> greater than 15000um2 and both side (X and Y) are greater than 80um.
> Then the minimum spacing to adjacent RES_MK layer

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 10, LRES.9a.

Published figure: 20 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: LRES.9a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/lres.rb:95.

Reading detail: rule_decks/lres.rb:95: LRES.9a

Layers involved: Nplus (32/0), Poly2 (30/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

### LRES.9b

Entry: 33_ANALOG_DEVICE2_82.csv:10:LRES.9b.

> Nplus Poly2 resistor shall be covered by RES_MK marking. RES_MK length
> shall be coincide with resistor length (Defined by SAB length) and width
> covering the width of Poly2. If the size of single RES_MK mark layer is
> greater than 15000um2 and both side (X and Y) are greater than 80um.
> Then the minimum spacing to adjacent RES_MK layer

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 10, LRES.9b.

Published figure: 20 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: full.

- Output: LRES.9b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/lres.rb:109.

Reading detail: rule_decks/lres.rb:109: LRES.9b

Layers involved: Nplus (32/0), Poly2 (30/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Runs on every RES_MK regardless of resistor type (same as
PRES.9b).

### HRES.1

Entry: 33_ANALOG_DEVICE3_84.csv:2:HRES.1.

> Minimum space Note : Merge if the spacing is less than 0.40 um

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 2.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: HRES.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:38.

Reading detail: rule_decks/hres.rb:38: HRES.1

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

Interpretation: HRES is found as Poly2 touching Pplus, SAB, RES_MK and
RESISTOR; space of RESISTOR.

### HRES.2

Entry: 33_ANALOG_DEVICE3_84.csv:3:HRES.2.

> Minimum width of Poly2 resistor

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 3.

Published figure: 1 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: HRES.2. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:44.

Reading detail: rule_decks/hres.rb:44: HRES.2

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

### HRES.3

Entry: 33_ANALOG_DEVICE3_84.csv:4:HRES.3.

> Minimum space between Poly2 resistors

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 4.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: HRES.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:50.

Reading detail: rule_decks/hres.rb:50: HRES.3

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

### HRES.4

Entry: 33_ANALOG_DEVICE3_84.csv:5:HRES.4.

> Minimum RESISTOR overlap of Poly2 resistor

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 5.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: HRES.4. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:58.

Reading detail: rule_decks/hres.rb:58: HRES.4

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

### HRES.6

Entry: 33_ANALOG_DEVICE3_84.csv:7:HRES.6.

> Minimum RESISTOR space to COMP

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 7.

Published figure: 0.3 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: HRES.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:74.

Reading detail: rule_decks/hres.rb:74: HRES.6

Layers involved: COMP (22/0), Poly2 (30/0), Pplus (31/0), RES_MK (110/5),
Resistor (62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

### HRES.7

Entry: 33_ANALOG_DEVICE3_84.csv:8:HRES.7.

> Minimum Pplus overlap of contact on Poly2 resistor

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 8.

Published figure: 0.2 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: HRES.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:86.

Reading detail: rule_decks/hres.rb:86: HRES.7

Layers involved: Contact (33/0), Poly2 (30/0), Pplus (31/0), RES_MK
(110/5), Resistor (62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

### HRES.8

Entry: 33_ANALOG_DEVICE3_84.csv:9:HRES.8.

> Space from salicide block to contact on Poly2 resistor

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 9.

Published figure: 0.22 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: HRES.8. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:95.

Reading detail: rule_decks/hres.rb:95: HRES.8

Layers involved: Contact (33/0), Poly2 (30/0), Pplus (31/0), RES_MK
(110/5), Resistor (62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

### HRES.10

Entry: 33_ANALOG_DEVICE3_84.csv:11:HRES.10.

> Minimum & maximum Pplus overlap of SAB

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 11.

Published figure: 0.1 um.

Evidence: source reading, low confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: HRES.10. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:123.

Reading detail: rule_decks/hres.rb:123: HRES.10

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

Interpretation: Pplus AND SAB through the universal DRC's 'width != 0.1',
plus head Pplus not overlapping SAB; the '!=' semantics weren't traced.

### HRES.12b

Entry: 33_ANALOG_DEVICE3_84.csv:13:HRES.12b.

> P type Poly2 resistor (high sheet rho) shall be covered by RES_MK
> marking. RES_MK length shall be coincide with resistor length (Defined
> by Pplus space) and width covering the width of Poly2. If the size of
> single RES_MK mark layer is greater than 15000um2 and both side (X and
> Y) are greater than 80um. Then the minimum spacing to adjacent RES_MK
> layer

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 13, HRES.12b.

Published figure: 20 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: HRES.12b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:150.

Reading detail: rule_decks/hres.rb:150: HRES.12b

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

Interpretation: Stricter (one long side suffices), as PRES.9b.

### MIMTM.1

Entry: 35_MIM2_88.csv:2:MIMTM.1.

> Minimum MiM bottom plate (1) spacing to the bottom plate metal (whether
> adjacent MiM or routing metal)

Source: 35_MIM2_88.csv, CSV record 2.

Published figure: 1.2 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.1. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:39.

Reading detail: rule_decks/mim_b.rb:39: MIMTM.1

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Metal4 against the virtual plate ((FuseTop sized 1.06) AND
Metal4 touching FuseTop), as note 1 defines it. On 5LM: bottom plate
Metaln-1 = Metal4, Vian-1 = Via4, Vian-2 = Via3.

### MIMTM.2

Entry: 35_MIM2_88.csv:3:MIMTM.2.

> Minimum MiM bottom plate (1) overlap of “Vian-1” layer [This is
> applicable for “Vian-1” within 1.06um oversize of FuseTop layer
> (referenced to virtual bottom plate)]

Source: 35_MIM2_88.csv, CSV record 3.

Published figure: 0.4 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.2. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:51.

Reading detail: rule_decks/mim_b.rb:51: MIMTM.2

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Via4 overlapping the virtual plate, enclosed by all of
Metal4 (not by the virtual plate).

### MIMTM.3

Entry: 35_MIM2_88.csv:4:MIMTM.3.

> Minimum MiM bottom plate overlap of Top plate

Source: 35_MIM2_88.csv, CSV record 4.

Published figure: 0.6 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:64.

Reading detail: rule_decks/mim_b.rb:64: MIMTM.3

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

### MIMTM.4

Entry: 35_MIM2_88.csv:5:MIMTM.4.

> Minimum MiM top plate (FuseTop) overlap of “Vian-1”

Source: 35_MIM2_88.csv, CSV record 5.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.4. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:75.

Reading detail: rule_decks/mim_b.rb:75: MIMTM.4

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

### MIMTM.5

Entry: 35_MIM2_88.csv:6:MIMTM.5.

> Minimum spacing between top plate and the “Vian-1” connecting to the
> bottom Plate

Source: 35_MIM2_88.csv, CSV record 6.

Published figure: 0.4 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.5. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:83.

Reading detail: rule_decks/mim_b.rb:83: MIMTM.5

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

### MIMTM.6

Entry: 35_MIM2_88.csv:7:MIMTM.6.

> Minimum spacing between unrelated top plates

Source: 35_MIM2_88.csv, CSV record 7.

Published figure: 0.6 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:90.

Reading detail: rule_decks/mim_b.rb:90: MIMTM.6

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: All FuseTop pairs (stricter than 'unrelated').

### MIMTM.7

Entry: 35_MIM2_88.csv:8:MIMTM.7.

> Min FuseTop enclosure by CAP_MK

Source: 35_MIM2_88.csv, CSV record 8.

Published figure: 0 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:96.

Reading detail: rule_decks/mim_b.rb:96: MIMTM.7

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

### MIMTM.8a

Entry: 35_MIM2_88.csv:9:MIMTM.8a.

> Minimum MIM cap area (defined by FuseTop area)

Source: 35_MIM2_88.csv, CSV record 9.

Published figure: 5*5um2 .

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.8a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:102.

Reading detail: rule_decks/mim_b.rb:102: MIMTM.8a

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Read as an area of 25 um2; if '5*5' means 5 um a side, a
2.5 x 10 um plate passes.

### MIMTM.8b

Entry: 35_MIM2_88.csv:10:MIMTM.8b.

> Maximum single MIM Cap area (Use multiple MIM caps in parallel
> connection if bigger capacitors are required)

Source: 35_MIM2_88.csv, CSV record 10.

Published figure: 100*100um2 .

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.8b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:109.

Reading detail: rule_decks/mim_b.rb:109: MIMTM.8b

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

### MIMTM.9

Entry: 35_MIM2_88.csv:11:MIMTM.9.

> Min. Via (“Vian-1”) spacing for sea of Via on MIM top plate

Source: 35_MIM2_88.csv, CSV record 11.

Published figure: 0.5 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.9. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:116.

Reading detail: rule_decks/mim_b.rb:116: MIMTM.9

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

### MIMTM.11

Entry: 35_MIM2_88.csv:13:MIMTM.11.

> Bottom plate of multiple MIM caps can be shared (for common nodes) as
> long as total MIM area with that single common plate does not exceed
> “MIMTM.8b” rule.

Source: 35_MIM2_88.csv, CSV record 13.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: MIMTM.11. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:144.

Reading detail: rule_decks/mim_b.rb:144: MIMTM.11

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

### DE.2

Entry: 39_Dummy_layers_104.csv:3:DE.2.

> Minimum NDMY or PMNDMY size (x or y dimension in um)

Source: 39_Dummy_layers_104.csv, CSV record 3.

Published figure: 0.8 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DE.2. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/dummy_exclude.rb:35.

Reading detail: rule_decks/dummy_exclude.rb:35: DE.2

Layers involved: NDMY (111/5), PMNDMY (152/5).

Scope: Read the quoted rule for feature alternatives and exceptions.

### DE.3c

Entry: 39_Dummy_layers_104.csv:4:DE.3c.

> (c) Maximum NDMY size (um2)

Source: 39_Dummy_layers_104.csv, CSV record 4, DE.3c.

Published figure: 15000 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DE.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/dummy_exclude.rb:44.

Reading detail: rule_decks/dummy_exclude.rb:44: DE.3

Layers involved: NDMY (111/5).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Flags every edge of an NDMY of 15000 um2 or more (stricter
by the equality).

### DE.3d

Entry: 39_Dummy_layers_104.csv:5:DE.3d.

> (d) If size greater than 15000um2 then two sides should not be greater
> than (um).

Source: 39_Dummy_layers_104.csv, CSV record 5, DE.3d.

Published figure: 80 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DE.3. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/dummy_exclude.rb:44.

Reading detail: rule_decks/dummy_exclude.rb:44: DE.3

Layers involved: NDMY (111/5).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Subsumed: DE.3 already flags any NDMY over 15000 um2. The
manual's (c) and (d) contradict each other: a shape over 15000 um2 can't
have both sides <= 80 um (80 x 80 = 6400).

### DE.4

Entry: 39_Dummy_layers_104.csv:6:DE.4.

> Minimum NDMY to NDMY space (Merge if space is less).

Source: 39_Dummy_layers_104.csv, CSV record 6.

Published figure: 20 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: full.

- Output: DE.4. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/dummy_exclude.rb:53.

Reading detail: rule_decks/dummy_exclude.rb:53: DE.4

Layers involved: NDMY (111/5).

Scope: Read the quoted rule for feature alternatives and exceptions.

## partial

### other_check

#### PRES.9a

Entry: 33_ANALOG_DEVICE1_80.csv:10:PRES.9a.

> Pplus Poly2 resistor shall be covered by RES_MK marking. RES_MK length
> shall be coincide with resistor length (Defined by SAB length) and width
> covering the width of Poly2. If the size of single RES_MK mark layer is
> greater than 15000um2 and both side (X and Y) are greater than 80um.
> then the minimum spacing to adjacent RES_MK layer

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 10, PRES.9a.

Published figure: 20 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: the deck finds PRES through RES_MK,
so a PRES drawn without RES_MK isn't flagged

- Output: PRES.9a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:94.

Reading detail: rule_decks/pres.rb:94: PRES.9a

Case connectivity (other_check): a PRES missing its RES_MK (LVS's to
catch)

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### HRES.12a

Entry: 33_ANALOG_DEVICE3_84.csv:13:HRES.12a.

> P type Poly2 resistor (high sheet rho) shall be covered by RES_MK
> marking. RES_MK length shall be coincide with resistor length (Defined
> by Pplus space) and width covering the width of Poly2. If the size of
> single RES_MK mark layer is greater than 15000um2 and both side (X and
> Y) are greater than 80um. Then the minimum spacing to adjacent RES_MK
> layer

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 13, HRES.12a.

Published figure: 20 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: HRES is found through RES_MK, so an
HRES drawn without RES_MK isn't flagged

- Output: HRES.12a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:137.

Reading detail: rule_decks/hres.rb:137: HRES.12a

Case connectivity (other_check): an HRES missing its RES_MK (LVS's to
catch)

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

### not_coded

#### GRID

Entry: 10_Design_Geometry_Rules27.csv:2:GRID.

> The design grid must be an integer multiple of 0.005μm.

Source: 10_Design_Geometry_Rules27.csv, CSV record 2.

Published figure: 0.005 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Under variant D the geometry helper
does not read Metal1_Dummy (34/4), Metal2_Dummy (36/4), Metal3_Slot
(42/3), Metal4_Slot (46/3), Metal5_Slot (81/3). It does read the other
extracted variant-D inputs; arbitrary additional GDS pairs are not swept.

- Output: border_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: cap_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: comp_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: comp_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: comp_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: contact_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: dev_wf_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: diode_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: dnwell_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: drc_bjt_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: dualgate_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: efuse_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: esd_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: esd_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: fhres_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: fusetop_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: fusewindow_d_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: guard_ring_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: hvpolyrs_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ind_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: latchup_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ldmos_xtor_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvpwell_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_bjt_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_drain_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_io_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_rf_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_source_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mcell_feol_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mdiode_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_slot_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_slot_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mim_l_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mos_cap_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mtpmark_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mvpsd_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mvsd_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: nat_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ndmy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: neo_ee_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: nplus_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: nwell_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: opc_drc_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: otp_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: pad_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: plfuse_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: pmndmy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: poly2_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: poly2_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: poly2_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: polyfuse_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: pplus_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: pr_bndry_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: probe_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: res_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: resistor_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: sab_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: schottky_diode_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: sramcore_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ubmeplate_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ubmparray_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ubmpperi_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: v5_xtor_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: via1_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: via2_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: via3_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: via4_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: well_diode_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ymtp_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: zener_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: DBU. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:251.

Reading detail: rule_decks/geom.rb:251: DBU (database unit must be 0.001)

Case unchecked_purposes (not_coded): The configured grid checks leave
Metal1_Dummy (34/4), Metal2_Dummy (36/4), Metal3_Slot (42/3), Metal4_Slot
(46/3), Metal5_Slot (81/3) unchecked. Other GDS pairs outside the selected
helper inputs are not checked either.

Layers involved: Border (63/0), CAP_MK (117/5), COMP (22/0), COMP_Dummy
(22/4), COMP_Label (22/10), Contact (33/0), DEV_WF_MK (128/17), DIODE_MK
(115/5), DNWELL (12/0), DRC_BJT (127/5), Dualgate (55/0), EFUSE_MK (80/5),
ESD (24/0), ESD_MK (24/5), FHRES (227/0), FuseTop (75/0), FuseWindow_D
(96/1), GUARD_RING_MK (167/5), HVPOLYRS (123/5), IND_MK (151/5),
LDMOS_XTOR (226/0), LVPWELL (204/0), LVS_BJT (118/5), LVS_Drain (100/7),
LVS_IO (119/5), LVS_RF (100/5), LVS_Source (100/8), Latchup_MK (137/5),
MCELL_FEOL_MK (11/17), MDIODE (116/5), MIM_L_MK (117/10), MOS_CAP_MK
(166/5), MTPMARK (122/5), MVPSD (11/39), MVSD (210/0), Metal1 (34/0),
Metal1_BLK (34/5), Metal1_Dummy (34/4), Metal1_Label (34/10), Metal1_Res
(110/11), Metal1_Slot (34/3), Metal2 (36/0), Metal2_BLK (36/5),
Metal2_Dummy (36/4), Metal2_Label (36/10), Metal2_Res (110/12),
Metal2_Slot (36/3), Metal3 (42/0), Metal3_BLK (42/5), Metal3_Dummy (42/4),
Metal3_Label (42/10), Metal3_Res (110/13), Metal3_Slot (42/3), Metal4
(46/0), Metal4_BLK (46/5), Metal4_Dummy (46/4), Metal4_Label (46/10),
Metal4_Res (110/14), Metal4_Slot (46/3), Metal5 (81/0), Metal5_BLK (81/5),
Metal5_Dummy (81/4), Metal5_Label (81/10), Metal5_Res (110/15),
Metal5_Slot (81/3), NAT (5/0), NDMY (111/5), NEO_EE_MK (88/17), Nplus
(32/0), Nwell (21/0), OPC_drc (124/5), OTP_MK (173/5), PLFUSE (125/5),
PMNDMY (152/5), POLYFUSE (220/0), PROBE_MK (13/17), PR_bndry (0/0), Pad
(37/0), Poly2 (30/0), Poly2_Dummy (30/4), Poly2_Label (30/10), Pplus
(31/0), RES_MK (110/5), Resistor (62/0), SAB (49/0), Schottky_diode
(241/0), SramCore (108/5), UBMEPlate (185/0), UBMPArray (184/0), UBMPPeri
(183/0), V5_XTOR (112/1), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4
(41/0), WELL_DIODE_MK (153/51), YMTP_MK (86/17), ZENER (178/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The helper input list is in rule_decks/geom.rb;
generic_layers.rb supplies the GDS pairs. Dummy Metal1/Metal2 and slotted
Metal3/Metal4/Metal5 are omitted although their drawn purposes are read.

#### OFFGRID

Entry: 10_Design_Geometry_Rules27.csv:3:OFFGRID.

> All edge boundaries must be snapped to the grid defined above.

Source: 10_Design_Geometry_Rules27.csv, CSV record 3.

Published figure: 0.005 um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Under variant D the geometry helper
does not read Metal1_Dummy (34/4), Metal2_Dummy (36/4), Metal3_Slot
(42/3), Metal4_Slot (46/3), Metal5_Slot (81/3). It does read the other
extracted variant-D inputs; arbitrary additional GDS pairs are not swept.

- Output: border_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: cap_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: comp_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: comp_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: comp_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: contact_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: dev_wf_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: diode_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: dnwell_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: drc_bjt_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: dualgate_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: efuse_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: esd_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: esd_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: fhres_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: fusetop_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: fusewindow_d_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: guard_ring_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: hvpolyrs_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ind_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: latchup_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ldmos_xtor_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvpwell_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_bjt_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_drain_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_io_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_rf_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: lvs_source_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mcell_feol_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mdiode_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal1_slot_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal2_slot_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal3_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal4_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_blk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: metal5_res_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mim_l_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mos_cap_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mtpmark_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mvpsd_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: mvsd_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: nat_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ndmy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: neo_ee_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: nplus_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: nwell_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: opc_drc_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: otp_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: pad_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: plfuse_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: pmndmy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: poly2_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: poly2_dummy_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: poly2_label_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: polyfuse_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: pplus_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: pr_bndry_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: probe_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: res_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: resistor_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: sab_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: schottky_diode_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: sramcore_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ubmeplate_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ubmparray_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ubmpperi_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: v5_xtor_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: via1_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: via2_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: via3_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: via4_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: well_diode_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: ymtp_mk_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

- Output: zener_OFFGRID. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:26.

Case unchecked_purposes (not_coded): The configured grid checks leave
Metal1_Dummy (34/4), Metal2_Dummy (36/4), Metal3_Slot (42/3), Metal4_Slot
(46/3), Metal5_Slot (81/3) unchecked. Other GDS pairs outside the selected
helper inputs are not checked either.

Layers involved: Border (63/0), CAP_MK (117/5), COMP (22/0), COMP_Dummy
(22/4), COMP_Label (22/10), Contact (33/0), DEV_WF_MK (128/17), DIODE_MK
(115/5), DNWELL (12/0), DRC_BJT (127/5), Dualgate (55/0), EFUSE_MK (80/5),
ESD (24/0), ESD_MK (24/5), FHRES (227/0), FuseTop (75/0), FuseWindow_D
(96/1), GUARD_RING_MK (167/5), HVPOLYRS (123/5), IND_MK (151/5),
LDMOS_XTOR (226/0), LVPWELL (204/0), LVS_BJT (118/5), LVS_Drain (100/7),
LVS_IO (119/5), LVS_RF (100/5), LVS_Source (100/8), Latchup_MK (137/5),
MCELL_FEOL_MK (11/17), MDIODE (116/5), MIM_L_MK (117/10), MOS_CAP_MK
(166/5), MTPMARK (122/5), MVPSD (11/39), MVSD (210/0), Metal1 (34/0),
Metal1_BLK (34/5), Metal1_Dummy (34/4), Metal1_Label (34/10), Metal1_Res
(110/11), Metal1_Slot (34/3), Metal2 (36/0), Metal2_BLK (36/5),
Metal2_Dummy (36/4), Metal2_Label (36/10), Metal2_Res (110/12),
Metal2_Slot (36/3), Metal3 (42/0), Metal3_BLK (42/5), Metal3_Dummy (42/4),
Metal3_Label (42/10), Metal3_Res (110/13), Metal3_Slot (42/3), Metal4
(46/0), Metal4_BLK (46/5), Metal4_Dummy (46/4), Metal4_Label (46/10),
Metal4_Res (110/14), Metal4_Slot (46/3), Metal5 (81/0), Metal5_BLK (81/5),
Metal5_Dummy (81/4), Metal5_Label (81/10), Metal5_Res (110/15),
Metal5_Slot (81/3), NAT (5/0), NDMY (111/5), NEO_EE_MK (88/17), Nplus
(32/0), Nwell (21/0), OPC_drc (124/5), OTP_MK (173/5), PLFUSE (125/5),
PMNDMY (152/5), POLYFUSE (220/0), PROBE_MK (13/17), PR_bndry (0/0), Pad
(37/0), Poly2 (30/0), Poly2_Dummy (30/4), Poly2_Label (30/10), Pplus
(31/0), RES_MK (110/5), Resistor (62/0), SAB (49/0), Schottky_diode
(241/0), SramCore (108/5), UBMEPlate (185/0), UBMPArray (184/0), UBMPPeri
(183/0), V5_XTOR (112/1), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4
(41/0), WELL_DIODE_MK (153/51), YMTP_MK (86/17), ZENER (178/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The helper input list is in rule_decks/geom.rb;
generic_layers.rb supplies the GDS pairs. Dummy Metal1/Metal2 and slotted
Metal3/Metal4/Metal5 are omitted although their drawn purposes are read.

#### ACUTE

Entry: 10_Design_Geometry_Rules27.csv:4:ACUTE.

> All shapes must be orthogonal or on a 45° unless otherwise stated.

Source: 10_Design_Geometry_Rules27.csv, CSV record 4.

Published figure: 0, 45, 90 deg.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Under variant D the geometry helper
does not read Metal1_Dummy (34/4), Metal2_Dummy (36/4), Metal3_Slot
(42/3), Metal4_Slot (46/3), Metal5_Slot (81/3). It does read the other
extracted variant-D inputs; arbitrary additional GDS pairs are not swept.

- Output: border_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: cap_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: comp_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: comp_dummy_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: comp_label_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: contact_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: dev_wf_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: diode_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: dnwell_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: drc_bjt_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: dualgate_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: efuse_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: esd_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: esd_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: fhres_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: fusetop_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: fusewindow_d_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: guard_ring_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: hvpolyrs_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: ind_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: latchup_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: ldmos_xtor_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: lvpwell_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: lvs_bjt_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: lvs_drain_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: lvs_io_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: lvs_rf_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: lvs_source_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: mcell_feol_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: mdiode_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal1_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal1_blk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal1_label_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal1_res_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal1_slot_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal2_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal2_blk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal2_label_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal2_res_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal2_slot_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal3_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal3_blk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal3_dummy_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal3_label_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal3_res_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal4_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal4_blk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal4_dummy_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal4_label_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal4_res_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal5_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal5_blk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal5_dummy_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal5_label_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: metal5_res_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: mim_l_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: mos_cap_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: mtpmark_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: mvpsd_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: mvsd_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: nat_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: ndmy_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: neo_ee_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: nplus_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: nwell_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: opc_drc_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: otp_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: pad_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: plfuse_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: pmndmy_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: poly2_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: poly2_dummy_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: poly2_label_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: polyfuse_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: pplus_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: pr_bndry_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: probe_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: res_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: resistor_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: sab_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: schottky_diode_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: sramcore_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: ubmeplate_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: ubmparray_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: ubmpperi_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: v5_xtor_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: via1_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: via2_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: via3_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: via4_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: well_diode_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: ymtp_mk_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

- Output: zener_ACUTE. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/geom.rb:29.

Reading detail: rule_decks/geom.rb:29: <layer>_ACUTE (edges not at 0, 45,
90 or -45 deg)

Case unchecked_purposes (not_coded): The configured angle checks leave
Metal1_Dummy (34/4), Metal2_Dummy (36/4), Metal3_Slot (42/3), Metal4_Slot
(46/3), Metal5_Slot (81/3) unchecked. Other GDS pairs outside the selected
helper inputs are not checked either.

Layers involved: Border (63/0), CAP_MK (117/5), COMP (22/0), COMP_Dummy
(22/4), COMP_Label (22/10), Contact (33/0), DEV_WF_MK (128/17), DIODE_MK
(115/5), DNWELL (12/0), DRC_BJT (127/5), Dualgate (55/0), EFUSE_MK (80/5),
ESD (24/0), ESD_MK (24/5), FHRES (227/0), FuseTop (75/0), FuseWindow_D
(96/1), GUARD_RING_MK (167/5), HVPOLYRS (123/5), IND_MK (151/5),
LDMOS_XTOR (226/0), LVPWELL (204/0), LVS_BJT (118/5), LVS_Drain (100/7),
LVS_IO (119/5), LVS_RF (100/5), LVS_Source (100/8), Latchup_MK (137/5),
MCELL_FEOL_MK (11/17), MDIODE (116/5), MIM_L_MK (117/10), MOS_CAP_MK
(166/5), MTPMARK (122/5), MVPSD (11/39), MVSD (210/0), Metal1 (34/0),
Metal1_BLK (34/5), Metal1_Dummy (34/4), Metal1_Label (34/10), Metal1_Res
(110/11), Metal1_Slot (34/3), Metal2 (36/0), Metal2_BLK (36/5),
Metal2_Dummy (36/4), Metal2_Label (36/10), Metal2_Res (110/12),
Metal2_Slot (36/3), Metal3 (42/0), Metal3_BLK (42/5), Metal3_Dummy (42/4),
Metal3_Label (42/10), Metal3_Res (110/13), Metal3_Slot (42/3), Metal4
(46/0), Metal4_BLK (46/5), Metal4_Dummy (46/4), Metal4_Label (46/10),
Metal4_Res (110/14), Metal4_Slot (46/3), Metal5 (81/0), Metal5_BLK (81/5),
Metal5_Dummy (81/4), Metal5_Label (81/10), Metal5_Res (110/15),
Metal5_Slot (81/3), NAT (5/0), NDMY (111/5), NEO_EE_MK (88/17), Nplus
(32/0), Nwell (21/0), OPC_drc (124/5), OTP_MK (173/5), PLFUSE (125/5),
PMNDMY (152/5), POLYFUSE (220/0), PROBE_MK (13/17), PR_bndry (0/0), Pad
(37/0), Poly2 (30/0), Poly2_Dummy (30/4), Poly2_Label (30/10), Pplus
(31/0), RES_MK (110/5), Resistor (62/0), SAB (49/0), Schottky_diode
(241/0), SramCore (108/5), UBMEPlate (185/0), UBMPArray (184/0), UBMPPeri
(183/0), V5_XTOR (112/1), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4
(41/0), WELL_DIODE_MK (153/51), YMTP_MK (86/17), ZENER (178/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The helper input list is in rule_decks/geom.rb;
generic_layers.rb supplies the GDS pairs. Dummy Metal1/Metal2 and slotted
Metal3/Metal4/Metal5 are omitted although their drawn purposes are read.

#### NW.2a

Entry: 13_Nwell31.csv:5:NW.2a.

> Min. Nwell Space (Outside DNWELL) [Equi-potential], Merge if the space
> is less than

Source: 13_Nwell31.csv, CSV record 5.

Published figure: 0.6 | 0.74 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: YMTP_MK.

- Output: NW.2a_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:72.

- Output: NW.2a_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nwell.rb:81.

Reading detail: rule_decks/nwell.rb:72: NW.2a_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by YMTP_MK. The MV source excludes these inputs, and the
initial reading does not settle whether another rule covers each excluded
case. The listed MV output establishes coverage only of its selected
inputs.

Layers involved: DNWELL (12/0), Dualgate (55/0), Nwell (21/0), V5_XTOR
(112/1), YMTP_MK (86/17).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Net-aware: nets.space(0.6, props_eq) on connectivity built
because the nwell deck is selected (Nwell-NCOMP-contact-metal). Checked
inside DNWELL too, which is stricter. The NW.2a_MV source block runs with
decks=all,-density under variant D. The MV inputs use Dualgate (55/0);
V5_XTOR (112/1) distinguishes 5 V from 6 V gates where the figures differ.

#### DF.1a

Entry: 14_COMP33_1.csv:3:DF.1a.

> Min. COMP Width

Source: 14_COMP33_1.csv, CSV record 3.

Published figure: 0.22 | 0.3 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: MVSD, MVPSD.

- Output: DF.1a_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:29.

- Output: DF.1a_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:44.

Reading detail: rule_decks/comp.rb:29: DF.1a_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by MVSD, MVPSD. The MV source excludes these inputs, and
the initial reading does not settle whether another rule covers each
excluded case. The listed MV output establishes coverage only of its
selected inputs.

Layers involved: COMP (22/0), Dualgate (55/0), MVPSD (11/39), MVSD
(210/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.1a_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

#### DF.3a

Entry: 14_COMP33_1.csv:8:DF.3a.

> Min. COMP Space. P-substrate tap (PCOMP outside NWELL and DNWELL) can be
> butted for different voltage devices as the potential is same

Source: 14_COMP33_1.csv, CSV record 8.

Published figure: 0.28 | 0.36 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: OTP_MK.

- Output: DF.3a_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:128.

- Output: DF.3a_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:145.

Reading detail: rule_decks/comp.rb:128: DF.3a_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by OTP_MK. The MV source excludes these inputs, and the
initial reading does not settle whether another rule covers each excluded
case. The listed MV output establishes coverage only of its selected
inputs.

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), Nplus
(32/0), Nwell (21/0), OTP_MK (173/5), Pplus (31/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.3a_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

#### DF.4c

Entry: 14_COMP33_1.csv:13:DF.4c.

> Min. (Nwell overlap of PCOMP) outside DNWELL

Source: 14_COMP33_1.csv, CSV record 13.

Published figure: 0.43 | 0.6 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: SramCore.

- Output: DF.4c_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:277.

- Output: DF.4c_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:296.

Reading detail: rule_decks/comp.rb:277: DF.4c_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by SramCore. The MV source excludes these inputs, and the
initial reading does not settle whether another rule covers each excluded
case. The listed MV output establishes coverage only of its selected
inputs.

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), Nwell
(21/0), Pplus (31/0), SramCore (108/5), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout 0.30.12's DRC default zero-distance mode
(IncludeZeroDistanceWhenTouching) reports coincident edges, so an inner
shape touching the outer one's edge is flagged too (a PCOMP straddling the
Nwell edge). The DF.4c_MV source block runs with decks=all,-density under
variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

#### DF.4d

Entry: 14_COMP33_1.csv:14:DF.4d.

> Min. (Nwell overlap of NCOMP) outside DNWELL

Source: 14_COMP33_1.csv, CSV record 14.

Published figure: 0.12 | 0.16 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: YMTP_MK, NEO_EE_MK.

- Output: DF.4d_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:316.

- Output: DF.4d_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:337.

Reading detail: rule_decks/comp.rb:316: DF.4d_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by YMTP_MK, NEO_EE_MK. The MV source excludes these
inputs, and the initial reading does not settle whether another rule
covers each excluded case. The listed MV output establishes coverage only
of its selected inputs.

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), NEO_EE_MK
(88/17), Nplus (32/0), Nwell (21/0), V5_XTOR (112/1), YMTP_MK (86/17).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.4d_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

#### DF.6

Entry: 14_COMP33_1.csv:17:DF.6.

> Min. COMP extend beyond gate (it also means source/drain overhang)

Source: 14_COMP33_1.csv, CSV record 17.

Published figure: 0.24 | 0.4 um.

Evidence: source reading, medium confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: a gate with no source/drain
overhang because its Poly2 runs off the COMP's end This missing
source/drain overhang can occur in both the LV and MV paths. MV
special-process exclusions remain unconfirmed: OTP_MK, YMTP_MK, SramCore,
MVSD, MVPSD.

- Output: DF.6_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:414.

- Output: DF.6_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:435.

Reading detail: rule_decks/comp.rb:414: DF.6_LV

Case remaining_geometry (not_coded): a gate with no source/drain overhang
because its Poly2 runs off the COMP's end This missing source/drain
overhang can occur in both the LV and MV paths.

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by OTP_MK, YMTP_MK, SramCore, MVSD, MVPSD. The MV source
excludes these inputs, and the initial reading does not settle whether
another rule covers each excluded case. The listed MV output establishes
coverage only of its selected inputs.

Layers involved: COMP (22/0), Dualgate (55/0), MVPSD (11/39), MVSD
(210/0), OTP_MK (173/5), Poly2 (30/0), SramCore (108/5), V5_XTOR (112/1),
YMTP_MK (86/17).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: A Poly2 end inside COMP short of its edge is flagged (by
DF.6 itself when under 0.24 from the edge, else by PL.6). The DF.6_MV
source block runs with decks=all,-density under variant D. The MV inputs
use Dualgate (55/0); V5_XTOR (112/1) distinguishes 5 V from 6 V gates
where the figures differ.

#### DF.7

Entry: 14_COMP33_1.csv:18:DF.7.

> Min. (LVPWELL Spacer to PCOMP) inside DNWELL.

Source: 14_COMP33_1.csv, CSV record 18.

Published figure: 0.43 | 0.6 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: SramCore.

- Output: DF.7_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:453.

- Output: DF.7_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:468.

Reading detail: rule_decks/comp.rb:453: DF.7_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by SramCore. The MV source excludes these inputs, and the
initial reading does not settle whether another rule covers each excluded
case. The listed MV output establishes coverage only of its selected
inputs.

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), LVPWELL
(204/0), Pplus (31/0), SramCore (108/5), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.7_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

#### DF.8

Entry: 14_COMP33_1.csv:19:DF.8.

> Min. (LVPWELL overlap of NCOMP) Inside DNWELL

Source: 14_COMP33_1.csv, CSV record 19.

Published figure: 0.43 | 0.6 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: SramCore.

- Output: DF.8_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:483.

- Output: DF.8_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:498.

Reading detail: rule_decks/comp.rb:483: DF.8_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by SramCore. The MV source excludes these inputs, and the
initial reading does not settle whether another rule covers each excluded
case. The listed MV output establishes coverage only of its selected
inputs.

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), LVPWELL
(204/0), Nplus (32/0), SramCore (108/5), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The DF.8_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

#### DF.11

Entry: 14_COMP33_1.csv:22:DF.11.

> Min. Length of butting COMP edge

Source: 14_COMP33_1.csv, CSV record 22.

Published figure: 0.3 | 0.3 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: checks the width (0.3) of every
COMP that holds a butted NCOMP, not the butting edge's length: misses a
butting edge shorter than 0.3 made by a jogged implant boundary across a
wide COMP; stricter where that COMP is narrower elsewhere (a 0.22 um
transistor in the same COMP is flagged)

- Output: DF.11. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:539.

Reading detail: rule_decks/comp.rb:539: DF.11

Case remaining_geometry (not_coded): a butting edge under 0.3 um from a
jogged Nplus/Pplus boundary across a COMP at least 0.3 um wide

Layers involved: COMP (22/0), Nplus (32/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### DF.13

Entry: 14_COMP33_1.csv:24:DF.13.

> Max distance of Nwell tap (NCOMP inside Nwell) from (PCOMP inside Nwell)

Source: 14_COMP33_1.csv, CSV record 24.

Published figure: 20 | 15 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: PCOMP 20 to 21.65 um from the
nearest n-tap in directions between the axes and diagonals The MV path
uses the same octagonal growth with a 15 um radius and can likewise miss
distances beyond the 15 um Euclidean limit.

- Output: DF.13_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:578.

- Output: DF.13_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:606.

Reading detail: rule_decks/comp.rb:578: DF.13_LV

Case remaining_geometry (not_coded): PCOMP 20 to 21.65 um from the nearest
n-tap in directions between the axes and diagonals The MV path uses the
same octagonal growth with a 15 um radius and can likewise miss distances
beyond the 15 um Euclidean limit.

Layers involved: COMP (22/0), Dualgate (55/0), Nplus (32/0), Nwell (21/0),
Pplus (31/0), V5_XTOR (112/1).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: A PCOMP passes when any part of it is in reach (distance
between shapes); the growth stays inside the Nwell, so the distance is
measured within the well. The DF.13_MV source block runs with
decks=all,-density under variant D. The MV inputs use Dualgate (55/0);
V5_XTOR (112/1) distinguishes 5 V from 6 V gates where the figures differ.

Upstream findings: gf180-tap-reach.

#### DF.16

Entry: 14_COMP33_2.csv:3:DF.16.

> Min. space from (Nwell outside DNWELL) to (NCOMP outside Nwell and
> DNWELL).

Source: 14_COMP33_2.csv, CSV record 3.

Published figure: 0.43 | 0.6 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: YMTP_MK, SramCore.

- Output: DF.16_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:681.

- Output: DF.16_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:705.

Reading detail: rule_decks/comp.rb:681: DF.16_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by YMTP_MK, SramCore. The MV source excludes these inputs,
and the initial reading does not settle whether another rule covers each
excluded case. The listed MV output establishes coverage only of its
selected inputs.

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), Nplus
(32/0), Nwell (21/0), SramCore (108/5), V5_XTOR (112/1), YMTP_MK (86/17).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: KLayout 0.30.12's DRC default zero-distance mode
(IncludeZeroDistanceWhenTouching) reports coincident edges, so an inner
shape touching the outer one's edge is flagged too. The DF.16_MV source
block runs with decks=all,-density under variant D. The MV inputs use
Dualgate (55/0); V5_XTOR (112/1) distinguishes 5 V from 6 V gates where
the figures differ.

#### PL.1

Entry: 16_Poly2_42.csv:3:PL.1.

> Interconnect Width (outside PLFUSE)

Source: 16_Poly2_42.csv, CSV record 3.

Published figure: 0.18 | 0.2 | 0.2 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: YMTP_MK.

- Output: PL.1_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:39.

- Output: PL.1_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:45.

Reading detail: rule_decks/poly2.rb:39: PL.1_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by YMTP_MK. The MV source excludes these inputs, and the
initial reading does not settle whether another rule covers each excluded
case. The listed MV output establishes coverage only of its selected
inputs.

Layers involved: Dualgate (55/0), PLFUSE (125/5), Poly2 (30/0), V5_XTOR
(112/1), YMTP_MK (86/17).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The PL.1_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

#### PL.4

Entry: 16_Poly2_42.csv:8:PL.4.

> Extension beyond COMP to form Poly2 end cap

Source: 16_Poly2_42.csv, CSV record 8.

Published figure: 0.22 | 0.22 | 0.22 um.

Evidence: source reading, medium confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: OTP_MK, YMTP_MK, MVSD, MVPSD.

- Output: DF.6_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/comp.rb:414.

- Output: PL.4_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:100.

- Output: PL.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:142.

- Output: PL.4_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:106.

Reading detail: rule_decks/poly2.rb:100: PL.4_LV

Reading detail: rule_decks/comp.rb:414: DF.6_LV

Reading detail: rule_decks/poly2.rb:142: PL.6

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by OTP_MK, YMTP_MK, MVSD, MVPSD. The MV source excludes
these inputs, and the initial reading does not settle whether another rule
covers each excluded case. The listed MV output establishes coverage only
of its selected inputs.

Layers involved: COMP (22/0), Dualgate (55/0), MVPSD (11/39), MVSD
(210/0), OTP_MK (173/5), Poly2 (30/0), V5_XTOR (112/1), YMTP_MK (86/17).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: PL.4 is COMP enclosed by Poly2; a Poly2 ending inside the
COMP (negative end cap) isn't reported by it, but DF.6 flags the end when
it is under 0.24 um from the COMP edge and PL.6 when its corners are 0.1
um or more inside. The PL.4_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

#### PL.5a

Entry: 16_Poly2_42.csv:9:PL.5a.

> Space from field Poly2 to unrelated COMP Spacer from field Poly2 to
> Guard-ring

Source: 16_Poly2_42.csv, CSV record 9.

Published figure: 0.1 | 0.3 | 0.3 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: OTP_MK, YMTP_MK, MVSD, MVPSD, SramCore.

- Output: PL.5a_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:112.

- Output: PL.5a_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:119.

Reading detail: rule_decks/poly2.rb:112: PL.5a_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by OTP_MK, YMTP_MK, MVSD, MVPSD, SramCore. The MV source
excludes these inputs, and the initial reading does not settle whether
another rule covers each excluded case. The listed MV output establishes
coverage only of its selected inputs.

Layers involved: COMP (22/0), Dualgate (55/0), MVPSD (11/39), MVSD
(210/0), OTP_MK (173/5), Poly2 (30/0), SramCore (108/5), V5_XTOR (112/1),
YMTP_MK (86/17).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: All Poly2 against all COMP; same code as PL.5b. The
PL.5a_MV source block runs with decks=all,-density under variant D. The MV
inputs use Dualgate (55/0); V5_XTOR (112/1) distinguishes 5 V from 6 V
gates where the figures differ.

#### PL.5b

Entry: 16_Poly2_42.csv:10:PL.5b.

> Space from field Poly2 to related COMP

Source: 16_Poly2_42.csv, CSV record 10.

Published figure: 0.1 | 0.3 | 0.3 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: MV special-process exclusions
remain unconfirmed: OTP_MK, YMTP_MK, MVSD, MVPSD, SramCore.

- Output: PL.5b_LV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:126.

- Output: PL.5b_MV. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:132.

Reading detail: rule_decks/poly2.rb:126: PL.5b_LV

Case mv_scope_unconfirmed (not_coded): The 5/6 V part is not confirmed for
geometry marked by OTP_MK, YMTP_MK, MVSD, MVPSD, SramCore. The MV source
excludes these inputs, and the initial reading does not settle whether
another rule covers each excluded case. The listed MV output establishes
coverage only of its selected inputs.

Layers involved: COMP (22/0), Dualgate (55/0), MVPSD (11/39), MVSD
(210/0), OTP_MK (173/5), Poly2 (30/0), SramCore (108/5), V5_XTOR (112/1),
YMTP_MK (86/17).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: The PL.5b_MV source block runs with decks=all,-density
under variant D. The MV inputs use Dualgate (55/0); V5_XTOR (112/1)
distinguishes 5 V from 6 V gates where the figures differ.

#### PL.6

Entry: 16_Poly2_42.csv:11:PL.6.

> 90 deg bends on the COMP are not allowed

Source: 16_Poly2_42.csv, CSV record 11.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: a bend whose corner lies within 0.1
um of the COMP edge isn't flagged: the check needs the 0.2 um square
around the corner wholly inside the COMP

- Output: PL.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/poly2.rb:142.

Reading detail: rule_decks/poly2.rb:142: PL.6

Case remaining_geometry (not_coded): Poly2 bends on COMP within 0.1 um of
the COMP edge

Layers involved: COMP (22/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### NP.3a

Entry: 17_Nplus_44.csv:5:NP.3a.

> Space to PCOMP for PCOMP: (1) Inside Nwell (2) Outside LVPWELL but
> inside DNWELL

Source: 17_Nplus_44.csv, CSV record 5.

Published figure: 0.16 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Nplus that touches a butted NCOMP
is left out of NP.3a-c entirely (np3_nplus =
nplus.not_interacting(ncomp_butted)), so its space to any other PCOMP
isn't checked

- Output: NP.3a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:59.

Reading detail: rule_decks/nplus.rb:59: NP.3a

Case remaining_geometry (not_coded): Nplus of a butted junction: its space
to other PCOMP in an Nwell

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Nwell (21/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### NP.3c.I

Entry: 17_Nplus_44.csv:7:NP.3c.I.

> Space to PCOMP: For Outside DNWELL: I\) For PCOMP space to Nwell <
> 0.43μm II\) For PCOMP space to Nwell >= 0.43μm

Source: 17_Nplus_44.csv, CSV record 7, NP.3c.I.

Published figure: 0.16 0.08 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Nplus that touches a butted NCOMP
is left out of NP.3a-c entirely (np3_nplus =
nplus.not_interacting(ncomp_butted)), so its space to any other PCOMP
isn't checked

- Output: NP.3ci. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:89.

Reading detail: rule_decks/nplus.rb:89: NP.3ci

Case remaining_geometry (not_coded): Nplus of a butted junction: its space
to PCOMP near an Nwell

Layers involved: COMP (22/0), DNWELL (12/0), Nplus (32/0), Nwell (21/0),
Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### NP.3c.II

Entry: 17_Nplus_44.csv:7:NP.3c.II.

> Space to PCOMP: For Outside DNWELL: I\) For PCOMP space to Nwell <
> 0.43μm II\) For PCOMP space to Nwell >= 0.43μm

Source: 17_Nplus_44.csv, CSV record 7, NP.3c.II.

Published figure: 0.16 0.08 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Nplus that touches a butted NCOMP
is left out of NP.3a-c entirely (np3_nplus =
nplus.not_interacting(ncomp_butted)), so its space to any other PCOMP
isn't checked

- Output: NP.3cii. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:99.

Reading detail: rule_decks/nplus.rb:99: NP.3cii

Case remaining_geometry (not_coded): Nplus of a butted junction: its space
to substrate PCOMP

Layers involved: COMP (22/0), DNWELL (12/0), Nplus (32/0), Nwell (21/0),
Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### NP.5d.I

Entry: 17_Nplus_44.csv:15:NP.5d.I.

> Extension beyond COMP: For Outside DNWELL, inside Nwell: I\) For Nwell
> overlap of Nplus < 0.43μm II\) For Nwell overlap of Nplus >= 0.43μm

Source: 17_Nplus_44.csv, CSV record 15, NP.5d.I.

Published figure: 0.16 0.02 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: keyed on the NCOMP edge lying
within 0.429 um of the Nwell edge, not on the Nplus as the rule is: an
n-tap COMP 0.43-0.59 um inside the Nwell whose Nplus comes within 0.43 um
of the Nwell edge is held only to NP.5d.II's 0.02

- Output: NP.5di. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:186.

Reading detail: rule_decks/nplus.rb:186: NP.5di

Case remaining_geometry (not_coded): n-tap Nplus extension of 0.02-0.16 um
that brings the Nplus within 0.43 um of the Nwell edge while the COMP is
0.43 um or more inside

Layers involved: COMP (22/0), DNWELL (12/0), Nplus (32/0), Nwell (21/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Read literally the manual's condition makes extensions
between (COMP depth - 0.43) and 0.16 illegal and smaller ones legal; the
deck's COMP-keyed reading may be the intent.

Upstream findings: gf180-nplus-case.

#### NP.10

Entry: 17_Nplus_44.csv:21:NP.10.

> Overlap of unsalicided COMP

Source: 17_Nplus_44.csv, CSV record 21.

Published figure: 0.18 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: unsalicided COMP partly outside the
Nplus isn't flagged (no not_outside term, unlike NP.9)

- Output: NP.10. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/nplus.rb:244.

Reading detail: rule_decks/nplus.rb:244: NP.10

Case remaining_geometry (not_coded): unsalicided COMP partly outside the
Nplus isn't flagged (no not_outside term, unlike NP.9)

Layers involved: COMP (22/0), Nplus (32/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### PP.3a

Entry: 18_Pplus_48.csv:5:PP.3a.

> Space to NCOMP for NCOMP (1) inside LVPWELL (2) outside NWELL and DNWELL

Source: 18_Pplus_48.csv, CSV record 5.

Published figure: 0.16 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Pplus that touches a butted PCOMP
is left out of PP.3a-c entirely (pp3_pplus =
pplus.not_interacting(pcomp_butted))

- Output: PP.3a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:58.

Reading detail: rule_decks/pplus.rb:58: PP.3a

Case remaining_geometry (not_coded): Pplus of a butted junction: its space
to NCOMP outside Nwell

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nplus
(32/0), Nwell (21/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### PP.3c.I

Entry: 18_Pplus_48.csv:7:PP.3c.I.

> Space to NCOMP: For Outside DNWELL, inside Nwell: I\) NWELL Overlap of
> NCOMP >= 0.43μm II\) NWELL Overlap of NCOMP < 0.43μm

Source: 18_Pplus_48.csv, CSV record 7, PP.3c.I.

Published figure: 0.08 0.16 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Pplus that touches a butted PCOMP
is left out of PP.3a-c entirely (pp3_pplus =
pplus.not_interacting(pcomp_butted))

- Output: PP.3ci. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:87.

Reading detail: rule_decks/pplus.rb:87: PP.3ci

Case remaining_geometry (not_coded): Pplus of a butted junction: its space
to n-taps

Layers involved: COMP (22/0), DNWELL (12/0), Nplus (32/0), Nwell (21/0),
Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### PP.3c.II

Entry: 18_Pplus_48.csv:7:PP.3c.II.

> Space to NCOMP: For Outside DNWELL, inside Nwell: I\) NWELL Overlap of
> NCOMP >= 0.43μm II\) NWELL Overlap of NCOMP < 0.43μm

Source: 18_Pplus_48.csv, CSV record 7, PP.3c.II.

Published figure: 0.08 0.16 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Pplus that touches a butted PCOMP
is left out of PP.3a-c entirely (pp3_pplus =
pplus.not_interacting(pcomp_butted)); and Pplus lying wholly outside the
Nwell isn't measured against NCOMP inside it (PP.3c clips the Pplus to the
Nwell, PP.3a takes only NCOMP outside it; a Pplus crossing the edge is
caught through its clipped edge)

- Output: PP.3cii. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:97.

Reading detail: rule_decks/pplus.rb:97: PP.3cii

Case remaining_geometry (not_coded): Pplus wholly outside the Nwell within
0.16 um of an n-tap 0.12-0.16 um inside it; Pplus of a butted junction

Layers involved: COMP (22/0), DNWELL (12/0), Nplus (32/0), Nwell (21/0),
Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### PP.5d.II

Entry: 18_Pplus_48.csv:15:PP.5d.II.

> Extension beyond COMP: For Outside DNWELL I\) For Pplus to NWELL space
> >= 0.43μm for Pfield or LVPWELL tap II\) For Pplus to NWELL space <
> 0.43μm for Pfield or LVPWELL tap

Source: 18_Pplus_48.csv, CSV record 15, PP.5d.II.

Published figure: 0.02 0.16 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: keyed on the PCOMP edge lying
within 0.429 um of the Nwell, not on the Pplus as the rule is: a tap COMP
0.43-0.59 um from the Nwell whose Pplus comes within 0.43 um of it is held
only to PP.5d.I's 0.02

- Output: PP.5dii. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:196.

Reading detail: rule_decks/pplus.rb:196: PP.5dii

Case remaining_geometry (not_coded): substrate-tap Pplus extension of
0.02-0.16 um that brings the Pplus within 0.43 um of an Nwell while the
COMP is 0.43 um or more away

Layers involved: COMP (22/0), DNWELL (12/0), LVPWELL (204/0), Nwell
(21/0), Pplus (31/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: gf180-pplus-case.

#### PP.10

Entry: 18_Pplus_48.csv:21:PP.10.

> Overlap of unsalicided COMP

Source: 18_Pplus_48.csv, CSV record 21.

Published figure: 0.18 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: unsalicided COMP partly outside the
Pplus isn't flagged

- Output: PP.10. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pplus.rb:242.

Reading detail: rule_decks/pplus.rb:242: PP.10

Case remaining_geometry (not_coded): unsalicided COMP partly outside the
Pplus isn't flagged

Layers involved: COMP (22/0), Pplus (31/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### SB.5a

Entry: 19_SAB_52.csv:7:SB.5a.

> Space from salicide block to unrelated Poly2 on field

Source: 19_SAB_52.csv, CSV record 7.

Published figure: 0.3 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: Poly2 (field pieces) that overlaps
any SAB is left out as 'related', so a SAB's space to another resistor's
Poly2 (e.g. its head, beyond its own SAB) isn't checked

- Output: SB.5a. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:66.

Reading detail: rule_decks/sab.rb:66: SB.5a

Case remaining_geometry (not_coded): a resistor's SAB within 0.3 um of a
neighbouring resistor's Poly2 (end-to-end resistors); PRES.4 and HRES.5
leave such Poly2 out too

Layers involved: Poly2 (30/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### SB.7

Entry: 19_SAB_52.csv:10:SB.7.

> COMP extension beyond related salicide block

Source: 19_SAB_52.csv, CSV record 10.

Published figure: 0.22 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: .polygons() without enlargement
drops zero-distance errors

- Output: SB.7. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:85.

Reading detail: rule_decks/sab.rb:85: SB.7

Case remaining_geometry (not_coded): .polygons() without enlargement drops
zero-distance errors

Layers involved: COMP (22/0), SAB (49/0).

Scope: SAB on COMP.

#### SB.9

Entry: 19_SAB_52.csv:12:SB.9.

> Salicide block extension beyond unsalicided Poly2

Source: 19_SAB_52.csv, CSV record 12.

Published figure: 0.22 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: SB.9's output goes through
.polygons() without enlargement, which drops the zero-distance case (SAB
edge on the Poly2 edge); and a SAB narrower than the Poly2 (negative
extension) isn't reported by an enclosure check. PRES.6 and HRES.9 (0.28)
catch the zero case

- Output: HRES.9. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:109.

- Output: PRES.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:73.

- Output: SB.9. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:97.

Reading detail: rule_decks/sab.rb:97: SB.9

Reading detail: rule_decks/pres.rb:73: PRES.6

Reading detail: rule_decks/hres.rb:109: HRES.9

Case remaining_geometry (not_coded): a SAB narrower than a PRES's Poly2
(on either side) or than an HRES's (on both sides)

Layers involved: Poly2 (30/0), Resistor (62/0), SAB (49/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Upstream findings: gf180-zero-distance.

#### SB.11

Entry: 19_SAB_52.csv:14:SB.11.

> Overlap with COMP

Source: 19_SAB_52.csv, CSV record 14.

Published figure: 0.22 um.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: partial. Its limits: .polygons() drops zero-distance
errors

- Output: SB.11. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/sab.rb:109.

Reading detail: rule_decks/sab.rb:109: SB.11

Case remaining_geometry (not_coded): .polygons() drops zero-distance
errors

Layers involved: COMP (22/0), SAB (49/0).

Scope: SAB on COMP.

#### CO.2b

Entry: 21_Contact_56.csv:5:CO.2b.

> Space in 4x4 or larger contact array

Source: 21_Contact_56.csv, CSV record 5.

Published figure: 0.28 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: clusters (contacts merged at <=
0.32 um) at least 1.5 um in both extents with 16 or more contacts are
checked; a cluster with any part narrower than 1.5 um over 1.5 um or more
of length is skipped whole, so a 4x4 block joined to a 1-3 wide row isn't
checked

- Output: CO.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/contact.rb:55.

Reading detail: rule_decks/contact.rb:55: CO.2b

Case remaining_geometry (not_coded): a 4x4 contact block joined to a
narrow row of contacts at array pitch

Layers involved: Contact (33/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### Vn.2b

Entry: 23_Vian_59.csv:5:Vn.2b.

> Vian Space in 4x4 or larger Vian array

Source: 23_Vian_59.csv, CSV record 5.

Published figure: 0.36 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: clusters (vias merged at <= 0.4 um)
at least 1.86 um in both extents with 16 or more vias are checked; a
cluster with any part narrower than 1.86 um over 1.86 um or more of length
is skipped whole, so a 4x4 block joined to a 1-3 wide row isn't checked;
spaces are measured only between vias that project on each other by 0.26
or more, not diagonally

- Output: V1.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:49.

- Output: V2.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:49.

- Output: V3.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:49.

- Output: V4.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/via.rb:49.

Reading detail: rule_decks/via.rb:49: V1.2b .. V4.2b

Case remaining_geometry (not_coded): a 4x4 via block joined to a narrow
row; diagonal spaces in staggered arrays

Layers involved: Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: MIMTM.9's 0.5 is stricter for the Via4 sea on a MIM top
plate.

#### MT.2b

Entry: 24_MetalTop_61.csv:5:MT.2b.

> Space between wide (length & width > 10um) MetalTop

Source: 24_MetalTop_61.csv, CSV record 5.

Published figure: 0.50/0.60* um.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: 'wide' is a Metal5 polygon every
edge of which is 10.005 um or longer; a wide plate with any shorter edge
(a stub, a jog, a notch) isn't wide, so space to it is held only to
MT.2a's 0.46

- Output: MT.2b. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/metaltop.rb:77.

Reading detail: rule_decks/metaltop.rb:77: MT.2b

Case remaining_geometry (not_coded): space 0.46-0.60 um to a Metal5 plate
over 10x10 um that has any edge under 10 um

Layers involved: Metal5 (81/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: Mn.2b's shrink-and-grow finds wide parts properly; MT.2b
doesn't. The code comment says 'Metal2'.

Upstream findings: gf180-top-wide.

#### PRES.4

Entry: 33_ANALOG_DEVICE1_80.csv:5:PRES.4.

> Minimum space from Poly2 resistor to unrelated Poly2

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 5.

Published figure: 0.6 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: 'unrelated Poly2' is taken as Poly2
not touching any SAB, so the space to an HRES's Poly2, or to a dummy Poly2
under SAB, isn't measured (PRES.2 covers PRES to PRES at 0.4; else only
PL.3a's 0.24)

- Output: PRES.4. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:57.

Reading detail: rule_decks/pres.rb:57: PRES.4

Case remaining_geometry (not_coded): PRES within 0.6 um of an HRES or of
other SAB-covered Poly2

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### PRES.6

Entry: 33_ANALOG_DEVICE1_80.csv:7:PRES.6.

> Minimum salicide block overlap of Poly2 resistor in width direction

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 7.

Published figure: 0.28 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: a SAB narrower than the Poly2 (its
long edge inside the Poly2) isn't reported: an enclosure check doesn't
report the inner shape sticking out, and unlike HRES.9 there is no term
for it (SB.9 neither; SB.10 only if the overhang is under 0.22)

- Output: PRES.6. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/pres.rb:73.

Reading detail: rule_decks/pres.rb:73: PRES.6

Case remaining_geometry (not_coded): SAB narrower than a PRES's Poly2

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### HRES.5

Entry: 33_ANALOG_DEVICE3_84.csv:6:HRES.5.

> Minimum RESISTOR space to unrelated Poly2

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 6.

Published figure: 0.3 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: 'unrelated Poly2' is Poly2 not
touching any SAB, so another resistor's Poly2 (a PRES) or a dummy under
SAB isn't measured; and an unrelated Poly2 overlapping the RESISTOR layer
isn't flagged (a separation check)

- Output: HRES.5. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:66.

Reading detail: rule_decks/hres.rb:66: HRES.5

Case remaining_geometry (not_coded): RESISTOR within 0.3 um of (or over) a
PRES or other SAB-covered Poly2; unrelated Poly2 inside RESISTOR

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

#### HRES.9

Entry: 33_ANALOG_DEVICE3_84.csv:10:HRES.9.

> Minimum salicide block overlap of Poly2 resistor in width direction

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 10.

Published figure: 0.28 um.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: catches a SAB short of the Poly2 on
one side (a SAB end edge inside the Poly2 that touches outside-SAB at one
end only) but not a SAB narrower than the Poly2 on both sides

- Output: HRES.9. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/hres.rb:109.

Reading detail: rule_decks/hres.rb:109: HRES.9

Case remaining_geometry (not_coded): SAB narrower than an HRES's Poly2 on
both sides

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

#### MIMTM.10a

Entry: 35_MIM2_88.csv:12:MIMTM.10a.

> (a) There cannot be any “Vian-2” touching MIM bottom plate “Metaln-1”
> (b) MIM bottom plate “Metaln-1” can only be connected through the higher
> Via (“Vian-1”).

Source: 35_MIM2_88.csv, CSV record 12, MIMTM.10a.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: only Via3 under the FuseTop
footprint is flagged (Via3 AND Metal4 AND FuseTop); a Via3 under the
bottom plate's margin beyond the top plate, or under the plate's Metal4
elsewhere, isn't

- Output: MIMTM.10. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:123.

Reading detail: rule_decks/mim_b.rb:123: MIMTM.10

Case remaining_geometry (not_coded): Via3 under the Metal4 bottom plate
outside the FuseTop footprint

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via3 (40/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

#### MIMTM.10b

Entry: 35_MIM2_88.csv:12:MIMTM.10b.

> (a) There cannot be any “Vian-2” touching MIM bottom plate “Metaln-1”
> (b) MIM bottom plate “Metaln-1” can only be connected through the higher
> Via (“Vian-1”).

Source: 35_MIM2_88.csv, CSV record 12, MIMTM.10b.

Evidence: source reading, medium confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: partial. Its limits: only Via3 under the FuseTop
footprint is flagged (Via3 AND Metal4 AND FuseTop); a Via3 under the
bottom plate's margin beyond the top plate, or under the plate's Metal4
elsewhere, isn't

- Output: MIMTM.10. Source:
gf180mcuD/libs.tech/klayout/tech/drc/rule_decks/mim_b.rb:123.

Reading detail: rule_decks/mim_b.rb:123: MIMTM.10

Case remaining_geometry (not_coded): the bottom plate reached by Via3
outside the FuseTop footprint

Layers involved: CAP_MK (117/5), FuseTop (75/0), Metal4 (46/0), Metal5
(81/0), Via3 (40/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: One output for (a) and (b).

## none

### not_geometric

#### PL.10

Entry: 16_Poly2_42.csv:15:PL.10.

> Maximum Poly2 current density

Source: 16_Poly2_42.csv, CSV record 15.

Published figure: 1mA/um | 1mA/um | 1mA/um .

Published flags: *.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (electrical)

Case operating_data (not_geometric): not coded (current density)

Layers involved: Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### PRES.8

Entry: 33_ANALOG_DEVICE1_80.csv:9:PRES.8.

> Maximum current density of Poly2 resistor (mA/um)

Source: 33_ANALOG_DEVICE1_80.csv, CSV record 9.

Published figure: 1 .

Published flags: *.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (electrical)

Case operating_data (not_geometric): not coded (current density)

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### LRES.8

Entry: 33_ANALOG_DEVICE2_82.csv:9:LRES.8.

> Maximum current density of Poly2 resistor (mA/m)

Source: 33_ANALOG_DEVICE2_82.csv, CSV record 9.

Published figure: 1 .

Published flags: *.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none. Its limits: not coded

Case operating_data (not_geometric): not coded

Layers involved: Nplus (32/0), Poly2 (30/0), RES_MK (110/5), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__npolyf_u.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

Upstream findings: gf180-manual-lres-unit.

#### HRES.11

Entry: 33_ANALOG_DEVICE3_84.csv:12:HRES.11.

> Maximum current density of Poly2 resistor (mA/um)

Source: 33_ANALOG_DEVICE3_84.csv, CSV record 12.

Published figure: 1 .

Published flags: *.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (electrical)

Case operating_data (not_geometric): not coded (current density)

Layers involved: Poly2 (30/0), Pplus (31/0), RES_MK (110/5), Resistor
(62/0), SAB (49/0).

Device classes involved: gf180mcu_fd_pr__ppolyf_u_1k,
gf180mcu_fd_pr__ppolyf_u_2k, gf180mcu_fd_pr__ppolyf_u_1k_6p0,
gf180mcu_fd_pr__ppolyf_u_2k_6p0, gf180mcu_fd_pr__ppolyf_u_3k.

Scope: High-sheet-resistance poly classes listed in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv; the 3.3 V
class is not a prerequisite.

Interpretation: on GF's 'Rules not coded' list (drm_16)

### whole_chip

#### PL.8

Entry: 16_Poly2_42.csv:13:PL.8.

> Poly2 coverage over the entire die shall be >= 14% Dummy poly2 lines
> must be added to meet the minimum poly2 density requirement.

Source: 16_Poly2_42.csv, CSV record 13.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none. Its limits: in density.rb, which
decks=all,-density leaves off

Case chip_context (whole_chip): in density.rb, which decks=all,-density
leaves off

Layers involved: Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### Mn.4

Entry: 22_Metaln_58.csv:7:Mn.4.

> Metaln coverage over the entire die shall be >30% (Refer to section 13.0
> for Dummy Metal fill guidelines. Customer needs to ensure enough dummy
> metal to satisfy Metaln coverage)

Source: 22_Metaln_58.csv, CSV record 7.

Published flags: guideline.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none. Its limits: in density.rb, which
decks=all,-density leaves off

Case chip_context (whole_chip): in density.rb, which decks=all,-density
leaves off

Layers involved: Metal1 (34/0), Metal2 (36/0), Metal3 (42/0), Metal4
(46/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

#### MT.3

Entry: 24_MetalTop_61.csv:6:MT.3.

> MetalTop coverage over the entire die shall be >30% (Refer to section
> 10.3 for Dummy Metal-fill guidelines. Customer needs to ensure enough
> dummy metal to satisfy Metaln coverage)

Source: 24_MetalTop_61.csv, CSV record 6.

Published flags: guideline.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none. Its limits: in density.rb, which
decks=all,-density leaves off

Case chip_context (whole_chip): in density.rb, which decks=all,-density
leaves off

Layers involved: Metal5 (81/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

### flagged

#### PL.3b

Entry: 16_Poly2_42.csv:7:PL.3b.

> Poly2 Space on COMP for low active sheet resistivity (guideline)

Source: 16_Poly2_42.csv, CSV record 7.

Published figure: 0.26 | 0.4 | 0.4 um.

Published flags: *, guideline.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (guideline)

Case published_guidance (flagged): not coded (guideline) Published flags:
*, guideline.

Layers involved: COMP (22/0), Poly2 (30/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### CO.6.III

Entry: 21_Contact_56.csv:10:CO.6.III.

> Metal1 overlap of contact I\) Metal1 (< 0.34μm) end-of-line overlap (1)
> II\) If Metal1 overlaps contact by < 0.04μm on one side, adjacent metal1
> edges overlap III\) Minimum Metal1 overlap of contact on all sides for
> minimum contact resistance variation* (guideline)

Source: 21_Contact_56.csv, CSV record 10, CO.6.III.

Published figure: 0.005 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (guideline; contact.rb:188
says so)

Case published_guidance (flagged): not coded (guideline) Published flags:
guideline.

Layers involved: Contact (33/0), Metal1 (34/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### Vn.3.iii

Entry: 23_Vian_59.csv:6:Vn.3.iii.

> Metaln (where n=1 to 5) overlap of Vian i. Metaln (< 0.34μm) end-of-line
> overlap (1) ii. If Metaln overlap Vian by < 0.04μm on one side, adjacent
> Metaln edges overlap iii. Minimum Metaln overlap of Vian on all sides
> for minimum Vian resistance variation (guideline)*

Source: 23_Vian_59.csv, CSV record 6, Vn.3.iii.

Published figure: 0.00 (n = 1) 0.01 (2 <= n <= 5) 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (guideline)

Case published_guidance (flagged): not coded (guideline) Published flags:
guideline.

Layers involved: Metal1 (34/0), Metal2 (36/0), Metal3 (42/0), Metal4
(46/0), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### Vn.4.iii

Entry: 23_Vian_59.csv:7:Vn.4.iii.

> Metal [n+1] overlap of Vian i. Metal [n+1] (< 0.34μm) end-of-line
> overlap1 ii. If Metal [n+1] overlap Vian by < 0.04μm on one side,
> adjacent Metal [n+1] edges overlap iii. Minimum Metal[n+1] overlap of
> Vian on all sides for minimum Vian resistance variation (guideline)*

Source: 23_Vian_59.csv, CSV record 7, Vn.4.iii.

Published figure: 0.01 0.06 0.06 0.12 um.

Published flags: guideline.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (guideline)

Case published_guidance (flagged): not coded (guideline) Published flags:
guideline.

Layers involved: Metal2 (36/0), Metal3 (42/0), Metal4 (46/0), Metal5
(81/0), Via1 (35/0), Via2 (38/0), Via3 (40/0), Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### Guideline

Entry: 35_MIM2_88.csv:15:G.MIMTM.

> There cannot be any sensitive matching analog circuitry underneath MIM.

Source: 35_MIM2_88.csv, CSV record 15, Guideline.

Published flags: guideline.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (guideline)

Case published_guidance (flagged): not coded (guideline: no sensitive
matched circuitry under a MIM) Published flags: guideline.

Layers involved: CAP_MK (117/5), FuseTop (75/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16) The source table
labels this row Guideline; the reading calls it G.MIMTM.

#### DE.1

Entry: 39_Dummy_layers_104.csv:2:DE.1.

> Dummy COMP exclude and dummy poly/metal exclude layers shall be drawn
> only if necessary (for example for certain critical RF circuit area
> where RF coupling is critical). Other wise in normal analog and digital
> active circuits, the presence of “dummy COMP” Around it rather maintains
> the better Ioff performance of the transistors and junctions.

Source: 39_Dummy_layers_104.csv, CSV record 2.

Published flags: *.

Evidence: source reading, high confidence; followed up. No rule fixtures
confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (guideline)

Case published_guidance (flagged): not coded (guideline) Published flags:
*.

Layers involved: COMP (22/0), NDMY (111/5), PMNDMY (152/5).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

### other_check

#### NW.7

Entry: 13_Nwell31.csv:11:NW.7.

> If Nwell is used as resistor, it must be covered by RES_MK (for LVS
> purpose). Width of the resistor determined by Nwell width. Length by
> COMP to COMP space. RES_MK length shall be coincide with resistor length
> (Touching COMP each side) and width covering the width of Nwell)"

Source: 13_Nwell31.csv, CSV record 11.

Published flags: *.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (LVS marking)

Case connectivity (other_check): not coded (LVS marking)

Layers involved: COMP (22/0), Nwell (21/0), RES_MK (110/5).

Device classes involved: nwell.

Scope: The resistor model is named nwell in
analog/model_parameters/LV/tables_clear/25_Resistor_Models.csv and
sm141064.spice.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### DF.15a

Entry: 14_COMP33_1.csv:26:DF.15a.

> NCOMP inside DNWELL and Dualgate, but outside LVPWELL i.e. [(NCOMP AND
> DNWELL AND Dualgate) AND (NOT LVPWELL)] can only be connected to 5V/6V
> VDD."

Source: 14_COMP33_1.csv, CSV record 26.

Published flags: *.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none. Its limits: not coded

Case connectivity (other_check): not coded

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), LVPWELL
(204/0), Nplus (32/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### DF.15b

Entry: 14_COMP33_1.csv:27:DF.15b.

> NCOMP inside DNWELL but outside Dualgate and LVPWELL i.e.[(NCOMP AND
> DNWELL) AND (NOT Dualgate) AND ( NOT LVPWELL) can only be connected to
> 3.3V VDD.

Source: 14_COMP33_1.csv, CSV record 27.

Published flags: *.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none. Its limits: not coded

Case connectivity (other_check): not coded

Layers involved: COMP (22/0), DNWELL (12/0), Dualgate (55/0), LVPWELL
(204/0), Nplus (32/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### MIMTM.12

Entry: 35_MIM2_88.csv:14:MIMTM.12.

> For MIM need to identify its' length and width, use MIM_L_MK to mark MIM
> capacitor's length

Source: 35_MIM2_88.csv, CSV record 14.

Published flags: *.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none. Its limits: not coded (LVS)

Case connectivity (other_check): not coded (LVS)

Layers involved: CAP_MK (117/5), FuseTop (75/0), MIM_L_MK (117/10), Metal4
(46/0), Metal5 (81/0), Via4 (41/0).

Device classes involved: gf180mcu_fd_pr__cap_mim_2f0fF.

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

### not_coded

#### DF.1b

Entry: 14_COMP33_1.csv:4:DF.1b.

> Min. COMP Width as a resistor with low sheet resistivity

Source: 14_COMP33_1.csv, CSV record 4.

Published figure: 0.3 | 0.3 um.

Published flags: *.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none. Its limits: not coded

Case remaining_geometry (not_coded): not coded

Layers involved: COMP (22/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

#### Vn.5

Entry: 23_Vian_59.csv:8:Vn.5.

> Vian stack (2) over contact is permitted

Source: 23_Vian_59.csv, CSV record 8.

Published flags: *.

Evidence: source reading, high confidence; not followed up. No rule
fixtures confirm this verdict.

Deck klayout_drc: none.

Case remaining_geometry (not_coded): The configured decks do not code this
requirement.

Layers involved: Contact (33/0), Via1 (35/0), Via2 (38/0), Via3 (40/0),
Via4 (41/0).

Scope: Read the quoted rule for feature alternatives and exceptions.

Interpretation: on GF's 'Rules not coded' list (drm_16)

## not_applicable

No entries.

## Not yet read

No unread entries are inventoried here. This does not claim that every
table or prose rule has been read.
