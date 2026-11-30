# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

require "set"
require "rbconfig"
require "etc"

raise "wrong Ruby release" unless RUBY_VERSION == "3.4.11"
raise "RubyGems must be disabled" if defined?(Gem)
raise "standard library failed" unless Set[1, 1, 2].size == 2
raise "native extension failed" unless Etc.nprocessors > 0
raise "KLayout bindings failed" unless RBA::Layout.new.cells == 0
