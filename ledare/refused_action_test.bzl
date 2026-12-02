# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A test that an action of a target, built, is refused with the words that it
gives: the action as its rule declared it, run again by a build action of the
test's own, which records its exit code and its stderr, and the test, which
reads them. For a refusal that the build makes when it runs an action, not
when it analyses the target, which a `fails_to_build_test` can't hold, as an
analysis test can't run an action."""

load(":internal.bzl", "INTERNAL")

visibility(INTERNAL)

_ActionsInfo = provider(
    doc = "The actions that a target declared, as an aspect sees them.",
    fields = {"actions": "A list of structs of `mnemonic`, `argv`, `inputs` and `outputs`."},
)

def _actions_impl(target, _ctx):
    return [_ActionsInfo(actions = [
        struct(mnemonic = action.mnemonic, argv = action.argv, inputs = action.inputs, outputs = action.outputs)
        for action in target.actions
        if action.argv
    ])]

_actions = aspect(implementation = _actions_impl)

def _refused_action_test_impl(ctx):
    found = [action for action in ctx.attr.target[_ActionsInfo].actions if action.mnemonic == ctx.attr.mnemonic]
    if len(found) != 1:
        fail("%s declares %d actions of %s, not one" % (ctx.attr.target.label, len(found), ctx.attr.mnemonic))
    action = found[0]

    # Its outputs at paths of this test's own, which it may write, as no
    # action but the target's may write the target's.
    argv = list(action.argv)
    outputs = []
    for output in action.outputs.to_list():
        own = ctx.actions.declare_file("%s/%s" % (ctx.label.name, output.basename))
        outputs.append(own)
        argv = [argument.replace(output.path, own.path) for argument in argv]
    result = ctx.actions.declare_file(ctx.label.name + ".result")
    ctx.actions.run_shell(
        inputs = action.inputs,
        outputs = [result] + outputs,
        arguments = [result.path] + [own.path for own in outputs] + ["--"] + argv,
        command = """result=$1; shift
touched=""
while [ "$1" != "--" ]; do touched="$touched $1"; shift; done; shift
"$@" 2> "$result.stderr"
echo "exit=$?" > "$result"
cat "$result.stderr" >> "$result"
for file in $touched; do [ -e "$file" ] || : > "$file"; done
""",
        mnemonic = "LedareRefusedAction",
        progress_message = "Running %s's action again, as it should be refused" % ctx.attr.target.label,
    )
    words = ctx.actions.declare_file(ctx.label.name + ".words")
    ctx.actions.write(words, ctx.attr.words + "\n")

    # Run from the runfiles of the workspace, where each file is at its
    # short path.
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(run, """#!/bin/sh
result="{result}"; words="{words}"
if grep -q '^exit=0$' "$result"; then echo "the action wasn't refused:"; cat "$result"; exit 1; fi
if ! grep -qF -f "$words" "$result"; then echo "refused, but not with: $(cat "$words")"; cat "$result"; exit 1; fi
cat "$result"
""".format(result = result.short_path, words = words.short_path), is_executable = True)
    return [DefaultInfo(
        executable = run,
        runfiles = ctx.runfiles(files = [result, words]),
    )]

# Tests that `target`'s one action of `mnemonic`, run again, fails, its
# stderr holding `words`; `target` may be manual, as one that the build
# refuses.
refused_action_test = rule(
    implementation = _refused_action_test_impl,
    test = True,
    attrs = {
        "mnemonic": attr.string(mandatory = True),
        "target": attr.label(mandatory = True, aspects = [_actions]),
        "words": attr.string(mandatory = True),
    },
)
