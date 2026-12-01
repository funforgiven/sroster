import { useLocale } from "./lib/locale";
import { requestErrorText } from "./lib/request-errors";

export function RequestErrorText({ error }: { error: Error | string | null | undefined }) {
  const { text, locale } = requestErrorText(error, useLocale());
  return <span lang={locale}>{text}</span>;
}
