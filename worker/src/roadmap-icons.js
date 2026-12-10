import LIST from "./roadmap-icons.json";

export const ICONS = new Map();
for (const [index, icon] of LIST.entries()) {
  if (typeof icon.name !== "string" || !/^[a-z-]+$/.test(icon.name) || typeof icon.label !== "string" || typeof icon.svg !== "string" || !icon.svg.startsWith("<")) throw new Error(`roadmap-icons.json entry ${index} is malformed`);
  if (ICONS.has(icon.name)) throw new Error(`roadmap-icons.json has ${icon.name} twice`);
  ICONS.set(icon.name, icon);
}

export function iconSvg(name) {
  return `<svg viewBox="0 0 24 24" aria-hidden="true">${ICONS.get(name).svg}</svg>`;
}
