export async function overLimit(limiter, request, scope) {
  const address = request.headers.get("CF-Connecting-IP") ?? "unknown";
  const { success } = await limiter.limit({ key: `${scope}:${address}` });
  return !success;
}

export function tooMany() {
  return new Response("Too many requests. Try again in a minute.", { status: 429, headers: { "Retry-After": "60" } });
}
