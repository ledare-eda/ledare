<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: GPL-3.0-only
-->

# Stale results

A workaround for a Bazel bug, which the pools' rules use: their results'
directories keep the results of requests that are no longer planned
([stale_results.bzl](stale_results.bzl) says why and how to remove it).
