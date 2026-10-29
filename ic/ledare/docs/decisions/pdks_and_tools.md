# Ledare design decisions: PDKs and tools

Which PDKs, where they come from and how they are checked, what their
corners mean, how the EDA tools are built and run, and type checking of
scratch code.

Its sections are by topic: a change reads the one for it, and any entry
elsewhere whose title governs it (AGENTS.md, "Before changing Ledare").
Entries refer to others by title, in this directory or in
[../decisions.md](../decisions.md), which holds the decisions that apply
across Ledare. See "Recording decisions" in AGENTS.md before adding one.

## PDKs

**Devices by role.** Blocks ask the PDK for a device class (`core`,
`thick_oxide`, ...; `pdk.device_class`) instead of naming its cells, so
that one generator serves every PDK. Escape hatch: a block may use a
PDK-specific cell by name, and then supports only that PDK.

**PDK selection per target, not a global flag.** A block supports the PDKs
that its parameter files are keyed by (`ledare_block`'s `parameters_files`),
and each has targets of its own, so one `bazel test //...` checks every
supported PDK and caches each one's results independently.
*Rejected:* a global PDK flag (a build would check one PDK only).

**SKY130 and GF180MCU from the start.** Two PDKs keep the framework honest.
GF180MCU uses the same tools but differs in voltages, metal stacks and model
library structure, which exposes hidden assumptions.

**Corners vary MOSFETs only; the resistors' and capacitors' corners are a
dimension of conditions of their own, named alike on every PDK, as SKY130
pairs them.** The standard corners ("tt", "ff", "ss", "fs", "sf") mean the
same on every PDK: MOSFET process corners, with resistors and capacitors
typical. The passive corners ("tt", "ll", "hh", "hl", "lh") are two letters,
the resistance's and then the capacitance's, h for high, l for low and t
for typical ("hl": high resistance, low capacitance), and vary the
resistors and capacitors alone. A condition takes one of each
(ic/ledare/spec/conditions.py, `corners()` and `passive_corners()`), and
one that names no passive corner has typical resistors and capacitors.
The descriptor gives each MOSFET corner its sections, then each of its
passive corners' (`Corner.passive_corners`), which a deck includes in
that order, so that each PDK's corners come from its models' own sections:
SKY130's library has a section of each MOSFET corner with each passive
corner ("ff_hl", and "ff" with typical passives, "hl" with typical MOSFETs),
and none of either alone, so each passive corner of a MOSFET corner is
that section, and the MOSFET corner has no section of its own; GF180MCU's
gives its MOSFETs', its resistors' ("res_ss", "res_ff") and its MIM
capacitors' ("mimcap_ss", "mimcap_ff") corners apart, so a MOSFET corner
is its section, and each passive corner of it a resistors' section with a
capacitors', the same with every MOSFET corner. SKY130's passive corners
couple the two: each of its r+c/ files sets the resistors and the
capacitors together, with the metals' resistances and widths, "hh" taking
the metals' resistances 70 % of the way to their extreme (its met1 0.139 Ω
a square, against 0.125 typical and 0.145 in "hl") and "hl" all of the way;
its high-resistance poly resistors' spread is the same in both, but generic
poly, its contacts and the diffusion and well resistances differ. A deck at
a MOSFET corner and typical passives is the deck that the MOSFET corner
alone was, and a circuit without the PDK's resistors and capacitors
simulates at the typical passive corner whichever its condition names
(netlists_and_simulation.md, "A circuit without the PDK's resistors and
capacitors ..."). pdk_test.py checks that every descriptor has the MOSFET
corners and, with each, the passive corners that conditions.py names, and
conformance_test.py that a passive corner moves the resistor and the
capacitor as its letters say, the same to the bit at every MOSFET corner,
and leaves the MOSFETs as their corner has them, to the bit.
*Rejected:* tying passive corners to MOSFET corners (GF180MCU's "ff" would then
mean something different from SKY130's); resistors' corners alone, with
typical capacitors (SKY130's files can't express them: each r+c/ file sets
both, a second one would define every parameter twice, and a file of
Ledare's own would be a corner that the foundry doesn't define); the
resistors' and the capacitors' corners as two dimensions (SKY130 defines
five of their nine combinations); a list of passive corners beside the
MOSFET corners, each with the files that a deck adds to any MOSFET
corner's (SKY130's MOSFET corners would then be its files, not its
sections, with its `.param` lines in the descriptor, and every deck on
SKY130 would change, rerunning each of its simulations for the same
results); a passive corner with a MOSFET corner's sections chosen by
their names (SKY130's "<corner>_<passive corner>", as the Miller OTA's
passive sweep chose them: a rule of one PDK's naming).

**Mixed corners are named NMOS first.** "fs" is a fast NMOS with a slow PMOS
on every PDK. SKY130 names its corner sections the other way around, so its
descriptor maps "fs" to its "sf" section and vice versa.

**Every PDK passes a conformance suite.** The PDK and simulator pitfalls
recorded in this file and in netlists_and_simulation.md are fixed in
descriptors and the netlister, where blocks can't hit them.
`ic/ledare/pdk/conformance_test.py` guards against them coming back
(or appearing in a new PDK) by checking physical invariants through the whole
stack: fingers match parallel devices, mismatch scales with parallel devices,
mismatch is present and reproducible, corners order NMOS and PMOS currents as
named, and resistors and capacitors are typical at every corner and match the
descriptor's estimates; each passive corner moves the resistor and the
capacitor as its letters say, alike at every MOSFET corner, and leaves the
MOSFETs as they are, to the bit, which a circuit without the PDK's resistors
and capacitors relies on. Its first run found SKY130's reversed corner names.

**PDKs from ciel releases.** Pinned by open_pdks commit; the same files are used
by the simulator, DRC and LVS, the simulator's through Ledare's copies of the
model files, in which each section of a library is a file of its own
(netlists_and_simulation.md, "A deck includes each library section ...").
*Rejected:* gdsfactory's PDK pip packages (`sky130` depends on the proprietary
`gdsfactoryplus`; they would also be a second, separately versioned source of
PDK data).

**DRC, LVS and extraction depend on a PDK's files, not on Ledare's copies of
its models.** They read the PDK's decks and setup but no models, so their
tools and the DRC tests depend on `//ic/ledare/pdk:<pdk>_verification`, the
descriptor and the PDK's files, and `:<pdk>` adds the copies for what
simulates, so that a change to the copies reruns no block's DRC, LVS or
extraction, as it reran every one on both PDKs while `:<pdk>` held them
(!253). *Rejected:* one target with the copies (every change to them
reruns every layout's checks).

## Tools

**ngspice built from source by Bazel.** Hermetic, relocatable, and usable with
remote execution. Includes KLU and OSDI.

**netgen from a pinned conda package.** Fetched by Bazel, installed offline
by a pinned micromamba. No container runtime needed.
*Rejected:* Docker or rootless runc (needs user namespaces, large images);
building netgen from source (not needed yet; with Tcl built for Magic, it
would be a smaller job than Magic was).

**Magic built from source, without Tk.** Magic's releases fix things that
change Ledare's results: 8.3.679 corrected sidewall coupling, which open_pdks'
tech files had double with older Magic, and conda-forge was still at 8.3.678.
Building it also lets Ledare patch it. Ledare only runs Magic in batch mode
(`-dnull`), so it is built as `configure --without-tk --without-x` builds it:
Tcl only, no X11 libraries, and `magicdnull` as the interpreter. Tcl is built
from source too (`//tools/tcl`): the Bazel Central Registry has none, and the
conda package has no headers or stub library. As for ngspice, configure's
checks run against Bazel's toolchain (`rules_cc_autoconf`). Moving to 8.3.685
left DRC results, LVS netlists and resistor networks unchanged for every
block on both PDKs, and took 20 to 47 % off coupling capacitances: the
inverter's post-layout delay fell by 4 to 5 %, and the StrongARM's decision
time on GF180MCU from 1.04 to 0.93 ns.
*Rejected:* a version-bump PR to conda-forge's feedstock (a dependency on
someone merging it, for every release, and no way to patch); linking against
the conda environment's Tcl (it has no headers); building Tk and X11 (a GUI
Ledare doesn't use).

**The conda environment is relocated after installing, and is a Bazel input.**
Conda writes the install path, which differs per machine, into scripts and
binaries. The repository rule replaces it: scripts get an environment
variable the tool wrappers set, binaries a shorter, nonexistent placeholder,
padded with NULs to the string's length. netgen and Tcl take what they need
from environment variables instead (`CAD_ROOT`, `TCL_LIBRARY`), and netgen's
startup script is passed on
its command line (so netgen runs only with `-batch`, not reading commands from
stdin). The result is the same on every machine, so actions that use
the tools can run remotely and share a cache. The wrappers find the
environment in their runfiles.
*Rejected:* calling the tools by absolute path, with the environment outside
Bazel's inputs (no remote execution, no shared cache); baking the tools into a
remote worker image at a fixed path (an image to maintain, and local and
remote setups would differ); rewriting binaries to `/proc/self/fd/<n>`, a
directory descriptor the wrapper keeps open (breaks when a program closes
inherited descriptors).

**KLayout built from source by Bazel, without Qt.** For PDK DRC decks written
for KLayout (GF180MCU's signoff deck). The decks are Ruby, so the build embeds
a prebuilt relocatable Ruby (bazel-contrib/portable-ruby, as rules_ruby uses)
and runs decks with `strmrun`. Without Qt there is no `RBA::Application`, which
GF180MCU's deck asks for KLayout's version; a patch to the PDK skips that check.
See `tools/klayout/README.md`.
*Rejected:* the `klayout` pip package (built without Ruby, so it cannot run the
decks); conda packages (none on conda-forge; litex-hub's is 0.28.17 from 2024,
and the newest, 0.30.7 on a personal channel, is before the 0.30.9 that the
GF180MCU deck wants for parallel runs); klayout.org's `.deb` and `.rpm`
packages (need the host's Qt 5, Ruby and Python libraries); Nix or container
images (need Nix or a container runtime on the host); building Ruby from source
(its build bootstraps itself through a `miniruby`, which is a large Bazel port
for no gain over a pinned prebuilt release).

**Tools get the runfiles environment.** The wrappers of Magic, netgen and
KLayout find their files in the runfiles. Tests set `RUNFILES_DIR`, but
binaries run with `bazel run` (such as sweeps) don't pass it to their
subprocesses, so `eda.py` adds the runfiles variables to the tools'
environment.

**Tools run in UTC.** Magic reads a GDS cell's date in the local time zone
(with `mktime`) and writes it into the cell's `.ext` file, and Bazel doesn't
pass `TZ` to actions and tests, so the date came from the machine's
`/etc/localtime`. Netlists have no date, but LVS tests keep their `.ext`
files in their outputs, which would then differ between machines in
different time zones. `eda.py` sets `TZ=UTC` for Magic, netgen and KLayout,
as it sets the runfiles variables; the extraction test runs in three time
zones.
*Rejected:* `--action_env=TZ=UTC` and `--test_env=TZ=UTC` in `.bazelrc`
(every action's cache key changes, and `bazel run` binaries such as sweeps
don't get it); Magic's `gds datestamp` (it replaces the GDS's dates rather
than reading them the same everywhere, and covers only Magic); patching
Magic to read dates as UTC (`timegm`; a patch for what an environment
variable does).

**Linux only (for now).** netgen has no native macOS arm64 builds.

**Throwaway code can skip type checking.** Scratch code is for exploring and
is thrown away; type errors in it only slow that down. Targets tagged
`no-typecheck` skip ty on their own sources (their dependencies are still
checked), and `manual` keeps them out of `//...`; see AGENTS.md. A target
with a deliberate type error checks that the tag works.

## Deferred

* **Low-threshold devices.** The PDKs' descriptors have core and
  thick-oxide devices only, and rows draw core ones. SKY130's core PMOS
  threshold, 1.04 V at fs and -40 °C, keeps the outputs of the
  preamplifier's diode-connected loads below the StrongARM's input range
  there, whatever their size, so the preamplifier has no SKY130
  parameters; its low-threshold PMOS would need a device class, and rows
  that draw its marker layer (`lvtn`).
