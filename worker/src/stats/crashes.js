import { escape, now, SECONDS_PER_DAY } from "../shared.js";
import { empty, page, panel, tiles } from "./page.js";

export async function crashesPage(env) {
  const historyStart = now() - Number(env.HISTORY_DAYS) * SECONDS_PER_DAY;
  const { results } = await env.DB.prepare("SELECT build, description, thread, location, COUNT(*) AS times, MAX(at) AS last FROM crashes WHERE at >= ?1 GROUP BY build, description, thread, location ORDER BY times DESC, last DESC").bind(historyStart).all();
  const total = results.reduce((sum, row) => sum + row.times, 0);
  const rows = results.map((row) => `<tr><td class="num">${row.times}</td><td><code>${escape(row.location || row.description)}</code></td><td>${escape(row.thread)}</td><td>${escape(row.build)}</td><td>${new Date(row.last * 1000).toISOString().slice(0, 16).replace("T", " ")}</td></tr>`).join("");
  const table = rows === "" ? empty(`No crashes in the last ${env.HISTORY_DAYS} days.`) : `<div class="admin-scroll"><table class="admin-table"><tr><th class="num">Times</th><th>Where</th><th>Thread</th><th>Build</th><th>Last</th></tr>${rows}</table></div>`;
  const body = `${tiles([
    { value: total, label: `Crashes in ${env.HISTORY_DAYS} days` },
    { value: results.length, label: "Different places" },
  ])}
<div class="admin-panels">${panel("By place", table, true)}</div>`;
  return page("crashes", "Crashes", body);
}
