import type { Locale } from "./locale";

type Quote = {
  quantity?: number | null;
  unit_gold?: number | null;
  total_gold?: string | null;
};

export function stackPrice(quote: Quote, locale: Locale): string | null {
  if (quote.total_gold != null) return BigInt(quote.total_gold).toLocaleString(locale);
  if (quote.unit_gold == null || !quote.quantity) return null;
  return (BigInt(quote.unit_gold) * BigInt(quote.quantity)).toLocaleString(locale);
}

export function unitPrice(quote: Quote, locale: Locale): string | null {
  if (quote.unit_gold != null) return quote.unit_gold.toLocaleString(locale);
  if (quote.total_gold == null || !quote.quantity) return null;
  const total = BigInt(quote.total_gold);
  const quantity = BigInt(quote.quantity);
  const whole = total / quantity;
  const rest = total % quantity;
  if (rest === 0n) return whole.toLocaleString(locale);
  let divisor = quantity;
  let remainder = rest;
  while (remainder !== 0n) {
    [divisor, remainder] = [remainder, divisor % remainder];
  }
  const fraction = `${(rest / divisor).toLocaleString(locale)}/${(quantity / divisor).toLocaleString(locale)}`;
  return whole === 0n ? fraction : `${whole.toLocaleString(locale)} + ${fraction}`;
}
