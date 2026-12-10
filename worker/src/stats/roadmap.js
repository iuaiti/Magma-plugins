import { IMAGE_TYPES, IMAGES, readImage } from "../images.js";
import { CHECK, roadmapPanel } from "../roadmap-page.js";
import { ICONS, iconSvg } from "../roadmap-icons.js";
import { loadRoadmap, PROGRESS_KEY, percentText, readPercent } from "../roadmap.js";
import { escape, now } from "../shared.js";
import { page, panel, redirect, sameOrigin } from "./page.js";

const HOME = "/stats/roadmap";
const MAX_TITLE = 60;
const KEEP = "keep";
const MAX_DESCRIPTION = 600;

export async function milestonesPage(env, url) {
  const roadmap = await loadRoadmap(env);
  const editing = roadmap.milestones.find((milestone) => String(milestone.id) === url.searchParams.get("edit"));
  if (editing || url.searchParams.has("new")) return formPage(editing);
  const tools = `<span class="roadmap-knob" role="slider" tabindex="0" aria-label="Progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${roadmap.progress}"></span><span class="roadmap-ghost" hidden><b></b></span>`;
  const body = `<div class="roadmap-panel roadmap-editor" data-roadmap-editor>${roadmapPanel(roadmap, tools)}</div>
${dialog()}`;
  const head = `  <link rel="stylesheet" href="/roadmap.css">
  <script src="/stats-roadmap.js" defer></script>
`;
  return page("roadmap", "Roadmap", body, `<div class="admin-actions"><a class="button button--quiet" href="/roadmap">See the page</a><a class="button" href="${HOME}?new" data-new-milestone>Add a milestone</a></div>`, head);
}

function dialog() {
  return `<dialog class="admin-dialog" id="milestone-dialog" aria-labelledby="milestone-dialog-title">
<form class="admin-form" method="post" action="${HOME}" enctype="multipart/form-data">
<h2 id="milestone-dialog-title"></h2>
<input type="hidden" name="action" value="save"><input type="hidden" name="id">
<label>Title<input name="title" required maxlength="${MAX_TITLE}" autocomplete="off"></label>
<label>Description<textarea name="description" rows="3" maxlength="${MAX_DESCRIPTION}"></textarea></label>
<label>At, in %<input name="percent" type="number" min="0" max="100" step="0.1" required></label>
${iconPicker("", null)}
<div class="admin-actions admin-actions--start"><button class="button">Save</button><button class="button button--quiet" type="button" data-close>Cancel</button><button class="admin-link admin-link--danger" type="button" data-delete>Delete</button></div>
</form>
</dialog>`;
}

function iconPicker(selected, upload) {
  const choice = (value, label, picture, hidden = false, kind = "") =>
    `<label class="icon-choice${kind}" title="${label}"${hidden ? " hidden" : ""}${value === KEEP ? " data-keep" : ""}><input type="radio" name="preset" value="${value}" aria-label="${label}"${value === selected ? " checked" : ""}>${picture}</label>`;
  const keep = choice(KEEP, "Uploaded", `<img src="${upload ?? ""}" alt="">`, upload === null);
  const presets = [...ICONS.values()].map((icon) => choice(icon.name, icon.label, iconSvg(icon.name))).join("");
  return `<fieldset class="icon-picker"><legend>Icon</legend><div class="icon-choices">${keep}${choice("", "Default", CHECK, false, " icon-choice--check")}${presets}</div></fieldset>
<label>Upload an icon<input name="icon" type="file" accept="${IMAGE_TYPES.join(",")}"></label>`;
}

function formPage(editing) {
  const upload = editing?.has_icon ? `${IMAGES.icon.admin}${editing.id}?v=${editing.updated}` : null;
  const selected = upload !== null ? KEEP : ICONS.has(editing?.preset) ? editing.preset : "";
  const form = `<form class="admin-form" method="post" action="${HOME}" enctype="multipart/form-data">
${editing ? `<input type="hidden" name="id" value="${editing.id}">` : ""}
<label>Title<input name="title" required maxlength="${MAX_TITLE}" value="${escape(editing?.title ?? "")}"></label>
<label>Description<textarea name="description" rows="3" maxlength="${MAX_DESCRIPTION}">${escape(editing?.description ?? "")}</textarea></label>
<label>At, in %<input name="percent" type="number" min="0" max="100" step="0.1" required value="${editing ? percentText(editing.percent) : ""}"></label>
${iconPicker(selected, upload)}
<div class="admin-actions admin-actions--start"><button class="button" name="action" value="save">Save</button><a class="button button--quiet" href="${HOME}">Cancel</a></div>
</form>`;
  return page("roadmap", editing ? `Edit ${editing.title}` : "Add a milestone", `<div class="admin-panels">${panel("Details", form, true)}</div>`);
}

export async function changeRoadmap(request, env) {
  if (request.method !== "POST") return new Response(null, { status: 405 });
  if (!sameOrigin(request)) return new Response("Forbidden", { status: 403 });
  let data;
  try {
    data = await request.formData();
  } catch {
    return new Response("Bad form", { status: 400 });
  }
  const action = data.get("action");
  if (action === "progress") {
    const progress = readPercent(data.get("progress"));
    if (progress === null) return new Response("The progress must be a number from 0 to 100", { status: 400 });
    await env.DB.prepare("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2").bind(PROGRESS_KEY, String(progress)).run();
    return redirect(HOME);
  }
  const id = data.has("id") ? Number(data.get("id")) : null;
  if (id !== null && !Number.isInteger(id)) return new Response("Bad milestone", { status: 400 });
  if (action === "delete") {
    if (id === null) return new Response("Bad milestone", { status: 400 });
    await env.DB.prepare("DELETE FROM milestones WHERE id = ?1").bind(id).run();
    return redirect(HOME);
  }
  if (action !== "save") return new Response("Bad action", { status: 400 });
  const title = data.get("title");
  if (typeof title !== "string" || title.trim() === "" || title.length > MAX_TITLE) return new Response(`The title must be 1 to ${MAX_TITLE} characters`, { status: 400 });
  const percent = readPercent(data.get("percent"));
  if (percent === null) return new Response("The position must be a number from 0 to 100", { status: 400 });
  const icon = await readImage(data.get("icon"), "icon");
  if (typeof icon === "string") return new Response(icon, { status: 400 });
  const description = data.get("description");
  if (description !== null && (typeof description !== "string" || description.length > MAX_DESCRIPTION)) return new Response(`The description must be at most ${MAX_DESCRIPTION} characters`, { status: 400 });
  const preset = data.has("preset") ? data.get("preset") : KEEP;
  if (preset !== KEEP && preset !== "" && !ICONS.has(preset)) return new Response("Unknown icon", { status: 400 });
  const text = description === null ? null : description.trim().replaceAll("\r\n", "\n") || null;
  if (id === null) {
    const chosen = icon === null && ICONS.has(preset) ? preset : null;
    await env.DB.prepare("INSERT INTO milestones (title, description, percent, updated, created, icon, icon_type, preset) VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7)").bind(title.trim(), text, percent, now(), icon?.bytes ?? null, icon?.type ?? null, chosen).run();
    return redirect(HOME);
  }
  const changes = [["title", title.trim()], ["percent", percent], ["updated", now()]];
  if (description !== null) changes.push(["description", text]);
  if (icon !== null) changes.push(["icon", icon.bytes], ["icon_type", icon.type], ["preset", null]);
  else if (preset !== KEEP) changes.push(["icon", null], ["icon_type", null], ["preset", preset === "" ? null : preset]);
  const columns = changes.map(([column], index) => `${column} = ?${index + 1}`).join(", ");
  await env.DB.prepare(`UPDATE milestones SET ${columns} WHERE id = ?${changes.length + 1}`).bind(...changes.map(([, value]) => value), id).run();
  return redirect(HOME);
}
