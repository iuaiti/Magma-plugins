import json
import re
import tomllib
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent / "site"
DATA = SITE / "data" / "calculator.toml"
PAGE = SITE / "calculator.html"
MARKERS = re.compile(r"(<!-- calculator -->)(.*?)(<!-- /calculator -->)", re.S)
SIDES = ("calcite", "vanilla")


def check(data: dict) -> None:
    for key in ("reserve_mb", "cpu_fill", "memory", "cores", "players", "loads"):
        if key not in data:
            raise SystemExit(f"calculator.toml needs {key}")
    if not 0 < data["cpu_fill"] <= 1:
        raise SystemExit("cpu_fill must be above 0 and at most 1")
    memory, cores = data["memory"], data["cores"]
    if not memory["min_gb"] <= memory["start_gb"] <= memory["max_gb"]:
        raise SystemExit("memory start_gb must sit between min_gb and max_gb")
    if not 1 <= cores["min"] <= cores["start"] <= cores["max"]:
        raise SystemExit("cores start must sit between min and max")
    if memory["min_gb"] * 1024 <= data["reserve_mb"]:
        raise SystemExit("min_gb must leave memory after reserve_mb")
    players = [load["players"] for load in data["loads"]]
    if players != sorted(set(players)):
        raise SystemExit("loads must have distinct players in rising order")
    if data["players"]["start"] not in players:
        raise SystemExit("players start must be one of the loads")
    for load in data["loads"]:
        for side in SIDES:
            if load[f"{side}_mb"] <= 0 or load[f"{side}_cpu"] <= 0:
                raise SystemExit(f'{load["players"]} players needs positive {side} values')


def main() -> None:
    data = tomllib.loads(DATA.read_text(encoding="utf-8"))
    check(data)
    block = json.dumps(data, separators=(",", ":"))
    page = PAGE.read_text(encoding="utf-8")
    if not MARKERS.search(page):
        raise SystemExit("calculator.html has no calculator markers")
    written = MARKERS.sub(lambda match: f'{match.group(1)}<script type="application/json" id="calculator-data">{block}</script>{match.group(3)}', page)
    PAGE.write_text(written, encoding="utf-8", newline="\n")
    print(f'{len(data["loads"])} loads')


if __name__ == "__main__":
    main()
