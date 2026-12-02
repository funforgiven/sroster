import { copyFor, type Locale } from "./locale.ts";
import { genericRequestErrorCopy, requestErrorCopy } from "./request-error-copy.ts";

export function requestErrorText(error: Error | string | null | undefined, locale: Locale) {
  const message = typeof error === "string" ? error : error?.message;
  const general = copyFor(genericRequestErrorCopy, locale);
  if (!message) return { text: general("failure"), locale };
  if (Object.hasOwn(requestErrorCopy, message)) {
    return { text: copyFor(requestErrorCopy, locale)(message as keyof typeof requestErrorCopy), locale };
  }
  const status = error instanceof Error && "status" in error ? error.status : undefined;
  const code = typeof status === "number" && Number.isInteger(status) && status >= 400 && status <= 599
    ? String(status) : /^Request failed \(([1-5][0-9]{2})\)\.$/.exec(message)?.[1];
  if (code) return { text: general("response", { code }), locale };
  return { text: general("failure"), locale };
}
