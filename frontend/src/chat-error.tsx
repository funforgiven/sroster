import { ApiError } from "./lib/api";
import { chatCopy } from "./lib/chat-copy";
import { ChatInputError } from "./lib/chat-crypto";
import { useCopy } from "./lib/locale";

export function ChatError({ error, fallback }: {
  error: Error;
  fallback: "operationUnavailable" | "sendUnavailable" | "earlierUnavailable";
}) {
  const t = useCopy(chatCopy);
  return error instanceof ApiError ? <p role="alert" lang="en">{error.message}</p>
    : <p role="alert">{t(error instanceof ChatInputError ? error.code : fallback)}</p>;
}
