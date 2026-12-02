import * as THREE from "three";
import type { World3dAssetManager } from "./asset-manager";
import type { Buff3d, EffectEvent3d, EffectProgram3d, Viewer3dSettings } from "./types";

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
}

function elementColor(name: string, element?: string | null): number {
  const s = `${element ?? ""} ${name}`.toLowerCase();
  if (s.includes("fire") || s.includes("flame") || s.includes("burn")) return 0xff6b2b;
  if (s.includes("cold") || s.includes("ice") || s.includes("frost") || s.includes("snow")) return 0x5cd3ff;
  if (s.includes("light") || s.includes("thunder") || s.includes("pierc") || s.includes("walk")) return 0xffe45e;
  if (s.includes("holy") || s.includes("heal") || s.includes("bless") || s.includes("recovery")) return 0x7ef2a6;
  if (s.includes("dark") || s.includes("warlock") || s.includes("curse") || s.includes("vampir")) return 0xc26bff;
  return 0x4de6c4;
}

export class EffectsSystem {
  readonly group = new THREE.Group();

  private buffAuras = new Map<string, THREE.Group>();
  private seenSkillIds = new Set<string>();
  private activeBursts: ActiveSkillBurst[] = [];
  private walkMarker: THREE.Group;
  private walkMarkerRemaining = 0;
  private assetManager: World3dAssetManager | null = null;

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
    this.assetManager = manager;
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

    if (enabled) {
      for (const actor of actors) {
        activeIds.add(actor.id);
        let aura = this.buffAuras.get(actor.id);
        const primary = actor.buffs[0];
        const hex = elementColor(primary.name, primary.element);
        if (!aura || aura.userData.hex !== hex) {
          if (aura) this.disposeGroup(aura);
          aura = new THREE.Group();
          aura.userData.hex = hex;

          const baseRing = new THREE.Mesh(
            new THREE.RingGeometry(0.72, 0.94, 28),
            new THREE.MeshBasicMaterial({
              color: hex,
              transparent: true,
              opacity: 0.52,
              side: THREE.DoubleSide,
              blending: THREE.AdditiveBlending,
              depthWrite: false,
            }),
          );
          baseRing.rotation.x = -Math.PI / 2;
          baseRing.position.y = 0.1;
          aura.add(baseRing);

          const orbitRing = new THREE.Mesh(
            new THREE.TorusGeometry(0.85, 0.035, 8, 28),
            new THREE.MeshBasicMaterial({
              color: hex,
              transparent: true,
              opacity: 0.48,
              blending: THREE.AdditiveBlending,
              depthWrite: false,
            }),
          );
          orbitRing.rotation.x = Math.PI / 2;
          orbitRing.position.y = 0.95;
          aura.add(orbitRing);

          this.group.add(aura);
          this.buffAuras.set(actor.id, aura);
        }
        aura.position.copy(actor.position);
        aura.visible = true;
      }
    }

    for (const [id, aura] of this.buffAuras) {
      if (!activeIds.has(id)) {
        this.disposeGroup(aura);
        this.buffAuras.delete(id);
      }
    }
  }

  ingestSkillEvents(
    events: EffectEvent3d[],
    anchor: { x: number; y: number; z: number },
    sampleY: (wx: number, wy: number) => number,
    settings: Viewer3dSettings,
    elapsed: number,
    onCasterAction?: (sourceUid: number | null | undefined) => void,
  ) {
    const hideParticles = settings.hide_skill_effects || settings.effect_quality === "off";
    const hitOnly = settings.effect_quality === "hit";

    for (const ev of events) {
      if (this.seenSkillIds.has(ev.id)) continue;
      this.seenSkillIds.add(ev.id);
      if (this.seenSkillIds.size > 256) {
        const first = this.seenSkillIds.values().next().value;
        if (first) this.seenSkillIds.delete(first);
      }
      // Keep character cast animation even when Hide Skill Effects is enabled (3D-SETTINGS-HIDE-SKILL-EFFECTS).
      if (ev.kind !== "buff" && onCasterAction) {
        onCasterAction(ev.source_uid);
      }
      if (hideParticles) continue;

      const hex = elementColor(ev.name, ev.element);
      const sx = ev.source_x - anchor.x;
      const sz = -(ev.source_y - anchor.y);
      const sy = (typeof ev.source_z === "number" ? ev.source_z - anchor.z : sampleY(ev.source_x, ev.source_y)) + 1.25;

      const tx = (ev.target_x ?? ev.source_x) - anchor.x;
      const tz = -((ev.target_y ?? ev.source_y) - anchor.y);
      const ty =
        (typeof ev.target_z === "number"
          ? ev.target_z - anchor.z
          : sampleY(ev.target_x ?? ev.source_x, ev.target_y ?? ev.source_y)) + 1.2;

      const grp = new THREE.Group();
      const sphere = new THREE.Mesh(
        new THREE.SphereGeometry(hitOnly ? 0.55 : 0.35, 10, 8),
        new THREE.MeshBasicMaterial({
          color: hex,
          transparent: true,
          opacity: 0.72,
          blending: THREE.AdditiveBlending,
          depthWrite: false,
        }),
      );
      grp.add(sphere);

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
      grp.add(shock);

      const start = new THREE.Vector3(sx, sy, sz);
      const end = new THREE.Vector3(tx, ty, tz);
      grp.position.copy(hitOnly ? end : start);
      this.group.add(grp);

      const burst: ActiveSkillBurst = {
        id: ev.id,
        mesh: grp,
        bornAt: elapsed,
        duration: 1.05,
        start,
        end,
        isHitOnly: hitOnly,
        scaleStart: 0.65,
        scaleEnd: 2.3,
        sprites: [],
      };
      this.activeBursts.push(burst);

      if (ev.skill_id && this.assetManager && this.assetManager.source !== "procedural") {
        void this.attachNativeEfpSprites(burst, ev.skill_id, hitOnly, hex);
      }
    }
  }

  private async attachNativeEfpSprites(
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

    const emitter = prog.emitters.find((e) => e.textures.length > 0) ?? prog.emitters[0];
    const texKey = emitter.textures[0] ?? prog.textures[0];
    if (!texKey) return;
    const tex = await manager.loadTexture(texKey, { srgb: true, repeat: false });
    if (!tex || !this.activeBursts.includes(burst)) return;

    const tint = emitter.colors?.[0]
      ? new THREE.Color(emitter.colors[0][0], emitter.colors[0][1], emitter.colors[0][2])
      : new THREE.Color(fallbackHex);
    const count = Math.min(8, Math.max(2, Math.round(emitter.emit_count / 3)));
    for (let i = 0; i < count; i++) {
      const mat = new THREE.SpriteMaterial({
        map: tex,
        color: tint,
        transparent: true,
        opacity: 0.88,
        blending: emitter.additive ? THREE.AdditiveBlending : THREE.NormalBlending,
        depthWrite: false,
      });
      const sprite = new THREE.Sprite(mat);
      const angle = (i / count) * Math.PI * 2;
      sprite.scale.set(0.9, 0.9, 1);
      burst.mesh.add(sprite);
      burst.sprites.push({
        sprite,
        velocity: new THREE.Vector3(Math.cos(angle) * 0.9, 0.55 + (i % 3) * 0.25, Math.sin(angle) * 0.9),
        baseOpacity: 0.88,
      });
    }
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
      for (const aura of this.buffAuras.values()) {
        aura.rotation.y = elapsed * 1.4;
        const orbit = aura.children[1];
        if (orbit) {
          orbit.position.y = 0.85 + Math.sin(elapsed * 2.6) * 0.25;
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
        burst.mesh.position.lerpVectors(burst.start, burst.end, Math.min(1, progress * 1.4));
      }
      const scale = burst.scaleStart + progress * (burst.scaleEnd - burst.scaleStart);
      burst.mesh.scale.setScalar(scale);
      for (const sp of burst.sprites) {
        sp.sprite.position.addScaledVector(sp.velocity, dt);
        (sp.sprite.material as THREE.SpriteMaterial).opacity = Math.max(0, (1 - progress) * sp.baseOpacity);
      }
      burst.mesh.traverse((obj) => {
        if (obj instanceof THREE.Mesh && obj.material instanceof THREE.MeshBasicMaterial) {
          obj.material.opacity = Math.max(0, (1 - progress) * 0.75);
        }
      });
    }
  }

  private disposeGroup(grp: THREE.Group) {
    this.group.remove(grp);
    grp.traverse((obj) => {
      if (obj instanceof THREE.Mesh) {
        obj.geometry.dispose();
        if (Array.isArray(obj.material)) obj.material.forEach((m) => m.dispose());
        else obj.material.dispose();
      } else if (obj instanceof THREE.Sprite) {
        obj.material.dispose();
      }
    });
  }

  dispose() {
    for (const aura of this.buffAuras.values()) this.disposeGroup(aura);
    this.buffAuras.clear();
    for (const b of this.activeBursts) this.disposeGroup(b.mesh);
    this.activeBursts = [];
    this.disposeGroup(this.walkMarker);
    this.scene.remove(this.group);
  }
}
