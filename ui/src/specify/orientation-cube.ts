// The orientation cube: a labelled cube turned with the view, whose faces, edges and corners
// are directions to look from. Shared by navigator.ts (drawn in a corner of its own renderer)
// and cad-view.ts (drawn on a small canvas of its own over three-cad-viewer's).
import * as THREE from 'three';

import type { PmiVec } from '../types/pmi';

const CUBE_SIDE = 1.7;
const HALF = CUBE_SIDE / 2;
/** How far out from a face's centre (as a share of its half side) a point is on an edge band. */
const CUBE_EDGE_BAND = 0.62;

// BoxGeometry orders its materials +X, -X, +Y, -Y, +Z, -Z. Z is up here. Each face's label is
// laid out as it reads from outside: its outward normal, then the label's right and up. The sides
// read upright; TOP as seen tilting up from FRONT, BOTTOM tilting down from it.
const CUBE_FACES: readonly (readonly [string, PmiVec, PmiVec, PmiVec])[] = [
  ['RIGHT', [1, 0, 0], [0, 1, 0], [0, 0, 1]], ['LEFT', [-1, 0, 0], [0, -1, 0], [0, 0, 1]],
  ['BACK', [0, 1, 0], [-1, 0, 0], [0, 0, 1]], ['FRONT', [0, -1, 0], [1, 0, 0], [0, 0, 1]],
  ['TOP', [0, 0, 1], [1, 0, 0], [0, 1, 0]], ['BOTTOM', [0, 0, -1], [1, 0, 0], [0, -1, 0]],
];

/**
 * The cube's box, its texture coordinates set from each face's right and up: BoxGeometry's own
 * assume Y up, which in this Z-up scene turns the side labels and mirrors BACK and BOTTOM.
 */
export function cubeGeometry(): THREE.BoxGeometry {
  const box = new THREE.BoxGeometry(CUBE_SIDE, CUBE_SIDE, CUBE_SIDE);
  const position = box.getAttribute('position');
  const uv = box.getAttribute('uv');
  const dot = (a: PmiVec, i: number) => a[0] * position.getX(i) + a[1] * position.getY(i) + a[2] * position.getZ(i);
  for (const group of box.groups) {
    const [, , right, up] = CUBE_FACES[group.materialIndex ?? 0]!;
    for (let k = group.start; k < group.start + group.count; k++) {
      const i = box.index ? box.index.getX(k) : k;
      uv.setXY(i, 0.5 + dot(right, i) / CUBE_SIDE, 0.5 + dot(up, i) / CUBE_SIDE);
    }
  }
  uv.needsUpdate = true;
  return box;
}

export interface OrientationCube {
  /** The cube's scene and camera, to render into a square viewport. */
  readonly scene: THREE.Scene;
  readonly camera: THREE.OrthographicCamera;
  /** Turn the cube to show the model as a camera with this orientation sees it. */
  follow(cameraQuaternion: THREE.Quaternion): void;
  /** The direction to look from at (x, y) of a square viewport ``side`` pixels across: a face, an
   * edge or a corner; null off the cube. */
  at(x: number, y: number, side: number): PmiVec | null;
  /** Light the face, edge or corner of a direction, or none. */
  mark(direction: PmiVec | null): void;
  dispose(): void;
}

export function createOrientationCube(): OrientationCube {
  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1.5, 1.5, 1.5, -1.5, 0.1, 20);
  camera.position.set(0, 0, 6);
  const materials = CUBE_FACES.map(([name]) => new THREE.MeshBasicMaterial({ map: faceTexture(name) }));
  const cube = new THREE.Mesh(cubeGeometry(), materials);
  scene.add(cube);
  const patch = new THREE.Mesh(
    new THREE.BoxGeometry(1, 1, 1),
    new THREE.MeshBasicMaterial({ color: 0x2f6fb5, transparent: true, opacity: 0.3, depthWrite: false }),
  );
  patch.visible = false;
  cube.add(patch);
  const ray = new THREE.Raycaster();

  return {
    scene, camera,
    follow(q) { cube.quaternion.copy(q).invert(); },
    at(x, y, side) {
      if (x < 0 || x > side || y < 0 || y > side) return null;
      ray.setFromCamera(new THREE.Vector2((x / side) * 2 - 1, -(y / side) * 2 + 1), camera);
      const hit = ray.intersectObject(cube, false)[0];
      if (!hit) return null;
      const local = cube.worldToLocal(hit.point.clone()).multiplyScalar(2 / CUBE_SIDE);
      const direction = [local.x, local.y, local.z].map(
        (v) => (Math.abs(v) > CUBE_EDGE_BAND ? Math.sign(v) : 0),
      ) as unknown as PmiVec;
      if (direction.some(Boolean)) return direction;
      return CUBE_FACES[hit.face?.materialIndex ?? 0]?.[1] ?? null;
    },
    mark(direction) {
      patch.visible = Boolean(direction);
      if (!direction) return;
      for (let axis = 0; axis < 3; axis++) {
        const out = direction[axis] ?? 0;
        patch.scale.setComponent(axis, out ? (1.02 - CUBE_EDGE_BAND) * HALF : 2 * CUBE_EDGE_BAND * HALF);
        patch.position.setComponent(axis, out ? out * ((1.02 + CUBE_EDGE_BAND) / 2) * HALF : 0);
      }
    },
    dispose() {
      for (const material of materials) {
        material.map?.dispose();
        material.dispose();
      }
      cube.geometry.dispose();
      patch.geometry.dispose();
      (patch.material as THREE.Material).dispose();
    },
  };
}

function faceTexture(text: string): THREE.CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = 128;
  canvas.height = 128;
  const g = canvas.getContext('2d');
  if (g) {
    g.fillStyle = '#e9edf1';
    g.fillRect(0, 0, 128, 128);
    g.strokeStyle = '#98a2ad';
    g.lineWidth = 5;
    g.strokeRect(2.5, 2.5, 123, 123);
    g.fillStyle = '#2b3138';
    g.font = '600 26px ui-sans-serif, -apple-system, sans-serif';
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    g.fillText(text, 64, 66);
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 4;
  return texture;
}
