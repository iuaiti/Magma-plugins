import re
import sys
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent / "site"
PARTS = {
    "header": (re.compile(r'^([ \t]*)<header class="topbar">.*?</header>', re.S | re.M), SITE / "parts" / "topbar.html"),
    "footer": (re.compile(r'^([ \t]*)<footer class="footer">.*?</footer>', re.S | re.M), SITE / "parts" / "footer.html"),
}


def stamp(page: str, name: str) -> str:
    own = './"' if name == "index.html" else f'./{name}"'
    for pattern, part in PARTS.values():
        shared = part.read_text(encoding="utf-8").rstrip("\n").replace(f'href="{own}', f'href="{own} aria-current="page"')
        match = pattern.search(page)
        if match is None:
            raise SystemExit(f"{name} has no {part.stem}")
        indent = match.group(1)
        block = "\n".join(indent + line if line else line for line in shared.split("\n"))
        page = page[: match.start()] + block + page[match.end():]
    return page


def main() -> None:
    names = sys.argv[1:] or sorted(path.name for path in SITE.glob("*.html"))
    for name in names:
        path = SITE / name
        page = path.read_text(encoding="utf-8")
        stamped = stamp(page, name)
        if stamped != page:
            path.write_text(stamped, encoding="utf-8", newline="\n")
            print(f"stamped {name}")


if __name__ == "__main__":
    main()
