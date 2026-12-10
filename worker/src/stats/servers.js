import { escape, now, SECONDS_PER_DAY } from "../shared.js";
import { bar, empty, page, panel, tiles } from "./page.js";

export async function serversPage(env) {
  const since = now() - Number(env.ACTIVE_MINUTES) * 60;
  const historyStart = now() - Number(env.HISTORY_DAYS) * SECONDS_PER_DAY;
  const latest = `SELECT p.* FROM pings p JOIN (SELECT session, MAX(at) AS at FROM pings WHERE at >= ?1 GROUP BY session) l ON p.session = l.session AND p.at = l.at`;
  const [totals, builds, systems, history] = await env.DB.batch([
    env.DB.prepare(`SELECT COUNT(*) AS servers, COALESCE(SUM(players), 0) AS players, COALESCE(SUM(entities), 0) AS entities, AVG(tick_ms) AS tick, AVG(memory_mb) AS memory FROM (${latest})`).bind(since),
    env.DB.prepare(`SELECT build AS name, COUNT(*) AS servers FROM (${latest}) GROUP BY build ORDER BY servers DESC`).bind(since),
    env.DB.prepare(`SELECT os || ' ' || arch AS name, COUNT(*) AS servers FROM (${latest}) GROUP BY name ORDER BY servers DESC`).bind(since),
    env.DB.prepare(`SELECT at / ${SECONDS_PER_DAY} AS day, COUNT(DISTINCT session) AS servers, AVG(players) AS players FROM pings WHERE at >= ?1 GROUP BY day ORDER BY day DESC`).bind(historyStart),
  ]);
  const total = totals.results[0];
  const body = `${tiles([
    { value: total.servers, label: "Servers online" },
    { value: total.players, label: "Players online" },
    { value: total.entities, label: "Entities loaded" },
    { value: format(total.tick), unit: "ms", label: "Average tick" },
    { value: format(total.memory), unit: "MB", label: "Average memory" },
  ])}
<div class="admin-panels">
${panel("Builds", breakdown(builds.results))}
${panel("Systems", breakdown(systems.results))}
${panel(`Last ${env.HISTORY_DAYS} days`, days(history.results), true)}
</div>
<p class="admin-note">A server counts as online when it reported in the last ${env.ACTIVE_MINUTES} minutes. Each start is a new run.</p>`;
  return page("servers", "Servers", body);
}

function breakdown(rows) {
  if (rows.length === 0) return empty("No servers online.");
  const most = Math.max(...rows.map((row) => row.servers));
  const lines = rows.map((row) => `<tr><td>${escape(row.name)}</td><td class="num">${row.servers}</td>${bar(row.servers, most)}</tr>`).join("");
  return `<div class="admin-scroll"><table class="admin-table"><tr><th>Name</th><th class="num">Servers</th><th></th></tr>${lines}</table></div>`;
}

function days(rows) {
  if (rows.length === 0) return empty("No reports yet.");
  const most = Math.max(...rows.map((row) => row.servers));
  const lines = rows.map((row) => `<tr><td>${new Date(row.day * SECONDS_PER_DAY * 1000).toISOString().slice(0, 10)}</td><td class="num">${row.servers}</td>${bar(row.servers, most)}<td class="num">${format(row.players)}</td></tr>`).join("");
  return `<div class="admin-scroll"><table class="admin-table"><tr><th>Day</th><th class="num">Server runs</th><th></th><th class="num">Average players</th></tr>${lines}</table></div>`;
}

function format(value) {
  return value === null || value === undefined ? "0" : Number(value).toFixed(1);
}
