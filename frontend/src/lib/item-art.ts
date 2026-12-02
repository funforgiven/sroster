import { useEffect, useState } from "react";
import { queryOptions, useQuery } from "@tanstack/react-query";
import { publicOptions } from "./public.ts";

export function itemArtOptions(path: string | null, token?: string) {
  return queryOptions({
    queryKey: ["item-art-image", path, token ?? null],
    enabled: path !== null,
    retry: false,
    staleTime: Infinity,
    gcTime: 0,
    queryFn: async ({ signal }) => {
      if (!path) return null;
      const response = await fetch(path, {
        credentials: "same-origin",
        cache: "no-store",
        ...(token ? publicOptions(token) : {}),
        signal,
      });
      if (!response.ok) throw new Error("Item icon unavailable.");
      return response.blob();
    },
  });
}

export function useItemArtUrl(path: string | null, token?: string) {
  const { data: png } = useQuery(itemArtOptions(path, token));
  const [image, setImage] = useState<{ png: Blob; url: string }>();
  useEffect(() => {
    if (!png) return;
    const url = URL.createObjectURL(png);
    setImage({ png, url });
    return () => URL.revokeObjectURL(url);
  }, [png]);
  return image?.png === png ? image?.url : undefined;
}
