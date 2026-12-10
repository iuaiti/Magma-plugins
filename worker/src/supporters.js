import { escape } from "./shared.js";
import TIERS from "./supporter-tiers.json";

const SIZE = 5;
const HALF = Math.ceil(SIZE / 2);

if (!Array.isArray(TIERS) || TIERS.length === 0 || TIERS[0].from_cents !== 0) throw new Error("supporter-tiers.json must start at 0 cents");
for (const [index, tier] of TIERS.entries()) {
  if (typeof tier.name !== "string" || !/^[a-z]+$/.test(tier.name) || !Number.isInteger(tier.from_cents)) throw new Error(`supporter-tiers.json entry ${index} is malformed`);
  if (index > 0 && tier.from_cents <= TIERS[index - 1].from_cents) throw new Error("supporter-tiers.json must rise in from_cents");
}

export function supporter(row) {
  return `<li class="supporter supporter--${tierOf(row.total)}"><span class="supporter-icon" aria-hidden="true">${mosaic(row.from_name)}</span><span>${escape(row.from_name)}</span></li>`;
}

function tierOf(cents) {
  return TIERS.findLast((tier) => cents >= tier.from_cents).name;
}

function mosaic(name) {
  let bits = hash(name);
  const cells = [];
  for (let x = 0; x < HALF; x++) {
    for (let y = 0; y < SIZE; y++) {
      const filled = bits & 1;
      const tone = bits & 2 ? "a" : "b";
      bits = (bits >>> 2) | ((bits & 3) << 30);
      if (!filled) continue;
      for (const column of new Set([x, SIZE - 1 - x])) cells.push(`<rect class="${tone}" x="${column}" y="${y}" width="1" height="1"/>`);
    }
  }
  return `<svg viewBox="0 0 ${SIZE} ${SIZE}" shape-rendering="crispEdges">${cells.join("")}</svg>`;
}

function hash(text) {
  let value = 0x811c9dc5;
  for (let index = 0; index < text.length; index++) value = Math.imul(value ^ text.charCodeAt(index), 0x01000193);
  return value >>> 0;
}
