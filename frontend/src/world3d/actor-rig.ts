import * as THREE from "three";
import type { World3dAssetManager } from "./asset-manager";
import { buildAnimationClip, buildPartGeometry, buildSkeleton, convertSilkroadPosition, type BuiltSkeleton } from "./bms-geometry";
import type {
  CatalogDefaults3d,
  EquipmentPiece3d,
  ModelKit3d,
  Viewer3dSettings,
} from "./types";

export interface ActorRigSpec {
  role: "humanoid" | "monster" | "npc" | "pet" | "drop";
  model?: number | null;
  race?: string;
  gender?: string;
  appearance?: "real" | "approximate";
  equipment?: EquipmentPiece3d[] | null;
  weaponKind?: string;
  weaponPlus?: number;
  weaponRare?: boolean;
  hasShield?: boolean;
  dropRare?: boolean;
  dropGold?: boolean;
  teamTintHex?: number | null;
  pickUserData: Record<string, unknown>;
}

const ARMOR_SLOTS = new Set([0, 1, 2, 3, 4, 5]);
// Exact Silkroad base body sub-meshes covered by each equipment slot (verified on chinaman & europeman BSRs).
const SLOT_PART_TOKENS: Record<string, string[]> = {
  head: ["hair"],
  chest: ["torso_upper", "torso_lower"],
  shoulders: ["arm_upper"],
  hands: ["arm_lower"],
  legs: ["pelvis", "thigh"],
  feet: ["calf"],
};

function plusGlowPalette(plus: number, rare: boolean): { core: number; halo: number } | null {
  if (plus >= 11) return { core: 0x52e0ff, halo: 0xffe478 };
  if (plus >= 9) return { core: 0xff52b8, halo: 0xffd858 };
  if (plus >= 7) return { core: 0xffa630, halo: 0xffe173 };
  if (plus >= 5) return { core: 0xb866ff, halo: 0xe3b3ff };
  if (plus >= 3) return { core: 0xdce8ff, halo: 0x99ccff };
  if (rare) return { core: 0xffd54f, halo: 0xfff0a8 };
  return null;
}

function weaponAnimGroup(weaponKind: string | undefined): string {
  switch (weaponKind) {
    case "polearm":
    case "spear":
    case "glaive":
      return "spear";
    case "bow":
    case "crossbow":
      return "bow";
    case "blade":
    case "sword":
      return "sword";
    default:
      return "default";
  }
}

export class NativeActorRig {
  readonly group = new THREE.Group();

  private builtSkel: BuiltSkeleton | null = null;
  private mixer: THREE.AnimationMixer | null = null;
  private actions = new Map<string, THREE.AnimationAction>();
  private currentState: string | null = null;
  private attackUntil = 0;
  private animMap: Record<string, string> = {};
  private loadingAnims = new Set<string>();
  private basePartMeshes: { name: string; mesh: THREE.Object3D }[] = [];
  private weaponGlowNodes: THREE.Object3D[] = [];
  private weaponSparks: { sprite: THREE.Sprite; start: THREE.Vector3; end: THREE.Vector3; phase: number; speed: number }[] = [];
  private pendingTextures: Promise<void>[] = [];
  private geometries: THREE.BufferGeometry[] = [];
  private materials: THREE.Material[] = [];
  private disposed = false;
  private _ready = false;
  private _failed = false;
  private _height = 1.9;

  constructor(
    private readonly spec: ActorRigSpec,
    private readonly assets: World3dAssetManager,
    private readonly onReady: () => void,
  ) {
    this.group.name = `native-rig-${spec.role}`;
    void this.load();
  }

  get ready(): boolean {
    return this._ready;
  }

  get failed(): boolean {
    return this._failed;
  }

  get height(): number {
    return this._height;
  }

  triggerAttack(elapsed: number) {
    this.attackUntil = Math.max(this.attackUntil, elapsed + 0.95);
    this.ensureAnimation("attack");
  }

  private async load() {
    try {
      const defaults = await this.assets.loadDefaults();
      if (this.disposed) return;

      const { bsr, variant } = await this.resolvePrimaryResource(defaults);
      if (this.disposed) return;
      if (!bsr) {
        this._failed = true;
        return;
      }

      const kit = await this.assets.loadModelKit(bsr, variant);
      if (this.disposed) return;
      if (!kit?.parts?.length) {
        this._failed = true;
        return;
      }

      if (kit.skeleton?.bones?.length) {
        this.builtSkel = buildSkeleton(kit.skeleton);
        if (this.builtSkel) {
          for (const rootBone of this.builtSkel.rootBones) {
            this.group.add(rootBone);
          }
          this.mixer = new THREE.AnimationMixer(this.group);
        }
      }

      // Build base parts (body/face/hair or full monster/NPC/pet/drop model)
      this.attachKitParts(kit, { isBase: true });

      // Compute accurate nameplate height from native bounding box
      if (kit.bbox && kit.bbox.length === 6) {
        const h = (kit.bbox[4] - Math.min(0, kit.bbox[1])) * 0.1;
        if (Number.isFinite(h) && h > 0.3 && h < 18) {
          this._height = h + 0.35;
        }
      }

      // Select animation map for this actor and preload idle/walk/attack (await idle so actor never T-poses!)
      let idlePromise: Promise<void> | null = null;
      if (kit.animations) {
        const groupName = this.spec.role === "humanoid" ? weaponAnimGroup(this.spec.weaponKind) : "default";
        this.animMap = {
          ...(kit.animations.default ?? {}),
          ...(kit.animations[groupName] ?? {}),
        };
        idlePromise = this.ensureAnimation("idle");
        void this.ensureAnimation("walk");
        void this.ensureAnimation("attack");
      }

      // Humanoid equipment & weapons assembly
      if (this.spec.role === "humanoid" && this.builtSkel) {
        await this.assembleHumanoidGear(defaults);
        if (this.disposed) return;
      }

      // Wait for ALL native .ddj textures AND base idle .ban animation so the actor never renders untextured or T-posed!
      if (idlePromise) {
        await idlePromise;
      }
      if (this.pendingTextures.length > 0) {
        await Promise.all(this.pendingTextures);
        this.pendingTextures.length = 0;
      }
      if (this.disposed) return;
      if (this.mixer && this.actions.has("idle")) {
        this.playState("idle");
        this.mixer.update(0.016);
      }

      // Tag all meshes with pick userData so clicking the real 3D mesh selects the entity cleanly
      this.group.traverse((obj) => {
        if (obj instanceof THREE.Mesh) {
          obj.userData.pick = this.spec.pickUserData;
        }
      });

      this._ready = true;
      this.onReady();
    } catch {
      this._failed = true;
    }
  }

  private async resolvePrimaryResource(
    defaults: CatalogDefaults3d | null,
  ): Promise<{ bsr: string | null; variant: number }> {
    if (this.spec.role === "drop") {
      if (this.spec.model) {
        const item = await this.assets.loadItemCatalog(this.spec.model);
        if (item?.drop_bsr) return { bsr: item.drop_bsr, variant: 0 };
      }
      if (this.spec.dropGold && defaults?.drop_meshes?.gold) {
        return { bsr: defaults.drop_meshes.gold, variant: 0 };
      }
      if (this.spec.dropRare && defaults?.drop_meshes?.rare) {
        return { bsr: defaults.drop_meshes.rare, variant: 0 };
      }
      return { bsr: defaults?.drop_meshes?.equip ?? null, variant: 0 };
    }

    if (this.spec.model && this.spec.model > 0) {
      const cat = await this.assets.loadCharacterCatalog(this.spec.model);
      if (cat?.bsr) {
        return { bsr: cat.bsr, variant: cat.variant ?? 0 };
      }
    }

    if (this.spec.role === "humanoid" && defaults?.bodies) {
      const race = this.spec.race === "european" ? "european" : "chinese";
      const gender = this.spec.gender === "female" ? "female" : "male";
      const key = `${race}_${gender}`;
      return { bsr: defaults.bodies[key] ?? defaults.bodies.chinese_male ?? null, variant: 0 };
    }

    return { bsr: null, variant: 0 };
  }

  private async assembleHumanoidGear(defaults: CatalogDefaults3d | null) {
    const race = this.spec.race === "european" ? "european" : "chinese";
    const gender = this.spec.gender === "female" ? "female" : "male";
    const bodyKey = `${race}_${gender}`;
    const coveredSlots = new Set<string>();

    if (this.spec.appearance === "real" && this.spec.equipment?.length) {
      // Check if an avatar dress overrides chest/legs/etc.
      const avatarItems = this.spec.equipment.filter((e) => e.container === "avatar" && e.model);
      const equipItems = this.spec.equipment.filter((e) => e.container !== "avatar" && e.model);
      const ordered = [...equipItems, ...avatarItems];

      await Promise.all(
        ordered.map(async (piece) => {
          if (!piece.model) return;
          const cat = await this.assets.loadItemCatalog(piece.model);
          if (this.disposed || !cat?.bsr) return;

          // Gender-aware alternate BSR when available (some Silkroad items store female BSR in bsr_alt)
          const bsrPath =
            gender === "female" && cat.bsr_alt && cat.bsr.includes("man_item")
              ? cat.bsr_alt
              : cat.bsr;
          const itemKit = await this.assets.loadModelKit(bsrPath);
          if (this.disposed || !itemKit?.parts?.length) return;

          const isWeaponOrShield =
            piece.slot === 6 ||
            piece.slot === 7 ||
            cat.slot_kind === "weapon" ||
            cat.slot_kind === "shield" ||
            Boolean(itemKit.attach_bone);

          if (isWeaponOrShield) {
            this.attachHandItem(itemKit, {
              fallbackBone: piece.slot === 7 || cat.slot_kind === "shield" ? "Bip01 L Hand" : "Bip01 R HandMid",
              plus: piece.plus ?? 0,
              rare: Boolean(piece.rare || cat.rare),
              isWeapon: piece.slot === 6 || cat.slot_kind === "weapon",
              rareEfp: cat.rare_efp,
            });
          } else if (piece.slot == null || ARMOR_SLOTS.has(piece.slot) || piece.container === "avatar") {
            this.attachKitParts(itemKit, { isBase: false, isMetallic: true });
            if (cat.slot_kind) coveredSlots.add(cat.slot_kind);
          }
        }),
      );
    } else if (defaults?.starter_armor) {
      // Unshared player: authentic Degree-1 Silkroad starter outfit (zero private gear leaked!)
      const starter = defaults.starter_armor[bodyKey] ?? defaults.starter_armor.chinese_male ?? {};
      await Promise.all(
        Object.entries(starter).map(async ([slotKind, bsrPath]) => {
          const itemKit = await this.assets.loadModelKit(bsrPath);
          if (this.disposed || !itemKit?.parts?.length) return;
          this.attachKitParts(itemKit, { isBase: false, isMetallic: false });
          coveredSlots.add(slotKind);
        }),
      );
      const rawKind = this.spec.weaponKind ?? "blade";
      const wepKind = rawKind === "polearm" ? "spear" : rawKind;
      const wepBsr = defaults.starter_weapons?.[wepKind] ?? defaults.starter_weapons?.blade;
      if (wepBsr) {
        const wepKit = await this.assets.loadModelKit(wepBsr);
        if (!this.disposed && wepKit?.parts?.length) {
          this.attachHandItem(wepKit, {
            fallbackBone: "Bip01 R HandMid",
            plus: 0,
            rare: false,
            isWeapon: true,
          });
        }
      }
    }

    // Hide base naked body sub-meshes replaced by equipped armor so they don't clip through.
    if (coveredSlots.size > 0) {
      for (const basePart of this.basePartMeshes) {
        const low = basePart.name.toLowerCase();
        if (low.includes("face") || low.includes("head") && !coveredSlots.has("head")) continue;
        for (const slot of coveredSlots) {
          const tokens = SLOT_PART_TOKENS[slot];
          if (tokens?.some((tok) => low.includes(tok))) {
            // Never hide the face when wearing a helmet!
            if (low.includes("face")) continue;
            basePart.mesh.visible = false;
            break;
          }
        }
      }
    }
  }

  private attachKitParts(
    kit: ModelKit3d,
    options: { isBase: boolean; isMetallic?: boolean },
  ) {
    const boneIdx = this.builtSkel?.boneIndexByName;
    for (const part of kit.parts) {
      const built = buildPartGeometry(part, boneIdx);
      if (!built) continue;
      this.geometries.push(built.geometry);

      const material = this.createPartMaterial(part, options.isMetallic ?? false);
      this.materials.push(material);

      let mesh: THREE.Mesh;
      if (built.skinned && this.builtSkel) {
        const skinned = new THREE.SkinnedMesh(built.geometry, material);
        skinned.bind(this.builtSkel.skeleton, new THREE.Matrix4());
        skinned.frustumCulled = false;
        mesh = skinned;
      } else {
        mesh = new THREE.Mesh(built.geometry, material);
      }
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      this.group.add(mesh);
      if (options.isBase) {
        this.basePartMeshes.push({ name: part.name ?? "", mesh });
      }
    }
  }

  private attachHandItem(
    kit: ModelKit3d,
    options: { fallbackBone: string; plus: number; rare: boolean; isWeapon: boolean; rareEfp?: string },
  ) {
    const boneName = kit.attach_bone ?? options.fallbackBone;
    const targetBone =
      this.builtSkel?.boneByName.get(boneName) ??
      this.builtSkel?.boneByName.get(options.fallbackBone) ??
      this.builtSkel?.boneByName.get("Bip01 R Hand");

    const holder = new THREE.Group();
    holder.name = `attach-${boneName}`;

    for (const part of kit.parts) {
      const built = buildPartGeometry(part);
      if (!built) continue;
      this.geometries.push(built.geometry);
      const material = this.createPartMaterial(part, true);
      this.materials.push(material);
      const mesh = new THREE.Mesh(built.geometry, material);
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      holder.add(mesh);
    }

    // Native Silkroad weapon +N / SOX plasma aura & rising sparks along [ai_start, ai_end]!
    const palette = options.isWeapon
      ? plusGlowPalette(options.plus, options.rare)
      : options.rare
        ? { core: 0xffd54f, halo: 0xfff0a8 }
        : null;
    if (palette !== null && kit.weapon_trail) {
      const [sRaw, eRaw] = kit.weapon_trail;
      const start = new THREE.Vector3(...convertSilkroadPosition(sRaw[0], sRaw[1], sRaw[2]));
      const end = new THREE.Vector3(...convertSilkroadPosition(eRaw[0], eRaw[1], eRaw[2]));
      const delta = end.clone().sub(start);
      const len = delta.length();
      if (Number.isFinite(len) && len > 0.12 && len < 4.5) {
        const mid = start.clone().addScaledVector(delta, 0.5);
        const dir = delta.clone().normalize();
        const quat = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir);

        const glowGeo = new THREE.CylinderGeometry(0.052, 0.082, len, 10, 1, true);
        const glowMat = new THREE.MeshBasicMaterial({
          color: palette.core,
          transparent: true,
          opacity: options.rare || options.plus >= 7 ? 0.56 : 0.42,
          blending: THREE.AdditiveBlending,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        this.geometries.push(glowGeo);
        this.materials.push(glowMat);
        const sheath = new THREE.Mesh(glowGeo, glowMat);
        sheath.position.copy(mid);
        sheath.quaternion.copy(quat);
        holder.add(sheath);
        this.weaponGlowNodes.push(sheath);

        if (options.rare || options.plus >= 7) {
          const haloGeo = new THREE.CylinderGeometry(0.115, 0.145, len * 1.08, 10, 1, true);
          const haloMat = new THREE.MeshBasicMaterial({
            color: palette.halo,
            transparent: true,
            opacity: 0.3,
            blending: THREE.AdditiveBlending,
            side: THREE.DoubleSide,
            depthWrite: false,
          });
          this.geometries.push(haloGeo);
          this.materials.push(haloMat);
          const halo = new THREE.Mesh(haloGeo, haloMat);
          halo.position.copy(mid);
          halo.quaternion.copy(quat);
          holder.add(halo);
          this.weaponGlowNodes.push(halo);
        }

        // Native Silkroad weapon spark sprites (sourced from itemrare.txt .efp texture when available)
        if (options.rare || options.plus >= 5) {
          this.pendingTextures.push(
            (async () => {
              let sparkTex: THREE.Texture | null = null;
              if (options.rareEfp) {
                const prog = await this.assets.loadEffect(options.rareEfp);
                const tkey = prog?.textures?.[0];
                if (tkey) {
                  sparkTex = await this.assets.loadTexture(tkey, { srgb: true, repeat: false });
                }
              }
              if (this.disposed) return;
              const sparkCount = options.plus >= 9 || options.rare ? 6 : 4;
              for (let i = 0; i < sparkCount; i++) {
                const smat = new THREE.SpriteMaterial({
                  map: sparkTex ?? undefined,
                  color: i % 2 === 0 ? palette.core : palette.halo,
                  transparent: true,
                  opacity: sparkTex ? 0.85 : 0.45,
                  blending: THREE.AdditiveBlending,
                  depthWrite: false,
                });
                this.materials.push(smat);
                const sp = new THREE.Sprite(smat);
                const s = sparkTex ? 0.34 : 0.14;
                sp.scale.set(s, s, 1);
                sp.position.lerpVectors(start, end, i / Math.max(1, sparkCount - 1));
                holder.add(sp);
                this.weaponGlowNodes.push(sp);
                this.weaponSparks.push({
                  sprite: sp,
                  start: start.clone(),
                  end: end.clone(),
                  phase: i * 0.27,
                  speed: 0.55 + (i % 3) * 0.18,
                });
              }
            })(),
          );
        }
      }
    }

    if (targetBone) {
      targetBone.add(holder);
    } else {
      holder.position.set(0.35, 1.15, 0.2);
      this.group.add(holder);
    }
  }

  private createPartMaterial(part: ModelKit3d["parts"][number], isMetallic: boolean): THREE.MeshStandardMaterial {
    const diffuse =
      Array.isArray(part.diffuse) && part.diffuse.length === 3 && part.diffuse.every(Number.isFinite)
        ? new THREE.Color(part.diffuse[0], part.diffuse[1], part.diffuse[2])
        : new THREE.Color(0xffffff);

    const material = new THREE.MeshStandardMaterial({
      color: part.texture ? 0xffffff : diffuse,
      roughness: isMetallic ? 0.38 : 0.72,
      metalness: isMetallic ? 0.36 : 0.06,
      envMapIntensity: isMetallic ? 1.65 : 0.75,
      side: part.double_sided ? THREE.DoubleSide : THREE.FrontSide,
    });
    material.userData.metallicBase = isMetallic ? 0.38 : 0.06;

    // Joymax BMT flag 0x0001 is alpha cutout (D3DRS_ALPHATESTENABLE: hair, blades, shields, greaves),
    // whereas 0x0002 or explicitly *_alpha materials use true translucent alpha blending.
    const matFlags = part.mat_flags ?? 0;
    const isCutout = Boolean(part.alpha_test) || Boolean(matFlags & 0x0001);
    const isTrueBlend =
      Boolean(matFlags & 0x0002) ||
      (Boolean(part.alpha_blend) && !(matFlags & 0x0001)) ||
      (part.name ?? "").toLowerCase().endsWith("_alpha");

    if (isTrueBlend) {
      material.transparent = true;
      material.depthWrite = false;
    } else if (isCutout) {
      material.alphaTest = 0.42;
    }

    if (this.spec.teamTintHex != null) {
      material.emissive = new THREE.Color(this.spec.teamTintHex);
      material.emissiveIntensity = 0.22;
    } else if (part.emissive) {
      material.emissive = new THREE.Color(part.emissive[0], part.emissive[1], part.emissive[2]);
      material.emissiveIntensity = 0.35;
    }

    if (part.texture) {
      this.pendingTextures.push(
        this.assets.loadTexture(part.texture, { srgb: true, repeat: true }).then((tex) => {
          if (!tex || this.disposed) return;
          material.map = tex;
          material.needsUpdate = true;
        }),
      );
    }
    return material;
  }

  private ensureAnimation(state: string): Promise<void> {
    if (!this.mixer || !this.builtSkel || this.actions.has(state) || this.loadingAnims.has(state)) {
      return Promise.resolve();
    }
    const banKey =
      this.animMap[state] ??
      (state === "run" ? this.animMap.walk : undefined) ??
      (state === "combat_idle" ? this.animMap.idle : undefined);
    if (!banKey) return Promise.resolve();

    this.loadingAnims.add(state);
    return this.assets.loadAnimation(banKey).then((raw) => {
      if (this.disposed || !raw || !this.mixer || !this.builtSkel) return;
      const clip = buildAnimationClip(raw, this.builtSkel.boneByName);
      if (!clip) return;
      const action = this.mixer.clipAction(clip);
      if (state === "die" || state === "attack") {
        action.setLoop(THREE.LoopOnce, 1);
        action.clampWhenFinished = state === "die";
      } else {
        action.setLoop(THREE.LoopRepeat, Infinity);
      }
      this.actions.set(state, action);
      if (this.currentState === state || (!this.currentState && state === "idle")) {
        this.playState(state);
      }
    });
  }

  private playState(nextState: string) {
    if (this.currentState === nextState && this.actions.get(nextState)?.isRunning()) return;
    const nextAction = this.actions.get(nextState) ?? this.actions.get("idle");
    if (!nextAction) {
      this.currentState = nextState;
      this.ensureAnimation(nextState);
      return;
    }
    const prevAction = this.currentState ? this.actions.get(this.currentState) : undefined;
    if (prevAction && prevAction !== nextAction) {
      nextAction.reset();
      nextAction.play();
      prevAction.crossFadeTo(nextAction, 0.2, false);
    } else {
      nextAction.reset().play();
    }
    this.currentState = nextState;
  }

  applySettings(settings: Viewer3dSettings) {
    const cast = settings.shadow_detail === "detail";
    const showWeaponGlow = !settings.hide_weapon_effects && settings.effect_quality !== "off";
    for (const node of this.weaponGlowNodes) {
      node.visible = showWeaponGlow;
    }
    this.group.traverse((obj) => {
      if (obj instanceof THREE.Mesh) {
        obj.castShadow = cast;
        if (obj.material instanceof THREE.MeshStandardMaterial) {
          const base = (obj.material.userData.metallicBase as number | undefined) ?? 0.08;
          obj.material.metalness = settings.metallic_sheen ? base : 0.04;
          obj.material.roughness = settings.metallic_sheen ? (base > 0.2 ? 0.36 : 0.72) : 0.85;
        }
      }
    });
  }

  tick(dt: number, elapsed: number, moving: boolean, dead: boolean, settings: Viewer3dSettings) {
    if (!this._ready) return;

    const desired = dead
      ? "die"
      : elapsed < this.attackUntil
        ? "attack"
        : moving
          ? "walk"
          : "idle";
    if (desired !== this.currentState) {
      this.ensureAnimation(desired);
      this.playState(desired);
    }

    if (this.mixer && settings.dynamic_animation) {
      this.mixer.update(dt);
    }

    if (settings.dynamic_animation && this.weaponGlowNodes.length > 0) {
      const pulse = 0.88 + Math.sin(elapsed * 5.2) * 0.14;
      for (const node of this.weaponGlowNodes) {
        if (node.visible && !(node instanceof THREE.Sprite)) {
          node.scale.set(pulse, 1, pulse);
        }
      }
      for (const sp of this.weaponSparks) {
        if (!sp.sprite.visible) continue;
        const t = (elapsed * sp.speed + sp.phase) % 1;
        sp.sprite.position.lerpVectors(sp.start, sp.end, t);
        const s = (0.24 + Math.sin(t * Math.PI) * 0.18) * (sp.sprite.material.map ? 1.0 : 0.45);
        sp.sprite.scale.set(s, s, 1);
      }
    }
  }

  dispose() {
    this.disposed = true;
    this.mixer?.stopAllAction();
    this.mixer?.uncacheRoot(this.group);
    this.mixer = null;
    this.actions.clear();
    this.group.removeFromParent();
    for (const geo of this.geometries) geo.dispose();
    for (const mat of this.materials) mat.dispose();
    this.geometries.length = 0;
    this.materials.length = 0;
  }
}
