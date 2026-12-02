import * as THREE from "three";
import { NativeActorRig, type ActorRigSpec } from "./actor-rig";
import type { World3dAssetManager } from "./asset-manager";
import { characterSightDistance, type Vec3 } from "./coordinates";
import type { TerrainSystem } from "./terrain";
import type {
  Actor3d,
  Buff3d,
  Drop3d,
  EquipmentPiece3d,
  Monster3d,
  Npc3d,
  Pet3d,
  Scene3dSnapshot,
  SelectedEntity3d,
  Viewer3dSettings,
} from "./types";

export interface NameplateTarget {
  id: string;
  kind: "own" | "other" | "monster" | "npc" | "pet" | "drop" | "teleport";
  name: string;
  guild?: string | null;
  level?: number | null;
  worldPos: THREE.Vector3;
  isParty?: boolean;
  isRare?: boolean;
  isUnique?: boolean;
  isStall?: boolean;
}

interface ActorNode {
  id: string;
  uid?: number | null;
  root: THREE.Group;
  body: THREE.Group;
  fallbackBody: THREE.Group;
  nativeRig?: NativeActorRig;
  rigScale?: number;
  leftArm?: THREE.Object3D;
  rightArm?: THREE.Object3D;
  leftLeg?: THREE.Object3D;
  rightLeg?: THREE.Object3D;
  blobShadow: THREE.Mesh;
  weaponGlow?: THREE.Mesh;
  buffAuraGroup?: THREE.Group;
  targetPos: THREE.Vector3;
  targetYaw: number;
  moving: boolean;
  dead: boolean;
  labelHeight: number;
  nameplate: Omit<NameplateTarget, "worldPos">;
  selection: SelectedEntity3d;
  isSelf: boolean;
  buffs: Buff3d[];
  hasRareWeapon: boolean;
  weaponPlus: number;
  lastActiveSkill?: number | null;
}

function classifyWeapon(text: string | null | undefined): "polearm" | "bow" | "staff" | "harp" | "blade" {
  const s = (text ?? "").toLowerCase();
  if (s.includes("spear") || s.includes("glaive") || s.includes("halberd") || s.includes("tblade")) return "polearm";
  if (s.includes("bow") || s.includes("crossbow")) return "bow";
  if (s.includes("staff") || s.includes("rod") || s.includes("cleric") || s.includes("warlock")) return "staff";
  if (s.includes("harp")) return "harp";
  return "blade";
}

function weaponInfoFromEquipment(
  equipment: EquipmentPiece3d[] | null | undefined,
  weaponFallback: string | null | undefined,
  lastSkill: string | null | undefined,
): { kind: "polearm" | "bow" | "staff" | "harp" | "blade"; hasShield: boolean; plus: number; rare: boolean } {
  if (equipment && equipment.length > 0) {
    const wep = equipment.find((e) => e.slot === 6) ?? equipment.find((e) => (e.code ?? "").includes("WEAPON"));
    const shd = equipment.find((e) => e.slot === 7);
    return {
      kind: classifyWeapon(wep?.name ?? wep?.code ?? weaponFallback),
      hasShield: Boolean(shd),
      plus: Math.max(0, wep?.plus ?? 0),
      rare: Boolean(wep?.rare || (wep?.code ?? "").includes("RARE")),
    };
  }
  return {
    kind: classifyWeapon(weaponFallback ?? lastSkill),
    hasShield: false,
    plus: 0,
    rare: false,
  };
}

function createBlobShadow(radius: number): THREE.Mesh {
  const mesh = new THREE.Mesh(
    new THREE.CircleGeometry(radius, 18),
    new THREE.MeshBasicMaterial({
      color: 0x05080f,
      transparent: true,
      opacity: 0.36,
      depthWrite: false,
    }),
  );
  mesh.rotation.x = -Math.PI / 2;
  mesh.position.y = 0.05;
  return mesh;
}

function plusGlowHex(plus: number, rare: boolean): number | null {
  if (rare && plus >= 8) return 0xffd34e;
  if (plus >= 10) return 0xf052ff;
  if (plus >= 7) return 0x4ca6ff;
  if (plus >= 5) return 0xffa63d;
  if (plus >= 3) return 0xe0e8ff;
  if (rare) return 0xf5cc58;
  return null;
}

export class ActorSystem {
  readonly group = new THREE.Group();
  readonly pickables: THREE.Object3D[] = [];
  readonly focusWorldPos = new THREE.Vector3(0, 0, 0);

  private nodes = new Map<string, ActorNode>();
  private assetManager: World3dAssetManager | null = null;
  private lastSettings: Viewer3dSettings | null = null;

  constructor(private readonly scene: THREE.Scene) {
    this.group.name = "actors";
    scene.add(this.group);
  }

  setAssetManager(manager: World3dAssetManager | null) {
    if (this.assetManager === manager) return;
    this.assetManager = manager;
    const isNative = Boolean(manager && manager.source !== "procedural");
    for (const node of this.nodes.values()) {
      node.nativeRig?.dispose();
      node.nativeRig = undefined;
      node.fallbackBody.visible = !isNative;
      node.root.visible = !isNative;
      node.root.userData.visualSig = "";
    }
  }

  getReadiness(): { ready: boolean; loaded: number; total: number } {
    const isNative = Boolean(this.assetManager && this.assetManager.source !== "procedural");
    if (!isNative) return { ready: true, loaded: 1, total: 1 };
    let loaded = 0;
    let total = 0;
    let selfReady = false;
    let hasSelf = false;
    for (const node of this.nodes.values()) {
      if (node.nameplate.kind === "drop") continue;
      total += 1;
      const done = Boolean(node.nativeRig?.ready || node.nativeRig?.failed);
      if (done) loaded += 1;
      if (node.isSelf) {
        hasSelf = true;
        selfReady = Boolean(node.nativeRig?.ready || node.nativeRig?.failed);
      }
    }
    if (!hasSelf) return { ready: false, loaded, total: Math.max(1, total) };
    // Require hero AND all visible party/nearby actors (or >= 90%) ready before lifting loading screen!
    const ready = selfReady && loaded >= total;
    return { ready, loaded, total: Math.max(1, total) };
  }

  triggerCastAnimation(sourceUid: number | null | undefined, elapsed: number, targetPos?: { x: number; z: number }) {
    if (typeof sourceUid !== "number" || sourceUid <= 0) return;
    for (const node of this.nodes.values()) {
      if (node.uid === sourceUid) {
        if (targetPos) {
          const dx = targetPos.x - node.root.position.x;
          const dz = targetPos.z - node.root.position.z;
          if (Math.hypot(dx, dz) > 0.15) {
            node.targetYaw = Math.atan2(dx, dz);
          }
        }
        node.nativeRig?.triggerAttack(elapsed);
        return;
      }
    }
  }

  private attachNativeRig(node: ActorNode, spec: ActorRigSpec, scale = 1.0) {
    if (!this.assetManager || this.assetManager.source === "procedural") return;
    // Zero placeholders when native Silkroad client assets are enabled: keep hidden until native rig & textures finish!
    node.fallbackBody.visible = false;
    node.root.visible = false;
    node.rigScale = scale;
    const rig = new NativeActorRig(spec, this.assetManager, () => {
      if (node.nativeRig !== rig) return;
      rig.group.scale.setScalar(scale);
      rig.group.visible = true;
      node.fallbackBody.visible = false;
      node.root.visible = true;
      node.labelHeight = Math.max(1.15, rig.height * scale);
      if (this.lastSettings) {
        rig.applySettings(this.lastSettings);
      }
    });
    rig.group.visible = false;
    node.body.add(rig.group);
    node.nativeRig = rig;
  }

  sync(
    snapshot: Scene3dSnapshot,
    anchor: { x: number; y: number; z: number },
    terrain: TerrainSystem,
    settings: Viewer3dSettings,
  ) {
    this.lastSettings = settings;
    const seen = new Set<string>();
    const char = snapshot.character;
    const charX = (char.x ?? anchor.x) - anchor.x;
    const charZ = -((char.y ?? anchor.y) - anchor.y);
    const charY = terrain.sampleSceneHeight(char.x ?? anchor.x, char.y ?? anchor.y, char.z);

    // 1. Focused character
    const selfId = `char:${char.id}`;
    seen.add(selfId);
    this.upsertHumanoid(selfId, char, charX, charY, charZ, true, false, settings, char.dead);
    const selfNode = this.nodes.get(selfId);
    if (selfNode) {
      this.focusWorldPos.copy(selfNode.root.position);
    }

    // 2. Party members
    for (const p of snapshot.party) {
      const id = `party:${p.character_id ?? p.uid ?? p.name}`;
      if (seen.has(id)) continue;
      seen.add(id);
      const sx = p.x - anchor.x;
      const sz = -(p.y - anchor.y);
      const sy = terrain.sampleSceneHeight(p.x, p.y, p.z);
      this.upsertHumanoid(id, p, sx, sy, sz, false, true, settings);
    }

    // 3. Nearby players (owned/shared get real appearance; unshared get degree 1 approximate appearance)
    for (const p of snapshot.players) {
      const id = `player:${p.character_id ?? p.uid ?? p.name}`;
      if (seen.has(id)) continue;
      seen.add(id);
      const sx = p.x - anchor.x;
      const sz = -(p.y - anchor.y);
      const sy = terrain.sampleSceneHeight(p.x, p.y, p.z);
      this.upsertHumanoid(id, p, sx, sy, sz, false, false, settings);
    }

    // 4. Monsters
    for (let i = 0; i < snapshot.monsters.length; i++) {
      const m = snapshot.monsters[i];
      const id = `monster:${m.uid ?? `${m.name}:${i}`}`;
      seen.add(id);
      const sx = m.x - anchor.x;
      const sz = -(m.y - anchor.y);
      const sy = terrain.sampleSceneHeight(m.x, m.y, m.z);
      this.upsertMonster(id, m, sx, sy, sz, settings);
    }

    // 5. NPCs (explicitly non-interactive)
    for (let i = 0; i < snapshot.npcs.length; i++) {
      const n = snapshot.npcs[i];
      const id = `npc:${n.uid ?? `${n.name}:${i}`}`;
      seen.add(id);
      const sx = n.x - anchor.x;
      const sz = -(n.y - anchor.y);
      const sy = terrain.sampleSceneHeight(n.x, n.y, n.z);
      this.upsertNpc(id, n, sx, sy, sz, settings);
    }

    // 6. Summoned Pets
    for (let i = 0; i < snapshot.pets.length; i++) {
      const p = snapshot.pets[i];
      const id = `pet:${p.uid ?? `${p.name}:${i}`}`;
      seen.add(id);
      const sx = p.x - anchor.x;
      const sz = -(p.y - anchor.y);
      const sy = terrain.sampleSceneHeight(p.x, p.y, p.z);
      this.upsertPet(id, p, sx, sy, sz, settings);
    }

    // 7. Ground Drops
    for (let i = 0; i < snapshot.drops.length; i++) {
      const d = snapshot.drops[i];
      const id = `drop:${d.name}:${Math.round(d.x)}:${Math.round(d.y)}:${i}`;
      seen.add(id);
      const sx = d.x - anchor.x;
      const sz = -(d.y - anchor.y);
      const sy = terrain.sampleSceneHeight(d.x, d.y);
      this.upsertDrop(id, d, sx, sy, sz, settings);
    }

    // Remove departed entities
    for (const [id, node] of this.nodes) {
      if (!seen.has(id)) {
        this.disposeNode(node);
        this.nodes.delete(id);
      }
    }

    // Rebuild pickables & apply settings (sight range, shadows, sheen, weapon effects)
    this.pickables.length = 0;
    const isNative = Boolean(this.assetManager && this.assetManager.source !== "procedural");
    const maxDist = characterSightDistance(settings.character_sight_range);
    for (const node of this.nodes.values()) {
      const dist = node.isSelf ? 0 : node.targetPos.distanceTo(this.focusWorldPos);
      const inRange = node.isSelf || dist <= maxDist;
      const nativeReady = !isNative || Boolean(node.nativeRig?.ready);
      node.root.visible = inRange && nativeReady;
      if (isNative) {
        node.fallbackBody.visible = false;
      }
      node.blobShadow.visible = settings.shadow_detail === "circle" && node.root.visible;
      const castShadow = settings.shadow_detail === "detail";
      if (node.nativeRig) {
        node.nativeRig.applySettings(settings);
      } else {
        node.fallbackBody.traverse((obj) => {
          if (obj instanceof THREE.Mesh) {
            obj.castShadow = castShadow;
            if (obj.material instanceof THREE.MeshStandardMaterial && obj.userData.metallicBase) {
              obj.material.metalness = settings.metallic_sheen ? obj.userData.metallicBase : 0.05;
              obj.material.roughness = settings.metallic_sheen ? 0.28 : 0.78;
            }
          }
        });
      }
      if (node.weaponGlow) {
        node.weaponGlow.visible =
          !settings.hide_weapon_effects &&
          settings.effect_quality !== "off" &&
          (node.weaponPlus >= 3 || node.hasRareWeapon);
      }
      if (node.root.visible) {
        this.pickables.push(node.body);
      }
    }
  }

  private upsertHumanoid(
    id: string,
    actor: Actor3d,
    x: number,
    y: number,
    z: number,
    isSelf: boolean,
    isParty: boolean,
    settings: Viewer3dSettings,
    isDead = false,
  ) {
    const existing = this.nodes.get(id);
    const weapon = weaponInfoFromEquipment(actor.equipment, actor.weapon ?? actor.weapon_hint, actor.last_skill);
    const equipSig = (actor.equipment ?? [])
      .map((e) => `${e.container}:${e.slot ?? ""}:${e.model ?? ""}:${e.plus ?? 0}:${e.rare ? 1 : 0}`)
      .join(",");
    const visualSig = `${actor.appearance ?? "approximate"}:${actor.model ?? ""}:${actor.race ?? "chinese"}:${actor.gender ?? "male"}:${actor.hostility ?? ""}:${settings.display_friendly_enemy}:${weapon.kind}:${weapon.hasShield}:${weapon.plus}:${weapon.rare}:${actor.stall ? 1 : 0}:${equipSig}`;

    if (existing && existing.root.userData.visualSig === visualSig) {
      existing.uid = actor.uid ?? existing.uid;
      existing.targetPos.set(x, y, z);
      existing.targetYaw = actor.heading ?? existing.targetYaw;
      existing.moving = Boolean(actor.moving);
      existing.dead = isDead;
      existing.buffs = actor.buffs ?? [];
      existing.nameplate.guild = actor.guild;
      existing.nameplate.level = actor.level;
      existing.selection.hp = actor.hp;
      existing.selection.hp_max = actor.hp_max;
      existing.selection.level = actor.level;
      if (actor.active_skill && actor.active_skill !== existing.lastActiveSkill) {
        existing.lastActiveSkill = actor.active_skill;
        existing.nativeRig?.triggerAttack(performance.now() * 0.001);
      } else if (!actor.active_skill) {
        existing.lastActiveSkill = null;
      }
      return;
    }

    if (existing) {
      this.disposeNode(existing);
    }

    const root = new THREE.Group();
    root.position.set(x, y, z);
    root.userData.visualSig = visualSig;
    const body = new THREE.Group();
    const fallbackBody = new THREE.Group();
    body.add(fallbackBody);
    root.add(body);

    const isEuropean = actor.race === "european";
    const isReal = actor.appearance === "real" || isSelf;
    const isDressMode = settings.display_friendly_enemy === "dress";

    // Armor palette: real owned/shared characters wear distinct higher-degree armor colors;
    // unshared players wear humble Degree 1 linen/leather dress; Friend/Enemy Dress tints teams clearly.
    let torsoHex = isReal ? (isEuropean ? 0x3b4e7c : 0x7c3434) : 0x7d7669;
    let accentHex = isReal ? 0xd9b15f : 0x5c554b;
    if (isDressMode) {
      if (isSelf) {
        torsoHex = 0x1f6e5c;
        accentHex = 0x59e3b5;
      } else if (isParty || actor.hostility === "party" || actor.hostility === "friendly") {
        torsoHex = 0x265c96;
        accentHex = 0x7cc4ff;
      } else if (actor.hostility === "enemy") {
        torsoHex = 0x992424;
        accentHex = 0xff6b57;
      }
    }

    const skinMat = new THREE.MeshStandardMaterial({ color: 0xe6bfa0, roughness: 0.72 });
    const armorMat = new THREE.MeshStandardMaterial({ color: torsoHex, roughness: 0.45, metalness: isReal ? 0.55 : 0.12 });
    armorMat.userData = {};
    const trimMat = new THREE.MeshStandardMaterial({ color: accentHex, roughness: 0.35, metalness: 0.7 });
    const pantsMat = new THREE.MeshStandardMaterial({ color: 0x2a2f3b, roughness: 0.8 });

    // Legs
    const legGeo = new THREE.CapsuleGeometry(0.14, 0.55, 4, 8);
    const leftLeg = new THREE.Mesh(legGeo, pantsMat);
    leftLeg.position.set(-0.17, 0.42, 0);
    const rightLeg = new THREE.Mesh(legGeo, pantsMat);
    rightLeg.position.set(0.17, 0.42, 0);
    body.add(leftLeg, rightLeg);

    // Torso & shoulders
    const torso = new THREE.Mesh(new THREE.CylinderGeometry(0.32, 0.26, 0.82, 10), armorMat);
    torso.position.y = 1.15;
    torso.userData.metallicBase = isReal ? 0.55 : 0.12;
    body.add(torso);

    const shoulderGeo = new THREE.SphereGeometry(isReal ? 0.21 : 0.16, 8, 6);
    const leftShoulder = new THREE.Mesh(shoulderGeo, trimMat);
    leftShoulder.position.set(-0.38, 1.46, 0);
    leftShoulder.userData.metallicBase = 0.7;
    const rightShoulder = new THREE.Mesh(shoulderGeo, trimMat);
    rightShoulder.position.set(0.38, 1.46, 0);
    rightShoulder.userData.metallicBase = 0.7;
    body.add(leftShoulder, rightShoulder);

    // Head & helm/hair
    const head = new THREE.Mesh(new THREE.SphereGeometry(0.24, 12, 10), skinMat);
    head.position.y = 1.82;
    body.add(head);

    const hair = new THREE.Mesh(
      new THREE.SphereGeometry(0.255, 10, 8, 0, Math.PI * 2, 0, Math.PI * 0.62),
      new THREE.MeshStandardMaterial({ color: isEuropean ? 0x6b4b2a : 0x1a1c24, roughness: 0.78 }),
    );
    hair.position.y = 1.85;
    body.add(hair);

    // Arms
    const armGeo = new THREE.CapsuleGeometry(0.1, 0.48, 4, 8);
    const leftArm = new THREE.Group();
    leftArm.position.set(-0.38, 1.38, 0);
    const leftArmMesh = new THREE.Mesh(armGeo, armorMat);
    leftArmMesh.position.y = -0.26;
    leftArm.add(leftArmMesh);
    body.add(leftArm);

    const rightArm = new THREE.Group();
    rightArm.position.set(0.38, 1.38, 0);
    const rightArmMesh = new THREE.Mesh(armGeo, armorMat);
    rightArmMesh.position.y = -0.26;
    rightArm.add(rightArmMesh);
    body.add(rightArm);

    // Weapon attached to right hand
    const wepMat = new THREE.MeshStandardMaterial({ color: 0xcbd5e1, roughness: 0.25, metalness: 0.85 });
    let weaponMesh: THREE.Mesh;
    if (weapon.kind === "polearm") {
      weaponMesh = new THREE.Mesh(new THREE.CylinderGeometry(0.04, 0.04, 2.35, 6), wepMat);
      weaponMesh.position.set(0, -0.42, 0.35);
      weaponMesh.rotation.x = Math.PI * 0.32;
    } else if (weapon.kind === "staff") {
      weaponMesh = new THREE.Mesh(new THREE.CylinderGeometry(0.045, 0.045, 2.0, 6), trimMat);
      weaponMesh.position.set(0, -0.35, 0.28);
      weaponMesh.rotation.x = Math.PI * 0.16;
    } else if (weapon.kind === "bow") {
      weaponMesh = new THREE.Mesh(new THREE.TorusGeometry(0.58, 0.045, 6, 14, Math.PI * 1.15), trimMat);
      weaponMesh.position.set(0, -0.45, 0.3);
      weaponMesh.rotation.y = Math.PI / 2;
    } else if (weapon.kind === "harp") {
      weaponMesh = new THREE.Mesh(new THREE.TorusGeometry(0.34, 0.04, 6, 12), trimMat);
      weaponMesh.position.set(-0.08, -0.4, 0.25);
    } else {
      weaponMesh = new THREE.Mesh(new THREE.BoxGeometry(0.08, 1.35, 0.14), wepMat);
      weaponMesh.position.set(0, -0.52, 0.38);
      weaponMesh.rotation.x = Math.PI * 0.36;
    }
    weaponMesh.userData.metallicBase = 0.85;
    rightArm.add(weaponMesh);

    // Weapon enhancement +N / rare Seal glow shell
    const glowHex = plusGlowHex(weapon.plus, weapon.rare);
    let weaponGlow: THREE.Mesh | undefined;
    if (glowHex !== null) {
      weaponGlow = new THREE.Mesh(
        weaponMesh.geometry.clone(),
        new THREE.MeshBasicMaterial({
          color: glowHex,
          transparent: true,
          opacity: 0.45,
          blending: THREE.AdditiveBlending,
          depthWrite: false,
        }),
      );
      weaponGlow.position.copy(weaponMesh.position);
      weaponGlow.rotation.copy(weaponMesh.rotation);
      weaponGlow.scale.set(1.55, 1.06, 1.55);
      rightArm.add(weaponGlow);
    }

    if (weapon.hasShield || (actor.shield && isReal)) {
      const shield = new THREE.Mesh(new THREE.CylinderGeometry(0.42, 0.36, 0.1, 8), trimMat);
      shield.rotation.x = Math.PI / 2;
      shield.position.set(-0.14, -0.42, 0.18);
      shield.userData.metallicBase = 0.78;
      leftArm.add(shield);
    }

    // Optional player stall awning (explicitly read-only in 3D!)
    if (actor.stall) {
      const awning = new THREE.Mesh(
        new THREE.ConeGeometry(1.55, 0.75, 4),
        new THREE.MeshStandardMaterial({ color: 0xb94a3e, roughness: 0.85 }),
      );
      awning.position.y = 2.65;
      awning.rotation.y = Math.PI / 4;
      body.add(awning);
    }

    const selection: SelectedEntity3d = {
      id,
      kind: isSelf ? "character" : isParty ? "party" : "player",
      name: actor.name,
      guild: actor.guild,
      level: actor.level,
      hp: actor.hp,
      hp_max: actor.hp_max,
      appearance: isReal ? "real" : "approximate",
      stall: Boolean(actor.stall),
    };
    body.traverse((obj) => {
      obj.userData.pick = { kind: "entity", entity: selection };
    });

    const blobShadow = createBlobShadow(0.75);
    root.add(blobShadow);
    this.group.add(root);

    // Move procedural children into fallbackBody so NativeActorRig can hide them cleanly once loaded
    while (body.children.length > 1) {
      const child = body.children[body.children.length - 1];
      if (child !== fallbackBody) fallbackBody.add(child);
    }

    const node: ActorNode = {
      id,
      uid: actor.uid,
      root,
      body,
      fallbackBody,
      leftArm,
      rightArm,
      leftLeg,
      rightLeg,
      blobShadow,
      weaponGlow,
      targetPos: new THREE.Vector3(x, y, z),
      targetYaw: actor.heading ?? 0,
      moving: Boolean(actor.moving),
      dead: isDead,
      labelHeight: actor.stall ? 3.3 : 2.45,
      nameplate: {
        id,
        kind: isSelf ? "own" : "other",
        name: actor.name,
        guild: actor.guild,
        level: actor.level,
        isParty,
        isStall: Boolean(actor.stall),
      },
      selection,
      isSelf,
      buffs: actor.buffs ?? [],
      hasRareWeapon: weapon.rare,
      weaponPlus: weapon.plus,
    };
    this.nodes.set(id, node);
    // Keep authentic Silkroad armor textures intact for self & party; only tint hostile enemies in dress mode.
    const teamTintHex = isDressMode && !isSelf && !isParty && actor.hostility === "enemy" ? 0xcc3030 : null;
    this.attachNativeRig(node, {
      role: "humanoid",
      model: actor.model,
      race: actor.race,
      gender: actor.gender,
      appearance: isReal ? "real" : "approximate",
      equipment: isReal ? actor.equipment : null,
      weaponKind: weapon.kind,
      weaponPlus: weapon.plus,
      weaponRare: weapon.rare,
      hasShield: weapon.hasShield,
      teamTintHex,
      pickUserData: { kind: "entity", entity: selection },
    });
  }

  private upsertMonster(
    id: string,
    monster: Monster3d,
    x: number,
    y: number,
    z: number,
    _settings: Viewer3dSettings,
  ) {
    const existing = this.nodes.get(id);
    if (existing && existing.root.userData.visualSig === `mob:${monster.model ?? ""}:${monster.kind ?? ""}`) {
      existing.uid = monster.uid ?? existing.uid;
      existing.targetPos.set(x, y, z);
      existing.selection.hp = monster.hp;
      existing.selection.hp_max = monster.hp_max;
      return;
    }
    if (existing) {
      this.disposeNode(existing);
    }

    const kind = (monster.kind ?? "normal").toLowerCase();
    const isUnique = kind.includes("unique");
    const isGiant = kind.includes("giant") || kind.includes("titan") || kind.includes("elite");
    const isChamp = kind.includes("champion") || kind.includes("party");
    const scale = isUnique ? 2.15 : isGiant ? 1.55 : isChamp ? 1.25 : 1.0;

    const root = new THREE.Group();
    root.position.set(x, y, z);
    root.userData.visualSig = `mob:${monster.model ?? ""}:${monster.kind ?? ""}`;
    const body = new THREE.Group();
    const fallbackBody = new THREE.Group();
    body.add(fallbackBody);
    root.add(body);

    const primaryHex = isUnique ? 0xd49b27 : isGiant ? 0x8f332c : isChamp ? 0x4b5ca8 : 0x6f5a44;
    const mat = new THREE.MeshStandardMaterial({ color: primaryHex, roughness: 0.72, metalness: 0.22 });
    const eyeMat = new THREE.MeshBasicMaterial({ color: isUnique ? 0xffef66 : 0xff5245 });

    const torso = new THREE.Mesh(new THREE.DodecahedronGeometry(0.65 * scale, 1), mat);
    torso.scale.set(1.0, 0.9, 1.35);
    torso.position.y = 0.85 * scale;
    body.add(torso);

    const head = new THREE.Mesh(new THREE.BoxGeometry(0.55 * scale, 0.45 * scale, 0.55 * scale), mat);
    head.position.set(0, 1.28 * scale, 0.62 * scale);
    body.add(head);

    const eyeL = new THREE.Mesh(new THREE.SphereGeometry(0.06 * scale, 6, 6), eyeMat);
    eyeL.position.set(-0.14 * scale, 1.35 * scale, 0.9 * scale);
    const eyeR = eyeL.clone();
    eyeR.position.x = 0.14 * scale;
    body.add(eyeL, eyeR);

    if (isUnique || isChamp) {
      const auraRing = new THREE.Mesh(
        new THREE.RingGeometry(0.9 * scale, 1.12 * scale, 24),
        new THREE.MeshBasicMaterial({
          color: isUnique ? 0xffd24d : 0x5ea6ff,
          transparent: true,
          opacity: 0.55,
          side: THREE.DoubleSide,
          depthWrite: false,
        }),
      );
      auraRing.rotation.x = -Math.PI / 2;
      auraRing.position.y = 0.08;
      body.add(auraRing);
    }

    const selection: SelectedEntity3d = {
      id,
      kind: "monster",
      name: monster.name,
      monster_rank: kind,
      level: monster.level,
      hp: monster.hp,
      hp_max: monster.hp_max,
    };
    body.traverse((obj) => {
      obj.userData.pick = { kind: "entity", entity: selection };
    });

    const blobShadow = createBlobShadow(0.9 * scale);
    root.add(blobShadow);
    this.group.add(root);

    while (body.children.length > 1) {
      const child = body.children[body.children.length - 1];
      if (child !== fallbackBody) fallbackBody.add(child);
    }

    const node: ActorNode = {
      id,
      uid: monster.uid,
      root,
      body,
      fallbackBody,
      blobShadow,
      targetPos: new THREE.Vector3(x, y, z),
      targetYaw: monster.heading ?? 0,
      moving: false,
      dead: false,
      labelHeight: 2.0 * scale,
      nameplate: {
        id,
        kind: "monster",
        name: monster.name,
        level: monster.level,
        isUnique,
      },
      selection,
      isSelf: false,
      buffs: [],
      hasRareWeapon: false,
      weaponPlus: 0,
    };
    this.nodes.set(id, node);
    const nativeScale = isGiant ? 1.45 : isChamp ? 1.18 : isUnique ? 1.25 : 1.0;
    this.attachNativeRig(node, {
      role: "monster",
      model: monster.model,
      pickUserData: { kind: "entity", entity: selection },
    }, nativeScale);
  }

  private upsertNpc(id: string, npc: Npc3d, x: number, y: number, z: number, _settings: Viewer3dSettings) {
    const existing = this.nodes.get(id);
    if (existing && existing.root.userData.visualSig === `npc:${npc.model ?? ""}`) {
      existing.uid = npc.uid ?? existing.uid;
      existing.targetPos.set(x, y, z);
      return;
    }
    if (existing) this.disposeNode(existing);
    const root = new THREE.Group();
    root.position.set(x, y, z);
    root.userData.visualSig = `npc:${npc.model ?? ""}`;
    const body = new THREE.Group();
    const fallbackBody = new THREE.Group();
    body.add(fallbackBody);
    root.add(body);

    const robeMat = new THREE.MeshStandardMaterial({ color: 0xb68d40, roughness: 0.72 });
    const headMat = new THREE.MeshStandardMaterial({ color: 0xe6bfa0, roughness: 0.72 });

    const robe = new THREE.Mesh(new THREE.CylinderGeometry(0.28, 0.45, 1.45, 10), robeMat);
    robe.position.y = 0.72;
    const head = new THREE.Mesh(new THREE.SphereGeometry(0.24, 10, 8), headMat);
    head.position.y = 1.66;
    const hat = new THREE.Mesh(new THREE.ConeGeometry(0.42, 0.25, 10), new THREE.MeshStandardMaterial({ color: 0x3b3026, roughness: 0.85 }));
    hat.position.y = 1.88;
    body.add(robe, head, hat);

    const selection: SelectedEntity3d = {
      id,
      kind: "npc",
      name: npc.name,
      stall: Boolean(npc.stall),
    };
    body.traverse((obj) => {
      obj.userData.pick = { kind: "entity", entity: selection };
    });

    const blobShadow = createBlobShadow(0.7);
    root.add(blobShadow);
    this.group.add(root);

    while (body.children.length > 1) {
      const child = body.children[body.children.length - 1];
      if (child !== fallbackBody) fallbackBody.add(child);
    }

    const node: ActorNode = {
      id,
      uid: npc.uid,
      root,
      body,
      fallbackBody,
      blobShadow,
      targetPos: new THREE.Vector3(x, y, z),
      targetYaw: 0,
      moving: false,
      dead: false,
      labelHeight: 2.35,
      nameplate: {
        id,
        kind: "npc",
        name: npc.name,
        isStall: Boolean(npc.stall),
      },
      selection,
      isSelf: false,
      buffs: [],
      hasRareWeapon: false,
      weaponPlus: 0,
    };
    this.nodes.set(id, node);
    this.attachNativeRig(node, {
      role: "npc",
      model: npc.model,
      pickUserData: { kind: "entity", entity: selection },
    });
  }

  private upsertPet(id: string, pet: Pet3d, x: number, y: number, z: number, _settings: Viewer3dSettings) {
    const existing = this.nodes.get(id);
    if (existing && existing.root.userData.visualSig === `pet:${pet.model ?? ""}`) {
      existing.uid = pet.uid ?? existing.uid;
      existing.targetPos.set(x, y, z);
      return;
    }
    if (existing) this.disposeNode(existing);
    const root = new THREE.Group();
    root.position.set(x, y, z);
    root.userData.visualSig = `pet:${pet.model ?? ""}`;
    const body = new THREE.Group();
    const fallbackBody = new THREE.Group();
    body.add(fallbackBody);
    root.add(body);

    const furMat = new THREE.MeshStandardMaterial({ color: 0xd9a752, roughness: 0.65 });
    const torso = new THREE.Mesh(new THREE.SphereGeometry(0.42, 10, 8), furMat);
    torso.scale.set(1.1, 0.85, 1.35);
    torso.position.y = 0.45;
    const head = new THREE.Mesh(new THREE.SphereGeometry(0.28, 10, 8), furMat);
    head.position.set(0, 0.65, 0.48);
    body.add(torso, head);

    const selection: SelectedEntity3d = {
      id,
      kind: "pet",
      name: pet.name,
      pet_kind: pet.kind,
      hp: pet.hp,
      hp_max: pet.hp_max,
    };
    body.traverse((obj) => {
      obj.userData.pick = { kind: "entity", entity: selection };
    });

    const blobShadow = createBlobShadow(0.5);
    root.add(blobShadow);
    this.group.add(root);

    while (body.children.length > 1) {
      const child = body.children[body.children.length - 1];
      if (child !== fallbackBody) fallbackBody.add(child);
    }

    const node: ActorNode = {
      id,
      uid: pet.uid,
      root,
      body,
      fallbackBody,
      blobShadow,
      targetPos: new THREE.Vector3(x, y, z),
      targetYaw: 0,
      moving: false,
      dead: false,
      labelHeight: 1.25,
      nameplate: { id, kind: "pet", name: pet.name },
      selection,
      isSelf: false,
      buffs: [],
      hasRareWeapon: false,
      weaponPlus: 0,
    };
    this.nodes.set(id, node);
    this.attachNativeRig(node, {
      role: "pet",
      model: pet.model,
      pickUserData: { kind: "entity", entity: selection },
    });
  }

  private upsertDrop(id: string, drop: Drop3d, x: number, y: number, z: number, _settings: Viewer3dSettings) {
    const existing = this.nodes.get(id);
    if (existing && existing.root.userData.visualSig === `drop:${drop.model ?? ""}:${drop.name}`) {
      existing.targetPos.set(x, y, z);
      return;
    }
    if (existing) this.disposeNode(existing);
    const root = new THREE.Group();
    root.position.set(x, y, z);
    root.userData.visualSig = `drop:${drop.model ?? ""}:${drop.name}`;
    const body = new THREE.Group();
    const fallbackBody = new THREE.Group();
    body.add(fallbackBody);
    root.add(body);

    const rare = Boolean(drop.blue || (drop.plus ?? 0) >= 3);
    const box = new THREE.Mesh(
      new THREE.OctahedronGeometry(0.32, 0),
      new THREE.MeshStandardMaterial({
        color: rare ? 0xffcf4d : 0xd4a46a,
        emissive: rare ? 0xa36d00 : 0x261808,
        emissiveIntensity: rare ? 0.65 : 0.15,
        roughness: 0.3,
        metalness: 0.7,
      }),
    );
    box.position.y = 0.45;
    body.add(box);

    const selection: SelectedEntity3d = {
      id,
      kind: "drop",
      name: drop.plus ? `${drop.name} (+${drop.plus})` : drop.name,
      pickup_available: drop.can_pick,
    };
    body.traverse((obj) => {
      obj.userData.pick = { kind: "entity", entity: selection };
    });

    const blobShadow = createBlobShadow(0.35);
    root.add(blobShadow);
    this.group.add(root);

    while (body.children.length > 1) {
      const child = body.children[body.children.length - 1];
      if (child !== fallbackBody) fallbackBody.add(child);
    }

    const node: ActorNode = {
      id,
      root,
      body,
      fallbackBody,
      blobShadow,
      targetPos: new THREE.Vector3(x, y, z),
      targetYaw: 0,
      moving: false,
      dead: false,
      labelHeight: 1.15,
      nameplate: {
        id,
        kind: "drop",
        name: selection.name,
        isRare: rare,
      },
      selection,
      isSelf: false,
      buffs: [],
      hasRareWeapon: false,
      weaponPlus: 0,
    };
    this.nodes.set(id, node);
    this.attachNativeRig(node, {
      role: "drop",
      model: drop.model,
      dropRare: rare,
      dropGold: drop.name.toLowerCase().includes("gold"),
      pickUserData: { kind: "entity", entity: selection },
    });
  }

  tick(dt: number, elapsed: number, settings: Viewer3dSettings, terrain: TerrainSystem, anchor: Vec3) {
    const lerpAlpha = Math.min(1, dt * 8.5);
    for (const node of this.nodes.values()) {
      const prevDist = node.root.position.distanceTo(node.targetPos);
      if (prevDist > 25) {
        node.root.position.copy(node.targetPos);
      } else {
        node.root.position.lerp(node.targetPos, lerpAlpha);
      }
      if (prevDist > 0.12) {
        const dx = node.targetPos.x - node.root.position.x;
        const dz = node.targetPos.z - node.root.position.z;
        if (Math.hypot(dx, dz) > 0.05) {
          node.targetYaw = Math.atan2(dx, dz);
        }
      }
      const deltaYaw = ((node.targetYaw - node.body.rotation.y + Math.PI * 3) % (Math.PI * 2)) - Math.PI;
      node.body.rotation.y += deltaYaw * Math.min(1, dt * 10);

      if (node.isSelf) {
        const position = node.root.position;
        const floor = terrain.sampleSceneHeight(anchor.x + position.x, anchor.y - position.z);
        position.y = Math.max(position.y, floor);
        this.focusWorldPos.copy(position);
      }

      const walking = node.moving || prevDist > 0.15;
      if (node.nativeRig?.ready) {
        node.nativeRig.tick(dt, elapsed, walking, node.dead, settings);
        if (settings.dynamic_animation && node.nameplate.kind === "drop") {
          node.body.rotation.y = elapsed * 1.6;
        }
        continue;
      }

      if (!settings.dynamic_animation) continue;

      if (node.leftLeg && node.rightLeg && node.leftArm && node.rightArm) {
        const stride = walking ? Math.sin(elapsed * 9.5) * 0.65 : Math.sin(elapsed * 2.1) * 0.05;
        node.leftLeg.rotation.x = stride;
        node.rightLeg.rotation.x = -stride;
        node.leftArm.rotation.x = -stride * 0.7;
        node.rightArm.rotation.x = stride * 0.7 - (walking ? 0 : 0.12);
      } else if (node.nameplate.kind === "drop") {
        node.body.rotation.y = elapsed * 1.8;
        node.body.position.y = Math.sin(elapsed * 3.0) * 0.1;
      }
    }
  }

  collectBuffActors(): { id: string; position: THREE.Vector3; buffs: Buff3d[] }[] {
    const out: { id: string; position: THREE.Vector3; buffs: Buff3d[] }[] = [];
    for (const node of this.nodes.values()) {
      if (node.root.visible && node.buffs.length > 0) {
        out.push({ id: node.id, position: node.root.position, buffs: node.buffs });
      }
    }
    return out;
  }

  collectNameplates(teleports: { source_id: number; name: string; x: number; y: number; z?: number | null }[], anchor: { x: number; y: number; z: number }, terrain: TerrainSystem): NameplateTarget[] {
    const list: NameplateTarget[] = [];
    for (const node of this.nodes.values()) {
      if (!node.root.visible) continue;
      list.push({
        ...node.nameplate,
        worldPos: new THREE.Vector3(
          node.root.position.x,
          node.root.position.y + node.labelHeight,
          node.root.position.z,
        ),
      });
    }
    for (const tp of teleports) {
      const sx = tp.x - anchor.x;
      const sz = -(tp.y - anchor.y);
      const sy = typeof tp.z === "number" ? tp.z - anchor.z : terrain.sampleSceneHeight(tp.x, tp.y);
      list.push({
        id: `tp:${tp.source_id}`,
        kind: "teleport",
        name: tp.name,
        worldPos: new THREE.Vector3(sx, sy + 4.35, sz),
      });
    }
    return list;
  }

  private disposeNode(node: ActorNode) {
    node.nativeRig?.dispose();
    node.nativeRig = undefined;
    this.group.remove(node.root);
    node.root.traverse((obj) => {
      if (obj instanceof THREE.Mesh) {
        obj.geometry.dispose();
        if (Array.isArray(obj.material)) obj.material.forEach((m) => m.dispose());
        else obj.material.dispose();
      }
    });
  }

  dispose() {
    for (const node of this.nodes.values()) {
      this.disposeNode(node);
    }
    this.nodes.clear();
    this.scene.remove(this.group);
  }
}
