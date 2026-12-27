#!/usr/bin/env python3
"""Check local Markdown links in the hand-written Smithplates guides."""

from functools import cache
from pathlib import Path
import re
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]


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
    guides = [ROOT / name for name in ("README.md", "CONTRIBUTING.md", "CHANGELOG.md")]
    guides.extend(sorted((ROOT / "docs").rglob("*.md")))
    errors = [error for guide in guides for error in check(guide)]
    if errors:
        raise SystemExit("\n".join(errors))
    print(f"Checked local links in {len(guides)} guides.")
