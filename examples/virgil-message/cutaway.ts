import * as T from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoundedBoxGeometry } from "three/addons/geometries/RoundedBoxGeometry.js";

const ink = 0x283846, steel = 0x71848c, porcelain = 0xfffdf3, teal = 0x277974, glow = 0x6adeca, red = 0xe44c2b;
const up = new T.Vector3(0, 1, 0);

function part(parent: T.Group, shape: T.BufferGeometry, color: number, x: number, y: number, z: number) {
  const mesh = new T.Mesh(shape, new T.MeshStandardMaterial({
    color, metalness: color === steel ? 0.45 : 0.1, roughness: 0.42,
    emissive: color === glow ? 0x247f73 : 0,
  }));
  mesh.position.set(x, y, z);
  mesh.castShadow = mesh.receiveShadow = true;
  parent.add(mesh);
  return mesh;
}

function box(g: T.Group, color: number, x: number, y: number, z: number, w: number, h: number, d: number) {
  return part(g, new RoundedBoxGeometry(w, h, d, 2, 0.06), color, x, y, z);
}

function disc(g: T.Group, color: number, x: number, y: number, z: number, radius: number, height: number) {
  return part(g, new T.CylinderGeometry(radius, radius, height, 48), color, x, y, z);
}

function desktop(g: T.Group) {
  box(g, steel, 0, 0.08, -0.22, 0.84, 0.1, 0.6);
  box(g, steel, 0, 0.28, -0.27, 0.25, 0.55, 0.14);
  box(g, ink, 0, 1, -0.21, 2.35, 1.44, 0.17);
  box(g, porcelain, 0, 1, -0.1, 2.15, 1.23, 0.05);
  box(g, teal, -0.86, 1, -0.06, 0.41, 1.23, 0.04);
  for (let i = 0; i < 4; i++) box(g, glow, -0.86, 1.46 - i * 0.14, -0.03, 0.21, 0.045, 0.03);
  box(g, steel, -0.14, 1.35, -0.05, 0.77, 0.21, 0.05);
  box(g, teal, 0.46, 1.03, -0.05, 0.97, 0.22, 0.05);
  box(g, steel, 0.04, 0.6, -0.05, 1.15, 0.07, 0.04);
  disc(g, red, 0.84, 0.6, -0.04, 0.12, 0.07).rotation.x = Math.PI / 2;
  box(g, ink, 0, 0.08, 0.47, 1.52, 0.09, 0.46);
  for (let i = 0; i < 3; i++) box(g, steel, 0, 0.13, 0.35 + i * 0.12, 1.31, 0.02, 0.065);
}

function daemon(g: T.Group) {
  box(g, teal, 0, 0.13, 0, 2.38, 0.18, 1.49);
  box(g, ink, 0, 0.44, 0, 1.42, 0.45, 1.03);
  box(g, steel, 0, 0.7, 0, 1.26, 0.13, 0.93);
  box(g, ink, 0, 0.79, 0, 1.02, 0.09, 0.71);
  for (let i = -1; i <= 1; i++) box(g, glow, i * 0.2, 0.84, 0, 0.09, 0.01, 0.32);
  for (const sign of [-1, 1]) {
    for (let i = -2; i <= 2; i++) {
      box(g, 0xe8b868, sign * 0.86, 0.27, i * 0.18, 0.35, 0.09, 0.08);
      box(g, 0xe8b868, i * 0.24, 0.27, sign * 0.57, 0.09, 0.09, 0.19);
    }
  }
}

function door(g: T.Group) {
  // Include the open passage in the click target.
  box(g, teal, 0, 0.7, 0, 1.1, 1.1, 0.8).visible = false;
  box(g, ink, 0, 0.11, 0, 2.24, 0.2, 1.14);
  for (const sign of [-1, 1]) {
    box(g, ink, sign * 0.78, 0.74, 0, 0.52, 1.16, 0.84);
    box(g, teal, sign * 0.52, 0.74, 0, 0.14, 1.1, 0.77);
    box(g, glow, sign * 0.5, 0.74, 0.41, 0.07, 1.02, 0.04);
    for (let i = 0; i < 4; i++) box(g, steel, sign * 0.8, 0.44 + i * 0.13, 0.43, 0.24, 0.04, 0.05);
  }
  box(g, steel, 0, 1.34, 0, 2.2, 0.23, 0.96);
  box(g, glow, 0, 1.34, 0.49, 0.66, 0.07, 0.03);
  box(g, teal, 0, 0.47, 0.31, 0.46, 0.4, 0.4);
  box(g, porcelain, 0, 0.48, 0.52, 0.31, 0.05, 0.02);
}

function postgres(g: T.Group) {
  disc(g, ink, 0, 0.64, 0, 0.68, 1.16);
  for (let i = 0; i < 3; i++) {
    const y = 0.29 + i * 0.4;
    disc(g, steel, 0, y, 0, 0.78, 0.32);
    disc(g, porcelain, 0, y + 0.12, 0, 0.79, 0.11);
    box(g, glow, 0, y - 0.05, 0.78, 0.25, 0.08, 0.05);
  }
  disc(g, teal, 0, 1.27, 0, 0.56, 0.04);
}

function realtime(g: T.Group) {
  disc(g, ink, 0, 0.15, 0, 0.64, 0.24);
  disc(g, teal, 0, 0.3, 0, 0.46, 0.1);
  disc(g, steel, 0, 0.79, 0, 0.08, 1.1);
  part(g, new T.SphereGeometry(0.17), teal, 0, 1.34, 0);
  for (const sign of [-1, 1]) {
    box(g, ink, sign * 0.19, 0.68, 0, 0.11, 0.84, 0.16).rotation.z = sign * 0.38;
    for (const radius of [0.43, 0.75]) {
      const wave = part(g, new T.TorusGeometry(radius, 0.055, 10, 40, 1.6), teal, 0, 1.34, 0);
      wave.rotation.z = sign === -1 ? Math.PI - 0.8 : -0.8;
    }
  }
}

// Local anchors on the underside of the sending plate and on the receiving rim.
function wire(from: T.Group, to: T.Group, side: number, conditional = false) {
  const cable = new T.Group();
  const count = conditional ? 6 : 1;
  for (let i = 0; i < count; i++) {
    disc(cable, teal, 0, (i + 0.5) / count, 0, 0.028, conditional ? 0.09 : 1);
  }
  const arrow = part(cable, new T.ConeGeometry(0.14, 0.38, 16), teal, 0, 0.58, 0);
  const socket = new T.Vector3(-side * 1.39, 0.03, 0.1);
  disc(to, teal, socket.x, socket.y, socket.z, 0.09, 0.05);
  return {
    cable,
    align() {
      // Keep the drop near its receiving socket as the plates slide apart.
      const end = socket.clone().add(to.position);
      const x = end.x - from.position.x - (to.position.z - from.position.z) * 0.44;
      cable.position.copy(from.position).add(new T.Vector3(T.MathUtils.clamp(x, -1.21, 1.21), -0.22, 0.1));
      const delta = end.sub(cable.position);
      cable.scale.y = delta.length();
      arrow.scale.y = 1 / cable.scale.y;
      cable.quaternion.setFromUnitVectors(up, delta.normalize());
    },
  };
}

export function mountCutaway(host: HTMLElement, labels: string[], select: (index: number) => void) {
  const renderer = new T.WebGLRenderer({ alpha: true, antialias: true });
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = T.VSMShadowMap;
  const stage = document.createElement("div");
  stage.className = "cutaway";
  const canvas = renderer.domElement;
  stage.append(canvas);
  host.append(stage);
  const scene = new T.Scene();
  const key = new T.DirectionalLight(0xfff6e8, 2.4);
  key.position.set(-3, 8, 5);
  key.castShadow = true;
  key.shadow.mapSize.set(1024, 1024);
  key.shadow.normalBias = 0.018;
  key.shadow.radius = 4;
  key.shadow.blurSamples = 8;
  Object.assign(key.shadow.camera, { left: -7, right: 7, top: 7, bottom: -7 });
  scene.add(key, new T.HemisphereLight(0xf1f7ff, 0xd0c9bb, 2));
  const camera = new T.OrthographicCamera(-5, 5, 5, -5, 0.1, 100);
  camera.position.set(7, 9, 16);
  const orbit = new OrbitControls(camera, canvas);
  orbit.enableZoom = orbit.enablePan = false;
  const homeAngle = orbit.getAzimuthalAngle();
  orbit.minPolarAngle = 0.98;
  orbit.maxPolarAngle = 1.36;
  orbit.minAzimuthAngle = -0.05;
  orbit.maxAzimuthAngle = 0.79;

  // Anchors sit on the miniature, so each leader follows its part during rotation.
  const anchors = [[-1.18, 0.84], [1.17, 0.19], [-1.03, 0.68], [-0.78, 0.68], [0.67, 0.19]];
  const stops = [desktop, daemon, door, postgres, realtime].map((build, index) => {
    const g = new T.Group();
    const rim = box(g, ink, 0, -0.19, 0, 3.16, 0.16, 1.86);
    box(g, porcelain, 0, -0.06, 0, 3.12, 0.15, 1.82);
    for (const x of [-1.39, 1.39]) for (const z of [-0.73, 0.73]) disc(g, steel, x, 0.021, z, 0.047, 0.018);
    build(g);
    g.userData.index = index;
    scene.add(g);

    const label = document.createElement("button");
    label.className = "cutaway-label";
    label.type = "button";
    label.dataset.number = "0" + (index + 1);
    label.textContent = labels[index];
    label.setAttribute("aria-label", `Step ${index + 1}, ${labels[index]}`);
    label.onclick = () => select(index);
    stage.append(label);
    return { g, rim, label };
  });
  const groups = stops.map(stop => stop.g);
  const wires = [wire(groups[0], groups[1], 1), wire(groups[1], groups[2], -1),
    wire(groups[2], groups[3], -1), wire(groups[2], groups[4], 1, true)];
  scene.add(...wires.map(w => w.cable));

  let peel = 0.65, target = peel, selected = 0, frame = 0;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  function draw() {
    const { clientWidth: width, clientHeight: height } = stage;
    if (!width || !height) return;
    const small = width < 660;
    const clearance = 2.8 * Math.abs(orbit.getAzimuthalAngle() - homeAngle);
    const scale = Math.min(width / (small ? 9.3 : 14), (height - (small ? 45 : 20)) / (8.6 + 2 * peel + clearance));
    camera.right = width / (2 * scale);
    camera.left = -camera.right;
    camera.top = height / (2 * scale);
    camera.bottom = -camera.top;
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
    const spread = 0.25 + 1.85 * peel;
    const levels = [-spread, spread, -spread * 0.45, -2.15, 2.15];
    const widths = stops.map(stop => stop.label.offsetWidth);
    stops.forEach(({ g, rim, label }, i) => {
      const x = levels[i];
      const y = (1.5 - Math.min(i, 3)) * (1.82 + 0.87 * peel) - 0.62 + (small ? 0.4 : 0);
      g.position.set(x * 0.92, y, -x * 0.4);
      rim.material.color.set(i === selected ? red : ink);
      rim.material.emissive.set(i === selected ? 0x7f2308 : 0);
      label.setAttribute("aria-pressed", String(i === selected));
      const [dx, dy] = anchors[i];
      const offset = small && i < 2 ? -dx : dx;
      const anchor = new T.Vector3(offset, dy, 0).add(g.position).project(camera);
      const px = (1 + anchor.x) * width / 2;
      const py = (1 - anchor.y) * height / 2;
      const below = small && i > 2;
      const left = below ? width * (i === 3 ? 0.25 : 0.75) - widths[i] / 2
        : offset > 0 ? width - widths[i] - 12 : 12;
      label.style.left = left + "px";
      label.style.top = (below ? height - 24 : py) + "px";
      label.dataset.side = below ? "bottom" : offset > 0 ? "right" : "left";
      const line = offset > 0 ? left - px : px - left - widths[i];
      label.style.setProperty("--leader", Math.max(0, line) + "px");
    });
    wires.forEach(w => w.align());
    renderer.render(scene, camera);
  }

  const resize = new ResizeObserver(() => {
    renderer.setSize(stage.clientWidth, stage.clientHeight, false);
    draw();
  });
  resize.observe(stage);
  orbit.addEventListener("change", draw);
  const pointer = new T.Vector2();
  canvas.onpointerdown = e => pointer.set(e.clientX, e.clientY);
  canvas.onclick = e => {
    if (pointer.distanceTo(new T.Vector2(e.clientX, e.clientY)) > 5) return;
    const rect = canvas.getBoundingClientRect();
    pointer.set(2 * (e.clientX - rect.left) / rect.width - 1, 1 - 2 * (e.clientY - rect.top) / rect.height);
    const ray = new T.Raycaster();
    ray.setFromCamera(pointer, camera);
    const hit = ray.intersectObjects(groups)[0];
    if (hit) select(hit.object.parent!.userData.index);
  };

  function animate() {
    peel = reduced.matches || Math.abs(peel - target) < 0.003 ? target : T.MathUtils.lerp(peel, target, 0.24);
    draw();
    frame = peel === target ? 0 : requestAnimationFrame(animate);
  }
  return {
    update(index: number, value: number) {
      selected = index;
      target = value;
      if (!frame) animate();
    },
    reset() { orbit.reset() },
    destroy() {
      cancelAnimationFrame(frame);
      resize.disconnect();
      orbit.dispose();
      scene.traverse(object => {
        if (object instanceof T.Mesh) {
          object.geometry.dispose();
          object.material.dispose();
        }
      });
      key.shadow.dispose();
      renderer.dispose();
      stage.remove();
    },
  };
}
