import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { Board, Kind } from "../dashboard-grid";
import type { FlowBlock } from "../flow-cards-editor";
import { api } from "./api";
import type { Card, Device, OverviewBlock } from "./overview-layouts";
import { useSession } from "./session";

export type Surface = "overview" | "roster";
export type Visibility = "link" | "public";
export type Sort = "liked" | "newest" | "used";
export type GallerySearch = { surface?: Surface; device?: Device; sort?: Sort; offset?: number };
export type RosterBoard = { blocks: FlowBlock<Kind>[]; grid: Board };
export type OverviewBoard = { blocks: OverviewBlock[]; grid?: Board<Card> };
export type Adoption<T> = { id: string; title: string; revision: number; board: T };
export type Adoptions<T> = Record<Device, Adoption<T> | null>;
export type LayoutShape = { surface: "roster"; board: RosterBoard } | { surface: "overview"; board: OverviewBoard };
export type PublicationPreview = LayoutShape & { device: Device; source_version: string };
export type Publication = {
  id: string; title: string; author: string; revision: number; visibility: Visibility;
  device: Device; created: number; likes: number; uses: number; mine: boolean; liked: boolean; in_use: boolean;
} & LayoutShape;
export type OwnPublication = Pick<Publication, "id" | "title" | "author" | "revision" | "visibility" | "device" | "surface"> & { source: string };
export const galleryPath = "/api/layout-gallery";
export const surfaceNames: Record<Surface, string> = { overview: "Character Overview", roster: "Characters page" };
export const sortNames: Record<Sort, string> = { liked: "Most liked", newest: "Newest", used: "Most used" };

export function gallerySearch(input: Record<string, unknown>): GallerySearch {
  const { surface, device, sort, offset } = input;
  return {
    surface: surface === "roster" || surface === "overview" ? surface : undefined,
    device: device === "computer" || device === "phone" ? device : undefined,
    sort: sort === "liked" || sort === "newest" || sort === "used" ? sort : undefined,
    offset: typeof offset === "number" && Number.isInteger(offset) && offset > 0 && offset <= 0xffffffff ? offset : undefined,
  };
}

export function useGalleryChange() {
  const session = useSession();
  const queryClient = useQueryClient();
  const csrf = session.data?.csrf_token;
  return {
    locked: !csrf || session.data?.user?.locked === true,
    change: useMutation({
      mutationFn: ({ url, method, body }: { url: string; method: "PUT" | "POST" | "DELETE"; body?: unknown }) =>
        api<Publication | undefined>(url, {
          method,
          headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf ?? "" },
          body: body === undefined ? undefined : JSON.stringify(body),
        }),
      onSuccess: async () => {
        await Promise.all([
          queryClient.invalidateQueries({ queryKey: ["layout-gallery"] }),
          queryClient.invalidateQueries({ queryKey: ["overview-layouts"] }),
          queryClient.invalidateQueries({ queryKey: ["dashboard-layouts"] }),
        ]);
      },
    }),
  };
}
