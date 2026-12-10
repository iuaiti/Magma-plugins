import { escape, html } from "../shared.js";

const TABS = [
  { id: "servers", href: "/stats", label: "Servers" },
  { id: "crashes", href: "/stats/crashes", label: "Crashes" },
  { id: "kofi", href: "/stats/kofi", label: "Ko-fi" },
  { id: "sponsors", href: "/stats/sponsors", label: "Sponsors" },
  { id: "roadmap", href: "/stats/roadmap", label: "Roadmap" },
];

export function page(active, title, body, action = "", head = "") {
  const tabs = TABS.map((tab) => `<a href="${tab.href}"${tab.id === active ? ' aria-current="page"' : ""}>${tab.label}</a>`).join("");
  const signOut = '<form method="post" action="/stats/logout"><button class="button button--small button--quiet">Sign out</button></form>';
  return shell(title, head, signOut, `<main class="admin patterned">
    <div class="container">
      <nav class="admin-tabs" aria-label="Sections">${tabs}</nav>
      <div class="admin-head"><h1>${escape(title)}</h1>${action}</div>
      ${body}
    </div>
  </main>`);
}

export function shell(title, head, actions, main, status = 200) {
  return html(`<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="robots" content="noindex">
  <title>${escape(title)}, Calcite stats</title>
  <link rel="icon" href="/images/favicon.svg" type="image/svg+xml">
  <link rel="stylesheet" href="/fonts.css">
  <link rel="stylesheet" href="/tokens.css">
  <link rel="stylesheet" href="/base.css">
  <link rel="stylesheet" href="/style.css">
  <link rel="stylesheet" href="/stats.css">
${head}  <script>try { const theme = localStorage.getItem("theme"); if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme; } catch {}</script>
</head>
<body>
  <header class="topbar">
    <div class="container topbar-row">
      <div class="topbar-inner">
        <a class="topbar-home" href="/stats"><img src="/images/logo.svg" alt="" width="64" height="64"><span>Calcite</span></a>
        <div class="admin-site"><a class="button button--small button--quiet" href="/">Site</a>${actions}</div>
      </div>
      <button type="button" class="theme-toggle" aria-label="Switch between light and dark" data-theme-toggle><svg class="theme-moon" viewBox="0 0 24 24" aria-hidden="true"><path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5Z"/></svg><svg class="theme-sun" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg></button>
    </div>
  </header>
  ${main}
  <script src="/site.js" defer></script>
</body>
</html>`, status);
}

export function tiles(items) {
  return `<div class="admin-tiles">${items.map(({ value, unit, label }) => `<div class="admin-tile"><b>${value}${unit ? `<span> ${unit}</span>` : ""}</b><span>${label}</span></div>`).join("")}</div>`;
}

export function panel(title, content, wide = false) {
  return `<section class="admin-panel${wide ? " admin-panel--wide" : ""}"><h2>${title}</h2>${content}</section>`;
}

export function empty(text) {
  return `<p class="admin-empty">${text}</p>`;
}

export function bar(value, most) {
  const width = most === 0 ? 0 : Math.round((value / most) * 100);
  return `<td class="admin-bar"><i style="width: ${width}%"></i></td>`;
}

export function sameOrigin(request) {
  return request.headers.get("Origin") === new URL(request.url).origin;
}

export function redirect(location) {
  return new Response(null, { status: 303, headers: { Location: location } });
}
