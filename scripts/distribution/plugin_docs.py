"""Check plugin guide declarations and the source files used for local staging."""

import os
import re
import stat
from collections.abc import Iterator
from pathlib import Path


COMPONENT = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_.-]{0,99}")
DEVICE = re.compile(r"con|prn|aux|nul|com[1-9]|lpt[1-9]", re.ASCII | re.IGNORECASE)
IMAGE_HEADERS = {
    ".png": (b"\x89PNG\r\n\x1a\n",),
    ".jpg": (b"\xff\xd8\xff",),
    ".jpeg": (b"\xff\xd8\xff",),
    ".gif": (b"GIF87a", b"GIF89a"),
    ".webp": (b"RIFF",),
}


def portable_component(name: str) -> bool:
    return (
        COMPONENT.fullmatch(name) is not None
        and not name.endswith(".")
        and not DEVICE.fullmatch(name.partition(".")[0])
    )


def validate_path(value: object, *, directory: bool = False) -> str:
    """Return the path for lookup. Keep the original string in the manifest."""
    if not isinstance(value, str) or not value:
        raise ValueError("docsDir must be a nonempty repository-relative directory string")
    path = value.removesuffix("/") if directory else value
    if len(path) > 240 or path.count("/") >= 12:
        raise ValueError("docsDir exceeds 240 characters or 12 path components")
    if not all(portable_component(part) for part in path.split("/")):
        raise ValueError(f"docsDir requires portable relative paths: {value!r}")
    return path


def validate_plugin_docs(document: dict) -> None:
    """Check declarations after the publisher has validated the manifest shape."""
    names: set[str] = set()
    paths: dict[str, str] = {}
    for plugin in document.get("plugins", []):
        if "docsDir" not in plugin:
            continue
        name = plugin["name"]
        if not portable_component(name):
            raise ValueError(f"docsDir requires a portable plugin name: {name}")
        if name.lower() in names:
            raise ValueError(f"docsDir plugin name collision: {name}")
        names.add(name.lower())
        prefix = ""
        for part in validate_path(plugin["docsDir"], directory=True).split("/"):
            prefix += part + "/"
            if paths.setdefault(prefix.lower(), prefix) != prefix:
                raise ValueError(f"docsDir path collision: {prefix}")
    if names and len(document["version"]) > 100:
        raise ValueError("docsDir requires a version of at most 100 characters")


def regular_files(root: Path) -> Iterator[tuple[str, int]]:
    directories = [root]
    seen: set[str] = set()
    while directories:
        for path in directories.pop().iterdir():
            name = path.relative_to(root).as_posix()
            validate_path(name)
            if name.lower() in seen:
                raise ValueError(f"docsDir path collision: {name}")
            seen.add(name.lower())
            info = path.lstat()
            if stat.S_ISDIR(info.st_mode):
                directories.append(path)
            elif stat.S_ISREG(info.st_mode):
                yield name, info.st_size
            else:
                raise ValueError(f"docsDir requires regular files: {name}")


def read_guide_file(path: Path, size: int) -> bytes:
    suffix = path.suffix
    if suffix != ".md" and suffix not in IMAGE_HEADERS:
        raise ValueError(f"unsupported docsDir file: {path}")
    limit = 512 * 1024 if suffix == ".md" else 2 * 1024**2
    if not 0 < size <= limit:
        raise ValueError(f"docsDir file must contain 1–{limit} bytes: {path}")
    with path.open("rb") as stream:
        data = stream.read(size + 1)
    if len(data) != size:
        raise ValueError(f"docsDir file changed while staging: {path}")
    if suffix == ".md":
        if b"\0" in data:
            raise ValueError(f"NUL in docsDir Markdown: {path}")
        try:
            data.decode("utf-8")
        except UnicodeDecodeError:
            raise ValueError(f"expected UTF-8 docsDir Markdown: {path}") from None
    elif not data.startswith(IMAGE_HEADERS[suffix]) or (suffix == ".webp" and data[8:12] != b"WEBP"):
        raise ValueError(f"invalid docsDir image: {path}")
    return data


def source_files(checkout: Path, docs_dir: str) -> dict[str, bytes]:
    """Read a single plugin's bounded guide tree for a local package rehearsal."""
    if checkout.is_symlink():
        raise ValueError("docsDir requires a regular checkout directory")
    root = checkout
    for part in validate_path(docs_dir, directory=True).split("/"):
        root /= part
        if root.is_symlink() or not root.is_dir() or os.path.lexists(root / ".git"):
            raise ValueError(f"missing or unsafe docsDir: {docs_dir}")

    files: dict[str, bytes] = {}
    routes: set[str] = set()
    total = 0
    for name, size in regular_files(root):
        total += size
        if len(files) >= 128 or total > 8 * 1024**2:
            raise ValueError("docsDir exceeds 128 files or 8 MiB")
        files[name] = read_guide_file(root / name, size)
        if name.endswith(".md"):
            page = name.removesuffix(".md")
            route = "" if page == "index" else page.removesuffix("/index")
            if route.lower() in routes:
                raise ValueError(f"duplicate docsDir page route: {name}")
            routes.add(route.lower())
    if "index.md" not in files:
        raise ValueError(f"docsDir must contain index.md: {docs_dir}")
    return files
