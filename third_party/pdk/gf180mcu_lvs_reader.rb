# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

# Reads the CDL $input with GF180MCU's LVS reader of the schematic, the
# deck's SubcircuitModelsReader of $classes (custom_classes.lvs), and
# prints each device as "<name>|<W>|<L>", its name empty where it has
# none, for gf180mcu_lvs_reader_test.py. A netlist that the reader refuses
# fails the run.
load $classes
netlist = RBA::Netlist.new
netlist.read($input, RBA::NetlistSpiceReader.new(SubcircuitModelsReader.new))
netlist.each_circuit do |circuit|
  circuit.each_device do |device|
    puts "#{device.name}|#{device.parameter('W')}|#{device.parameter('L')}"
  end
end
