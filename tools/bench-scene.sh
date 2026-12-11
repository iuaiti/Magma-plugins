#!/usr/bin/env bash
set -euo pipefail

side=${1:?usage: bench-scene.sh vanilla|ours|<a folder in .rivals> <scene in tools/bench-scenes> [seconds] [port]}
scene=${2:?usage: bench-scene.sh vanilla|ours|<a folder in .rivals> <scene in tools/bench-scenes> [seconds] [port]}
seconds=${3:-60}
source "$(dirname "$0")/bench-common.sh"
port=${4:-$(free_port)}
dir=$scratch
file=$root/tools/bench-scenes/$scene.txt
[[ -f $file ]] || { echo "no scene $file" >&2; exit 2; }

write_config "$dir" "server-port=$port"
start_server "$side" "$dir" server console
wait_for "$dir/log" 'Done (' 180 "$server"
echo "gamerule spawn_mobs false" >&"$console"
send_scene "$file"
echo "say scene built" >&"$console"
wait_for "$dir/log" 'scene built' 600 "$server"
sleep "${BENCH_SETTLE:-20}"
if [[ -n ${BENCH_PERF:-} ]]; then
  perf record -F 499 -g -p "$server" -o "$BENCH_PERF" -- sleep 20 > /dev/null 2>&1
fi
if [[ -n ${BENCH_COUNT:-} ]]; then
  perf stat -e instructions:u,cycles:u -p "$server" -o "$BENCH_COUNT" -- sleep 20 > /dev/null 2>&1
fi
cpu_before=$(cpu_ticks "$server")
for (( sample = 0; sample < seconds; sample += 5 )); do
  sleep 5
  echo "tick query" >&"$console"
done
cpu_after=$(cpu_ticks "$server")
resources=$(resources "$server" $((cpu_after - cpu_before)) "$seconds")
settled=$(settled_memory "$side" "$server")
echo "stop" >&"$console"
exec {console}>&-
wait "$server" || true
echo "== $side, scene $scene"
echo "$resources"
echo "$settled"
awk '
  /Average time per tick/ { match($0, /tick: [0-9.]+/); sum += substr($0, RSTART + 6, RLENGTH - 6); count++ }
  /Percentiles/ { match($0, /P99: [0-9.]+/); value = substr($0, RSTART + 5, RLENGTH - 5); if (value > p99) p99 = value }
  END { if (count) printf "average tick %.1f ms, worst P99 %.1f ms\n", sum / count, p99; else print "no tick query answered" }
' "$dir/log"
