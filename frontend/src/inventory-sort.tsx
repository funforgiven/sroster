import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { post } from "./lib/api";
import { useCommandReceipt } from "./lib/command-receipt";
import { inventorySortCopy } from "./lib/inventory-sort-copy";
import { useCopy } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

export function InventorySort({ character }: { character: string }) {
  const t = useCopy(inventorySortCopy);
  const session = useSession();
  const cache = useQueryClient();
  const [attempt, setAttempt] = useState<string | null>(null);
  const send = useMutation({
    mutationFn: (requestId: string) =>
      post<{ id: string }>(
        `/api/characters/${encodeURIComponent(character)}/commands`,
        session.data?.csrf_token ?? "",
        { action: "sort_inventory", request_id: requestId },
      ),
    onSuccess: () => {
      setAttempt(null);
      void cache.invalidateQueries({ queryKey: ["commands", character] });
      void cache.invalidateQueries({ queryKey: ["dashboard-console"] });
    },
  });
  const id = send.data?.id ?? null;
  const { status, waiting, error: receiptError, refetch } = useCommandReceipt(character, id);
  return (
    <div>
      <Button
        variant="outline"
        size="sm"
        disabled={
          !session.data?.csrf_token ||
          session.data.user?.locked ||
          send.isPending ||
          waiting ||
          !!receiptError
        }
        onClick={() => {
          const request = attempt ?? crypto.randomUUID();
          setAttempt(request);
          send.mutate(request);
        }}
      >
        {t("sort")}
      </Button>
      {send.error && <p role="alert"><RequestErrorText error={send.error} /></p>}
      {id && receiptError && (
        <p role="alert">
          <RequestErrorText error={receiptError} />{" "}
          <button type="button" onClick={() => void refetch()}>
            {t("retry")}
          </button>
        </p>
      )}
      {id && !receiptError && (
        <p role="status">
          {t(status && Object.hasOwn(inventorySortCopy, status)
            ? status as keyof typeof inventorySortCopy
            : status === undefined ? "checking" : "unavailable")}
        </p>
      )}
    </div>
  );
}
