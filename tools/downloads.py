import html
import re
import tomllib
from datetime import date
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent / "site"
RELEASES = SITE / "data" / "releases.toml"
PAGE = SITE / "downloads.html"
WRANGLER = SITE.parent / "worker" / "wrangler.toml"
BYTES_PER_MIB = 1024 * 1024
CHANNELS = {"Release", "Beta"}


def load() -> dict:
    releases = tomllib.loads(RELEASES.read_text(encoding="utf-8"))
    platforms = {platform["id"]: platform for platform in releases["platforms"]}
    for build in releases.get("builds", []):
        if build["channel"] not in CHANNELS:
            raise SystemExit(f'{build["build"]} has channel {build["channel"]!r}, not one of {sorted(CHANNELS)}')
        if not isinstance(build["published"], bool):
            raise SystemExit(f'{build["build"]} needs published = true or false')
        if not isinstance(build["date"], date):
            raise SystemExit(f'{build["build"]} needs a date like 2026-11-15')
        if not isinstance(build.get("summary"), str) or not build["summary"].strip():
            raise SystemExit(f'{build["build"]} needs a summary')
        changes = build.setdefault("changes", [])
        if not isinstance(changes, list) or not all(isinstance(change, str) and change.strip() for change in changes):
            raise SystemExit(f'{build["build"]} needs changes as a list of sentences')
        for platform, file in build["files"].items():
            if platform not in platforms:
                raise SystemExit(f'{build["build"]} names unknown platform {platform}')
            if file["size"] <= 0:
                raise SystemExit(f'{build["build"]} {platform} needs a size')
    return {"platforms": releases["platforms"], "builds": releases.get("builds", [])}


def options(values: list[tuple[str, str]]) -> str:
    return "".join(f'<option value="{html.escape(value)}">{html.escape(label)}</option>' for value, label in values)


def notes(build: dict) -> str:
    changes = "".join(f"<li>{html.escape(change)}</li>" for change in build["changes"])
    listed = f"<ul>{changes}</ul>" if changes else ""
    return f'<div class="build-notes-body"><p>{html.escape(build["summary"])}</p>{listed}</div>'


def rows(releases: dict, paused: bool) -> str:
    platforms = {platform["id"]: platform for platform in releases["platforms"]}
    items = []
    for build in releases["builds"]:
        for platform_id, file in build["files"].items():
            platform = platforms[platform_id]
            size = f'{file["size"] / BYTES_PER_MIB:.1f} MiB'
            when = f'{build["date"].day} {build["date"]:%b %Y}'
            channel = build["channel"].lower()
            if build["published"]:
                label = f'Download {html.escape(build["name"])} for {platform["name"]}'
                icon = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11m0 0-4.5-4.5M12 15l4.5-4.5M5 19h14"/></svg><span>Download</span>'
                if paused:
                    get = f'<button type="button" class="button build-get" disabled aria-label="{label}" aria-describedby="download-status">{icon}</button>'
                else:
                    url = f'./downloads/{build["build"]}/{platform["file"]}'
                    get = f'<a class="button build-get" href="{url}" download aria-label="{label}">{icon}</a>'
            else:
                get = '<span class="button button--soon build-soon">Coming soon</span>'
            items.append(
                f'<li class="build-row" data-version="{html.escape(build["minecraft"])}" data-platform="{platform_id}">'
                f'<details class="build-notes"><summary class="build-summary">'
                f'<div class="build-row-text"><p class="build-name">{html.escape(build["name"])}<span class="tag tag--{channel}">{build["channel"]}</span></p>'
                f'<p class="build-meta"><span>{when}</span><span>{size}</span></p></div>'
                f'<svg class="build-chevron" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg></summary>'
                f'{notes(build)}</details>{get}</li>'
            )
    return "".join(items)


def fill(page: str, pattern: str, content: str) -> str:
    match = re.search(pattern, page, re.S)
    if match is None:
        raise SystemExit(f"downloads.html has no {pattern}")
    return page[: match.start(2)] + content + page[match.end(2):]


def main() -> None:
    releases = load()
    paused = tomllib.loads(WRANGLER.read_text(encoding="utf-8"))["vars"].get("DOWNLOADS_PAUSED") != "false"
    versions = list(dict.fromkeys(build["minecraft"] for build in releases["builds"]))
    page = PAGE.read_text(encoding="utf-8")
    page = fill(page, r'(<select[^>]*data-version[^>]*>)(.*?)</select>', options([(version, version) for version in versions]))
    page = fill(page, r'(<select[^>]*data-platform[^>]*>)(.*?)</select>', options([(platform["id"], platform["name"]) for platform in releases["platforms"]]))
    page = fill(page, r'(<ul class="builds"[^>]*>)(.*?)</ul>(?=\s*<p class="builds-empty")', rows(releases, paused))
    page = fill(page, r'(<p id="download-status" class="download-status")(.*?)>', "" if paused else " hidden")
    runs_on = "".join(f'<span data-runs-on="{platform["id"]}">{html.escape(platform["runs-on"])}</span>' for platform in releases["platforms"])
    page = fill(page, r'(<dd data-runs-on-list>)(.*?)</dd>', runs_on)
    hide = "".join(
        f':root[data-platform="{platform["id"]}"] :is(.build-row, [data-runs-on], [data-platform-only])'
        f':not([data-platform="{platform["id"]}"], [data-runs-on="{platform["id"]}"], [data-platform-only="{platform["id"]}"]) {{ display: none; }}'
        for platform in releases["platforms"]
    )
    page = fill(page, r'(<style data-platform-rules>)(.*?)</style>', hide)
    empty = '<p class="builds-empty" data-builds-empty hidden>' if releases["builds"] else '<p class="builds-empty" data-builds-empty>'
    page = re.sub(r'<p class="builds-empty" data-builds-empty(?: hidden)?>', empty, page)
    PAGE.write_text(page, encoding="utf-8", newline="\n")
    print(f'{len(releases["builds"])} builds, versions {", ".join(versions) or "none"}')


if __name__ == "__main__":
    main()
