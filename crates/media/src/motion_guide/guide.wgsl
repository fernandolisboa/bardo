// A port of the reference engine's preview.hlsl. One instance is one
// triangle; the same integer-centred samples; changing the pass does not
// change poses.
struct Camera {
    origin: vec4f,      // point.xyz, neutral depth
    forward: vec4f,     // direction.xyz, near
    horizontal: vec4f,  // right.xyz, focal length in pixels
    vertical: vec4f,    // up.xyz, fog distance
    light: vec4f,       // normalized light.xyz, shadow flag
    horizon: vec4f,     // low.rgb, width
    zenith: vec4f,      // high.rgb, height
    settings: vec4u,    // pass, shadow, reserved
};
@group(0) @binding(0) var<uniform> cam: Camera;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) rgb: vec3f,
    @location(1) @interpolate(flat) group: u32,
    @location(2) @interpolate(linear) weights: vec3f,
};

fn paint(k: u32) -> vec3f {
    return vec3f(f32((k >> 16u) & 255u), f32((k >> 8u) & 255u), f32(k & 255u));
}

fn project(p: vec3f) -> vec4f {
    let delta = p - cam.origin.xyz;
    let z = dot(delta, cam.forward.xyz);
    var pxy = vec2f(dot(delta, cam.horizontal.xyz), dot(delta, cam.vertical.xyz)) * cam.horizontal.w;
    pxy += vec2f(0.5, -0.5) * z;
    return vec4f(pxy * 2.0 / vec2f(cam.horizon.w, cam.zenith.w), cam.forward.w, z);
}

fn cast_shadow(p: vec3f) -> vec3f {
    return p - cam.light.xyz * (p.y / cam.light.y) + vec3f(0.0, 0.004, 0.0);
}

@vertex
fn draw(
    @builtin(vertex_index) index: u32,
    @location(0) a: vec3f,
    @location(1) paint_word: u32,
    @location(2) b: vec3f,
    @location(3) group: u32,
    @location(4) c: vec3f,
) -> Vertex {
    var o: Vertex;
    o.weights = select(select(vec3f(0.0, 0.0, 1.0), vec3f(0.0, 1.0, 0.0), index == 1u), vec3f(1.0, 0.0, 0.0), index == 0u);
    let p = select(select(c, b, index == 1u), a, index == 0u);
    o.group = group;
    if (cam.settings.y != 0u) {
        o.group = 0u;
        o.rgb = vec3f(74.0, 73.0, 76.0);
        var reject = group <= 1u || group == 11u || group == 10u || group == 13u || a.y > 9.0 || a.y < 0.015;
        reject = reject || dot(cast_shadow(a) - cam.origin.xyz, cam.forward.xyz) < cam.forward.w
                        || dot(cast_shadow(b) - cam.origin.xyz, cam.forward.xyz) < cam.forward.w
                        || dot(cast_shadow(c) - cam.origin.xyz, cam.forward.xyz) < cam.forward.w;
        o.position = select(project(cast_shadow(p)), vec4f(0.0, 0.0, 0.0, -1.0), reject);
    } else {
        o.position = project(p);
        o.rgb = paint(paint_word);
        if (paint_word < 0x1000000u) {
            var n = cross(b - a, c - a);
            n /= max(length(n), 1e-10);
            if (dot(n, a - cam.origin.xyz) > 0.0) { n = -n; }
            o.rgb = o.rgb * (0.52 + 0.14 * n.y + 0.47 * max(0.0, dot(n, cam.light.xyz))) + vec3f(3.0, 5.0, 8.0);
        }
    }
    return o;
}

@vertex
fn screen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(select(-1.0, 3.0, i == 2u), select(-1.0, 3.0, i == 1u), 0.0, 1.0);
}

@fragment
fn sky(@builtin(position) p: vec4f) -> @location(0) vec4f {
    if (cam.settings.x == 1u) { return vec4f(0.043, 0.064, 0.081, 1.0); }
    if (cam.settings.x > 1u) { return vec4f(0.0, 0.0, 0.0, 1.0); }
    let pix = p.xy - 0.5 - 0.5 * vec2f(cam.horizon.w, cam.zenith.w);
    let a = cam.forward.y + (cam.horizontal.y * pix.x - cam.vertical.y * pix.y) / cam.horizontal.w;
    return vec4f(floor(mix(cam.horizon.rgb, cam.zenith.rgb, saturate(a * 1.8))) / 255.0, 1.0);
}

fn matte(g: u32) -> vec3f {
    if (g == 0u || g == 11u) { return vec3f(0.0); }
    if (g == 1u) { return vec3f(0.10, 0.15, 0.2); }
    if (g == 2u || g == 3u) { return vec3f(0.86, 0.28, 0.17); }
    if (g >= 4u && g <= 7u) { return vec3f(1.0, 0.795, 0.425); }
    if (g == 8u) { return vec3f(0.16, 0.85, 0.83); }
    if (g == 9u) { return vec3f(0.18, 0.47, 0.74); }
    if (g == 10u || g == 14u) { return vec3f(0.51, 0.30, 0.64); }
    if (g == 12u) { return vec3f(0.32, 0.58, 0.67); }
    return vec3f(0.94, 0.46, 0.13);
}

@fragment
fn surface(v: Vertex) -> @location(0) vec4f {
    let z = cam.forward.w / max(v.position.z, 1e-12);
    var haze = z / (z + cam.vertical.w);
    haze = haze * haze * (2.0 - haze);
    if (v.group == 0u) { haze = saturate(1.7 * haze); }
    // Derivatives before any branch, as WGSL's uniformity rules ask.
    let w = v.weights / max(fwidth(v.weights), vec3f(0.000001));
    if (cam.settings.x == 1u) {
        // Anti-aliased wire edges measured in screen pixels, hidden lines removed.
        let d = min(w.x, min(w.y, w.z));
        let actor = v.group >= 2u && v.group <= 9u;
        let near_fade = 1.0 - smoothstep(1.5, 6.0, z / cam.origin.w);
        let a = (1.0 - smoothstep(0.10, select(0.72, 1.15, actor), d)) * (0.06 + 0.94 * near_fade);
        let ink = mix(vec3f(0.025, 0.049, 0.059), vec3f(0.063, 0.109, 0.125), saturate(v.rgb.r / 235.0));
        let lines = select(vec3f(0.28, 0.46, 0.53), mix(matte(v.group), vec3f(0.93, 0.96, 1.0), 0.47), actor);
        return vec4f(mix(ink, lines, select(0.58, 0.87, actor) * a), 1.0);
    }
    if (cam.settings.x == 2u) {
        let k = 1.0 / (1.0 + pow(abs(z / (cam.origin.w * 1.07)), 2.4));
        return vec4f(vec3f(k), 1.0);
    }
    if (cam.settings.x == 3u) { return vec4f(matte(v.group), 1.0); }
    return vec4f(floor(mix(v.rgb, cam.horizon.rgb, haze)) / 255.0, 1.0);
}
