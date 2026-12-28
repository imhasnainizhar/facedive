import { smoothstep } from '@/lib/math';
import { seeded } from './random';
import { pixelRatio, type LoadWorld } from './SceneLayer';

const COLUMNS = 7;
const EVENTS_PER_COLUMN = 11;
/** Slabs beyond the week's worth, which fall back behind the grid to keep the depth. */
const EXTRA = 70;
const COUNT = COLUMNS * EVENTS_PER_COLUMN + EXTRA;

const COLUMN_WIDTH = 3.1;
const GRID_WIDTH = COLUMNS * COLUMN_WIDTH;
const GRID_HEIGHT = 17;
const GRID_GAP = 0.22;
const GRID_Z = -18;
const CAMERA_START = 18;
const CAMERA_END = 4;
const FOV = 45;
const CORNER = 0.16;

const VERTEX = /* glsl */ `
attribute vec3 aField;
attribute vec3 aTilt;
attribute vec3 aGrid;
attribute vec4 aSize;
attribute vec2 aSeed;

uniform float uTime;
uniform float uFan;
uniform float uAlign;
uniform float uGridScale;
uniform vec2 uPointer;

varying vec3 vNormal;
varying vec3 vWorld;
varying vec2 vLocal;
varying vec2 vHalf;
varying float vFront;
varying float vSeed;
varying float vBehind;

mat3 turn(vec3 a) {
    vec3 s = sin(a);
    vec3 c = cos(a);
    return mat3(c.z, s.z, 0.0, -s.z, c.z, 0.0, 0.0, 0.0, 1.0)
        * mat3(c.y, 0.0, -s.y, 0.0, 1.0, 0.0, s.y, 0.0, c.y)
        * mat3(1.0, 0.0, 0.0, 0.0, c.x, s.x, 0.0, -s.x, c.x);
}

void main() {
    float seed = aSeed.x;
    float align = smoothstep(seed * 0.35, 0.65 + seed * 0.35, uAlign);
    vec2 size = mix(aSize.xy, aSize.zw * uGridScale, align);

    // Push the corners apart instead of scaling, so every slab keeps the same radius.
    vec3 p = position;
    p.xy += sign(p.xy) * (size - 1.0) * 0.5;

    float phase = seed * 6.2831;
    vec3 angles = aTilt * (1.0 - align);
    angles.x += sin(uTime * 0.23 + phase) * 0.08 * (1.0 - align) - uPointer.y * 0.16 * (1.0 - align * 0.75);
    angles.y += cos(uTime * 0.19 + phase) * 0.1 * (1.0 - align) + uPointer.x * 0.22 * (1.0 - align * 0.75);
    mat3 rotation = turn(angles);

    vec3 field = aField;
    field.xy *= 1.0 + 0.55 * uFan;
    field.x += sin(uTime * 0.11 + phase * 2.0) * 0.5;
    field.y += sin(uTime * 0.17 + phase) * 0.45;
    vec3 grid = vec3(aGrid.xy * uGridScale, aGrid.z);

    vec4 world = vec4(mix(field, grid, align) + rotation * p, 1.0);

    vWorld = world.xyz;
    vNormal = rotation * normal;
    vLocal = p.xy;
    vHalf = size * 0.5;
    vFront = step(0.9, normal.z);
    vSeed = seed;
    vBehind = aSeed.y * align;
    gl_Position = projectionMatrix * viewMatrix * world;
}
`;

const FRAGMENT = /* glsl */ `
uniform vec2 uResolution;
uniform vec2 uPointer;
uniform float uAlign;

varying vec3 vNormal;
varying vec3 vWorld;
varying vec2 vLocal;
varying vec2 vHalf;
varying float vFront;
varying float vSeed;
varying float vBehind;

const vec3 PAGE = vec3(15.0 / 255.0);
const vec3 COOL = vec3(0.78, 0.84, 1.0);
const vec3 WARM = vec3(1.0, 0.68, 0.46);

float box(vec2 p, vec2 half_, float radius) {
    vec2 q = abs(p) - half_ + radius;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
}

float fill(float d) {
    return 1.0 - smoothstep(-fwidth(d), fwidth(d), d);
}

float line(float y, float length_, float thick) {
    vec2 centre = vec2(-vHalf.x + 0.38 + length_ * 0.5, y);
    return fill(box(vLocal - centre, vec2(length_ * 0.5, thick), thick));
}

void main() {
    vec3 n = normalize(vNormal);
    vec3 v = normalize(cameraPosition - vWorld);
    vec3 key = normalize(vec3(-0.45, 0.7, 0.55));
    vec3 rim = normalize(vec3(0.9, -0.3, -0.15));

    float lit = max(dot(n, key), 0.0);
    float glint = pow(max(dot(reflect(-key, n), v), 0.0), 28.0);
    float fresnel = pow(1.0 - abs(dot(n, v)), 3.0);
    float warm = max(dot(n, rim), 0.0);

    vec3 colour = vec3(0.07, 0.074, 0.09) * (0.7 + 0.8 * lit)
        + COOL * (glint * 0.28 + fresnel * 0.16)
        + WARM * warm * (0.07 + 0.3 * fresnel);

    if (vFront > 0.5) {
        vec2 across = vLocal / vHalf;
        float edge = smoothstep(-0.06, -0.02, box(vLocal, vHalf, ${CORNER.toFixed(2)}));
        float sheen = smoothstep(0.55, 0.0, abs(across.x * 0.5 + across.y * 0.35 - uPointer.x * 0.5 - 0.2));

        colour += COOL * (0.045 * (across.y * 0.5 + 0.5) + 0.025 * sheen);
        colour += COOL * edge * (0.09 + 0.24 * max(across.y, 0.0));
        colour += WARM * edge * 0.09 * max(across.x - across.y, 0.0);

        float bar = fill(box(vLocal - vec2(-vHalf.x + 0.2, 0.0), vec2(0.03, max(vHalf.y - 0.18, 0.05)), 0.03));
        float title = line(vHalf.y - 0.28, vHalf.x * (0.7 + vSeed * 0.5), 0.05);
        float time = line(vHalf.y - 0.52, vHalf.x * 0.5, 0.035) * step(0.55, vHalf.y);
        colour += COOL * (bar * 0.2 + title * 0.17 + time * 0.09);
    }

    float fog = smoothstep(16.0, 52.0, length(cameraPosition - vWorld));
    fog = mix(fog, max(fog, 0.72), vBehind);

    // The middle of the frame stays dark, for the text in front of it.
    vec2 screen = gl_FragCoord.xy / uResolution - 0.5;
    float calm = mix(mix(0.2, 0.32, uAlign), 1.0, smoothstep(0.3, 1.2, length(screen / vec2(0.42, 0.36))));

    colour = mix(PAGE, colour, (1.0 - fog) * calm);
    colour += (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;

    gl_FragColor = vec4(colour, 1.0);
}
`;

function layout() {
    const random = seeded(7);
    const between = (low: number, high: number) => low + random() * (high - low);

    const field = new Float32Array(COUNT * 3);
    const tilt = new Float32Array(COUNT * 3);
    const grid = new Float32Array(COUNT * 3);
    const size = new Float32Array(COUNT * 4);
    const seed = new Float32Array(COUNT * 2);

    for (let i = 0; i < COUNT; i++) {
        let x = 0;
        let y = 0;

        // Nothing starts near the axis the camera flies down.
        while ((x / 8) ** 2 + (y / 5) ** 2 < 1) {
            x = between(-21, 21);
            y = between(-13, 13);
        }

        field.set([x, y, between(-40, 6)], i * 3);
        tilt.set([between(-0.4, 0.4), between(-0.65, 0.65), between(-0.25, 0.25)], i * 3);
        size.set([between(1.4, 3.4), between(0.9, 2.4)], i * 4);
        seed.set([random(), i < COUNT - EXTRA ? 0 : 1], i * 2);
    }

    for (let column = 0; column < COLUMNS; column++) {
        const weights = Array.from({ length: EVENTS_PER_COLUMN }, () => between(0.6, 2.4));
        const total = weights.reduce((sum, weight) => sum + weight, 0);
        const free = GRID_HEIGHT - GRID_GAP * (EVENTS_PER_COLUMN - 1);
        const x = (column - (COLUMNS - 1) / 2) * COLUMN_WIDTH;
        let top = GRID_HEIGHT / 2;

        weights.forEach((weight, row) => {
            const i = row * COLUMNS + column;
            const height = (weight / total) * free;

            grid.set([x, top - height / 2, GRID_Z], i * 3);
            size.set([COLUMN_WIDTH - GRID_GAP, height], i * 4 + 2);
            top -= height + GRID_GAP;
        });
    }

    for (let i = COUNT - EXTRA; i < COUNT; i++) {
        grid.set([between(-19, 19), between(-12, 12), between(-32, -23)], i * 3);
        size.set([between(1.4, 2.8), between(0.8, 2)], i * 4 + 2);
    }

    return { field, tilt, grid, size, seed };
}

export const loadHeroWorld: LoadWorld = async () => {
    const {
        ExtrudeGeometry,
        InstancedBufferAttribute,
        InstancedBufferGeometry,
        Mesh,
        PerspectiveCamera,
        Scene,
        ShaderMaterial,
        Shape,
        Vector2,
        WebGLRenderer,
    } = await import('three');

    return (canvas) => {
        const renderer = new WebGLRenderer({ canvas, antialias: true, failIfMajorPerformanceCaveat: true });
        renderer.setClearColor(0x0f0f0f);

        const half = 0.5;
        const inner = half - CORNER;
        const shape = new Shape()
            .moveTo(-inner, -half)
            .lineTo(inner, -half)
            .quadraticCurveTo(half, -half, half, -inner)
            .lineTo(half, inner)
            .quadraticCurveTo(half, half, inner, half)
            .lineTo(-inner, half)
            .quadraticCurveTo(-half, half, -half, inner)
            .lineTo(-half, -inner)
            .quadraticCurveTo(-half, -half, -inner, -half);
        const slab = new ExtrudeGeometry(shape, {
            depth: 0.12,
            bevelThickness: 0.035,
            bevelSize: 0.035,
            bevelOffset: -0.035,
            bevelSegments: 3,
            curveSegments: 8,
        }).center();

        const { field, tilt, grid, size, seed } = layout();
        const geometry = new InstancedBufferGeometry();
        geometry.setAttribute('position', slab.getAttribute('position'));
        geometry.setAttribute('normal', slab.getAttribute('normal'));
        geometry.setAttribute('aField', new InstancedBufferAttribute(field, 3));
        geometry.setAttribute('aTilt', new InstancedBufferAttribute(tilt, 3));
        geometry.setAttribute('aGrid', new InstancedBufferAttribute(grid, 3));
        geometry.setAttribute('aSize', new InstancedBufferAttribute(size, 4));
        geometry.setAttribute('aSeed', new InstancedBufferAttribute(seed, 2));
        geometry.instanceCount = COUNT;

        const uniforms = {
            uTime: { value: 0 },
            uFan: { value: 0 },
            uAlign: { value: 0 },
            uGridScale: { value: 1 },
            uPointer: { value: new Vector2() },
            uResolution: { value: new Vector2(1, 1) },
        };
        const material = new ShaderMaterial({ uniforms, vertexShader: VERTEX, fragmentShader: FRAGMENT });

        const mesh = new Mesh(geometry, material);
        // The shader moves the slabs, so the geometry's own bounds say nothing about where they are.
        mesh.frustumCulled = false;
        const scene = new Scene().add(mesh);
        const camera = new PerspectiveCamera(FOV, 1, 0.1, 100);

        return {
            resize(width, height) {
                renderer.setPixelRatio(pixelRatio(width, height));
                renderer.setSize(width, height, false);
                renderer.getDrawingBufferSize(uniforms.uResolution.value);
                camera.aspect = width / height;
                camera.updateProjectionMatrix();

                // Narrow frames shrink the week so all seven days stay in view.
                const visible = 2 * (CAMERA_END - GRID_Z) * Math.tan((FOV * Math.PI) / 360) * camera.aspect;
                uniforms.uGridScale.value = Math.min(1, (visible * 0.92) / GRID_WIDTH);
            },
            render({ progress, time, pointerX, pointerY }) {
                const align = smoothstep(0.45, 0.92, progress);
                const sway = 1 - align * 0.6;

                uniforms.uTime.value = time;
                uniforms.uFan.value = smoothstep(0.05, 0.5, progress);
                uniforms.uAlign.value = align;
                uniforms.uPointer.value.set(pointerX, pointerY);

                camera.position.set(
                    pointerX * 0.9 * sway,
                    pointerY * 0.6 * sway,
                    CAMERA_START + (CAMERA_END - CAMERA_START) * smoothstep(0, 0.9, progress),
                );
                camera.lookAt(0, 0, GRID_Z);
                renderer.render(scene, camera);
            },
            dispose() {
                slab.dispose();
                geometry.dispose();
                material.dispose();
                renderer.dispose();
                // three warns when asked to give up a context that is already lost.
                if (!renderer.getContext().isContextLost()) {
                    renderer.forceContextLoss();
                }
            },
        };
    };
};
