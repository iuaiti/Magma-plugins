export const SECONDS_PER_DAY = 86400;

export function now() {
  return Math.floor(Date.now() / 1000);
}

export function escape(text) {
  return String(text).replace(/[&<>"']/g, (character) => `&#${character.charCodeAt(0)};`);
}

export function date(seconds) {
  return new Date(seconds * 1000).toISOString().slice(0, 10);
}

export function money(cents, currency) {
  return `${(cents / 100).toFixed(2)} ${escape(currency)}`;
}

export function html(body, status = 200) {
  return new Response(body, { status, headers: { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" } });
}
