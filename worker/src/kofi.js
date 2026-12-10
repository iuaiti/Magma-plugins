const MAX_BODY = 16384;
const AMOUNT = /^\d{1,9}(\.\d{1,2})?$/;

export async function receivePayment(request, env) {
  if (!env.KOFI_TOKEN) return new Response(null, { status: 503 });
  const text = await request.text();
  if (text.length > MAX_BODY) return new Response(null, { status: 413 });
  const payment = parse(text, request.headers.get("Content-Type") ?? "");
  if (payment === null) return new Response(null, { status: 400 });
  if (payment.verification_token !== env.KOFI_TOKEN) return new Response(null, { status: 403 });
  const row = validate(payment);
  if (row === null) return new Response(null, { status: 400 });
  await env.DB.prepare("INSERT OR IGNORE INTO payments (message_id, at, kind, from_name, amount_cents, currency, monthly, tier, public) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")
    .bind(row.messageId, row.at, row.kind, row.fromName, row.amountCents, row.currency, row.monthly, row.tier, row.public)
    .run();
  return new Response(null, { status: 200 });
}

function parse(text, contentType) {
  const json = contentType.startsWith("application/x-www-form-urlencoded") ? new URLSearchParams(text).get("data") : text;
  if (json === null) return null;
  try {
    const value = JSON.parse(json);
    return typeof value === "object" && value !== null && !Array.isArray(value) ? value : null;
  } catch {
    return null;
  }
}

function validate(payment) {
  const text = (value, max) => typeof value === "string" && value.length > 0 && value.length <= max;
  const { message_id, timestamp, type, from_name, amount, currency, is_subscription_payment, tier_name } = payment;
  if (!text(message_id, 64) || !text(type, 32) || !text(from_name, 128) || !text(currency, 8)) return null;
  if (typeof amount !== "string" || !AMOUNT.test(amount) || typeof is_subscription_payment !== "boolean") return null;
  if (tier_name !== null && tier_name !== undefined && !text(tier_name, 128)) return null;
  const sent = typeof timestamp === "string" ? Date.parse(timestamp) : NaN;
  if (!Number.isFinite(sent)) return null;
  return {
    messageId: message_id,
    at: Math.floor(sent / 1000),
    kind: type,
    fromName: from_name,
    amountCents: Math.round(Number(amount) * 100),
    currency: currency.toUpperCase(),
    monthly: is_subscription_payment ? 1 : 0,
    tier: tier_name ?? null,
    public: payment.is_public === true ? 1 : 0,
  };
}
