import * as THREE from "three";
import { EffectComposer } from "three/examples/jsm/postprocessing/EffectComposer.js";
import { FXAAPass } from "three/examples/jsm/postprocessing/FXAAPass.js";
import { OutputPass } from "three/examples/jsm/postprocessing/OutputPass.js";
import { RenderPass } from "three/examples/jsm/postprocessing/RenderPass.js";
import { ShaderPass } from "three/examples/jsm/postprocessing/ShaderPass.js";
import { UnrealBloomPass } from "three/examples/jsm/postprocessing/UnrealBloomPass.js";
import { ActorSystem } from "./actors";
import type { World3dAssetManager } from "./asset-manager";
import { AtmosphereSystem } from "./atmosphere";
import {
  backgroundSightDistance,
  clampCameraOrbit,
  isCaveRegion,
  pixelRatioForQuality,
  sceneToGame,
} from "./coordinates";
import { EffectsSystem } from "./effects";
import { renderNameplates, type HitcountSprites } from "./nameplates";
import { WorldObjectsSystem } from "./objects";
import { Software3dFallback } from "./software-renderer";
import { TerrainSystem } from "./terrain";
import type {
  Region3dBundle,
  Scene3dSnapshot,
  SelectedEntity3d,
  Teleport3d,
  Viewer3dSettings,
} from "./types";

const SharpenVibranceShader = {
  uniforms: {
    tDiffuse: { value: null },
    uResolution: { value: new THREE.Vector2(1024, 512) },
    uStrength: { value: 0.28 },
  },
  vertexShader: `
    varying vec2 vUv;
    void main() {
      vUv = uv;
      gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
    }
  `,
  fragmentShader: `
    uniform sampler2D tDiffuse;
    uniform vec2 uResolution;
    uniform float uStrength;
    varying vec2 vUv;
    void main() {
      vec2 px = 1.0 / max(uResolution, vec2(1.0));
      vec4 c = texture2D(tDiffuse, vUv);
      vec3 n = texture2D(tDiffuse, vUv + vec2(0.0, px.y)).rgb;
      vec3 s = texture2D(tDiffuse, vUv - vec2(0.0, px.y)).rgb;
      vec3 e = texture2D(tDiffuse, vUv + vec2(px.x, 0.0)).rgb;
      vec3 w = texture2D(tDiffuse, vUv - vec2(px.x, 0.0)).rgb;
      vec3 sharp = c.rgb * (1.0 + 4.0 * uStrength) - (n + s + e + w) * uStrength;
      float luma = dot(sharp, vec3(0.299, 0.587, 0.114));
      vec3 finalColor = mix(vec3(luma), sharp, 1.07);
      gl_FragColor = vec4(clamp(finalColor, 0.0, 1.0), c.a);
    }
  `,
};

export interface World3dReadiness {
  ready: boolean;
  loaded: number;
  total: number;
}

export interface World3dEngineCallbacks {
  onSelectEntity: (entity: SelectedEntity3d | null) => void;
  onGroundClick: (point: { x: number; y: number; z: number }) => void;
  onTeleportClick: (teleport: Teleport3d) => void;
  onFps: (fps: number) => void;
  onContextLost: () => void;
  onHoverKind?: (kind: "default" | "walk" | "teleport" | "entity") => void;
  onReadinessChange?: (state: World3dReadiness) => void;
}

export class World3dEngine {
  private readonly renderer: THREE.WebGLRenderer | null;
  private readonly softwareFallback: Software3dFallback | null;
  private readonly scene = new THREE.Scene();
  private readonly camera: THREE.PerspectiveCamera;
  private readonly atmosphere: AtmosphereSystem;
  private readonly terrain: TerrainSystem;
  private readonly objects: WorldObjectsSystem;
  private readonly actors: ActorSystem;
  private readonly effects: EffectsSystem;
  private readonly raycaster = new THREE.Raycaster();
  private readonly pointerNdc = new THREE.Vector2();
  private readonly resizeObserver: ResizeObserver;

  private composer: EffectComposer | null = null;
  private bloomPass: UnrealBloomPass | null = null;
  private fxaaPass: FXAAPass | null = null;
  private sharpenPass: ShaderPass | null = null;

  private settings: Viewer3dSettings;
  private snapshot: Scene3dSnapshot | null = null;
  private regionBundle: Region3dBundle | null = null;
  private neighborBundles = new Map<number, Region3dBundle>();
  private anchor = { x: 0, y: 0, z: 0 };
  private anchorInitialized = false;
  private selectedId: string | null = null;

  // Third-person orbit camera state
  private yaw = 0.55;
  private pitch = 0.56;
  private distance = 24;
  private smoothedTarget = new THREE.Vector3(0, 1.4, 0);
  private dragging = false;
  private dragMoved = false;
  private dragPointerId: number | null = null;
  private lastPointer = { x: 0, y: 0 };

  private rafId = 0;
  private lastFrameMs = 0;
  private elapsed = 0;
  private fpsAccum = 0;
  private fpsFrames = 0;
  private disposed = false;
  private paused = false;
  private hitcountSprites: HitcountSprites | null = null;
  private lastReadinessSig = "";
  private assetManager: World3dAssetManager | null = null;

  constructor(
    private readonly glCanvas: HTMLCanvasElement,
    private readonly overlayCanvas: HTMLCanvasElement,
    initialSettings: Viewer3dSettings,
    private readonly callbacks: World3dEngineCallbacks,
  ) {
    this.settings = initialSettings;

    let createdRenderer: THREE.WebGLRenderer | null = null;
    const probe = document.createElement("canvas");
    const hasWebgl = Boolean(
      probe.getContext("webgl2") ||
      probe.getContext("webgl2", { failIfMajorPerformanceCaveat: false }) ||
      probe.getContext("webgl"),
    );
    if (hasWebgl) {
      for (const opts of [
        { canvas: glCanvas, antialias: true, alpha: false },
        { canvas: glCanvas, antialias: false, alpha: false, powerPreference: "low-power" as const, failIfMajorPerformanceCaveat: false },
      ]) {
        try {
          createdRenderer = new THREE.WebGLRenderer(opts);
          break;
        } catch {
          createdRenderer = null;
        }
      }
    }
    this.renderer = createdRenderer;
    this.softwareFallback = createdRenderer ? null : new Software3dFallback();

    if (this.renderer) {
      this.renderer.shadowMap.enabled = initialSettings.shadow_detail === "detail";
      this.renderer.shadowMap.type = THREE.PCFSoftShadowMap;
      this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
      this.renderer.toneMappingExposure = 1.04;
    }

    this.camera = new THREE.PerspectiveCamera(52, 16 / 9, 0.4, 650);
    this.atmosphere = new AtmosphereSystem(this.scene);
    this.terrain = new TerrainSystem(this.scene);
    this.objects = new WorldObjectsSystem(this.scene);
    this.actors = new ActorSystem(this.scene);
    this.effects = new EffectsSystem(this.scene);

    this.glCanvas.addEventListener("webglcontextlost", this.handleContextLost);
    this.glCanvas.addEventListener("pointerdown", this.handlePointerDown);
    this.glCanvas.addEventListener("pointermove", this.handlePointerMove);
    this.glCanvas.addEventListener("pointerup", this.handlePointerUp);
    this.glCanvas.addEventListener("pointercancel", this.handlePointerUp);
    this.glCanvas.addEventListener("wheel", this.handleWheel, { passive: false });

    this.resizeObserver = new ResizeObserver(() => this.resize());
    this.resizeObserver.observe(this.glCanvas);
    this.resize();
    this.rebuildPostProcessing();

    this.lastFrameMs = performance.now();
    this.rafId = requestAnimationFrame(this.loop);
  }

  private handleContextLost = (event: Event) => {
    event.preventDefault();
    this.callbacks.onContextLost();
  };

  setPaused(paused: boolean) {
    this.paused = paused;
  }

  setAssetManager(manager: World3dAssetManager | null) {
    this.assetManager = manager;
    this.hitcountSprites = null;
    this.lastReadinessSig = "";
    this.atmosphere.setAssetManager(manager);
    this.terrain.setAssetManager(manager);
    this.objects.setAssetManager(manager);
    this.actors.setAssetManager(manager);
    this.effects.setAssetManager(manager);
    if (manager && manager.source !== "procedural") {
      void this.loadHitcountSprites(manager);
    }
    if (this.snapshot) {
      this.syncSceneObjects();
    }
  }

  private async loadHitcountSprites(manager: World3dAssetManager) {
    const defs = await manager.loadDefaults();
    if (this.assetManager !== manager || !defs?.ui?.hitcount) return;
    const hc = defs.ui.hitcount;
    const [digits, enemy, critical, blocking] = await Promise.all([
      Promise.all((hc.digits ?? []).map((p) => manager.loadImageElement(p))),
      Promise.all((hc.enemy ?? []).map((p) => manager.loadImageElement(p))),
      hc.critical ? manager.loadImageElement(hc.critical) : Promise.resolve(null),
      hc.blocking ? manager.loadImageElement(hc.blocking) : Promise.resolve(null),
    ]);
    if (this.assetManager !== manager) return;
    this.hitcountSprites = { digits, enemy, critical, blocking };
  }

  updateNeighborRegions(bundles: Map<number, Region3dBundle>) {
    this.neighborBundles = bundles;
    this.terrain.updateNeighborRegions(bundles, this.settings);
    this.objects.updateNeighborRegions(bundles, this.anchor, this.settings);
  }

  setSelectedId(id: string | null) {
    this.selectedId = id;
  }

  zoomBy(factor: number) {
    const clamped = clampCameraOrbit(this.pitch, this.distance * factor);
    this.pitch = clamped.pitch;
    this.distance = clamped.distance;
  }

  orbitBy(deltaYaw: number, deltaPitch: number) {
    this.yaw += deltaYaw;
    const clamped = clampCameraOrbit(this.pitch + deltaPitch, this.distance);
    this.pitch = clamped.pitch;
  }

  updateSettings(next: Viewer3dSettings) {
    const postChanged =
      next.bloom_effect !== this.settings.bloom_effect ||
      next.softer_glow !== this.settings.softer_glow ||
      next.smooth_edges_and_sharpen !== this.settings.smooth_edges_and_sharpen;
    const dprChanged = next.picture_quality !== this.settings.picture_quality;

    this.settings = next;
    if (this.renderer) {
      this.renderer.shadowMap.enabled = next.shadow_detail === "detail";
    }
    this.camera.far = Math.max(580, backgroundSightDistance(next.background_sight_range) * 2.2);
    this.camera.updateProjectionMatrix();

    if (dprChanged) {
      this.resize();
    }
    if (postChanged) {
      this.rebuildPostProcessing();
    }
    if (this.snapshot) {
      this.syncSceneObjects();
    }
  }

  updateSnapshot(snapshot: Scene3dSnapshot, regionBundle: Region3dBundle | null) {
    const cx = snapshot.character.x ?? 0;
    const cy = snapshot.character.y ?? 0;
    const cz = typeof snapshot.character.z === "number" ? snapshot.character.z : 0;
    if (!this.anchorInitialized || Math.hypot(cx - this.anchor.x, cy - this.anchor.y) > 96) {
      this.anchor = { x: cx, y: cy, z: cz };
      this.anchorInitialized = true;
    }
    this.snapshot = snapshot;
    this.regionBundle = regionBundle?.region === snapshot.character.region ? regionBundle : null;
    this.syncSceneObjects();
  }

  private syncSceneObjects() {
    if (!this.snapshot) return;
    const maxAniso = this.renderer ? this.renderer.capabilities.getMaxAnisotropy() : 1;
    this.terrain.sync(this.snapshot, this.regionBundle, this.anchor, this.settings, maxAniso);
    this.terrain.updateNeighborRegions(this.neighborBundles, this.settings);
    this.objects.sync(this.snapshot, this.regionBundle, this.anchor, this.terrain, this.settings);
    this.objects.updateNeighborRegions(this.neighborBundles, this.anchor, this.settings);
    this.actors.sync(this.snapshot, this.anchor, this.terrain, this.settings);
    this.effects.syncBuffAuras(this.actors.collectBuffActors(), this.settings);
    this.effects.ingestSkillEvents(
      this.snapshot.effects,
      this.anchor,
      (wx, wy) => this.terrain.sampleSceneHeight(wx, wy),
      this.settings,
      this.elapsed,
      (sourceUid, targetPos) => this.actors.triggerCastAnimation(sourceUid, this.elapsed, targetPos),
    );
  }

  private rebuildPostProcessing() {
    if (this.composer) {
      this.composer.dispose();
      this.composer = null;
      this.bloomPass = null;
      this.fxaaPass = null;
      this.sharpenPass = null;
    }
    if (!this.renderer) return;
    const useBloom = this.settings.bloom_effect;
    const useSmoothSharpen = this.settings.smooth_edges_and_sharpen;
    if (!useBloom && !useSmoothSharpen) return;

    const w = Math.max(1, this.glCanvas.clientWidth);
    const h = Math.max(1, this.glCanvas.clientHeight);
    const dpr = this.renderer.getPixelRatio();

    const composer = new EffectComposer(this.renderer);
    composer.setPixelRatio(dpr);
    composer.setSize(w, h);
    composer.addPass(new RenderPass(this.scene, this.camera));

    if (useBloom) {
      const strength = this.settings.softer_glow ? 0.58 : 0.38;
      const radius = this.settings.softer_glow ? 0.85 : 0.42;
      const threshold = this.settings.softer_glow ? 0.68 : 0.8;
      this.bloomPass = new UnrealBloomPass(new THREE.Vector2(w, h), strength, radius, threshold);
      composer.addPass(this.bloomPass);
    }
    if (useSmoothSharpen) {
      this.fxaaPass = new FXAAPass();
      this.fxaaPass.material.uniforms.resolution.value.set(1 / (w * dpr), 1 / (h * dpr));
      composer.addPass(this.fxaaPass);

      this.sharpenPass = new ShaderPass(SharpenVibranceShader);
      this.sharpenPass.uniforms.uResolution.value.set(w * dpr, h * dpr);
      composer.addPass(this.sharpenPass);
    }
    composer.addPass(new OutputPass());
    this.composer = composer;
  }

  private resize() {
    const w = Math.max(1, this.glCanvas.clientWidth);
    const h = Math.max(1, this.glCanvas.clientHeight);
    const dpr = pixelRatioForQuality(this.settings.picture_quality, window.devicePixelRatio || 1);
    if (this.renderer) {
      this.renderer.setPixelRatio(dpr);
      this.renderer.setSize(w, h, false);
    }
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    if (this.composer) {
      this.composer.setPixelRatio(dpr);
      this.composer.setSize(w, h);
    }
    if (this.fxaaPass) {
      this.fxaaPass.material.uniforms.resolution.value.set(1 / (w * dpr), 1 / (h * dpr));
    }
    if (this.sharpenPass) {
      this.sharpenPass.uniforms.uResolution.value.set(w * dpr, h * dpr);
    }
  }

  private setPointerNdc(clientX: number, clientY: number) {
    const rect = this.glCanvas.getBoundingClientRect();
    this.pointerNdc.x = ((clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1;
    this.pointerNdc.y = -((clientY - rect.top) / Math.max(1, rect.height)) * 2 + 1;
  }

  private handlePointerDown = (event: PointerEvent) => {
    if (event.button !== 0 && event.button !== 2) return;
    this.dragging = true;
    this.dragMoved = false;
    this.dragPointerId = event.pointerId;
    this.lastPointer = { x: event.clientX, y: event.clientY };
  };

  private handlePointerMove = (event: PointerEvent) => {
    if (this.dragging && this.dragPointerId === event.pointerId) {
      const dx = event.clientX - this.lastPointer.x;
      const dy = event.clientY - this.lastPointer.y;
      if (!this.dragMoved && Math.hypot(dx, dy) > 4) {
        this.dragMoved = true;
        try {
          this.glCanvas.setPointerCapture(event.pointerId);
        } catch {
          // Ignore synthetic pointer events without active capture.
        }
      }
      if (this.dragMoved) {
        this.yaw -= dx * 0.0075;
        const clamped = clampCameraOrbit(this.pitch + dy * 0.006, this.distance);
        this.pitch = clamped.pitch;
        this.lastPointer = { x: event.clientX, y: event.clientY };
      }
      return;
    }

    if (this.callbacks.onHoverKind && this.snapshot) {
      if (this.softwareFallback) {
        const hit = this.softwareFallback.pickAt(event.clientX, event.clientY, this.glCanvas.getBoundingClientRect());
        if (hit?.teleport) {
          this.callbacks.onHoverKind("teleport");
        } else if (hit) {
          this.callbacks.onHoverKind("entity");
        } else if (this.snapshot.capabilities.can_walk) {
          this.callbacks.onHoverKind("walk");
        } else {
          this.callbacks.onHoverKind("default");
        }
        return;
      }
      this.setPointerNdc(event.clientX, event.clientY);
      this.raycaster.setFromCamera(this.pointerNdc, this.camera);
      if (this.objects.interactivePortals.length > 0 && this.raycaster.intersectObjects(this.objects.interactivePortals, false).length > 0) {
        this.callbacks.onHoverKind("teleport");
      } else if (this.raycaster.intersectObjects(this.actors.pickables, true).length > 0) {
        this.callbacks.onHoverKind("entity");
      } else if (this.snapshot.capabilities.can_walk && this.raycaster.intersectObjects(this.terrain.walkables, false).length > 0) {
        this.callbacks.onHoverKind("walk");
      } else {
        this.callbacks.onHoverKind("default");
      }
    }
  };

  private handlePointerUp = (event: PointerEvent) => {
    if (!this.dragging || this.dragPointerId !== event.pointerId) return;
    const wasClick = !this.dragMoved && event.button === 0;
    this.dragging = false;
    this.dragPointerId = null;
    try {
      if (this.glCanvas.hasPointerCapture(event.pointerId)) {
        this.glCanvas.releasePointerCapture(event.pointerId);
      }
    } catch {
      // Ignore.
    }
    if (wasClick) {
      this.handleClick(event.clientX, event.clientY);
    }
  };

  private handleWheel = (event: WheelEvent) => {
    event.preventDefault();
    const step = event.deltaY > 0 ? 1.12 : 0.89;
    this.zoomBy(step);
  };

  private handleClick(clientX: number, clientY: number) {
    if (!this.snapshot) return;
    if (this.softwareFallback) {
      const rect = this.glCanvas.getBoundingClientRect();
      const hit = this.softwareFallback.pickAt(clientX, clientY, rect);
      if (hit) {
        this.callbacks.onSelectEntity(hit.entity);
        if (hit.teleport) {
          this.callbacks.onTeleportClick(hit.teleport);
        }
        return;
      }
      const ground = this.softwareFallback.intersectGround(
        clientX,
        clientY,
        rect,
        this.camera,
        this.anchor,
        this.terrain,
      );
      if (ground) {
        this.softwareFallback.triggerWalkMarker(ground);
        this.callbacks.onGroundClick(sceneToGame(ground, this.anchor));
      }
      return;
    }
    this.setPointerNdc(clientX, clientY);
    this.raycaster.setFromCamera(this.pointerNdc, this.camera);

    // 1. Check usable teleport portals first
    const portalHits = this.raycaster.intersectObjects(this.objects.interactivePortals, false);
    if (portalHits.length > 0) {
      const tp = portalHits[0].object.userData.pick?.teleport as Teleport3d | undefined;
      if (tp) {
        this.callbacks.onSelectEntity({
          id: `tp:${tp.source_id}`,
          kind: "teleport",
          name: tp.name,
          teleport: tp,
        });
        this.callbacks.onTeleportClick(tp);
        return;
      }
    }

    // 2. Check entities (characters, party, players, monsters, NPCs, pets, drops)
    const entityHits = this.raycaster.intersectObjects(this.actors.pickables, true);
    if (entityHits.length > 0) {
      const entity = entityHits[0].object.userData.pick?.entity as SelectedEntity3d | undefined;
      if (entity) {
        this.callbacks.onSelectEntity(entity);
        return;
      }
    }

    // 3. Check walkable ground for click-to-walk
    const groundHits = this.raycaster.intersectObjects(this.terrain.walkables, false);
    if (groundHits.length > 0) {
      const hitPoint = groundHits[0].point;
      this.effects.triggerWalkMarker(hitPoint);
      const gamePoint = sceneToGame(hitPoint, this.anchor);
      this.callbacks.onGroundClick(gamePoint);
    }
  }

  private loop = (nowMs: number) => {
    if (this.disposed) return;
    this.rafId = requestAnimationFrame(this.loop);

    const dt = Math.min(0.1, Math.max(0.001, (nowMs - this.lastFrameMs) / 1000));
    this.lastFrameMs = nowMs;
    if (this.paused) return;

    const isNativeLoading = Boolean(this.assetManager && this.assetManager.source !== "procedural");
    let isReady = true;
    if (this.callbacks.onReadinessChange) {
      const tr = this.terrain.getReadiness();
      const ar = this.actors.getReadiness();
      isReady = tr.ready && ar.ready;
      const loaded = tr.loaded + ar.loaded;
      const total = tr.total + ar.total;
      const sig = `${isReady ? 1 : 0}:${loaded}:${total}`;
      if (sig !== this.lastReadinessSig) {
        this.lastReadinessSig = sig;
        if (!isReady && isNativeLoading) {
          this.callbacks.onReadinessChange({ ready: false, loaded, total });
          return;
        }
        // Let transforms & animations settle before painting frame 0 and lifting the loading screen
        this.elapsed += dt;
        this.terrain.tick(dt, this.elapsed, this.settings);
        this.objects.tick(this.elapsed, this.settings);
        this.actors.tick(dt, this.elapsed, this.settings, this.terrain, this.anchor);
        this.effects.tick(dt, this.elapsed, this.settings);
        this.updateCameraAndAtmosphere(dt);
        this.renderFrame(dt);
        this.callbacks.onReadinessChange({ ready: true, loaded, total });
        return;
      }
    }

    // While the full-viewport Silkroad loading screen covers the stage in native mode,
    // skip heavy WebGL post-processing & effect expiration so decoding runs at peak speed.
    if (!isReady && isNativeLoading) {
      return;
    }

    this.elapsed += dt;
    this.fpsAccum += dt;
    this.fpsFrames += 1;
    if (this.fpsAccum >= 0.5) {
      this.callbacks.onFps(Math.round(this.fpsFrames / this.fpsAccum));
      this.fpsAccum = 0;
      this.fpsFrames = 0;
    }

    this.terrain.tick(dt, this.elapsed, this.settings);
    this.objects.tick(this.elapsed, this.settings);
    this.actors.tick(dt, this.elapsed, this.settings, this.terrain, this.anchor);
    this.effects.tick(dt, this.elapsed, this.settings);
    this.updateCameraAndAtmosphere(dt);
    this.renderFrame(dt);
  };

  private updateCameraAndAtmosphere(dt: number) {
    // Update third-person camera orbit around focused character
    const desiredTarget = new THREE.Vector3(
      this.actors.focusWorldPos.x,
      this.actors.focusWorldPos.y + 1.55,
      this.actors.focusWorldPos.z,
    );
    if (this.settings.steadier_camera) {
      this.smoothedTarget.x += (desiredTarget.x - this.smoothedTarget.x) * Math.min(1, dt * 7);
      this.smoothedTarget.z += (desiredTarget.z - this.smoothedTarget.z) * Math.min(1, dt * 7);
      this.smoothedTarget.y += (desiredTarget.y - this.smoothedTarget.y) * Math.min(1, dt * 2.8);
    } else {
      this.smoothedTarget.lerp(desiredTarget, Math.min(1, dt * 16));
    }

    const targetFloor = this.terrain.sampleSceneHeight(
      this.anchor.x + this.smoothedTarget.x, this.anchor.y - this.smoothedTarget.z,
    );
    this.smoothedTarget.y = Math.max(this.smoothedTarget.y, targetFloor + 1.55);
    const horiz = Math.cos(this.pitch) * this.distance;
    const camX = this.smoothedTarget.x + Math.sin(this.yaw) * horiz;
    const camZ = this.smoothedTarget.z + Math.cos(this.yaw) * horiz;
    const terrainAtCam = this.terrain.sampleSceneHeight(this.anchor.x + camX, this.anchor.y - camZ);
    const camY = Math.max(this.smoothedTarget.y + Math.sin(this.pitch) * this.distance, terrainAtCam + 1.35);
    const clampedCam = this.terrain.clampCameraPosition(this.smoothedTarget, new THREE.Vector3(camX, camY, camZ));
    this.camera.position.copy(clampedCam);
    this.camera.lookAt(this.smoothedTarget);

    const isCave = isCaveRegion(this.snapshot?.character.region ?? 0);
    const worldTime = this.snapshot?.world_time_seconds ?? 36000;
    this.atmosphere.ensureEnvironment(this.renderer, isCave);
    this.atmosphere.update(
      this.camera,
      this.smoothedTarget,
      this.settings,
      worldTime,
      isCave,
      dt,
      isCave ? this.terrain.caveFog : null,
      isCave ? this.terrain.hasCaveLights : false,
    );
  }

  private renderFrame(dt: number) {
    if (this.renderer) {
      if (this.composer) {
        this.composer.render();
      } else {
        this.renderer.render(this.scene, this.camera);
      }
    } else if (this.softwareFallback) {
      this.camera.updateMatrixWorld();
      this.softwareFallback.render(
        this.glCanvas,
        this.camera,
        this.snapshot,
        this.regionBundle,
        this.anchor,
        this.terrain,
        this.settings,
        this.elapsed,
        dt,
      );
    }

    // Project 2D crisp Silkroad nameplates & floating combat damage numbers over WebGL canvas
    const plates = this.actors.collectNameplates(
      this.snapshot?.teleports ?? [],
      this.anchor,
      this.terrain,
    );
    const damages = this.effects.collectFloatingDamages(this.elapsed);
    renderNameplates(
      this.overlayCanvas,
      this.camera,
      plates,
      this.settings,
      this.selectedId,
      damages,
      this.hitcountSprites,
    );
  }

  dispose() {
    this.disposed = true;
    cancelAnimationFrame(this.rafId);
    this.resizeObserver.disconnect();
    this.glCanvas.removeEventListener("webglcontextlost", this.handleContextLost);
    this.glCanvas.removeEventListener("pointerdown", this.handlePointerDown);
    this.glCanvas.removeEventListener("pointermove", this.handlePointerMove);
    this.glCanvas.removeEventListener("pointerup", this.handlePointerUp);
    this.glCanvas.removeEventListener("pointercancel", this.handlePointerUp);
    this.glCanvas.removeEventListener("wheel", this.handleWheel);
    this.composer?.dispose();
    this.atmosphere.dispose();
    this.terrain.dispose();
    this.objects.dispose();
    this.actors.dispose();
    this.effects.dispose();
    this.renderer?.dispose();
  }
}
