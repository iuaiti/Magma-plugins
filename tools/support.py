import html
import re
import tomllib
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent / "site"
DATA = SITE / "data" / "support.toml"
PAGE = SITE / "support.html"
KOFI = re.compile(r"https://ko-fi\.com/[A-Za-z0-9_]+(/[A-Za-z0-9_-]+)?")
CONTACT = "contact@commonpowered.com"


def tip(url: str) -> str:
    return (
        '<article class="sponsor-option"><span class="sponsor-icon"><span class="icon icon--mug" aria-hidden="true"></span></span>'
        "<h2>Leave a tip</h2>"
        "<p>Once or every month, on Ko-fi. It pays for development, the compatibility tests against vanilla and the benchmarks.</p>"
        f'<a class="button" href="{html.escape(url)}" rel="noopener">Support on Ko-fi</a></article>'
    )


def company(url: str) -> str:
    return (
        '<article class="sponsor-option"><span class="sponsor-icon"><span class="icon icon--briefcase" aria-hidden="true"></span></span>'
        "<h2>Sponsor Calcite</h2>"
        "<p>Become a monthly sponsor on Ko-fi, then email your logo and website to "
        f'<a href="mailto:{CONTACT}?subject=Sponsoring%20Calcite">{CONTACT}</a>. They show on this page while you sponsor.</p>'
        f'<a class="button" href="{html.escape(url)}" rel="noopener">Become a sponsor</a></article>'
    )


def become(url: str) -> str:
    return (
        f'<a class="sponsor-tile sponsor-tile--become patterned" href="{html.escape(url)}" rel="noopener">'
        '<span class="sponsor-tile-name">Sponsor Calcite</span><span class="button button--small">Join on Ko-fi</span></a>'
    )


CARDS = {"kofi": tip, "company": company}


def fill(page: str, marker: str, markup: str) -> str:
    markers = re.compile(rf"(<!-- {marker} -->)(.*?)(<!-- /{marker} -->)", re.S)
    if not markers.search(page):
        raise SystemExit(f"support.html has no {marker} markers")
    return markers.sub(lambda match: match.group(1) + markup + match.group(3), page)


def main() -> None:
    data = tomllib.loads(DATA.read_text(encoding="utf-8"))
    page = PAGE.read_text(encoding="utf-8")
    for key, card in CARDS.items():
        url = data.get(key)
        if not isinstance(url, str):
            raise SystemExit(f'support.toml needs {key} = "" or a Ko-fi link')
        url = url.strip()
        if url and not KOFI.fullmatch(url):
            raise SystemExit(f"support.toml {key} must be a Ko-fi link like https://ko-fi.com/name, not {url!r}")
        page = fill(page, key, card(url) if url else "")
        if key == "company":
            page = fill(page, "become", become(url) if url else "")
        print(f"{key} option " + ("shown" if url else "hidden"))
    PAGE.write_text(page, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
