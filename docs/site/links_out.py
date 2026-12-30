#!/usr/bin/env python3
"""mdBook preprocessor: links to files outside docs/hardware lead to GitHub; a link to a missing file is an error."""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
SOURCE = ROOT / "docs" / "hardware"
GITHUB = "https://github.com/jonathanperret/h92-projector-cam"


def rewrite(match, page):
    path, anchor = match[1], match[2] or ""
    if not path or re.match(r"[a-z]+:", path):
        return match[0]
    file = (page.parent / path).resolve()
    if not file.exists():
        sys.exit(f"{page}: no such file: {path}")
    if not file.is_relative_to(SOURCE):
        return f"]({GITHUB}/{'tree' if file.is_dir() else 'blob'}/main/{file.relative_to(ROOT)}{anchor})"
    # mdBook calls the page of README.md index.html
    return f"]({re.sub(r'README[.]md$', 'index.md', path)}{anchor})"


def walk(items):
    for item in items:
        if chapter := isinstance(item, dict) and item.get("Chapter"):
            page = SOURCE / chapter["source_path"]
            chapter["content"] = re.sub(r"\]\(([^)#\s]*)(#[^)\s]*)?\)", lambda m: rewrite(m, page), chapter["content"])
            walk(chapter["sub_items"])


if sys.argv[1:2] == ["supports"]:
    sys.exit(0)
_, book = json.load(sys.stdin)
listed = (SOURCE / "SUMMARY.md").read_text()
for file in SOURCE.rglob("*.md"):
    if file.name != "SUMMARY.md" and f"({file.relative_to(SOURCE)})" not in listed:
        sys.exit(f"{file} is not in SUMMARY.md")
walk(book["items"])
json.dump(book, sys.stdout)
