import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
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
  const id = send.data?.id;
  const receipt = useQuery({
    queryKey: ["command-receipts", id],
    meta: { characterAccess: true },
    enabled: !!id,
    queryFn: () =>
      api<{ commands: { status: string }[] }>(
        `/api/commands/receipts?ids=${encodeURIComponent(id!)}`,
      ),
    refetchInterval: (q) => {
      const state = q.state.data?.commands[0]?.status;
      return state === "queued" || state === "dispatched" ? 1500 : false;
    },
  });
  const status = receipt.data?.commands[0]?.status;
  const waiting =
    !!id &&
    (receipt.isPending ||
      status === "queued" ||
      status === "dispatched" ||
      receipt.isError);
  return (
    <div>
      <Button
        variant="outline"
        size="sm"
        disabled={
          !session.data?.csrf_token ||
          session.data.user?.locked ||
          send.isPending ||
          waiting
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
      {receipt.isError && (
        <p role="alert">
          <RequestErrorText error={receipt.error} />{" "}
          <button type="button" onClick={() => void receipt.refetch()}>
            {t("retry")}
          </button>
        </p>
      )}
      {id && !receipt.isError && (
        <p role="status">
          {t(status && Object.hasOwn(inventorySortCopy, status)
            ? status as keyof typeof inventorySortCopy
            : receipt.isPending ? "checking" : "unavailable")}
        </p>
      )}
    </div>
  );
}
