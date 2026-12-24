// Material-removal simulation: a height map of the sheet's top, carved by a flat end mill swept
// along the posted G-code, drawn as a displaced GPU mesh (heights in a float texture, normals
// worked out in the vertex shader). Everything is in sheet coordinates, mm; program Z0 is the
// stock top, so stock height = thickness + Z.

import * as THREE from 'three';

const VS = /* glsl */ `
uniform sampler2D hmap;
uniform vec2 size;
uniform float cell;
varying vec3 vN;
varying float vH;
float H(ivec2 p) { return texelFetch(hmap, clamp(p, ivec2(0), ivec2(size) - 1), 0).r; }
void main() {
  ivec2 p = ivec2(round(uv * (size - 1.0)));
  float h = H(p);
  float hl = H(p - ivec2(1, 0)), hr = H(p + ivec2(1, 0)), hd = H(p - ivec2(0, 1)), hu = H(p + ivec2(0, 1));
  vN = normalize(vec3((hl - hr) / (2.0 * cell), (hd - hu) / (2.0 * cell), 1.0));
  vH = h;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position.xy, h, 1.0);
}`;

const FS = /* glsl */ `
uniform float thickness;
uniform vec3 lightDir;
varying vec3 vN;
varying float vH;
void main() {
  // Linear-space colours (the colorspace include converts to sRGB): birch-ply top,
  // darker freshly cut faces getting deeper with depth, and a green-grey spoilboard.
  vec3 top = vec3(0.66, 0.45, 0.20);
  vec3 cut = vec3(0.46, 0.27, 0.10);
  vec3 deep = vec3(0.24, 0.12, 0.04);
  vec3 bed = vec3(0.10, 0.13, 0.09);
  float d = clamp((thickness - vH) / max(thickness, 0.001), 0.0, 1.0);
  vec3 c = vH > thickness - 0.01 ? top : mix(cut, deep, d);
  float layer = step(0.5, fract(vH / 1.5));
  if (abs(vN.z) < 0.9) c *= mix(0.9, 1.05, layer);
  if (vH <= 0.02) c = bed;
  if (vH < -0.01) c = mix(bed, vec3(0.75, 0.2, 0.2), 0.35);
  float diff = max(dot(normalize(vN), normalize(lightDir)), 0.0);
  float sky = 0.35 + 0.2 * vN.z;
  gl_FragColor = vec4(c * (sky + 0.5 * diff), 1.0);
  #include <colorspace_fragment>
}`;

const FLAT_VS = /* glsl */ `
varying vec3 vN;
varying float vH;
void main() {
  vN = vec3(0.0, 0.0, 1.0);
  vH = position.z;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
}`;

export class StockSim {
  /** region: [x0, y0, x1, y1] of the sheet carved at full resolution (sheet coordinates, mm). */
  constructor({ width, length, thickness, region, cell, offsetX = 0 }) {
    this.width = width; this.length = length; this.t = thickness; this.cell = cell;
    const [x0, y0, x1, y1] = region;
    this.x0 = x0; this.y0 = y0;
    this.nx = Math.max(2, Math.round((x1 - x0) / cell) + 1);
    this.ny = Math.max(2, Math.round((y1 - y0) / cell) + 1);
    this.h = new Float32Array(this.nx * this.ny).fill(thickness);
    this.tex = new THREE.DataTexture(this.h, this.nx, this.ny, THREE.RedFormat, THREE.FloatType);
    this.tex.minFilter = this.tex.magFilter = THREE.NearestFilter;
    this.tex.needsUpdate = true;
    this.group = new THREE.Group();
    this.group.position.x = offsetX;
    const w = (this.nx - 1) * cell, l = (this.ny - 1) * cell;
    const geo = new THREE.PlaneGeometry(w, l, this.nx - 1, this.ny - 1);
    geo.translate(x0 + w / 2, y0 + l / 2, 0);
    this.mat = new THREE.ShaderMaterial({
      vertexShader: VS, fragmentShader: FS,
      uniforms: { hmap: { value: this.tex }, size: { value: new THREE.Vector2(this.nx, this.ny) }, cell: { value: cell }, thickness: { value: thickness }, lightDir: { value: new THREE.Vector3(0.4, -0.6, 1.0) } },
    });
    this.mesh = new THREE.Mesh(geo, this.mat);
    this.mesh.frustumCulled = false;
    this.group.add(this.mesh);
    // The uncarved rest of the sheet uses the same shading as the height map so they match.
    const plain = new THREE.ShaderMaterial({ vertexShader: FLAT_VS, fragmentShader: FS, uniforms: this.mat.uniforms });
    const side = new THREE.MeshLambertMaterial({ color: 0xc49a5c });
    const quad = (ax, ay, bx, by) => {
      if (bx - ax < 0.01 || by - ay < 0.01) return;
      const g = new THREE.PlaneGeometry(bx - ax, by - ay); g.translate((ax + bx) / 2, (ay + by) / 2, thickness);
      this.group.add(new THREE.Mesh(g, plain));
    };
    const rx1 = x0 + w, ry1 = y0 + l;
    quad(0, 0, width, y0); quad(0, ry1, width, length); quad(0, y0, x0, ry1); quad(rx1, y0, width, ry1);
    const box = new THREE.BoxGeometry(width, length, thickness);
    box.translate(width / 2, length / 2, thickness / 2);
    // The four sides and the bottom; the top is the height map.
    this.group.add(new THREE.Mesh(box, [side, side, side, side, new THREE.MeshBasicMaterial({ visible: false }), side]));
    this.dirty = false;
  }
  reset() { this.h.fill(this.t); this.dirty = true; }
  /** A flat end mill of radius r with its tip at (x, y, z), program coordinates. */
  stamp(x, y, z, r, ball = false) {
    const zz = this.t + z;
    if (zz >= this.t && !ball) return;
    const c = this.cell, nx = this.nx, ny = this.ny;
    const i0 = Math.max(0, Math.floor((x - r - this.x0) / c)), i1 = Math.min(nx - 1, Math.ceil((x + r - this.x0) / c));
    const j0 = Math.max(0, Math.floor((y - r - this.y0) / c)), j1 = Math.min(ny - 1, Math.ceil((y + r - this.y0) / c));
    const r2 = r * r;
    for (let j = j0; j <= j1; j++) {
      const dy = this.y0 + j * c - y, row = j * nx;
      for (let i = i0; i <= i1; i++) {
        const dx = this.x0 + i * c - x;
        const d2 = dx * dx + dy * dy;
        if (d2 > r2) continue;
        const cut = ball ? zz + r - Math.sqrt(Math.max(0, r2 - d2)) : zz;
        if (cut < this.t && this.h[row + i] > cut) { this.h[row + i] = cut; this.dirty = true; }
      }
    }
  }
  /** Sweep the bit from a to b over fraction [f0, f1] of the move. */
  sweep(a, b, r, f0, f1, ball = false) {
    if (a[2] >= 0 && b[2] >= 0) return;
    const len = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]) * (f1 - f0);
    const n = Math.max(1, Math.ceil(len / (this.cell * 0.5)));
    for (let k = 0; k <= n; k++) {
      const t = f0 + (f1 - f0) * k / n;
      this.stamp(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, r, ball);
    }
  }
  sync() { if (this.dirty) { this.tex.needsUpdate = true; this.dirty = false; } }
  dispose() {
    this.group.traverse(o => { if (o.geometry) o.geometry.dispose(); });
    this.tex.dispose(); this.mat.dispose();
  }
}

const TOOL_COLORS = { 1: 0x60a5fa, 2: 0x22d3ee, 3: 0xe879f9 };
export function toolColor(n) { return TOOL_COLORS[n] ?? 0xa3e635; }

/** Router bit, collet and spindle; the bit spins. The group's origin is the bit's tip. */
export class ToolModel {
  constructor() {
    this.group = new THREE.Group();
    this.bit = new THREE.Group();
    this.group.add(this.bit);
    const metal = new THREE.MeshStandardMaterial({ color: 0xb8c0cc, metalness: 0.85, roughness: 0.3 });
    const body = new THREE.MeshStandardMaterial({ color: 0xe5e7eb, metalness: 0.2, roughness: 0.5 });
    this.collet = new THREE.Mesh(new THREE.CylinderGeometry(14, 16, 22, 32), metal);
    this.spindle = new THREE.Mesh(new THREE.CylinderGeometry(40, 40, 140, 40), body);
    for (const m of [this.collet, this.spindle]) { m.rotation.x = Math.PI / 2; this.group.add(m); }
    this.set(2, 6.35);
  }
  set(number, diameter, flute = 22) {
    const key = number + ':' + diameter;
    if (this.key === key) return;
    this.key = key;
    this.bit.clear();
    const r = diameter / 2, color = toolColor(number);
    const cutter = new THREE.Mesh(new THREE.CylinderGeometry(r, r, flute, 24), new THREE.MeshStandardMaterial({ color, metalness: 0.6, roughness: 0.35, emissive: color, emissiveIntensity: 0.15 }));
    cutter.rotation.x = Math.PI / 2; cutter.position.z = flute / 2; this.bit.add(cutter);
    const fl = new THREE.MeshStandardMaterial({ color: 0x1f2937, metalness: 0.3, roughness: 0.6 });
    for (const s of [1, -1]) {
      const f = new THREE.Mesh(new THREE.BoxGeometry(r * 0.35, r * 2.06, flute * 0.96), fl);
      f.position.set(s * r * 0.45, 0, flute / 2); f.rotation.z = s * 0.35; this.bit.add(f);
    }
    const shankR = Math.max(r, 3.175);
    const shank = new THREE.Mesh(new THREE.CylinderGeometry(shankR, shankR, 28, 24), new THREE.MeshStandardMaterial({ color: 0xcbd5e1, metalness: 0.9, roughness: 0.25 }));
    shank.rotation.x = Math.PI / 2; shank.position.z = flute + 14; this.bit.add(shank);
    this.collet.position.z = flute + 28 + 11;
    this.spindle.position.z = flute + 28 + 22 + 70;
  }
  place(x, y, z) { this.group.position.set(x, y, z); }
  spin(dt, on) { if (on) this.bit.rotation.z += dt * 40; }
}
