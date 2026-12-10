import { receivePayment } from "./kofi.js";
import { imageFor, serveImage } from "./images.js";
import { overLimit, tooMany } from "./limits.js";
import { roadmapPage } from "./roadmap-page.js";
import { signedIn } from "./session.js";
import { now, SECONDS_PER_DAY } from "./shared.js";
import { supportPage } from "./support-page.js";
import { crashesPage } from "./stats/crashes.js";
import { LOGIN, login, logout, toLogin } from "./stats/login.js";
import { changePayment, paymentsPage } from "./stats/payments.js";
import { changeRoadmap, milestonesPage } from "./stats/roadmap.js";
import { serversPage } from "./stats/servers.js";
import { changeSponsor, sponsorsPage } from "./stats/sponsors.js";

const PING_FIELDS = {
  session: { type: "string", pattern: /^[0-9a-f]{16}$/ },
  build: { type: "string", max: 32 },
  os: { type: "string", max: 64 },
  arch: { type: "string", max: 16 },
  cores: { type: "integer", max: 4096 },
  memory_mb: { type: "integer", max: 16777216 },
  players: { type: "integer", max: 1000000 },
  entities: { type: "integer", max: 100000000 },
  tick_ms: { type: "number", max: 1000000 },
  uptime_s: { type: "integer", max: 1000000000 },
};
const CRASH_FIELDS = {
  build: { type: "string", max: 32 },
  description: { type: "string", max: 128 },
  thread: { type: "string", max: 64 },
  location: { type: "string", max: 256 },
};
const MAX_BODY = 2048;
const DOWNLOADS = "/downloads/";
const LIMITS = [
  { binding: "API_LIMIT", scope: "api", matches: (path) => path.startsWith("/api/") },
  { binding: "DOWNLOAD_LIMIT", scope: "downloads", matches: (path) => path.startsWith(DOWNLOADS) },
  { binding: "PAGE_LIMIT", scope: "pages", matches: (path) => path === "/support" || path === "/roadmap" || path === "/stats" || path.startsWith("/stats/") || imageFor(path) !== null },
];

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const limit = LIMITS.find((rule) => rule.matches(url.pathname));
    if (limit !== undefined && (await overLimit(env[limit.binding], request, limit.scope))) return tooMany();
    if (url.pathname === "/api/usage") {
      return request.method === "POST" ? receive(request, env, "pings", PING_FIELDS) : new Response(null, { status: 405 });
    }
    if (url.pathname === "/api/crash") {
      return request.method === "POST" ? receive(request, env, "crashes", CRASH_FIELDS) : new Response(null, { status: 405 });
    }
    if (url.pathname.startsWith(DOWNLOADS)) {
      return request.method === "GET" || request.method === "HEAD" ? download(url, env) : new Response(null, { status: 405 });
    }
    if (url.pathname === "/api/kofi") {
      return request.method === "POST" ? receivePayment(request, env) : new Response(null, { status: 405 });
    }
    if (url.pathname === LOGIN) {
      return login(request, env, url);
    }
    if (url.pathname === "/stats" || url.pathname.startsWith("/stats/")) {
      if (await signedIn(request, env)) return stats(request, env, url);
      return request.method === "GET" || request.method === "HEAD" ? toLogin(url) : new Response("Sign in first", { status: 401 });
    }
    const image = imageFor(url.pathname);
    if (image !== null) {
      return serveImage(image, url, env);
    }
    if (url.pathname === "/support") {
      return supportPage(request, env);
    }
    if (url.pathname === "/roadmap") {
      return roadmapPage(request, env);
    }
    return env.ASSETS.fetch(request);
  },

  async scheduled(_controller, env) {
    const oldest = now() - Number(env.KEEP_DAYS) * SECONDS_PER_DAY;
    await env.DB.batch(["pings", "crashes"].map((table) => env.DB.prepare(`DELETE FROM ${table} WHERE at < ?1`).bind(oldest)));
  },
};

function stats(request, env, url) {
  const reading = request.method === "GET" || request.method === "HEAD";
  const image = imageFor(url.pathname);
  if (image !== null) return serveImage(image, url, env);
  switch (url.pathname) {
    case "/stats":
      return reading ? serversPage(env) : new Response(null, { status: 405 });
    case "/stats/crashes":
      return reading ? crashesPage(env) : new Response(null, { status: 405 });
    case "/stats/kofi":
      return reading ? paymentsPage(env) : changePayment(request, env);
    case "/stats/sponsors":
      return reading ? sponsorsPage(env, url) : changeSponsor(request, env);
    case "/stats/logout":
      return logout(request);
    case "/stats/roadmap":
      return reading ? milestonesPage(env, url) : changeRoadmap(request, env);
    default:
      return new Response("Not found", { status: 404 });
  }
}

async function receive(request, env, table, fields) {
  const text = await request.text();
  if (text.length > MAX_BODY) return new Response(null, { status: 413 });
  let ping;
  try {
    ping = JSON.parse(text);
  } catch {
    return new Response(null, { status: 400 });
  }
  if (!valid(ping, fields)) return new Response(null, { status: 400 });
  const names = Object.keys(fields);
  const columns = ["at", ...names].join(", ");
  const slots = ["?1", ...names.map((_, index) => `?${index + 2}`)].join(", ");
  await env.DB.prepare(`INSERT INTO ${table} (${columns}) VALUES (${slots})`).bind(now(), ...names.map((name) => ping[name])).run();
  return new Response(null, { status: 204 });
}

function valid(ping, fields) {
  if (typeof ping !== "object" || ping === null || Array.isArray(ping)) return false;
  return Object.entries(fields).every(([name, rule]) => {
    const value = ping[name];
    if (rule.type === "string") {
      return typeof value === "string" && value.length <= (rule.max ?? value.length) && (!rule.pattern || rule.pattern.test(value));
    }
    const number = rule.type === "integer" ? Number.isInteger(value) : Number.isFinite(value);
    return number && value >= 0 && value <= rule.max;
  });
}

async function download(url, env) {
  if (env.DOWNLOADS_PAUSED !== "false") {
    return new Response("Calcite downloads are temporarily paused.", {
      status: 503,
      headers: { "Cache-Control": "no-store" },
    });
  }
  const name = url.pathname.slice(DOWNLOADS.length);
  const file = name === "" ? null : await env.DOWNLOADS.get(name);
  if (file === null) return new Response("Not found", { status: 404 });
  const headers = new Headers({
    "Content-Type": "application/octet-stream",
    "Content-Disposition": `attachment; filename="${name.split("/").pop()}"`,
    ETag: file.httpEtag,
    "Cache-Control": "no-cache",
  });
  return new Response(file.body, { headers });
}
