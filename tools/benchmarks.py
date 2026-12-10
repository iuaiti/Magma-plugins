import html
import re
import tomllib
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent / "site"
DATA = SITE / "data" / "benchmarks.toml"
PAGE = SITE / "benchmarks.html"
MARKERS = re.compile(r"(<!-- benchmarks -->)(.*?)(<!-- /benchmarks -->)", re.S)
SERIES = {"vanilla": "Vanilla", "calcite": "Calcite", "paper": "Paper", "fabric": "Fabric"}
REQUIRED = ("calcite", "vanilla")
COMBINE = {"sum": sum, "mean": lambda values: sum(values) / len(values), "max": max}
SCENES = {"servers": ("bots", "columns", "cell"), "blocks": ("count", "columns", "cell"), "map": ("chunks", "cell")}
GAP = 2
SERVER_GAP = 14
WORLD_MAP = "images/world-map.png"


def check(benchmark: dict) -> None:
    name = benchmark.get("id", "a benchmark")
    for key in ("id", "scene", "title", "accent", "setup", "groups"):
        if key not in benchmark:
            raise SystemExit(f"{name} needs {key}")
    scene = benchmark["scene"]
    if scene.get("kind") not in SCENES or set(scene) != {"kind", *SCENES[scene["kind"]]}:
        raise SystemExit(f'{name} scene needs a kind ({", ".join(SCENES)}) and exactly its keys')
    if scene["cell"] < 3:
        raise SystemExit(f"{name} scene cell is under 3 pixels")
    for group in benchmark["groups"]:
        if not group["rows"]:
            raise SystemExit(f'{name} {group["id"]} has no rows')
        if "missing" in group and all(side in row for row in group["rows"] for side in SERIES):
            raise SystemExit(f'{name} {group["id"]} has missing text but every server ran it')
        for key in ("name", "unit", "decimals", "better", "worse"):
            if key not in group:
                raise SystemExit(f'{name} {group["id"]} needs {key}')
        if len(group["rows"]) > 1 and (group.get("combine") not in COMBINE or "combined" not in group):
            raise SystemExit(f'{name} {group["id"]} has several rows, so it needs combine ({", ".join(COMBINE)}) and combined')
        for row in group["rows"]:
            for side in REQUIRED:
                if side not in row:
                    raise SystemExit(f'{name} {group["id"]} {row["label"]} needs {side}')
            for side, value in row.items():
                if side != "label" and (side not in SERIES or value <= 0):
                    raise SystemExit(f'{name} {group["id"]} {row["label"]} has a bad {side}')


def load() -> dict:
    data = tomllib.loads(DATA.read_text(encoding="utf-8"))
    for benchmark in data["benchmarks"]:
        check(benchmark)
    for table in ("about", "logos"):
        for side in data[table]:
            if side not in SERIES:
                raise SystemExit(f"{table} names an unknown server {side}")
    for side, logo in data["logos"].items():
        if not (SITE / logo).is_file():
            raise SystemExit(f"the {side} logo {logo} is missing")
    if not (SITE / WORLD_MAP).is_file():
        raise SystemExit(f"{WORLD_MAP} is missing")
    return data


def mark(side: str, logos: dict) -> str:
    if side in logos:
        return f'<img class="bench-mark" src="./{logos[side]}" alt="" width="18" height="18">'
    return '<span class="bench-mark bench-mark--dot" aria-hidden="true"></span>'


def block_pattern(pattern_id: str, cell: int) -> str:
    pitch = cell + GAP
    edge = max(1, cell // 6)
    inner = cell - edge
    return (
        f'<pattern id="{pattern_id}" width="{pitch}" height="{pitch}" patternUnits="userSpaceOnUse">'
        f'<rect class="scene-block" width="{cell}" height="{cell}"/>'
        f'<path class="scene-light" d="M0 0h{cell}v{edge}h-{inner}v{inner}h-{edge}z"/>'
        f'<path class="scene-seam" d="M{cell} 0v{cell}h-{cell}v-{edge}h{inner}v-{inner}z"/>'
        f"</pattern>"
    )


def block_stack(pattern_id: str, count: int, columns: int, cell: int, x: int, bottom: int) -> str:
    pitch = cell + GAP
    rows, rest = divmod(count, columns)
    parts = []
    if rows:
        parts.append(f'<rect fill="url(#{pattern_id})" y="{bottom - rows * pitch + GAP}" width="{columns * pitch - GAP}" height="{rows * pitch - GAP}"/>')
    if rest:
        parts.append(f'<rect fill="url(#{pattern_id})" y="{bottom - (rows + 1) * pitch + GAP}" width="{rest * pitch - GAP}" height="{cell}"/>')
    return f'<g transform="translate({x} 0)">{"".join(parts)}</g>'


def scene(benchmark: dict) -> str:
    spec = benchmark["scene"]
    cell = spec["cell"]
    pitch = cell + GAP
    pattern_id = f'blocks-{benchmark["id"]}'
    if spec["kind"] == "map":
        size = spec["chunks"] * cell
        return (
            f'<svg class="bench-scene bench-scene--map" viewBox="0 0 {size} {size}" width="{size}" height="{size}" aria-hidden="true">'
            f'<defs><pattern id="{pattern_id}" width="{cell}" height="{cell}" patternUnits="userSpaceOnUse"><path class="scene-grid" d="M{cell} 0V{cell}H0" fill="none"/></pattern></defs>'
            f'<image href="./{WORLD_MAP}" width="{size}" height="{size}" preserveAspectRatio="none"/>'
            f'<rect fill="url(#{pattern_id})" width="{size}" height="{size}"/>'
            f"</svg>"
        )
    columns = spec["columns"]
    counts = spec["bots"] if spec["kind"] == "servers" else [spec["count"]]
    tower = columns * pitch - GAP
    rows = max(-(-count // columns) for count in counts)
    slab = cell if spec["kind"] == "servers" else 0
    height = rows * pitch - GAP + (slab + GAP * 2 if slab else 0)
    width = len(counts) * tower + (len(counts) - 1) * SERVER_GAP
    stacks = []
    for index, count in enumerate(counts):
        x = index * (tower + SERVER_GAP)
        stacks.append(block_stack(pattern_id, count, columns, cell, x, rows * pitch - GAP))
        if slab:
            stacks.append(f'<rect class="scene-server" x="{x}" y="{height - slab}" width="{tower}" height="{slab}" rx="2"/>')
    return (
        f'<svg class="bench-scene" viewBox="0 0 {width} {height}" width="{width}" height="{height}" aria-hidden="true">'
        f"<defs>{block_pattern(pattern_id, cell)}</defs>{''.join(stacks)}</svg>"
    )


def number(value: float, decimals: int) -> str:
    return f"{value:,.{decimals}f}"


def unit_gap(group: dict) -> str:
    return "" if group["unit"].startswith("%") else " "


def shown(group: dict) -> tuple[str, dict]:
    rows = group["rows"]
    if len(rows) == 1:
        return rows[0]["label"], rows[0]
    combine = COMBINE[group["combine"]]
    present = [side for side in SERIES if all(side in row for row in rows)]
    return group["combined"], {side: combine([row[side] for row in rows]) for side in present}


def bar(side: str, value: float, peak: float, group: dict, index: int, logos: dict) -> str:
    return (
        f'<li class="bench-bar bench-bar--{side}" data-side="{side}" data-value="{round(value, group["decimals"])}" style="--share: {value / peak:.4f}; --i: {index}">'
        f'<span class="bench-name">{mark(side, logos)}{SERIES[side]}</span>'
        f'<span class="bench-value"><span data-count="{value}" data-decimals="{group["decimals"]}">{number(value, group["decimals"])}</span>{unit_gap(group)}{html.escape(group["unit"])}</span>'
        f'<span class="bench-track" aria-hidden="true"><span class="bench-fill"></span></span>'
        f"</li>"
    )


def absent(side: str, group: dict, logos: dict) -> str:
    return (
        f'<li class="bench-bar bench-bar--{side} bench-bar--absent" data-side="{side}">'
        f'<span class="bench-name">{mark(side, logos)}{SERIES[side]}</span>'
        f'<span class="bench-value">{html.escape(group["missing"])}</span>'
        f'<span class="bench-track" aria-hidden="true"></span>'
        f"</li>"
    )


def panel(group: dict, logos: dict) -> str:
    caption, values = shown(group)
    peak = max(values[side] for side in SERIES if side in values)
    rows = [
        bar(side, values[side], peak, group, index, logos) if side in values else absent(side, group, logos)
        for index, side in enumerate(SERIES)
        if side in values or "missing" in group
    ]
    return (
        f'<figure class="bench-panel" data-better="{html.escape(group["better"])}" data-worse="{html.escape(group["worse"])}">'
        f'<figcaption><b>{html.escape(group["name"])}</b><span>{html.escape(caption)}</span></figcaption>'
        f'<p class="bench-verdict" hidden></p>'
        f'<ul class="bench-bars">{"".join(rows)}</ul></figure>'
    )


def section(benchmark: dict, logos: dict) -> str:
    title_id = f'bench-{benchmark["id"]}'
    panels = "".join(panel(group, logos) for group in benchmark["groups"])
    return (
        f'<section class="bench" id="test-{benchmark["id"]}" aria-labelledby="{title_id}" data-bench-test>\n'
        f'      <div class="container">\n'
        f'        <div class="bench-intro">\n'
        f'          <div class="bench-copy">\n'
        f'            <h2 id="{title_id}">{html.escape(benchmark["title"])} <span class="accent">{html.escape(benchmark["accent"])}</span></h2>\n'
        f'            <p>{html.escape(benchmark["setup"])}</p>\n'
        f"          </div>\n"
        f'          <div class="bench-stage">{scene(benchmark)}</div>\n'
        f"        </div>\n"
        f'        <div class="bench-panels" data-bench>{panels}</div>\n'
        f"      </div>\n"
        f"    </section>"
    )


def side_button(side: str, about: dict, logos: dict) -> str:
    kind = " bench-side--logo" if side in logos else ""
    button = f'<button type="button" class="bench-side bench-side--{side}{kind}" data-side="{side}" aria-pressed="true"'
    label = f"{mark(side, logos)}{SERIES[side]}" if side in logos else SERIES[side]
    if side not in about:
        return f"{button}>{label}</button>"
    return (
        f'<span class="bench-side-wrap">{button} aria-describedby="about-{side}">{label}</button>'
        f'<span class="bench-about" id="about-{side}" role="tooltip">{html.escape(about[side])}</span></span>'
    )


def picker(benchmarks: list[dict], about: dict, logos: dict) -> str:
    tabs = "".join(
        f'<button type="button" class="bench-tab" role="tab" id="tab-{benchmark["id"]}" aria-controls="test-{benchmark["id"]}" data-test="{benchmark["id"]}" aria-selected="false">{html.escape(benchmark["title"])}</button>'
        for benchmark in benchmarks
    )
    sides = "".join(side_button(side, about, logos) for side in SERIES if side != "calcite")
    return (
        f'<div class="bench-picker">\n'
        f'      <div class="container">\n'
        f'        <div class="bench-picker-inner">\n'
        f'          <div class="bench-tabs" role="tablist" aria-label="Tests" data-bench-tabs hidden>{tabs}</div>\n'
        f'          <div class="bench-sides" role="group" aria-label="Servers shown" data-bench-sides hidden>{sides}</div>\n'
        f"        </div>\n"
        f"      </div>\n"
        f"    </div>"
    )


def main() -> None:
    data = load()
    benchmarks = data["benchmarks"]
    page = PAGE.read_text(encoding="utf-8")
    match = MARKERS.search(page)
    if match is None:
        raise SystemExit("benchmarks.html has no <!-- benchmarks --> markers")
    body = "\n    " + "\n\n    ".join([picker(benchmarks, data["about"], data["logos"])] + [section(benchmark, data["logos"]) for benchmark in benchmarks]) + "\n    "
    page = page[: match.start(2)] + body + page[match.end(2):]
    PAGE.write_text(page, encoding="utf-8", newline="\n")
    print(f"{len(benchmarks)} benchmarks")


if __name__ == "__main__":
    main()
