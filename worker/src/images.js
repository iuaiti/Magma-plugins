export const IMAGE_TYPES = ["image/png", "image/jpeg", "image/webp"];
const MAX_IMAGE = 262144;

export const IMAGES = {
  logo: {
    public: "/sponsor-logos/",
    admin: "/stats/logos/",
    query: "SELECT logo AS bytes, logo_type AS type, shown FROM sponsors WHERE id = ?1 AND logo IS NOT NULL",
  },
  icon: {
    public: "/roadmap-icons/",
    admin: "/stats/icons/",
    query: "SELECT icon AS bytes, icon_type AS type, 1 AS shown FROM milestones WHERE id = ?1 AND icon IS NOT NULL",
  },
};

export function imageFor(pathname) {
  for (const image of Object.values(IMAGES)) {
    if (pathname.startsWith(image.public)) return { image, admin: false };
    if (pathname.startsWith(image.admin)) return { image, admin: true };
  }
  return null;
}

export async function serveImage({ image, admin }, url, env) {
  const id = Number(url.pathname.slice((admin ? image.admin : image.public).length));
  if (!Number.isInteger(id)) return new Response("Not found", { status: 404 });
  const row = await env.DB.prepare(image.query).bind(id).first();
  if (row === null || (!row.shown && !admin)) return new Response("Not found", { status: 404 });
  const headers = {
    "Content-Type": row.type,
    "X-Content-Type-Options": "nosniff",
    "Cache-Control": admin ? "no-store" : "public, max-age=86400",
  };
  return new Response(new Uint8Array(row.bytes), { headers });
}

export async function readImage(file, name) {
  if (file === null || typeof file === "string" || file.size === 0) return null;
  if (!IMAGE_TYPES.includes(file.type)) return `The ${name} must be PNG, JPEG or WebP`;
  if (file.size > MAX_IMAGE) return `The ${name} must be 256 KB or less`;
  return { bytes: new Uint8Array(await file.arrayBuffer()), type: file.type };
}
