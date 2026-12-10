import { date, escape, money, now, SECONDS_PER_DAY } from "../shared.js";
import { empty, page, panel, redirect, sameOrigin, tiles } from "./page.js";

const RECENT = 100;
const CHANGES = new Map([
  ["toggle", "UPDATE payments SET public = 1 - public WHERE message_id = ?1"],
  ["delete", "DELETE FROM payments WHERE message_id = ?1"],
]);

export async function paymentsPage(env) {
  const monthStart = now() - 30 * SECONDS_PER_DAY;
  const [month, people, recent] = await env.DB.batch([
    env.DB.prepare("SELECT currency, SUM(amount_cents) AS cents, COUNT(*) AS payments FROM payments WHERE at >= ?1 GROUP BY currency ORDER BY cents DESC").bind(monthStart),
    env.DB.prepare("SELECT COUNT(DISTINCT from_name) AS members FROM payments WHERE at >= ?1 AND monthly = 1").bind(monthStart),
    env.DB.prepare(`SELECT * FROM payments ORDER BY at DESC LIMIT ${RECENT}`),
  ]);
  const totals = month.results.length === 0
    ? [{ value: "0", label: "Paid in the last 30 days" }]
    : month.results.map((row) => ({ value: money(row.cents, row.currency), label: "Paid in the last 30 days" }));
  const count = month.results.reduce((sum, row) => sum + row.payments, 0);
  const rows = recent.results.map(row).join("");
  const table = rows === "" ? empty("No payments yet. They show up here as soon as Ko-fi sends them.") : `<div class="admin-scroll"><table class="admin-table"><tr><th>Date</th><th>From</th><th>What</th><th class="num">Amount</th><th></th></tr>${rows}</table></div>`;
  const body = `${tiles([...totals, { value: count, label: "Payments in 30 days" }, { value: people.results[0].members, label: "Monthly supporters" }])}
<div class="admin-panels">${panel("Payments", table, true)}</div>`;
  return page("kofi", "Ko-fi", body);
}

function row(payment) {
  const what = `${escape(payment.tier ?? payment.kind)}${payment.monthly ? ' <span class="admin-pill admin-pill--on">Monthly</span>' : ""}`;
  const warning = escape(JSON.stringify(`Remove the payment from ${payment.from_name}? It can't be brought back.`));
  return `<tr><td>${date(payment.at)}</td><td>${escape(payment.from_name)}${payment.public ? "" : ' <span class="admin-pill">Private</span>'}</td><td>${what}</td><td class="num">${money(payment.amount_cents, payment.currency)}</td><td><div class="admin-actions"><a class="admin-link" href="/stats/sponsors?new=${encodeURIComponent(payment.from_name)}">Make sponsor</a><form method="post" action="/stats/kofi"><input type="hidden" name="message_id" value="${escape(payment.message_id)}"><button class="admin-link" name="action" value="toggle">${payment.public ? "Hide name" : "Show name"}</button></form><form method="post" action="/stats/kofi" onsubmit="return confirm(${warning})"><input type="hidden" name="message_id" value="${escape(payment.message_id)}"><button class="admin-link admin-link--danger" name="action" value="delete">Remove</button></form></div></td></tr>`;
}

export async function changePayment(request, env) {
  if (request.method !== "POST") return new Response(null, { status: 405 });
  if (!sameOrigin(request)) return new Response("Forbidden", { status: 403 });
  let data;
  try {
    data = await request.formData();
  } catch {
    return new Response("Bad form", { status: 400 });
  }
  const id = data.get("message_id");
  const change = CHANGES.get(data.get("action"));
  if (change === undefined || typeof id !== "string" || id.length === 0 || id.length > 64) return new Response("Bad payment", { status: 400 });
  await env.DB.prepare(change).bind(id).run();
  return redirect("/stats/kofi");
}
