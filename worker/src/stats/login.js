import { overLimit, tooMany } from "../limits.js";
import { endedCookie, passwordMatches, sessionCookie } from "../session.js";
import { escape } from "../shared.js";
import { sameOrigin, shell } from "./page.js";

export const LOGIN = "/stats/login";

export async function login(request, env, url) {
  if (request.method === "GET" || request.method === "HEAD") return loginPage(target(url.searchParams.get("next")), "");
  if (request.method !== "POST") return new Response(null, { status: 405 });
  if (!sameOrigin(request)) return new Response("Forbidden", { status: 403 });
  if (await overLimit(env.LOGIN_LIMIT, request, "login")) return tooMany();
  let data;
  try {
    data = await request.formData();
  } catch {
    return new Response("Bad form", { status: 400 });
  }
  const next = target(data.get("next"));
  if (!(await passwordMatches(data.get("password"), env))) return loginPage(next, "Wrong password", 401);
  return new Response(null, { status: 303, headers: { Location: next, "Set-Cookie": await sessionCookie(env) } });
}

export function logout(request) {
  if (request.method !== "POST") return new Response(null, { status: 405 });
  if (!sameOrigin(request)) return new Response("Forbidden", { status: 403 });
  return new Response(null, { status: 303, headers: { Location: LOGIN, "Set-Cookie": endedCookie() } });
}

export function toLogin(url) {
  return new Response(null, { status: 303, headers: { Location: `${LOGIN}?next=${encodeURIComponent(url.pathname + url.search)}` } });
}

function target(next) {
  return typeof next === "string" && /^\/stats(\/|\?|$)/.test(next) && !next.startsWith(LOGIN) ? next : "/stats";
}

function loginPage(next, error, status = 200) {
  const main = `<main class="admin-login patterned">
    <div class="admin-login-card">
      <img class="admin-login-picture" src="/images/reel-cliffs.webp" alt="" width="800" height="450">
      <form class="admin-login-form admin-form" method="post" action="${LOGIN}">
        <img class="admin-login-mark" src="/images/logo.svg" alt="" width="48" height="48">
        <h1>Sign in</h1>
        <input type="hidden" name="next" value="${escape(next)}">
        <label>Password<input name="password" type="password" required autocomplete="current-password" autofocus${error ? ' aria-invalid="true"' : ""}></label>
        ${error ? `<p class="admin-error" role="alert">${error}</p>` : ""}
        <button class="button">Sign in</button>
      </form>
    </div>
  </main>`;
  return shell("Sign in", "", "", main, status);
}
