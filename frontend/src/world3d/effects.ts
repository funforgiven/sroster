import * as THREE from "three";
import type { World3dAssetManager } from "./asset-manager";
import { buildPartGeometry } from "./bms-geometry";
import type { Buff3d, EffectEvent3d, EffectProgram3d, Viewer3dSettings } from "./types";

export interface FloatingDamage3d {
  id: string;
  value: number;
  critical: boolean;
  blocked: boolean;
  isEnemyHit: boolean;
  worldPos: THREE.Vector3;
  progress: number;
}

interface ActiveDamageRecord {
  id: string;
  value: number;
  critical: boolean;
  blocked: boolean;
  isEnemyHit: boolean;
  basePos: THREE.Vector3;
  bornAt: number;
  duration: number;
}

interface RotatingEffectMesh {
  mesh: THREE.Mesh;
  speed: number;
  baseOpacity: number;
  baseScale: number;
}

interface ActiveSkillBurst {
  id: string;
  mesh: THREE.Group;
  bornAt: number;
  duration: number;
  start: THREE.Vector3;
  end: THREE.Vector3;
  isHitOnly: boolean;
  scaleStart: number;
  scaleEnd: number;
  sprites: { sprite: THREE.Sprite; velocity: THREE.Vector3; baseOpacity: number }[];
  effectMeshes: RotatingEffectMesh[];
  fallbackGroup: THREE.Group;
}

interface BuffAuraEntry {
  group: THREE.Group;
  sig: string;
  rotators: { obj: THREE.Object3D; speed: number; bobAmp: number; baseY: number }[];
  risers: { sprite: THREE.Sprite; radius: number; phase: number; speed: number; maxH: number }[];
  disposed: boolean;
}

function elementColor(name: string, element?: string | null): number {
  const s = `${element ?? ""} ${name}`.toLowerCase();
  if (s.includes("fire") || s.includes("flame") || s.includes("burn") || s.includes("meteor")) return 0xff7230;
  if (s.includes("cold") || s.includes("ice") || s.includes("frost") || s.includes("snow")) return 0x62d6ff;
  if (s.includes("light") || s.includes("thunder") || s.includes("pierc") || s.includes("walk")) return 0xffe45e;
  if (s.includes("holy") || s.includes("heal") || s.includes("bless") || s.includes("recovery") || s.includes("orbit")) return 0x74f5a8;
  if (s.includes("bard") || s.includes("tambour") || s.includes("march") || s.includes("noise") || s.includes("mana")) return 0x5ae8c8;
  if (s.includes("dark") || s.includes("warlock") || s.includes("curse") || s.includes("vampir")) return 0xc76bff;
  return 0x55e8c6;
}

function canonicalBuffEffectFallback(buff: Buff3d): { mesh: string; tex: string; spriteTex: string; color: number } {
  const s = `${buff.element ?? ""} ${buff.name}`.toLowerCase();
  if (s.includes("tambour") || s.includes("bard") || s.includes("march") || s.includes("noise") || s.includes("rhythm")) {
    return {
      mesh: "meshes/magic-jin001.bms",
      tex: "textures/eu_circle.ddj",
      spriteTex: "textures/eu_music_sign01.ddj",
      color: s.includes("mana") ? 0x5cc8ff : 0x72f598,
    };
  }
  if (s.includes("heal") || s.includes("orbit") || s.includes("holy") || s.includes("bless") || s.includes("cleric") || s.includes("recovery") || s.includes("life")) {
    return {
      mesh: "meshes/magic-jin001.bms",
      tex: "textures/cross_main.ddj",
      spriteTex: "textures/eu_circle.ddj",
      color: 0x7af5c8,
    };
  }
  if (s.includes("fire") || s.includes("flame") || s.includes("shield")) {
    return {
      mesh: "meshes/levelup03.bms",
      tex: "textures/etc_mirage_fire.ddj",
      spriteTex: "textures/etc_mirage_fire.ddj",
      color: 0xff7b2e,
    };
  }
  if (s.includes("warlock") || s.includes("curse") || s.includes("dark") || s.includes("pain")) {
    return {
      mesh: "meshes/summons_jin_triangle01.bms",
      tex: "textures/magic-jin002-r01.ddj",
      spriteTex: "textures/fire-2.ddj",
      color: 0xc96eff,
    };
  }
  return {
    mesh: "meshes/magic-jin001.bms",
    tex: "textures/eu_circle.ddj",
    spriteTex: "textures/oura.ddj",
    color: elementColor(buff.name, buff.element),
  };
}

export class EffectsSystem {
  readonly group = new THREE.Group();

  private buffAuras = new Map<string, BuffAuraEntry>();
  private seenSkillIds = new Set<string>();
  private activeBursts: ActiveSkillBurst[] = [];
  private activeDamages: ActiveDamageRecord[] = [];
  private walkMarker: THREE.Group;
  private walkMarkerRemaining = 0;
  private assetManager: World3dAssetManager | null = null;
  private meshGeoCache = new Map<string, Promise<THREE.BufferGeometry | null>>();
  private cachedGeometries: THREE.BufferGeometry[] = [];

  constructor(private readonly scene: THREE.Scene) {
    this.group.name = "effects";
    scene.add(this.group);

    // Click-to-walk target ring decal
    this.walkMarker = new THREE.Group();
    const outer = new THREE.Mesh(
      new THREE.RingGeometry(0.62, 0.82, 32),
      new THREE.MeshBasicMaterial({
        color: 0x3be8b0,
        transparent: true,
        opacity: 0.85,
        side: THREE.DoubleSide,
        blending: THREE.AdditiveBlending,
        depthWrite: false,
      }),
    );
    outer.rotation.x = -Math.PI / 2;
    const inner = new THREE.Mesh(
      new THREE.RingGeometry(0.24, 0.36, 24),
      new THREE.MeshBasicMaterial({
        color: 0xbaffea,
        transparent: true,
        opacity: 0.9,
        side: THREE.DoubleSide,
        blending: THREE.AdditiveBlending,
        depthWrite: false,
      }),
    );
    inner.rotation.x = -Math.PI / 2;
    this.walkMarker.add(outer, inner);
    this.walkMarker.visible = false;
    this.group.add(this.walkMarker);
  }

  setAssetManager(manager: World3dAssetManager | null) {
    if (this.assetManager === manager) return;
    this.assetManager = manager;
    this.meshGeoCache.clear();
    for (const aura of this.buffAuras.values()) {
      aura.disposed = true;
      this.disposeGroup(aura.group);
    }
    this.buffAuras.clear();
  }

  private getEffectMeshGeometry(bmsKey: string): Promise<THREE.BufferGeometry | null> {
    if (!this.assetManager || this.assetManager.source === "procedural" || !bmsKey) {
      return Promise.resolve(null);
    }
    const existing = this.meshGeoCache.get(bmsKey);
    if (existing) return existing;
    const promise = (async () => {
      const part = await this.assetManager?.loadRawMesh(bmsKey);
      if (!part) return null;
      const built = buildPartGeometry(part);
      if (!built) return null;
      this.cachedGeometries.push(built.geometry);
      return built.geometry;
    })();
    this.meshGeoCache.set(bmsKey, promise);
    return promise;
  }

  triggerWalkMarker(pos: THREE.Vector3) {
    this.walkMarker.position.set(pos.x, pos.y + 0.12, pos.z);
    this.walkMarker.visible = true;
    this.walkMarkerRemaining = 2.4;
  }

  syncBuffAuras(
    actors: { id: string; position: THREE.Vector3; buffs: Buff3d[] }[],
    settings: Viewer3dSettings,
  ) {
    const enabled = !settings.hide_buff_effects && settings.effect_quality === "all";
    const activeIds = new Set<string>();
    const isNative = Boolean(this.assetManager && this.assetManager.source !== "procedural");

    if (enabled) {
      for (const actor of actors) {
        if (!actor.buffs.length) continue;
        activeIds.add(actor.id);
        const topBuffs = actor.buffs.slice(0, 3);
        const sig = topBuffs.map((b) => `${b.id ?? ""}:${b.name}:${b.element ?? ""}`).join("|");
        let entry = this.buffAuras.get(actor.id);

        if (!entry || entry.sig !== sig) {
          if (entry) {
            entry.disposed = true;
            this.disposeGroup(entry.group);
          }
          const grp = new THREE.Group();
          entry = {
            group: grp,
            sig,
            rotators: [],
            risers: [],
            disposed: false,
          };
          this.group.add(grp);
          this.buffAuras.set(actor.id, entry);

          if (isNative) {
            void this.populateNativeBuffAura(entry, topBuffs);
          } else {
            // Procedural fallback ONLY when native assets are absent
            const hex = elementColor(topBuffs[0].name, topBuffs[0].element);
            const ring = new THREE.Mesh(
              new THREE.RingGeometry(0.74, 0.94, 28),
              new THREE.MeshBasicMaterial({
                color: hex,
                transparent: true,
                opacity: 0.5,
                side: THREE.DoubleSide,
                blending: THREE.AdditiveBlending,
                depthWrite: false,
              }),
            );
            ring.rotation.x = -Math.PI / 2;
            ring.position.y = 0.08;
            grp.add(ring);
            entry.rotators.push({ obj: ring, speed: 1.1, bobAmp: 0, baseY: 0.08 });
          }
        }
        entry.group.position.copy(actor.position);
        entry.group.visible = true;
      }
    }

    for (const [id, entry] of this.buffAuras) {
      if (!activeIds.has(id)) {
        entry.disposed = true;
        this.disposeGroup(entry.group);
        this.buffAuras.delete(id);
      }
    }
  }

  private async populateNativeBuffAura(entry: BuffAuraEntry, buffs: Buff3d[]) {
    const manager = this.assetManager;
    if (!manager || entry.disposed) return;

    for (let bIdx = 0; bIdx < buffs.length; bIdx++) {
      const buff = buffs[bIdx];
      let meshKey: string | null = null;
      let texKey: string | null = null;
      let spriteTexKey: string | null = null;
      let tintHex = elementColor(buff.name, buff.element);

      if (buff.id && buff.id > 0) {
        const sk = await manager.loadSkillCatalog(buff.id);
        if (entry.disposed) return;
        const efpPath = sk?.efp_keep ?? sk?.efp_cast ?? sk?.efp_hit;
        if (efpPath) {
          const prog = await manager.loadEffect(efpPath);
          if (entry.disposed) return;
          if (prog) {
            const meshEmitter = prog.emitters.find((e) => e.meshes.length > 0);
            meshKey = meshEmitter?.meshes[0] ?? prog.meshes[0] ?? null;
            texKey = meshEmitter?.textures[0] ?? prog.textures[0] ?? null;
            const plateEmitter = prog.emitters.find((e) => e.render === "plate" && e.textures.length > 0);
            spriteTexKey = plateEmitter?.textures[0] ?? prog.textures[1] ?? prog.textures[0] ?? null;
            const c = meshEmitter?.colors?.[0] ?? plateEmitter?.colors?.[0];
            if (c) {
              tintHex = new THREE.Color(c[0], c[1], c[2]).getHex();
            }
          }
        }
      }

      const fallback = canonicalBuffEffectFallback(buff);
      meshKey = meshKey ?? fallback.mesh;
      texKey = texKey ?? fallback.tex;
      spriteTexKey = spriteTexKey ?? fallback.spriteTex;
      if (!buff.id) tintHex = fallback.color;

      const [geo, tex, spriteTex] = await Promise.all([
        this.getEffectMeshGeometry(meshKey),
        manager.loadTexture(texKey, { srgb: true, repeat: false }),
        spriteTexKey === texKey
          ? manager.loadTexture(texKey, { srgb: true, repeat: false })
          : manager.loadTexture(spriteTexKey, { srgb: true, repeat: false }),
      ]);
      if (entry.disposed) return;

      // Ground mandala / rune mesh layer using real Particles.pk2 .bms geometry + .ddj additive texture
      if (geo && tex) {
        geo.computeBoundingBox();
        const box = geo.boundingBox;
        const heightSpan = box ? box.max.y - box.min.y : 0;
        const isVertical = heightSpan > 0.35;
        const mat = new THREE.MeshBasicMaterial({
          map: tex,
          color: tintHex,
          transparent: true,
          opacity: isVertical ? 0.22 : bIdx === 0 ? 0.54 : 0.38,
          blending: THREE.AdditiveBlending,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        const mesh = new THREE.Mesh(geo, mat);
        // Scale down oversized world-unit mandalas to match Silkroad character footprint (~1.4–2.1m radius)
        const maxSpan = box ? Math.max(box.max.x - box.min.x, box.max.z - box.min.z, 0.2) : 2.0;
        const targetSpan = isVertical ? 1.85 : 2.5 + bIdx * 0.65;
        const s = THREE.MathUtils.clamp(targetSpan / maxSpan, 0.4, 2.0);
        mesh.scale.setScalar(s);
        const yOff = 0.06 + bIdx * 0.035;
        mesh.position.y = yOff;
        entry.group.add(mesh);
        entry.rotators.push({
          obj: mesh,
          speed: (bIdx % 2 === 0 ? 1 : -1) * (0.75 + bIdx * 0.28),
          bobAmp: 0,
          baseY: yOff,
        });
      }

      // Rising additive particle sprites (music notes, fire embers, holy sparkles)
      if (spriteTex && bIdx < 2) {
        const count = bIdx === 0 ? 5 : 3;
        for (let i = 0; i < count; i++) {
          const smat = new THREE.SpriteMaterial({
            map: spriteTex,
            color: tintHex,
            transparent: true,
            opacity: 0.75,
            blending: THREE.AdditiveBlending,
            depthWrite: false,
          });
          const sp = new THREE.Sprite(smat);
          const sz = bIdx === 0 ? 0.44 : 0.34;
          sp.scale.set(sz, sz, 1);
          entry.group.add(sp);
          entry.risers.push({
            sprite: sp,
            radius: 0.75 + bIdx * 0.35 + (i % 2) * 0.25,
            phase: (i / count) * Math.PI * 2 + bIdx * 1.1,
            speed: 0.65 + (i % 3) * 0.18,
            maxH: 2.2,
          });
        }
      }
    }
  }

  ingestSkillEvents(
    events: EffectEvent3d[],
    anchor: { x: number; y: number; z: number },
    sampleY: (wx: number, wy: number) => number,
    settings: Viewer3dSettings,
    elapsed: number,
    onCasterAction?: (sourceUid: number | null | undefined, targetPos?: { x: number; z: number }) => void,
  ) {
    const hideParticles = settings.hide_skill_effects || settings.effect_quality === "off";
    const hitOnly = settings.effect_quality === "hit";
    const isNative = Boolean(this.assetManager && this.assetManager.source !== "procedural");

    for (const ev of events) {
      if (this.seenSkillIds.has(ev.id)) continue;
      this.seenSkillIds.add(ev.id);
      if (this.seenSkillIds.size > 256) {
        const first = this.seenSkillIds.values().next().value;
        if (first) this.seenSkillIds.delete(first);
      }

      const sx = ev.source_x - anchor.x;
      const sz = -(ev.source_y - anchor.y);
      const sy = (typeof ev.source_z === "number" ? ev.source_z - anchor.z : sampleY(ev.source_x, ev.source_y)) + 1.15;

      const tx = (ev.target_x ?? ev.source_x) - anchor.x;
      const tz = -((ev.target_y ?? ev.source_y) - anchor.y);
      const ty =
        (typeof ev.target_z === "number"
          ? ev.target_z - anchor.z
          : sampleY(ev.target_x ?? ev.source_x, ev.target_y ?? ev.source_y)) + 1.1;

      // Always keep character cast animation & facing even when Hide Skill Effects is enabled.
      if (ev.kind !== "buff" && onCasterAction) {
        onCasterAction(ev.source_uid, { x: tx, z: tz });
      }

      // Floating Silkroad combat damage numbers
      if ((typeof ev.damage === "number" && ev.damage > 0) || ev.blocked) {
        this.activeDamages.push({
          id: `${ev.id}-dmg`,
          value: ev.damage ?? 0,
          critical: Boolean(ev.critical),
          blocked: Boolean(ev.blocked),
          isEnemyHit: true,
          basePos: new THREE.Vector3(tx, ty + 1.05, tz),
          bornAt: elapsed,
          duration: 1.85,
        });
        if (this.activeDamages.length > 32) {
          this.activeDamages.shift();
        }
      }

      if (hideParticles) continue;

      const hex = elementColor(ev.name, ev.element);
      const grp = new THREE.Group();
      const fallbackGroup = new THREE.Group();
      grp.add(fallbackGroup);

      // Only show fallback procedural shockwave in procedural mode; in native mode wait for real .efp assets!
      if (!isNative) {
        const shock = new THREE.Mesh(
          new THREE.RingGeometry(0.3, 0.85, 24),
          new THREE.MeshBasicMaterial({
            color: hex,
            transparent: true,
            opacity: 0.62,
            side: THREE.DoubleSide,
            blending: THREE.AdditiveBlending,
            depthWrite: false,
          }),
        );
        shock.rotation.x = -Math.PI / 2;
        fallbackGroup.add(shock);
      }

      const start = new THREE.Vector3(sx, sy, sz);
      const end = new THREE.Vector3(tx, ty, tz);
      grp.position.copy(hitOnly || ev.kind === "hit" ? end : start);
      this.group.add(grp);

      const burst: ActiveSkillBurst = {
        id: ev.id,
        mesh: grp,
        bornAt: elapsed,
        duration: 1.25,
        start,
        end,
        isHitOnly: hitOnly || ev.kind === "hit",
        scaleStart: 0.72,
        scaleEnd: 1.85,
        sprites: [],
        effectMeshes: [],
        fallbackGroup,
      };
      this.activeBursts.push(burst);

      if (ev.skill_id && isNative) {
        void this.attachNativeEfpProgram(burst, ev.skill_id, hitOnly || ev.kind === "hit", hex);
      }
    }
  }

  private async attachNativeEfpProgram(
    burst: ActiveSkillBurst,
    skillId: number,
    hitOnly: boolean,
    fallbackHex: number,
  ) {
    const manager = this.assetManager;
    if (!manager) return;
    const skill = await manager.loadSkillCatalog(skillId);
    if (!skill || !this.activeBursts.includes(burst)) return;
    const efpPath = hitOnly ? (skill.efp_hit ?? skill.efp_cast) : (skill.efp_cast ?? skill.efp_hit ?? skill.efp_keep);
    if (!efpPath) return;
    const prog: EffectProgram3d | null = await manager.loadEffect(efpPath);
    if (!prog?.emitters?.length || !this.activeBursts.includes(burst)) return;

    burst.fallbackGroup.visible = false;

    // Attach up to 2 native .bms effect meshes (slash arcs, shock cones, ground circles, pillars)
    const meshEmitters = prog.emitters.filter((e) => e.meshes.length > 0).slice(0, 2);
    for (const em of meshEmitters) {
      const mkey = em.meshes[0];
      const tkey = em.textures[0] ?? prog.textures[0];
      const [geo, tex] = await Promise.all([
        this.getEffectMeshGeometry(mkey),
        tkey ? manager.loadTexture(tkey, { srgb: true, repeat: false }) : Promise.resolve(null),
      ]);
      if (!geo || !this.activeBursts.includes(burst)) continue;
      const tint = em.colors?.[0]
        ? new THREE.Color(em.colors[0][0], em.colors[0][1], em.colors[0][2])
        : new THREE.Color(fallbackHex);
      const mat = new THREE.MeshBasicMaterial({
        map: tex ?? undefined,
        color: tint,
        transparent: true,
        opacity: 0.88,
        blending: em.additive ? THREE.AdditiveBlending : THREE.NormalBlending,
        side: THREE.DoubleSide,
        depthWrite: false,
      });
      const mesh = new THREE.Mesh(geo, mat);
      geo.computeBoundingBox();
      const box = geo.boundingBox;
      const maxSpan = box ? Math.max(box.max.x - box.min.x, box.max.y - box.min.y, box.max.z - box.min.z, 0.2) : 2.0;
      const normScale = THREE.MathUtils.clamp(2.4 / maxSpan, 0.35, 2.2);
      mesh.scale.setScalar(normScale);
      burst.mesh.add(mesh);
      burst.effectMeshes.push({
        mesh,
        speed: em.rotate_speed ?? 2.4,
        baseOpacity: 0.88,
        baseScale: normScale,
      });
    }

    // Attach native multi-emitter billboard particle sprites from Particles.pk2
    const plateEmitters = prog.emitters.filter((e) => e.textures.length > 0).slice(0, 2);
    for (let eIdx = 0; eIdx < plateEmitters.length; eIdx++) {
      const emitter = plateEmitters[eIdx];
      const texKey = emitter.textures[0];
      if (!texKey) continue;
      const tex = await manager.loadTexture(texKey, { srgb: true, repeat: false });
      if (!tex || !this.activeBursts.includes(burst)) continue;
      const tint = emitter.colors?.[0]
        ? new THREE.Color(emitter.colors[0][0], emitter.colors[0][1], emitter.colors[0][2])
        : new THREE.Color(fallbackHex);
      const count = Math.min(8, Math.max(3, Math.round(emitter.emit_count / 3)));
      for (let i = 0; i < count; i++) {
        const mat = new THREE.SpriteMaterial({
          map: tex,
          color: tint,
          transparent: true,
          opacity: 0.9,
          blending: emitter.additive ? THREE.AdditiveBlending : THREE.NormalBlending,
          depthWrite: false,
        });
        const sprite = new THREE.Sprite(mat);
        const angle = (i / count) * Math.PI * 2 + eIdx * 0.7;
        const size = 0.85 + (i % 3) * 0.25;
        sprite.scale.set(size, size, 1);
        burst.mesh.add(sprite);
        burst.sprites.push({
          sprite,
          velocity: new THREE.Vector3(Math.cos(angle) * 1.1, 0.65 + (i % 3) * 0.35, Math.sin(angle) * 1.1),
          baseOpacity: 0.9,
        });
      }
    }
  }

  collectFloatingDamages(elapsed: number): FloatingDamage3d[] {
    const out: FloatingDamage3d[] = [];
    for (let i = this.activeDamages.length - 1; i >= 0; i--) {
      const d = this.activeDamages[i];
      const progress = (elapsed - d.bornAt) / d.duration;
      if (progress >= 1) {
        this.activeDamages.splice(i, 1);
        continue;
      }
      if (progress < 0) continue;
      const rise = progress * 1.65;
      out.push({
        id: d.id,
        value: d.value,
        critical: d.critical,
        blocked: d.blocked,
        isEnemyHit: d.isEnemyHit,
        worldPos: new THREE.Vector3(d.basePos.x, d.basePos.y + rise, d.basePos.z),
        progress,
      });
    }
    return out;
  }

  tick(dt: number, elapsed: number, settings: Viewer3dSettings) {
    if (this.walkMarker.visible) {
      this.walkMarkerRemaining -= dt;
      if (this.walkMarkerRemaining <= 0) {
        this.walkMarker.visible = false;
      } else {
        const pulse = 0.85 + Math.sin(elapsed * 7.0) * 0.16;
        this.walkMarker.scale.set(pulse, 1, pulse);
        this.walkMarker.rotation.y = elapsed * 2.2;
      }
    }

    if (settings.dynamic_animation) {
      for (const entry of this.buffAuras.values()) {
        for (const r of entry.rotators) {
          r.obj.rotation.y = elapsed * r.speed;
          if (r.bobAmp > 0) {
            r.obj.position.y = r.baseY + Math.sin(elapsed * 2.5) * r.bobAmp;
          }
        }
        for (const sp of entry.risers) {
          const t = (elapsed * sp.speed * 0.45 + sp.phase / (Math.PI * 2)) % 1;
          const angle = elapsed * 1.2 + sp.phase;
          sp.sprite.position.set(
            Math.cos(angle) * sp.radius,
            0.2 + t * sp.maxH,
            Math.sin(angle) * sp.radius,
          );
          (sp.sprite.material as THREE.SpriteMaterial).opacity = Math.sin(t * Math.PI) * 0.8;
        }
      }
    }

    for (let i = this.activeBursts.length - 1; i >= 0; i--) {
      const burst = this.activeBursts[i];
      const progress = (elapsed - burst.bornAt) / burst.duration;
      if (progress >= 1) {
        this.disposeGroup(burst.mesh);
        this.activeBursts.splice(i, 1);
        continue;
      }
      if (!burst.isHitOnly) {
        burst.mesh.position.lerpVectors(burst.start, burst.end, Math.min(1, progress * 1.35));
      }
      const scale = burst.scaleStart + progress * (burst.scaleEnd - burst.scaleStart);
      burst.mesh.scale.setScalar(scale);
      for (const em of burst.effectMeshes) {
        em.mesh.rotation.y += em.speed * dt;
        (em.mesh.material as THREE.MeshBasicMaterial).opacity = Math.max(0, (1 - progress) * em.baseOpacity);
      }
      for (const sp of burst.sprites) {
        sp.sprite.position.addScaledVector(sp.velocity, dt);
        (sp.sprite.material as THREE.SpriteMaterial).opacity = Math.max(0, (1 - progress) * sp.baseOpacity);
      }
      burst.fallbackGroup.traverse((obj) => {
        if (obj instanceof THREE.Mesh && obj.material instanceof THREE.MeshBasicMaterial) {
          obj.material.opacity = Math.max(0, (1 - progress) * 0.65);
        }
      });
    }
  }

  private disposeGroup(grp: THREE.Group) {
    this.group.remove(grp);
    grp.traverse((obj) => {
      if (obj instanceof THREE.Mesh) {
        if (!this.cachedGeometries.includes(obj.geometry)) {
          obj.geometry.dispose();
        }
        if (Array.isArray(obj.material)) obj.material.forEach((m) => m.dispose());
        else obj.material.dispose();
      } else if (obj instanceof THREE.Sprite) {
        obj.material.dispose();
      }
    });
  }

  dispose() {
    for (const entry of this.buffAuras.values()) {
      entry.disposed = true;
      this.disposeGroup(entry.group);
    }
    this.buffAuras.clear();
    for (const b of this.activeBursts) this.disposeGroup(b.mesh);
    this.activeBursts = [];
    this.activeDamages = [];
    for (const geo of this.cachedGeometries) geo.dispose();
    this.cachedGeometries = [];
    this.meshGeoCache.clear();
    this.disposeGroup(this.walkMarker);
    this.scene.remove(this.group);
  }
}
