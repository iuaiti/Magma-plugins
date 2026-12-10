import { now, SECONDS_PER_DAY } from "./shared.js";

const COOKIE = "calcite_session";
const LIFETIME = 30 * SECONDS_PER_DAY;
const encoder = new TextEncoder();

export async function passwordMatches(password, env) {
  if (!env.DASHBOARD_KEY || typeof password !== "string") return false;
  const [given, expected] = await Promise.all([digest(password), digest(env.DASHBOARD_KEY)]);
  return crypto.subtle.timingSafeEqual(given, expected);
}

export async function signedIn(request, env) {
  if (!env.DASHBOARD_KEY) return false;
  const value = cookies(request).get(COOKIE);
  if (value === undefined) return false;
  const [expires, signature] = value.split(".");
  if (!/^\d+$/.test(expires ?? "") || Number(expires) <= now() || !/^[0-9a-f]{64}$/.test(signature ?? "")) return false;
  const expected = await sign(expires, env);
  return crypto.subtle.timingSafeEqual(encoder.encode(signature), encoder.encode(expected));
}

export async function sessionCookie(env) {
  const expires = String(now() + LIFETIME);
  return `${COOKIE}=${expires}.${await sign(expires, env)}; Path=/stats; Max-Age=${LIFETIME}; HttpOnly; Secure; SameSite=Lax`;
}

export function endedCookie() {
  return `${COOKIE}=; Path=/stats; Max-Age=0; HttpOnly; Secure; SameSite=Lax`;
}

async function sign(expires, env) {
  const key = await crypto.subtle.importKey("raw", encoder.encode(`session:${env.DASHBOARD_KEY}`), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const bytes = new Uint8Array(await crypto.subtle.sign("HMAC", key, encoder.encode(expires)));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

async function digest(text) {
  return new Uint8Array(await crypto.subtle.digest("SHA-256", encoder.encode(text)));
}

function cookies(request) {
  const found = new Map();
  for (const part of (request.headers.get("Cookie") ?? "").split(";")) {
    const at = part.indexOf("=");
    if (at > 0) found.set(part.slice(0, at).trim(), part.slice(at + 1).trim());
  }
  return found;
}
