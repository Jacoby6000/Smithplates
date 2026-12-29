#!/usr/bin/env python3
"""Check local Markdown links in the hand-written Smithplates guides."""

from functools import cache
from pathlib import Path
import re
import subprocess
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[2]
INTERNAL = re.compile(
    r"\bAGENTS\.md\b|(?<![\w.-])\.(?:agents|cursor|opencode|ai-doc-reference)(?![\w.-])", re.I
)


def prose(path):
    fenced = False
    for number, line in enumerate(path.read_text().splitlines(), 1):
        if line.lstrip().startswith("```"):
            fenced = not fenced
        elif not fenced:
            yield number, line


@cache
def anchors(path):
    names = set()
    for _, line in prose(path):
        names.update(re.findall(r'<a (?:name|id)="([^"]+)"', line))
        if match := re.match(r"^#{1,6} (.+)$", line):
            title = re.sub(r"\[([^]]+)\]\([^)]+\)", r"\1", match[1])
            slug = re.sub(r"[^\w -]", "", title.strip().lower()).replace(" ", "-")
            names.add(slug)
    return names


def check(path):
    if path.name != "AGENTS.md" and ".ai-doc-reference" not in path.parts:
        if match := INTERNAL.search(unquote(path.read_text())):
            yield f"{path.relative_to(ROOT)}: developer docs reference internal instructions: {match[0]}"
    for number, line in prose(path):
        for raw in re.findall(r"\]\(([^ )]+)\)", line):
            link = urlsplit(raw)
            if link.scheme or link.netloc:
                continue
            dest = (path.parent / unquote(link.path)).resolve() if link.path else path
            if not dest.is_relative_to(ROOT) or not dest.exists():
                yield f"{path.relative_to(ROOT)}:{number}: missing path: {raw}"
            elif link.fragment and dest.suffix == ".md" and unquote(link.fragment) not in anchors(dest):
                yield f"{path.relative_to(ROOT)}:{number}: missing heading: {raw}"


if __name__ == "__main__":
    # Limit discovery to project files. Example builds and test runs create
    # whole dependency trees with their own READMEs.
    paths = subprocess.check_output(
        [
            "git", "ls-files", "-z", "--cached", "--others", "--exclude-standard",
            "--", "*.md",
            ":!**/generated/**", ":!**/expected/**", ":!.cursor/**",
        ],
        cwd=ROOT,
    )
    # The index still lists files removed or renamed before staging.
    guides = [ROOT / name for name in paths.decode().split("\0") if (ROOT / name).is_file()]
    errors = [error for guide in guides for error in check(guide)]
    if errors:
        raise SystemExit("\n".join(errors))
    print(f"Checked local links in {len(guides)} guides.")
