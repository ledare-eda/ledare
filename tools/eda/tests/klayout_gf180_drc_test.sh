#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Runs the GF180MCU KLayout DRC deck on a clean and on a dirty layout.
set -eu
# Runfiles paths are relative to the starting directory.
abspath() { echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"; }
strmrun="$(abspath "$1")"
PDK_ROOT="$(cd "$(dirname "$2")" && pwd)"
deck="$PDK_ROOT/gf180mcuD/libs.tech/klayout/tech/drc/gf180mcu.drc"
cd "$TEST_TMPDIR"
cat > layouts.rb <<'RUBY'
# Metal1 (34/0) has a minimum width of 0.23um (M1.1). The deck wants a database
# unit of 1nm.
def write(path, width_nm)
  layout = RBA::Layout.new
  layout.dbu = 0.001
  top = layout.create_cell("TOP")
  top.shapes(layout.layer(34, 0)).insert(RBA::Box.new(0, 0, width_nm, 1000))
  layout.write(path)
end
write("clean.gds", 1000)
write("dirty.gds", 100)
RUBY
"$strmrun" layouts.rb
for layout in clean dirty; do
    # Only the metal1 rules: a lone rectangle fails the die-level density rules.
    "$strmrun" -v input="$layout.gds" -v report="$layout.lyrdb" -v variant=D \
        -v decks=metal1 "$deck" > "$layout.log" 2>&1 || { cat "$layout.log"; exit 1; }
done
grep -q "<item>" clean.lyrdb && { echo "Expected clean layout to pass DRC"; cat clean.lyrdb; exit 1; }
grep -q "<category>'M1.1'</category>" dirty.lyrdb || { echo "Expected dirty layout to fail M1.1"; cat dirty.lyrdb; exit 1; }
echo PASS
