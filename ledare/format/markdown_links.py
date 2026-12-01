# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Validate local Markdown links against source paths and heading anchors."""

import argparse
import posixpath
import re
import sys
import unicodedata
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import SplitResult, unquote, urlsplit

from markdown_it import MarkdownIt
from markdown_it.rules_inline import StateInline, autolink, html_inline, image
from markdown_it.rules_inline import link as parse_link


def _source_lines(
    rule: Callable[[StateInline, bool], bool],
) -> Callable[[StateInline, bool], bool]:
    """Keep source lines before parsing discards title and code-span newlines."""

    def located(state: StateInline, silent: bool) -> bool:
        position = state.pos
        first = len(state.tokens)
        matched = rule(state, silent)
        if matched and not silent:
            line = state.src.count("\n", 0, position)
            for token in state.tokens[first:]:
                # Nested rules already recorded their more precise positions.
                token.meta.setdefault("source_line", line)
        return matched

    return located


@dataclass(frozen=True)
class Link:
    line: int
    destination: str


@dataclass
class Document:
    anchors: set[str] = field(default_factory=set)
    links: list[Link] = field(default_factory=list)


class _HTMLLinks(HTMLParser):
    def __init__(self, document: Document, line: int) -> None:
        super().__init__(convert_charrefs=True)
        self.document = document
        self.line = line

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        for name, value in attrs:
            if value is None:
                continue
            if (tag == "a" and name == "href") or (tag == "img" and name == "src"):
                self.document.links.append(
                    Link(self.line + self.getpos()[0] - 1, value)
                )


class _Anchors(HTMLParser):
    """Read rendered heading text, in document order, and explicit anchors."""

    def __init__(self, anchors: set[str]) -> None:
        super().__init__(convert_charrefs=True)
        self.anchors = anchors
        self.headings: set[str] = set()
        self.heading_tag: str | None = None
        self.heading: list[str] | None = None

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        for name, value in attrs:
            if value is not None and (name == "id" or (tag == "a" and name == "name")):
                self.anchors.add(value)
        if tag in ("h1", "h2", "h3", "h4", "h5", "h6"):
            self.heading_tag = tag
            self.heading = []

    def handle_data(self, data: str) -> None:
        if self.heading is not None:
            self.heading.append(data)

    def handle_endtag(self, tag: str) -> None:
        if tag != self.heading_tag or self.heading is None:
            return
        text = "".join(self.heading).lower()
        slug = "".join(
            char
            for char in text
            if char in " -_\u200c\u200d" or unicodedata.category(char)[0] in "LMN"
        ).replace(" ", "-")
        anchor = slug
        suffix = 0
        while anchor in self.headings:
            suffix += 1
            anchor = f"{slug}-{suffix}"
        self.headings.add(anchor)
        self.anchors.add(anchor)
        self.heading_tag = None
        self.heading = None


def parse(source: str) -> Document:
    """Read links and GitHub-style heading IDs, excluding code and comments."""
    markdown = MarkdownIt("commonmark").enable(["table", "strikethrough"])
    for rule in (autolink, html_inline, image, parse_link):
        markdown.inline.ruler.at(rule.__name__, _source_lines(rule))
    tokens = markdown.parse(source)
    document = Document()
    # Heading IDs use the rendered text: images contribute no alt text, and
    # newlines are removed by slugging. Raw HTML and Markdown share numbering.
    _Anchors(document.anchors).feed(
        markdown.renderer.render(tokens, markdown.options, {})
    )
    for token in tokens:
        line = token.map[0] + 1 if token.map else 1
        if token.type == "html_block":
            _HTMLLinks(document, line).feed(token.content)
        elif token.type == "inline":
            for child in token.children or []:
                child_line = line + int(child.meta.get("source_line", 0))
                if child.type == "link_open":
                    document.links.append(
                        Link(child_line, str(child.attrGet("href") or ""))
                    )
                elif child.type == "image":
                    document.links.append(
                        Link(child_line, str(child.attrGet("src") or ""))
                    )
                elif child.type == "html_inline":
                    _HTMLLinks(document, child_line).feed(child.content)
    return document


_INTERNAL_PREFIXES = (
    "docs/internal",
    "docs/proposals",
    "framework_tests",
    "tools",
)
_INTERNAL_FILES = frozenset({"AGENTS.md"})
_PUBLIC_FALLBACK_PREFIXES = ("blocks/", "ledare/")
_UNAMBIGUOUS_SINGLE_REFS = frozenset({"HEAD", "main", "master"})
# Full SHA-1/SHA-256 object IDs, or abbreviated Git commit IDs (7-39 hex chars
# containing at least one digit so plain English words like "defaced" do not match).
_COMMIT_SHA_RE = re.compile(
    r"^(?:(?=[0-9a-fA-F]{7,39}$)(?=.*[0-9])[0-9a-fA-F]+|[0-9a-fA-F]{40}|[0-9a-fA-F]{64})$"
)
_GITHUB_REPO_PREFIX_RE = re.compile(
    r"^/ledare-eda/ledare/(?:blob|tree|raw|edit|blame|commits)/(.+)$",
    re.IGNORECASE,
)
_RAW_GITHUB_REPO_PREFIX_RE = re.compile(
    r"^/ledare-eda/ledare/(.+)$",
    re.IGNORECASE,
)


def _is_public_doc(path: str) -> bool:
    """Return True for public documentation under docs/."""
    return (
        path.startswith("docs/")
        and not path.startswith("docs/internal/")
        and not path.startswith("docs/proposals/")
    )


def _is_internal_target(target: str) -> bool:
    """Return True for targets that public docs must not link to."""
    if target in _INTERNAL_FILES:
        return True
    return any(
        target == prefix or target.startswith(prefix + "/")
        for prefix in _INTERNAL_PREFIXES
    )


def _repo_entries(paths: set[str]) -> set[str]:
    """Return repository file paths together with their parent directory paths."""
    entries = set(paths)
    for path in paths:
        parent = posixpath.dirname(path)
        while parent and parent not in (".", "/"):
            entries.add(parent)
            parent = posixpath.dirname(parent)
    return entries


def _hosted_internal_target(url: SplitResult, repo_entries: set[str]) -> str | None:
    """Return the matched internal repository path for hosted Ledare repo URLs."""
    if url.scheme.lower() not in ("", "http", "https"):
        return None
    host = (url.hostname or "").lower()
    path = posixpath.normpath(unquote(url.path))
    match: re.Match[str] | None = None
    if host in ("github.com", "www.github.com"):
        match = _GITHUB_REPO_PREFIX_RE.match(path)
    elif host == "raw.githubusercontent.com":
        match = _RAW_GITHUB_REPO_PREFIX_RE.match(path)
    if match is None:
        return None
    segments = [seg for seg in match.group(1).split("/") if seg and seg != "."]
    if (
        len(segments) >= 3
        and segments[0] == "refs"
        and segments[1] in ("heads", "tags")
    ):
        segments = segments[2:]
    if len(segments) < 2:
        return None
    # Unambiguous single-segment refs (commit SHAs and default/symbolic refs)
    # determine the repository path directly without suffix heuristics.
    if segments[0] in _UNAMBIGUOUS_SINGLE_REFS or _COMMIT_SHA_RE.match(segments[0]):
        repo_path = "/".join(segments[1:])
        return repo_path if _is_internal_target(repo_path) else None
    # Otherwise a branch or tag ref may contain slashes. Prefer the longest
    # suffix matching an existing repository path or directory, without letting
    # a bare root filename (like AGENTS.md or README.md) shadow a known
    # top-level tree prefix (like blocks/ or tools/).
    seen_known_tree = False
    for index in range(1, len(segments)):
        candidate = "/".join(segments[index:])
        if candidate in repo_entries:
            if "/" not in candidate and seen_known_tree:
                continue
            return candidate if _is_internal_target(candidate) else None
        if (
            _is_internal_target(candidate)
            or _is_public_doc(candidate)
            or candidate.startswith(_PUBLIC_FALLBACK_PREFIXES)
        ):
            seen_known_tree = True
    # Fallback for historical or absent paths under ambiguous refs: scan
    # left-to-right so the top-level repository tree decides. Ambiguous slashed
    # refs referencing absent files with an internal segment (for example
    # feature/tools/docs/future.md, which is syntactically indistinguishable
    # from branch feature + internal path tools/docs/future.md without network
    # ref resolution) fail closed.
    for index in range(1, len(segments)):
        candidate = "/".join(segments[index:])
        if _is_internal_target(candidate):
            return candidate
        if _is_public_doc(candidate) or candidate.startswith(_PUBLIC_FALLBACK_PREFIXES):
            return None
    return None


def problems(
    documents: dict[str, Document],
    paths: set[str],
    *,
    enforce_ledare_public_docs: bool = False,
) -> list[str]:
    """Check relative and repository-root links; remote URLs are never fetched."""
    errors = []
    known_entries = _repo_entries(paths) if enforce_ledare_public_docs else set()
    for name, document in sorted(documents.items()):
        check_public_boundary = enforce_ledare_public_docs and _is_public_doc(name)
        for link in document.links:
            url = urlsplit(link.destination)
            if url.scheme or url.netloc:
                if check_public_boundary:
                    hosted = _hosted_internal_target(url, known_entries)
                    if hosted is not None:
                        errors.append(
                            f"{name}:{link.line}: {link.destination!r}: "
                            f"public doc {name!r} may not link to internal target {hosted!r}"
                        )
                continue
            path = unquote(url.path)
            if not path:
                target = name
            elif path.startswith("/"):
                target = posixpath.normpath(path.lstrip("/"))
            else:
                target = posixpath.normpath(
                    posixpath.join(posixpath.dirname(name), path)
                )
            reason = ""
            if target not in paths:
                reason = f"target {target!r} does not exist in the source tree"
            elif check_public_boundary and _is_internal_target(target):
                reason = (
                    f"public doc {name!r} may not link to internal target {target!r}"
                )
            elif url.fragment and target in documents:
                anchor = unquote(url.fragment)
                if anchor not in documents[target].anchors:
                    reason = f"anchor #{anchor} does not exist in {target!r}"
            if reason:
                errors.append(f"{name}:{link.line}: {link.destination!r}: {reason}")
    return errors


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, fromfile_prefix_chars="@")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--source-root", type=Path, default=Path("."))
    parser.add_argument("--path", action="append", default=[])
    parser.add_argument(
        "--enforce-ledare-public-docs",
        action="store_true",
        help="Reject links from public docs/ into Ledare's internal trees.",
    )
    parser.add_argument("files", nargs="*", type=Path)
    args = parser.parse_args(argv)
    documents = {
        path.relative_to(args.source_root).as_posix(): parse(
            path.read_text(encoding="utf-8")
        )
        for path in args.files
    }
    errors = problems(
        documents,
        set(args.path),
        enforce_ledare_public_docs=args.enforce_ledare_public_docs,
    )
    report = "\n".join(errors) + ("\n" if errors else "")
    args.out.write_text(report, encoding="utf-8")
    if report:
        print(report, end="", file=sys.stderr)
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
