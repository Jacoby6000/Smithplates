#!/usr/bin/env python3

import argparse
import os
import sys
from collections.abc import Iterator
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCES = ROOT / "docs/reusable-components"
SKIP_DIRS = (".git", "target", "node_modules", ".venv")


def component_blocks() -> dict[str, str]:
    if not SOURCES.is_dir():
        raise SystemExit(f"Missing reusable components root: {SOURCES}")
    blocks = {}
    for path in sorted(SOURCES.iterdir()):
        if path.name == "README.md" or not path.is_file():
            continue
        if path.suffix != ".mmd":
            raise SystemExit(
                f"Unsupported reusable component extension {path.suffix!r} "
                f"for {path.name}; supported: .mmd"
            )
        blocks[path.name] = f"\n```mermaid\n{path.read_text().rstrip()}\n```\n"
    return blocks


def markdown_pages() -> Iterator[tuple[Path, str]]:
    for directory, dirs, files in os.walk(ROOT):
        base = Path(directory)
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS and base / d != SOURCES]
        for name in files:
            path = base / name
            if path.suffix != ".md" or not path.is_file():
                continue
            try:
                text = path.read_text()
            except (OSError, UnicodeDecodeError):
                continue
            yield path, text


def sync(check: bool) -> None:
    blocks = component_blocks()
    if not blocks:
        return
    unused = set(blocks)
    stale = []
    for path, text in markdown_pages():
        updated = text
        for name, block in blocks.items():
            before, start, rest = updated.partition(f"<!-- {name}:start -->")
            if not start:
                continue
            unused.discard(name)
            current, end, after = rest.partition(f"<!-- {name}:end -->")
            if not end:
                raise SystemExit(f"Missing {name} markers in {path}")
            if current == block:
                continue
            if check:
                stale.append((name, path))
            else:
                updated = before + start + block + end + after
        if updated != text:
            path.write_text(updated)

    if unused:
        raise SystemExit(f"No Markdown embed found for {min(unused)}")
    if stale:
        for name, path in sorted(stale):
            print(
                f"Embedded component {name} is out of date in {path}", file=sys.stderr
            )
        raise SystemExit(
            "Run scripts/docs/sync_reusable_components.py to refresh embedded component blocks."
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description="Embed Mermaid diagrams from docs/reusable-components/ in Markdown.",
        epilog=(
            "Every file except README.md must be a .mmd source. Mark each copy "
            "with <!-- NAME.mmd:start --> and <!-- NAME.mmd:end -->."
        ),
    )
    parser.add_argument(
        "--check", action="store_true", help="report stale embeds without writing"
    )
    sync(parser.parse_args().check)
