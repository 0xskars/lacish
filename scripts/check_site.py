#!/usr/bin/env python3
"""Check local site links, anchors, assets, and required public routes."""
from __future__ import annotations

from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit
import sys

ROOT = Path(__file__).resolve().parents[1] / "site"
EXPECTED_ROUTES = (
    "/", "/docs/", "/docs/install/", "/docs/library/",
    "/docs/cli/", "/docs/agents/", "/install.sh", "/install.ps1",
)
EXPECTED_ASSETS = (
    "/logo.svg", "/wordmark.svg", "/media/library.png", "/media/detail.png",
    "/media/demo.mp4", "/media/space-grotesk.woff2", "/media/space-grotesk.LICENSE",
)
SITE_HOST = "lacish.raffless.tech"


class Links(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.ids: set[str] = set()
        self.references: list[tuple[str, str]] = []


    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        attrs = dict(attrs)
        if attrs.get("id"):
            self.ids.add(attrs["id"] or "")
        for key in ("href", "src", "poster"):
            value = attrs.get(key)
            if value:
                self.references.append((key, value))

def route_file(path: str) -> Path:
    decoded = unquote(path)
    target = (ROOT / decoded.lstrip("/")).resolve()
    if target == ROOT.resolve() or decoded.endswith("/"):
        target /= "index.html"
    elif target.is_dir():
        target /= "index.html"
    return target


def main() -> int:
    failures: list[str] = []
    if not ROOT.is_dir():
        print(f"missing site root: {ROOT}", file=sys.stderr)
        return 1
    html_files = sorted(ROOT.rglob("*.html"))
    parsers: dict[Path, Links] = {}
    for file in html_files:
        parser = Links()
        try:
            parser.feed(file.read_text(encoding="utf-8"))
        except (OSError, UnicodeError) as exc:
            failures.append(f"{file.relative_to(ROOT)}: cannot read HTML: {exc}")
            continue
        parsers[file] = parser

    for route in EXPECTED_ROUTES + EXPECTED_ASSETS:
        if not route_file(route).is_file():
            failures.append(f"missing expected path: {route}")

    for source, parser in list(parsers.items()):
        relative = source.relative_to(ROOT)
        for kind, raw in parser.references:
            parts = urlsplit(raw)
            if parts.hostname == "github.com" and parts.path.startswith("/0xskars/lacish/blob/main/"):
                relative_path = unquote(parts.path.removeprefix("/0xskars/lacish/blob/main/"))
                target = (ROOT.parent / relative_path).resolve()
                if not target.is_relative_to(ROOT.parent) or not target.is_file():
                    failures.append(f"{relative}: missing GitHub file: {raw}")
                continue
            if parts.scheme or parts.netloc:
                if parts.scheme in ("http", "https") and parts.hostname == SITE_HOST:
                    path = unquote(parts.path)
                else:
                    continue
            else:
                if raw.startswith(("data:", "mailto:", "tel:", "javascript:")):
                    continue
                path = unquote(parts.path)
            if not path:
                target = source
            elif path.startswith("/"):
                target = route_file(path)
            else:
                target = (source.parent / path).resolve()
            try:
                target.relative_to(ROOT.resolve())
            except ValueError:
                failures.append(f"{relative}: {kind} escapes site root: {raw}")
                continue
            if not target.is_file():
                failures.append(f"{relative}: missing {kind} target: {raw}")
                continue
            if parts.fragment and target.suffix.lower() in (".html", ".htm"):
                anchor_parser = parsers.get(target)
                if anchor_parser is None:
                    anchor_parser = Links()
                    try:
                        anchor_parser.feed(target.read_text(encoding="utf-8"))
                    except (OSError, UnicodeError):
                        continue
                if unquote(parts.fragment) not in anchor_parser.ids:
                    failures.append(f"{relative}: missing anchor #{parts.fragment} in {target.relative_to(ROOT)}")

    if failures:
        print("Site check failed:")
        for failure in failures:
            print(f"- {failure}")
        return 1
    print(f"Site check passed ({len(html_files)} HTML files; routes, links, assets, and anchors)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
