import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { RotateCcw, RotateCw, Undo2 } from "lucide-react";
import { useCopy } from "../lib/locale";
import { NativeActorRig } from "./actor-rig";
import type { World3dAssetManager } from "./asset-manager";
import { DEFAULT_VIEWER3D_SETTINGS } from "./settings";
import type { EquipmentPiece3d } from "./types";
import { viewerInventoryCopy } from "./viewer-copy";

export function EquipmentPreview3d({
  assetManager,
  model,
  race,
  gender,
  equipment,
  rotateIcons,
}: {
  assetManager?: World3dAssetManager | null;
  model?: number | null;
  race?: string;
  gender?: string;
  equipment?: EquipmentPiece3d[] | null;
  rotateIcons?: { left?: string; right?: string; reset?: string };
}) {
  const t = useCopy(viewerInventoryCopy);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const yawRef = useRef(0.28);
  const [ready, setReady] = useState(false);

  const equipKey = (equipment ?? [])
    .map((e) => `${e.container}:${e.slot ?? ""}:${e.model ?? ""}:${e.plus ?? 0}:${e.rare ? 1 : 0}`)
    .join(",");

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !assetManager || assetManager.source === "procedural") return;

    let renderer: THREE.WebGLRenderer | null = null;
    try {
      renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true });
    } catch {
      return;
    }
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(164, 224, false);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.15;

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(34, 164 / 224, 0.2, 40);
    camera.position.set(0, 1.18, 3.65);
    camera.lookAt(0, 0.98, 0);

    // Warm Silkroad studio IBL environment so Degree-12 metallic armor gleams identically to the client preview
    const pmrem = new THREE.PMREMGenerator(renderer);
    const envScene = new THREE.Scene();
    const envDome = new THREE.Mesh(
      new THREE.SphereGeometry(16, 12, 10),
      new THREE.MeshBasicMaterial({ color: 0x8a7052, side: THREE.BackSide }),
    );
    envScene.add(envDome);
    const keyBulb = new THREE.Mesh(
      new THREE.SphereGeometry(3.2, 8, 8),
      new THREE.MeshBasicMaterial({ color: 0xffe8b8 }),
    );
    keyBulb.position.set(6, 7, 8);
    envScene.add(keyBulb);
    const fillBulb = new THREE.Mesh(
      new THREE.SphereGeometry(2.8, 8, 8),
      new THREE.MeshBasicMaterial({ color: 0xd0e0ff }),
    );
    fillBulb.position.set(-7, 4, 6);
    envScene.add(fillBulb);
    const envRT = pmrem.fromScene(envScene, 0.03);
    scene.environment = envRT.texture;
    envDome.geometry.dispose();
    (envDome.material as THREE.Material).dispose();
    keyBulb.geometry.dispose();
    (keyBulb.material as THREE.Material).dispose();
    fillBulb.geometry.dispose();
    (fillBulb.material as THREE.Material).dispose();
    pmrem.dispose();

    const hemi = new THREE.HemisphereLight(0xffeed6, 0x3b2f24, 1.05);
    const key = new THREE.DirectionalLight(0xfff0d4, 1.65);
    key.position.set(2.5, 4.2, 3.5);
    const rim = new THREE.DirectionalLight(0xaac8ff, 0.75);
    rim.position.set(-3.0, 2.5, -2.5);
    scene.add(hemi, key, rim);

    const wep = equipment?.find((e) => e.slot === 6);
    setReady(false);
    const rig = new NativeActorRig(
      {
        role: "humanoid",
        model,
        race: race ?? "chinese",
        gender: gender ?? "male",
        appearance: "real",
        equipment,
        weaponPlus: wep?.plus ?? 0,
        weaponRare: Boolean(wep?.rare || (wep?.code ?? "").includes("RARE")),
        pickUserData: {},
      },
      assetManager,
      () => {
        rig.applySettings({ ...DEFAULT_VIEWER3D_SETTINGS, metallic_sheen: true, dynamic_animation: true });
        setReady(true);
      },
    );
    scene.add(rig.group);

    let rafId = 0;
    let lastMs = performance.now();
    let elapsed = 0;
    const renderLoop = (nowMs: number) => {
      rafId = requestAnimationFrame(renderLoop);
      const dt = Math.min(0.1, Math.max(0.001, (nowMs - lastMs) / 1000));
      lastMs = nowMs;
      elapsed += dt;
      rig.group.rotation.y = yawRef.current;
      rig.tick(dt, elapsed, false, false, DEFAULT_VIEWER3D_SETTINGS);
      renderer?.render(scene, camera);
    };
    rafId = requestAnimationFrame(renderLoop);

    return () => {
      cancelAnimationFrame(rafId);
      rig.dispose();
      envRT.dispose();
      renderer?.dispose();
    };
  }, [assetManager, model, race, gender, equipKey]);

  return (
    <div className="world3d-sro-equip-preview">
      <canvas
        ref={canvasRef}
        className="world3d-sro-preview-canvas"
        aria-label={t("preview3dLabel")}
        data-ready={ready || undefined}
      />
      <div className="world3d-sro-preview-controls">
        <button
          type="button"
          className="world3d-sro-rotate-btn"
          aria-label={t("rotateLeft")}
          onClick={() => { yawRef.current -= 0.55; }}
        >
          {rotateIcons?.left ? <img src={rotateIcons.left} alt="" aria-hidden="true" /> : <RotateCcw size={12} />}
        </button>
        <button
          type="button"
          className="world3d-sro-rotate-btn"
          aria-label={t("rotateReset")}
          onClick={() => { yawRef.current = 0.28; }}
        >
          {rotateIcons?.reset ? <img src={rotateIcons.reset} alt="" aria-hidden="true" /> : <Undo2 size={12} />}
        </button>
        <button
          type="button"
          className="world3d-sro-rotate-btn"
          aria-label={t("rotateRight")}
          onClick={() => { yawRef.current += 0.55; }}
        >
          {rotateIcons?.right ? <img src={rotateIcons.right} alt="" aria-hidden="true" /> : <RotateCw size={12} />}
        </button>
      </div>
    </div>
  );
}
