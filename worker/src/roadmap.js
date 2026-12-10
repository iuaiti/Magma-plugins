export const PROGRESS_KEY = "roadmap_progress";

export async function loadRoadmap(env) {
  const [setting, milestones] = await env.DB.batch([
    env.DB.prepare("SELECT value FROM settings WHERE key = ?1").bind(PROGRESS_KEY),
    env.DB.prepare(`SELECT id, title, description, percent, updated, preset, icon_type IS NOT NULL AS has_icon FROM milestones ORDER BY percent, created`),
  ]);
  const progress = setting.results.length === 0 ? 0 : Number(setting.results[0].value);
  return { progress, milestones: milestones.results };
}

export function reached(milestone, progress) {
  return milestone.percent <= progress;
}

export function currentGoal(milestones, progress) {
  return milestones.find((milestone) => !reached(milestone, progress)) ?? null;
}

export function percentText(value) {
  return `${Math.round(value * 10) / 10}`;
}

export function readPercent(value) {
  if (typeof value !== "string" || value.trim() === "") return null;
  const number = Number(value);
  if (!Number.isFinite(number) || number < 0 || number > 100) return null;
  return Math.round(number * 10) / 10;
}
