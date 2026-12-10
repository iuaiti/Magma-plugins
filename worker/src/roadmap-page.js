import { IMAGES } from "./images.js";
import { ICONS, iconSvg } from "./roadmap-icons.js";
import { currentGoal, loadRoadmap, percentText, reached } from "./roadmap.js";
import { escape } from "./shared.js";

const ICON_GAP = 4.5;
const LABEL_PER_CHAR = 0.8;
const LABEL_PADDING = 2;
const END = 85;
const LABEL_SPOTS = [{ side: "below", lane: 0 }, { side: "above", lane: 0 }, { side: "below", lane: 1 }, { side: "above", lane: 1 }];
export const CHECK = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>';

export async function roadmapPage(request, env) {
  const page = await env.ASSETS.fetch(request);
  if (page.status !== 200 || !(page.headers.get("Content-Type") ?? "").startsWith("text/html")) return page;
  const roadmap = await loadRoadmap(env);
  const response = new HTMLRewriter()
    .on("#roadmap", {
      element: (element) => {
        element.removeAttribute("hidden");
        element.setInnerContent(roadmapPanel(roadmap), { html: true });
      },
    })
    .transform(page);
  const headers = new Headers(response.headers);
  headers.delete("ETag");
  headers.set("Cache-Control", "no-cache");
  return new Response(response.body, { status: 200, headers });
}

export function roadmapPanel({ progress, milestones }, extra = "") {
  const done = milestones.filter((milestone) => reached(milestone, progress));
  const latest = done.at(-1);
  const next = currentGoal(milestones, progress);
  const facts = [latest && fact(latest.title, "Reached"), next && fact(next.title, "Next")].filter(Boolean).join("");
  const iconLanes = lanes(milestones, (milestone) => milestone.percent - ICON_GAP / 2, () => ICON_GAP);
  const labelSpots = lanes(milestones, (milestone) => (milestone.percent > END ? milestone.percent - labelWidth(milestone) : milestone.percent), labelWidth, LABEL_SPOTS);
  const marks = milestones.map((milestone, index) => mark(milestone, progress, iconLanes[index], LABEL_SPOTS[labelSpots[index]])).join("");
  const labelLanes = (side) => Math.max(0, ...labelSpots.map((spot) => LABEL_SPOTS[spot]).filter((spot) => spot.side === side).map((spot) => spot.lane + 1));
  const style = `--progress: ${progress}%; --icon-lanes: ${Math.max(1, ...iconLanes.map((lane) => lane + 1))}; --label-lanes: ${Math.max(1, labelLanes("below"))}; --above-lanes: ${labelLanes("above")}`;
  return `<div class="roadmap-top"><p class="roadmap-number">${percentText(progress)}<span>%</span></p>${facts === "" ? "" : `<dl class="roadmap-facts">${facts}</dl>`}</div>
<div class="roadmap-bar" style="${style}"><div class="roadmap-track" role="progressbar" aria-label="Progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${progress}"><i></i></div><ol class="roadmap-marks">${marks}</ol>${extra}</div>`;
}

function fact(title, label) {
  return `<div><dt>${label}</dt><dd>${escape(title)}</dd></div>`;
}

function mark(milestone, progress, iconLane, labelSpot) {
  const state = reached(milestone, progress) ? "reached" : "ahead";
  const end = milestone.percent > END ? " roadmap-mark--end" : "";
  const above = labelSpot.side === "above" ? " roadmap-mark--above" : "";
  const preset = !milestone.has_icon && ICONS.has(milestone.preset) ? milestone.preset : "";
  const icon = milestone.has_icon ? `<img src="${IMAGES.icon.public}${milestone.id}?v=${milestone.updated}" alt="">` : preset !== "" ? iconSvg(preset) : state === "reached" ? CHECK : "";
  const kind = milestone.has_icon ? " roadmap-icon--custom" : preset !== "" ? " roadmap-icon--preset" : "";
  return `<li class="roadmap-mark roadmap-mark--${state}${end}${above}" data-id="${milestone.id}" data-title="${escape(milestone.title)}" data-percent="${milestone.percent}" data-description="${escape(milestone.description ?? "")}" data-icon="${milestone.has_icon ? "upload" : preset}" style="--at: ${milestone.percent}%; --icon-lane: ${iconLane}; --label-lane: ${labelSpot.lane}"><span class="roadmap-icon${kind}">${icon}</span><span class="roadmap-label"><b>${percentText(milestone.percent)}%</b><span>${escape(milestone.title)}</span></span></li>`;
}

function labelWidth(milestone) {
  return Math.max(milestone.title.length, 5) * LABEL_PER_CHAR + LABEL_PADDING;
}

function lanes(milestones, start, width, spots = 3) {
  const count = Array.isArray(spots) ? spots.length : spots;
  const ends = [];
  return milestones.map((milestone) => {
    const from = start(milestone);
    let lane = ends.findIndex((end) => from >= end);
    if (lane === -1) lane = ends.length < count ? ends.length : ends.indexOf(Math.min(...ends));
    ends[lane] = from + width(milestone);
    return lane;
  });
}
