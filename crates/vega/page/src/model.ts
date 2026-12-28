/*! This file bundles three.js.

The MIT License

Copyright © 2010-2026 three.js authors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
*/
import {
  AnimationMixer,
  Box3,
  PerspectiveCamera,
  PMREMGenerator,
  Scene,
  SRGBColorSpace,
  Timer,
  Vector3,
  WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";

const ANGLE = 40;
const ROOM = 1.3;

function say(why: string): void {
  document.body.dataset.model = "failed";
  const words = document.createElement("p");
  words.textContent = why;
  document.body.replaceChildren(words);
}

async function show(): Promise<void> {
  const renderer = new WebGLRenderer({ antialias: true, alpha: true });
  renderer.outputColorSpace = SRGBColorSpace;
  renderer.setPixelRatio(devicePixelRatio);
  const scene = new Scene();
  scene.environment = new PMREMGenerator(renderer).fromScene(new RoomEnvironment()).texture;
  const { scene: model, animations } = await new GLTFLoader().loadAsync(location.pathname);
  scene.add(model);

  const box = new Box3().setFromObject(model);
  const middle = box.getCenter(new Vector3());
  const radius = box.getSize(new Vector3()).length() / 2 || 1;
  const away = (ROOM * radius) / Math.sin((ANGLE * Math.PI) / 360);
  const camera = new PerspectiveCamera(ANGLE, 1, radius / 100, away * 20);
  camera.position.copy(middle).add(new Vector3(0.5, 0.35, 1).normalize().multiplyScalar(away));
  const controls = new OrbitControls(camera, renderer.domElement);
  controls.target.copy(middle);

  const moving = new AnimationMixer(model);
  for (const clip of animations) moving.clipAction(clip).play();
  const timer = new Timer();
  const draw = () => {
    timer.update();
    moving.update(timer.getDelta());
    renderer.render(scene, camera);
  };
  const fit = () => {
    camera.aspect = innerWidth / innerHeight;
    camera.updateProjectionMatrix();
    renderer.setSize(innerWidth, innerHeight);
    draw();
  };
  addEventListener("resize", fit);
  controls.addEventListener("change", draw);
  controls.update();
  document.body.append(renderer.domElement);
  fit();
  if (animations.length) renderer.setAnimationLoop(draw);
  document.body.dataset.model = "shown";
}

show().catch((why: unknown) => say(`This model cannot be shown: ${why instanceof Error ? why.message : String(why)}`));
