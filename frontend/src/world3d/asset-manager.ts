import * as THREE from "three";
import type {
  AnimationClip3d,
  CatalogCharacter3d,
  CatalogDefaults3d,
  CatalogItem3d,
  CatalogSkill3d,
  EffectProgram3d,
  ModelKit3d,
  Region3dBundle,
} from "./types";

export type AssetKind3d = "region" | "mesh" | "texture" | "skeleton" | "animation" | "effect" | "catalog";

interface AssetWantResult {
  assets: { kind: AssetKind3d; key: string; status: "ready" | "pending" | "missing" | "unavailable" | "busy" }[];
}

export function encodeAssetKeyPath(key: string): string {
  return key
    .split("/")
    .map((segment) => encodeURIComponent(segment))
    .join("/");
}

/**
 * Deduplicated, abortable, batched loader for authorized 3D Silkroad assets
 * (catalogs, model kits, textures, animations, effects, and neighbor regions).
 */
export class World3dAssetManager {
  private readonly jsonCache = new Map<string, Promise<unknown | null>>();
  private readonly textureCache = new Map<string, Promise<THREE.Texture | null>>();
  private readonly loadedTextures = new Set<THREE.Texture>();
  private readonly regionCache = new Map<number, Promise<Region3dBundle | null>>();
  private readonly abortController = new AbortController();
  private readonly textureLoader = new THREE.TextureLoader();

  // Batched publisher demand queue
  private wantQueue = new Map<string, { kind: AssetKind3d; key: string; waiters: ((ok: boolean) => void)[] }>();
  private wantTimer: number | null = null;
  private disposed = false;

  readonly characterId: number;
  readonly region: number;
  readonly source: "configured" | "publisher" | "procedural";
  private readonly csrf: string;

  constructor(
    characterId: number,
    region: number,
    source: "configured" | "publisher" | "procedural",
    csrf: string,
  ) {
    this.characterId = characterId;
    this.region = region;
    this.source = source;
    this.csrf = csrf;
    this.textureLoader.setWithCredentials(true);
  }

  blobUrl(kind: AssetKind3d, key: string): string {
    return `/api/characters/${this.characterId}/3d/assets/blob/${kind}/${encodeAssetKeyPath(key)}?region=${this.region}`;
  }

  /** Authorized URL for UI `<img>` tags (portraits, skill icons, monster ranks, gems). */
  textureUrl(key: string): string {
    return this.blobUrl("texture", key);
  }

  /** Ensure a texture is demanded from the publisher if needed before an `<img>` loads it. */
  async ensureTextureAvailable(key: string): Promise<string | null> {
    if (this.disposed || this.source === "procedural" || !key) return null;
    if (this.source === "configured") return this.textureUrl(key);
    const ok = await this.demandFromPublisher("texture", key);
    return ok ? this.textureUrl(key) : null;
  }

  loadDefaults(): Promise<CatalogDefaults3d | null> {
    return this.loadJson<CatalogDefaults3d>("catalog", "defaults");
  }

  loadCharacterCatalog(modelId: number): Promise<CatalogCharacter3d | null> {
    return this.loadJson<CatalogCharacter3d>("catalog", `char-${modelId}`);
  }

  loadItemCatalog(modelId: number): Promise<CatalogItem3d | null> {
    return this.loadJson<CatalogItem3d>("catalog", `item-${modelId}`);
  }

  loadSkillCatalog(skillId: number): Promise<CatalogSkill3d | null> {
    return this.loadJson<CatalogSkill3d>("catalog", `skill-${skillId}`);
  }

  loadModelKit(bsrPath: string, variant = 0): Promise<ModelKit3d | null> {
    const key = variant > 0 ? `${bsrPath}.v${variant}` : bsrPath;
    return this.loadJson<ModelKit3d>("mesh", key);
  }

  loadAnimation(banPath: string): Promise<AnimationClip3d | null> {
    return this.loadJson<AnimationClip3d>("animation", banPath);
  }

  loadEffect(efpPath: string): Promise<EffectProgram3d | null> {
    return this.loadJson<EffectProgram3d>("effect", efpPath);
  }

  loadTexture(texPath: string, options?: { srgb?: boolean; repeat?: boolean }): Promise<THREE.Texture | null> {
    if (this.disposed || this.source === "procedural" || !texPath) return Promise.resolve(null);
    const srgb = options?.srgb ?? true;
    const repeat = options?.repeat ?? true;
    const cacheKey = `${texPath}|${srgb ? 1 : 0}|${repeat ? 1 : 0}`;
    const existing = this.textureCache.get(cacheKey);
    if (existing) return existing;

    const promise = (async (): Promise<THREE.Texture | null> => {
      if (this.source === "publisher") {
        const ready = await this.demandFromPublisher("texture", texPath);
        if (!ready || this.disposed) return null;
      }
      const url = this.blobUrl("texture", texPath);
      return await new Promise<THREE.Texture | null>((resolve) => {
        if (this.disposed) {
          resolve(null);
          return;
        }
        this.textureLoader.load(
          url,
          (tex) => {
            if (this.disposed) {
              tex.dispose();
              resolve(null);
              return;
            }
            tex.colorSpace = srgb ? THREE.SRGBColorSpace : THREE.NoColorSpace;
            tex.wrapS = repeat ? THREE.RepeatWrapping : THREE.ClampToEdgeWrapping;
            tex.wrapT = repeat ? THREE.RepeatWrapping : THREE.ClampToEdgeWrapping;
            tex.needsUpdate = true;
            this.loadedTextures.add(tex);
            resolve(tex);
          },
          undefined,
          () => resolve(null),
        );
      });
    })();

    this.textureCache.set(cacheKey, promise);
    return promise;
  }

  loadRegion(regionId: number): Promise<Region3dBundle | null> {
    if (this.disposed || this.source === "procedural") return Promise.resolve(null);
    const existing = this.regionCache.get(regionId);
    if (existing) return existing;

    const promise = (async (): Promise<Region3dBundle | null> => {
      const hexKey = `region-0x${regionId.toString(16).padStart(4, "0")}`;
      if (this.source === "publisher") {
        const ready = await this.demandRegionFromPublisher(regionId, hexKey);
        if (!ready || this.disposed) return null;
      }
      try {
        const res = await fetch(`/api/characters/${this.characterId}/3d/assets/region/${regionId}`, {
          credentials: "same-origin",
          signal: this.abortController.signal,
        });
        if (!res.ok) return null;
        return (await res.json()) as Region3dBundle;
      } catch {
        return null;
      }
    })();

    this.regionCache.set(regionId, promise);
    return promise;
  }

  private loadJson<T>(kind: AssetKind3d, key: string): Promise<T | null> {
    if (this.disposed || this.source === "procedural" || !key) return Promise.resolve(null);
    const cacheKey = `${kind}:${key}`;
    const existing = this.jsonCache.get(cacheKey);
    if (existing) return existing as Promise<T | null>;

    const promise = (async (): Promise<T | null> => {
      if (this.source === "publisher") {
        const ready = await this.demandFromPublisher(kind, key);
        if (!ready || this.disposed) return null;
      }
      try {
        const res = await fetch(this.blobUrl(kind, key), {
          credentials: "same-origin",
          signal: this.abortController.signal,
        });
        if (!res.ok) return null;
        return (await res.json()) as T;
      } catch {
        return null;
      }
    })();

    this.jsonCache.set(cacheKey, promise);
    return promise;
  }

  private demandFromPublisher(kind: AssetKind3d, key: string): Promise<boolean> {
    if (this.disposed || !this.csrf) return Promise.resolve(false);
    const id = `${kind}:${key}`;
    return new Promise<boolean>((resolve) => {
      const entry = this.wantQueue.get(id);
      if (entry) {
        entry.waiters.push(resolve);
      } else {
        this.wantQueue.set(id, { kind, key, waiters: [resolve] });
      }
      if (this.wantTimer === null) {
        this.wantTimer = window.setTimeout(() => {
          this.wantTimer = null;
          void this.flushWantQueue();
        }, 65);
      }
    });
  }

  private async flushWantQueue() {
    if (this.disposed || this.wantQueue.size === 0) return;
    const batchEntries = [...this.wantQueue.entries()].slice(0, 64);
    for (const [id] of batchEntries) this.wantQueue.delete(id);
    if (this.wantQueue.size > 0 && this.wantTimer === null) {
      this.wantTimer = window.setTimeout(() => {
        this.wantTimer = null;
        void this.flushWantQueue();
      }, 80);
    }

    const pending = new Map(batchEntries.map(([id, item]) => [id, item]));
    for (let attempt = 0; attempt < 16 && pending.size > 0 && !this.disposed; attempt++) {
      if (attempt > 0) {
        const delay = attempt < 4 ? 1100 : attempt < 9 ? 2000 : 3200;
        await new Promise((r) => window.setTimeout(r, delay));
        if (this.disposed) break;
      }
      const specs = [...pending.values()].map(({ kind, key }) => ({ kind, key }));
      try {
        const res = await fetch(`/api/characters/${this.characterId}/3d/assets/want`, {
          method: "POST",
          credentials: "same-origin",
          headers: {
            "Content-Type": "application/json",
            "X-CSRF-Token": this.csrf,
          },
          body: JSON.stringify({ region: this.region, assets: specs, retry: false }),
          signal: this.abortController.signal,
        });
        if (!res.ok) break;
        const data = (await res.json()) as AssetWantResult;
        for (const row of data.assets ?? []) {
          const id = `${row.kind}:${row.key}`;
          const item = pending.get(id);
          if (!item) continue;
          if (row.status === "ready") {
            pending.delete(id);
            item.waiters.forEach((fn) => fn(true));
          } else if (row.status === "missing" || row.status === "unavailable") {
            pending.delete(id);
            item.waiters.forEach((fn) => fn(false));
          }
          // "pending" / "busy" remains in `pending` for next poll
        }
      } catch {
        break;
      }
    }
    for (const item of pending.values()) {
      item.waiters.forEach((fn) => fn(false));
    }
  }

  private async demandRegionFromPublisher(regionId: number, hexKey: string): Promise<boolean> {
    if (this.disposed || !this.csrf) return false;
    for (let attempt = 0; attempt < 14 && !this.disposed; attempt++) {
      if (attempt > 0) {
        await new Promise((r) => window.setTimeout(r, attempt < 4 ? 1200 : 2500));
        if (this.disposed) return false;
      }
      try {
        const res = await fetch(`/api/characters/${this.characterId}/3d/assets/want`, {
          method: "POST",
          credentials: "same-origin",
          headers: {
            "Content-Type": "application/json",
            "X-CSRF-Token": this.csrf,
          },
          body: JSON.stringify({
            region: regionId,
            assets: [{ kind: "region", key: hexKey }],
            retry: false,
          }),
          signal: this.abortController.signal,
        });
        if (!res.ok) return false;
        const data = (await res.json()) as AssetWantResult;
        const st = data.assets?.[0]?.status;
        if (st === "ready") return true;
        if (st === "missing" || st === "unavailable") return false;
      } catch {
        return false;
      }
    }
    return false;
  }

  dispose() {
    this.disposed = true;
    this.abortController.abort();
    if (this.wantTimer !== null) {
      window.clearTimeout(this.wantTimer);
      this.wantTimer = null;
    }
    for (const item of this.wantQueue.values()) {
      item.waiters.forEach((fn) => fn(false));
    }
    this.wantQueue.clear();
    for (const tex of this.loadedTextures) {
      tex.dispose();
    }
    this.loadedTextures.clear();
    this.textureCache.clear();
    this.jsonCache.clear();
    this.regionCache.clear();
  }
}
