export function regionAssetRequest(region: number, retry: boolean) {
  return {
    region,
    assets: [{ kind: "region", key: `region-0x${region.toString(16).padStart(4, "0")}` }],
    retry,
  };
}

export interface AssetRequestResponse {
  assets: { kind: string; key: string; status: "ready" | "pending" | "missing" | "unavailable" | "busy" }[];
}
