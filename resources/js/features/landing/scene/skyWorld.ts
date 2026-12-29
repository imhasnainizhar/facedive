import { pixelRatio, type LoadWorld } from './SceneLayer';

const VERTEX = /* glsl */ `
varying vec2 vUv;

void main() {
    vUv = position.xy * 0.5 + 0.5;
    gl_Position = vec4(position.xy, 0.0, 1.0);
}
`;

const FRAGMENT = /* glsl */ `
uniform float uTime;
uniform float uProgress;
uniform vec2 uSize;
uniform vec2 uPointer;

varying vec2 vUv;

const vec3 PAGE = vec3(15.0 / 255.0);

float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
        mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x),
        u.y
    );
}

float fbm(vec2 p) {
    float sum = 0.0;
    float weight = 0.5;
    for (int i = 0; i < 4; i++) {
        sum += weight * noise(p);
        p = p * 2.03 + 11.7;
        weight *= 0.5;
    }
    return sum / 0.9375;
}

float stars(vec2 px, float layer, float cell) {
    vec2 drift = vec2(uPointer.x * 5.0, uProgress * 70.0 + uPointer.y * 4.0) * (layer + 1.0);
    vec2 q = (px + drift) / cell;
    vec2 id = floor(q) + layer * 37.0;
    vec2 at = 0.15 + 0.7 * vec2(hash(id), hash(id + 19.1));
    float distance_ = length(fract(q) - at) * cell;
    float twinkle = 0.72 + 0.28 * sin(uTime * (0.5 + hash(id + 3.3)) + hash(id + 7.7) * 6.2831);
    return smoothstep(1.3 + layer * 0.45, 0.0, distance_) * step(0.55, hash(id + 5.5)) * twinkle;
}

void main() {
    vec2 px = vUv * uSize;
    float y = vUv.y;
    float horizon = mix(0.38, 0.17, uProgress);
    float h = y - horizon;

    vec3 colour = vec3(0.57, 0.38, 0.33);
    colour = mix(colour, vec3(0.40, 0.25, 0.37), smoothstep(0.0, 0.07, h));
    colour = mix(colour, vec3(0.14, 0.14, 0.32), smoothstep(0.04, 0.2, h));
    colour = mix(colour, vec3(0.055, 0.065, 0.16), smoothstep(0.16, 0.4, h));
    colour = mix(colour, vec3(0.032, 0.036, 0.072), smoothstep(0.34, 0.6, h));
    colour = mix(colour, vec3(0.17, 0.10, 0.15), smoothstep(0.0, 0.14, -h));

    float across = (vUv.x - 0.5 - uPointer.x * 0.03);
    colour += vec3(0.18, 0.10, 0.065) * exp(-h * h / 0.004) * exp(-across * across / 0.12);

    float wide = px.x / 520.0;
    for (int i = 0; i < 3; i++) {
        float n = float(i);
        float wave = fbm(vec2(wide * 0.8 + n * 3.1, uTime * 0.04 + n * 5.0));
        float above = y - (horizon + 0.13 + n * 0.1 + (wave - 0.5) * 0.3);
        float curtain = smoothstep(-0.035, 0.015, above) * exp(-max(above, 0.0) * (11.0 - n * 2.0));

        if (curtain > 0.003) {
            float rays = fbm(vec2(wide * 5.0 + wave * 4.0 + n * 7.0 + uPointer.x * 0.1, uTime * 0.07 - above * 1.5));
            vec3 tint = mix(vec3(0.22, 0.34, 0.78), vec3(0.46, 0.28, 0.62), n * 0.5);
            colour += tint * curtain * smoothstep(0.3, 0.82, rays) * (0.6 - n * 0.12);
        }
    }

    float high = smoothstep(horizon + 0.02, horizon + 0.3, y);
    float starlight = stars(px, 0.0, 46.0) * 0.4 + stars(px, 1.0, 83.0) * 0.6 + stars(px, 2.0, 157.0) * 0.85;
    colour += vec3(0.82, 0.86, 1.0) * starlight * high;

    // The page colour exactly at the foot, so the footer joins without a seam; the top fades in the same way.
    float shown = smoothstep(0.015, max(horizon * 0.9, 0.1), y) * (1.0 - smoothstep(0.82, 0.995, y));
    colour = mix(PAGE, colour, shown);

    float grain = hash(gl_FragCoord.xy) + hash(gl_FragCoord.xy + 41.3) - 1.0;
    colour += grain * step(0.0001, shown) / 255.0;

    gl_FragColor = vec4(colour, 1.0);
}
`;

export const loadSkyWorld: LoadWorld = async () => {
    const { BufferAttribute, BufferGeometry, Camera, Mesh, Scene, ShaderMaterial, Vector2, WebGLRenderer } =
        await import('three');

    return (canvas) => {
        const renderer = new WebGLRenderer({
            canvas,
            antialias: false,
            depth: false,
            failIfMajorPerformanceCaveat: true,
        });

        const geometry = new BufferGeometry();
        geometry.setAttribute('position', new BufferAttribute(new Float32Array([-1, -1, 0, 3, -1, 0, -1, 3, 0]), 3));

        const uniforms = {
            uTime: { value: 0 },
            uProgress: { value: 0 },
            uSize: { value: new Vector2(1, 1) },
            uPointer: { value: new Vector2() },
        };
        const material = new ShaderMaterial({ uniforms, vertexShader: VERTEX, fragmentShader: FRAGMENT });
        const mesh = new Mesh(geometry, material);
        mesh.frustumCulled = false;
        const scene = new Scene().add(mesh);
        const camera = new Camera();

        return {
            resize(width, height) {
                renderer.setPixelRatio(pixelRatio(width, height));
                renderer.setSize(width, height, false);
                uniforms.uSize.value.set(width, height);
            },
            render({ progress, time, pointerX, pointerY }) {
                uniforms.uTime.value = time;
                uniforms.uProgress.value = progress;
                uniforms.uPointer.value.set(pointerX, pointerY);
                renderer.render(scene, camera);
            },
            dispose() {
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
