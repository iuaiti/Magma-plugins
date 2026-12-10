import { escape } from "./shared.js";
import { IMAGES } from "./images.js";
import { supporter } from "./supporters.js";

const WIDE = { columns: 6, big: 3, small: 2, become: 2 };

const SUPPORTERS = 500;

export async function supportPage(request, env) {
  const page = await env.ASSETS.fetch(request);
  if (page.status !== 200 || !(page.headers.get("Content-Type") ?? "").startsWith("text/html")) return page;
  const [sponsors, supporters] = await env.DB.batch([
    env.DB.prepare("SELECT id, name, url, description, featured, name_in_logo, updated, logo_type IS NOT NULL AS has_logo FROM sponsors WHERE shown = 1 ORDER BY featured DESC, created"),
    env.DB.prepare(`SELECT from_name, SUM(amount_cents) AS total FROM payments WHERE public = 1 AND from_name NOT IN (SELECT kofi_name FROM sponsors WHERE kofi_name <> '') GROUP BY from_name ORDER BY total DESC, MAX(at) DESC LIMIT ${SUPPORTERS}`),
  ]);
  let rewriter = new HTMLRewriter();
  if (sponsors.results.length > 0) {
    rewriter = rewriter
      .on("#sponsors", { element: (element) => element.removeAttribute("hidden") })
      .on("#sponsors .sponsor-grid", { element: (element) => element.prepend(sponsors.results.map(tile).join(""), { html: true }) })
      .on("#sponsors .sponsor-tile--become", { element: (element) => element.setAttribute("style", `--wide: ${leftInRow(sponsors.results)}`) });
  }
  if (supporters.results.length > 0) {
    rewriter = rewriter
      .on("#supporters", { element: (element) => element.removeAttribute("hidden") })
      .on("#supporters .supporter-list", { element: (element) => element.setInnerContent(supporters.results.map(supporter).join(""), { html: true }) });
  }
  const response = rewriter.transform(page);
  const headers = new Headers(response.headers);
  headers.delete("ETag");
  headers.set("Cache-Control", "no-cache");
  return new Response(response.body, { status: 200, headers });
}

function tile(sponsor) {
  const named = sponsor.has_logo && sponsor.name_in_logo;
  const logo = sponsor.has_logo ? `<img src="${IMAGES.logo.public}${sponsor.id}?v=${sponsor.updated}" alt="${named ? escape(sponsor.name) : ""}" loading="lazy">` : "";
  const name = named ? "" : `<span class="sponsor-tile-name">${escape(sponsor.name)}</span>`;
  const text = sponsor.description === "" ? "" : `<span class="sponsor-tile-text">${escape(sponsor.description)}</span>`;
  const size = sponsor.featured ? " sponsor-tile--big" : "";
  return `<a class="sponsor-tile${size}" href="${escape(sponsor.url)}" rel="sponsored noopener">${logo}${name}${text}</a>`;
}

function leftInRow(sponsors) {
  let used = 0;
  for (const sponsor of sponsors) {
    const span = sponsor.featured ? WIDE.big : WIDE.small;
    if (used + span > WIDE.columns) used = 0;
    used = (used + span) % WIDE.columns;
  }
  const left = WIDE.columns - used;
  return used === 0 || left < WIDE.become ? WIDE.columns : left;
}
