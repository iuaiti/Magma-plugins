import { IMAGE_TYPES, IMAGES, readImage } from "../images.js";
import { date, escape, money, now } from "../shared.js";
import { empty, page, panel, redirect, sameOrigin } from "./page.js";

const LIMITS = { name: 80, url: 300, description: 200, kofi_name: 128 };
const FLAGS = ["shown", "featured", "name_in_logo"];
const HOME = "/stats/sponsors";

export async function sponsorsPage(env, url) {
  const [sponsors, paid] = await env.DB.batch([
    env.DB.prepare("SELECT id, name, url, description, kofi_name, shown, featured, name_in_logo, updated, logo_type IS NOT NULL AS has_logo FROM sponsors ORDER BY shown DESC, featured DESC, created"),
    env.DB.prepare("SELECT from_name, currency, SUM(amount_cents) AS cents, MAX(at) AS last FROM payments GROUP BY from_name, currency"),
  ]);
  const editing = sponsors.results.find((sponsor) => String(sponsor.id) === url.searchParams.get("edit"));
  if (editing || url.searchParams.has("new")) return formPage(editing, url.searchParams.get("new") ?? "");
  const byName = new Map();
  for (const row of paid.results) byName.set(row.from_name, [...(byName.get(row.from_name) ?? []), row]);
  const cards = sponsors.results.map((sponsor) => card(sponsor, byName.get(sponsor.kofi_name) ?? [])).join("");
  const body = cards === ""
    ? `<div class="admin-panels">${panel("No sponsors yet", empty('Add one with the button above, or press Make sponsor next to a payment in <a href="/stats/kofi">Ko-fi</a>.'), true)}</div>`
    : `<div class="admin-sponsors">${cards}</div>`;
  return page("sponsors", "Sponsors", body, `<a class="button" href="${HOME}?new">Add a sponsor</a>`);
}

function card(sponsor, payments) {
  const logo = sponsor.has_logo ? `<img src="${IMAGES.logo.admin}${sponsor.id}?v=${sponsor.updated}" alt="">` : `<span>${escape(sponsor.name.slice(0, 1).toUpperCase())}</span>`;
  const total = payments.length === 0 ? "Nothing yet" : payments.map((row) => money(row.cents, row.currency)).join(", ");
  const last = payments.length === 0 ? "" : `<div><dt>Last payment</dt><dd>${date(Math.max(...payments.map((row) => row.last)))}</dd></div>`;
  const pills = `<span class="admin-pill${sponsor.shown ? " admin-pill--on" : ""}">${sponsor.shown ? "On the site" : "Hidden"}</span>${sponsor.featured ? '<span class="admin-pill">Big tile</span>' : ""}`;
  const warning = escape(JSON.stringify(`Delete ${sponsor.name}? This can't be undone.`));
  return `<article class="admin-sponsor">
<div class="admin-sponsor-top"><div class="admin-logo">${logo}</div><div><h2>${escape(sponsor.name)}</h2><div class="admin-pills">${pills}</div></div></div>
${sponsor.description ? `<p>${escape(sponsor.description)}</p>` : ""}
<dl class="admin-facts"><div><dt>Paid</dt><dd>${total}</dd></div>${last}<div><dt>Ko-fi name</dt><dd>${escape(sponsor.kofi_name) || "None"}</dd></div><div><dt>Link</dt><dd><a href="${escape(sponsor.url)}" rel="noopener">${escape(sponsor.url.replace(/^https?:\/\//, ""))}</a></dd></div></dl>
<div class="admin-actions"><a class="button button--small button--quiet" href="${HOME}?edit=${sponsor.id}">Edit</a><form method="post" action="${HOME}"><input type="hidden" name="id" value="${sponsor.id}"><button class="button button--small button--quiet" name="action" value="toggle">${sponsor.shown ? "Hide" : "Show"}</button></form><form method="post" action="${HOME}" onsubmit="return confirm(${warning})"><input type="hidden" name="id" value="${sponsor.id}"><button class="admin-link admin-link--danger" name="action" value="delete">Delete</button></form></div>
</article>`;
}

function formPage(editing, fresh) {
  const value = (field) => escape(editing ? editing[field] : field === "name" || field === "kofi_name" ? fresh : "");
  const checked = (field, fallback) => ((editing ? editing[field] : fallback) ? " checked" : "");
  const current = editing?.has_logo ? `<img class="admin-current-logo" src="${IMAGES.logo.admin}${editing.id}?v=${editing.updated}" alt="">` : "";
  const form = `<form class="admin-form" method="post" action="${HOME}" enctype="multipart/form-data">
${editing ? `<input type="hidden" name="id" value="${editing.id}">` : ""}
<label>Name<input name="name" required maxlength="${LIMITS.name}" value="${value("name")}"></label>
<label>Link<input name="url" type="url" required maxlength="${LIMITS.url}" placeholder="https://" value="${value("url")}"></label>
<label>Description<textarea name="description" maxlength="${LIMITS.description}" rows="2">${value("description")}</textarea></label>
<label>Ko-fi name<input name="kofi_name" maxlength="${LIMITS.kofi_name}" value="${value("kofi_name")}"></label>
<label>Logo${current}<input name="logo" type="file" accept="${IMAGE_TYPES.join(",")}"></label>
<label class="admin-check"><input name="shown" type="checkbox"${checked("shown", 1)}>Show on the support page</label>
<label class="admin-check"><input name="featured" type="checkbox"${checked("featured", 0)}>Big tile</label>
<label class="admin-check"><input name="name_in_logo" type="checkbox"${checked("name_in_logo", 0)}>The logo already shows the name</label>
<div class="admin-actions admin-actions--start"><button class="button" name="action" value="save">Save</button><a class="button button--quiet" href="${HOME}">Cancel</a></div>
</form>`;
  return page("sponsors", editing ? `Edit ${editing.name}` : "Add a sponsor", `<div class="admin-panels">${panel("Details", form, true)}</div>`);
}

export async function changeSponsor(request, env) {
  if (request.method !== "POST") return new Response(null, { status: 405 });
  if (!sameOrigin(request)) return new Response("Forbidden", { status: 403 });
  let data;
  try {
    data = await request.formData();
  } catch {
    return new Response("Bad form", { status: 400 });
  }
  const id = data.has("id") ? Number(data.get("id")) : null;
  if (id !== null && !Number.isInteger(id)) return new Response("Bad sponsor", { status: 400 });
  const action = data.get("action");
  if (action === "delete" || action === "toggle") {
    if (id === null) return new Response("Bad sponsor", { status: 400 });
    const statement = action === "delete" ? "DELETE FROM sponsors WHERE id = ?1" : "UPDATE sponsors SET shown = 1 - shown, updated = ?2 WHERE id = ?1";
    await env.DB.prepare(statement).bind(...(action === "delete" ? [id] : [id, now()])).run();
    return redirect(HOME);
  }
  if (action !== "save") return new Response("Bad action", { status: 400 });
  const fields = readFields(data);
  if (typeof fields === "string") return new Response(fields, { status: 400 });
  const logo = await readImage(data.get("logo"), "logo");
  if (typeof logo === "string") return new Response(logo, { status: 400 });
  const values = [fields.name, fields.url, fields.description, fields.kofi_name, fields.shown, fields.featured, fields.name_in_logo, now()];
  if (id === null) {
    await env.DB.prepare("INSERT INTO sponsors (name, url, description, kofi_name, shown, featured, name_in_logo, updated, created, logo, logo_type) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10)")
      .bind(...values, logo?.bytes ?? null, logo?.type ?? null)
      .run();
  } else if (logo === null) {
    await env.DB.prepare("UPDATE sponsors SET name = ?1, url = ?2, description = ?3, kofi_name = ?4, shown = ?5, featured = ?6, name_in_logo = ?7, updated = ?8 WHERE id = ?9").bind(...values, id).run();
  } else {
    await env.DB.prepare("UPDATE sponsors SET name = ?1, url = ?2, description = ?3, kofi_name = ?4, shown = ?5, featured = ?6, name_in_logo = ?7, updated = ?8, logo = ?9, logo_type = ?10 WHERE id = ?11")
      .bind(...values, logo.bytes, logo.type, id)
      .run();
  }
  return redirect(HOME);
}

function readFields(data) {
  const fields = {};
  for (const [name, max] of Object.entries(LIMITS)) {
    const value = data.get(name) ?? "";
    if (typeof value !== "string" || value.length > max) return `${name} is too long`;
    fields[name] = value.trim();
  }
  if (fields.name === "") return "The name is empty";
  let link;
  try {
    link = new URL(fields.url);
  } catch {
    return "The link isn't a web address";
  }
  if (link.protocol !== "https:" && link.protocol !== "http:") return "The link must start with https://";
  for (const flag of FLAGS) fields[flag] = data.get(flag) === "on" ? 1 : 0;
  return fields;
}
