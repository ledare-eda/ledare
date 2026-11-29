# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Local external-repository fixture with generated `.proto` sources (both
unprefixed and `strip_import_prefix`) for testing `_parameters_view`'s
cross-repository proto import path derivation."""

def _ext_proto_fixture_impl(rctx):
    rctx.file("BUILD.bazel", "")
    rctx.file(
        "fixture/BUILD.bazel",
        """load("@protobuf//bazel:proto_library.bzl", "proto_library")
load("@protobuf//bazel:py_proto_library.bzl", "py_proto_library")

genrule(
    name = "gen_proto",
    outs = ["generated.proto"],
    cmd = '''cat > "$@" <<'EOF'
edition = "2023";

package ext_fixture;

// Generated external configuration message.
message ExtConfig {
  // Generated external multiplier field.
  int32 gain = 1;
}
EOF
''',
)

proto_library(
    name = "generated_proto",
    srcs = [":gen_proto"],
    visibility = ["//visibility:public"],
)

py_proto_library(
    name = "generated_py_pb2",
    visibility = ["//visibility:public"],
    deps = [":generated_proto"],
)
""",
    )
    rctx.file(
        "prefixed/BUILD.bazel",
        """load("@protobuf//bazel:proto_library.bzl", "proto_library")
load("@protobuf//bazel:py_proto_library.bzl", "py_proto_library")

genrule(
    name = "gen_stripped_proto",
    outs = ["stripped.proto"],
    cmd = '''cat > "$@" <<'EOF'
edition = "2023";

package ext_stripped;

// Stripped-prefix external message.
message StrippedConfig {
  // Stripped-prefix external enable bit.
  bool enabled = 1;
}
EOF
''',
)

proto_library(
    name = "stripped_proto",
    srcs = [":gen_stripped_proto"],
    strip_import_prefix = "/prefixed",
    visibility = ["//visibility:public"],
)

py_proto_library(
    name = "stripped_py_pb2",
    visibility = ["//visibility:public"],
    deps = [":stripped_proto"],
)
""",
    )

ext_proto_fixture = repository_rule(
    implementation = _ext_proto_fixture_impl,
    local = True,
)
