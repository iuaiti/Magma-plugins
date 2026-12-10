import html
import json
import re
import sys
import textwrap
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from pages import stamp

TEMPLATE = ROOT / "tools" / "licenses-page.html"
NOTICE = ROOT / "NOTICE"
RULE = re.compile(r"^-{20,}$", re.M)


def text_block(text: str) -> str:
    lines = textwrap.dedent(text.replace("\r", "").expandtabs(4)).strip("\n")
    return f'<pre>{html.escape(lines, quote=False)}</pre>'


def adapted() -> str:
    cards = []
    for section in RULE.split(NOTICE.read_text(encoding="utf-8"))[1:]:
        lines = section.strip("\n").split("\n")
        name, url = lines[0].strip(), lines[1].strip()
        paragraphs = "\n".join(lines[2:]).strip("\n").split("\n\n", 1)
        about = " ".join(paragraphs[0].split())
        cards.append(
            '<article class="credit">\n'
            f'  <h3><a href="{html.escape(url)}">{html.escape(name)}</a></h3>\n'
            f"  <p>{html.escape(about)}</p>\n"
            f'  <details class="reveal"><summary>License</summary>{text_block(paragraphs[1])}</details>\n'
            "</article>"
        )
    return "\n".join(cards)


def libraries(report: dict) -> str:
    groups: dict[str, dict] = {}
    for license in report["licenses"]:
        group = groups.setdefault(license["id"], {"name": license["name"], "texts": []})
        crates = [f'{use["crate"]["name"]} {use["crate"]["version"]}' for use in license["used_by"]]
        group["texts"].append((license["text"], crates))
    cards = []
    for group in groups.values():
        count = sum(len(crates) for _, crates in group["texts"])
        noun = "library" if count == 1 else "libraries"
        texts = "\n".join(
            '  <div class="license-text">\n'
            f'    <p class="crates">{"".join(f"<span>{html.escape(crate)}</span>" for crate in crates)}</p>\n'
            f"    {text_block(text)}\n"
            "  </div>"
            for text, crates in group["texts"]
        )
        cards.append(
            '<details class="fold">\n'
            f'  <summary>{html.escape(group["name"])}<small>{count} {noun}</small></summary>\n'
            f"{texts}\n"
            "</details>"
        )
    return "\n".join(cards)


def main() -> None:
    report = json.load(sys.stdin)
    page = TEMPLATE.read_text(encoding="utf-8")
    page = page.replace("{{adapted}}", adapted()).replace("{{libraries}}", libraries(report))
    sys.stdout.reconfigure(newline="\n")
    sys.stdout.write(stamp(page, "third-party-licenses.html"))


if __name__ == "__main__":
    main()
