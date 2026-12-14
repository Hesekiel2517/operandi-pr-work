// This shader is spliced into the opaque mesh shader. The snapshot holds
// gamma-encoded viewport color, paired with the nearest opaque depth.
@group(2) @binding({binding}) var<storage, read> reflection_snapshot: array<vec2<u32>>;
var<private> scene_reflection: vec4<f32>; // linear radiance and hit confidence

// Provisional screen-space quality controls (Advanced viewport §5).
const REFLECTION_STEPS: i32 = 160;
const REFLECTION_MIN_STRIDE: f32 = 1.0; // pixels per test at smaller viewport sizes
const REFLECTION_SPAN: f32 = 0.3; // fraction of the shorter view edge to search
const REFLECTION_BIAS: f32 = 3.0;    // keep the first tests off the receiver
const REFLECTION_EDGE: f32 = 16.0;   // fade to the environment near the viewport edge
const REFLECTION_BLUR: f32 = 24.0;   // maximum blur radius in pixels
const REFLECTION_THICKNESS: f32 = 4.0; // soft depth tolerance in local pixel footprints
const REFLECTION_SOLID_HIT: f32 = 0.5; // full confidence over the inner half of that tolerance
const REFLECTION_RINGS = array<vec2<f32>, 8>(
    vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0),
    vec2<f32>(0.45, 0.45), vec2<f32>(-0.45, 0.45),
    vec2<f32>(0.45, -0.45), vec2<f32>(-0.45, -0.45),
);

fn reflection_view(v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(v, cam.right.xyz), dot(v, cam.up.xyz), dot(v, cam.forward.xyz));
}

fn reflection_z(depth: f32) -> f32 {
    if cam.params.z > 0.5 { return cam.params.w / max(1.0 - depth, 1e-7); }
    return depth * cam.params.w - cam.eye.w;
}

fn reflection_pixel_size(z: f32, size: vec2<f32>) -> f32 {
    let scale = select(1.0, z, cam.params.z > 0.5);
    let pixel = 2.0 * scale / (abs(cam.params.xy) * size);
    return max(pixel.x, pixel.y);
}

fn reflection_project(p: vec3<f32>, size: vec2<f32>) -> vec3<f32> {
    var depth = (p.z + cam.eye.w) / cam.params.w;
    var ndc = p.xy * cam.params.xy;
    if cam.params.z > 0.5 {
        ndc /= p.z;
        depth = 1.0 - cam.params.w / p.z;
    }
    ndc += vec2<f32>(cam.right.w, cam.up.w);
    return vec3<f32>((ndc * vec2<f32>(0.5, -0.5) + 0.5) * size, depth);
}

fn reflection_inside(p: vec2<f32>, size: vec2<f32>) -> bool {
    return all(p >= vec2<f32>(0.0)) && all(p < size);
}

fn reflection_pixel(p: vec2<f32>) -> vec2<u32> {
    let pixel = vec2<u32>(p);
    return reflection_snapshot[1u + pixel.y * reflection_snapshot[0].x + pixel.x];
}

fn reflection_sample(
    hit: vec2<f32>, size: vec2<f32>, z: f32, travelled: f32, roughness: f32,
) -> vec4<f32> {
    var color = op_decode(unpack4x8unorm(reflection_pixel(hit).x).rgb);
    let radius = min(REFLECTION_BLUR, roughness * roughness * travelled);
    if look.env_on.z < 1.5 || radius < 1.0 { return vec4<f32>(color, 1.0); }
    var weight = 1.0;
    let depth_range = reflection_pixel_size(z, size) * radius * REFLECTION_THICKNESS;
    for (var i = 0u; i < 8u; i++) {
        let p = hit + REFLECTION_RINGS[i] * radius;
        if !reflection_inside(p, size) { continue; }
        let sample = reflection_pixel(p);
        let depth = bitcast<f32>(sample.y);
        if depth <= 0.0 || depth >= 1.0 { continue; }
        let blend = max(0.0, 1.0 - abs(reflection_z(depth) - z) / depth_range);
        color += op_decode(unpack4x8unorm(sample.x).rgb) * blend;
        weight += blend;
    }
    // Lost taps fade toward the usual environment reflection.
    return vec4<f32>(color / weight, weight / 9.0);
}

fn screen_reflection(
    rel: vec3<f32>, to_eye: vec3<f32>, n: vec3<f32>, roughness: f32,
) -> vec4<f32> {
    if look.env_on.z < 0.5 { return vec4<f32>(0.0); }
    let size = vec2<f32>(reflection_snapshot[0]);
    // The ordinary pass binds an empty snapshot. It also serves low-memory views.
    if any(size == vec2<f32>(0.0)) { return vec4<f32>(0.0); }
    let origin = reflection_view(rel);
    let direction = reflection_view(reflect(-to_eye, n));
    let normal = reflection_view(n);
    let perspective = cam.params.z > 0.5;
    let near = select(-cam.eye.w, cam.params.w, perspective);
    // March in screen pixels. The endpoint spans the viewport or approaches
    // the ray's vanishing point, and stops at the camera's near plane.
    let view_width = 2.0 / min(abs(cam.params.x), abs(cam.params.y));
    var reach = 4.0 * view_width * select(1.0, origin.z, perspective);
    if direction.z < 0.0 { reach = min(reach, (near - origin.z) / direction.z); }
    if reach <= 0.0 { return vec4<f32>(0.0); }
    let start = reflection_project(origin, size);
    let end = reflection_project(origin + direction * reach, size);
    let length_px = length(end.xy - start.xy);
    let stride = max(REFLECTION_MIN_STRIDE, min(size.x, size.y) * REFLECTION_SPAN / f32(REFLECTION_STEPS));
    var best = vec4<f32>(0.0);
    for (var i = 0; i < REFLECTION_STEPS; i++) {
        let distance = REFLECTION_BIAS + f32(i) * stride;
        if distance > length_px { break; }
        let ray = mix(start, end, distance / length_px);
        if !reflection_inside(ray.xy, size) || ray.z <= 0.0 || ray.z >= 1.0 { break; }
        let depth = bitcast<f32>(reflection_pixel(ray.xy).y);
        if depth <= 0.0 || depth >= 1.0 { continue; }
        let z = reflection_z(depth);
        let footprint = reflection_pixel_size(z, size);
        // A ray coming out from behind the visible side of an object can
        // enter its depth interval without crossing from the front. Test
        // the interval along the whole ray, including that approach.
        let ray_z = reflection_z(ray.z);
        let previous = mix(start.z, end.z, max(0.0, distance - stride) / length_px);
        let thickness = max(footprint * REFLECTION_THICKNESS, abs(ray_z - reflection_z(previous)));
        let gap = ray_z - z;
        let depth_error = select(gap / thickness, -gap / (2.0 * footprint), gap < 0.0);
        let depth_confidence = 1.0 - smoothstep(REFLECTION_SOLID_HIT, 1.0, depth_error);
        if depth_confidence <= 0.0 { continue; }
        let ndc = (ray.xy / size * 2.0 - 1.0) * vec2<f32>(1.0, -1.0);
        let shift = vec2<f32>(cam.right.w, cam.up.w);
        let hit = vec3<f32>((ndc - shift) * select(1.0, z, perspective) / cam.params.xy, z);
        if dot(hit - origin, normal) <= footprint { continue; }
        let edge = min(ray.xy, size - ray.xy);
        let confidence = depth_confidence * clamp(min(edge.x, edge.y) / REFLECTION_EDGE, 0.0, 1.0);
        if confidence <= best.a { continue; }
        let sample = reflection_sample(ray.xy, size, z, distance, roughness);
        if depth_confidence >= 1.0 { return vec4<f32>(sample.rgb, confidence * sample.a); }
        if confidence * sample.a > best.a { best = vec4<f32>(sample.rgb, confidence * sample.a); }
    }
    return best;
}
