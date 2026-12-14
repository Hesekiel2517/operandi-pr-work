// Group 2's previous depth takes the slot used by the Fast refraction picture.
// The two resources are accessed by different entry points.
@group(2) @binding({behind}) var peel_previous: {depth};
@group(0) @binding(1) var<uniform> peel_first: u32;

struct PeelLayer {
    @location(0) light: vec4<f32>,
    @location(1) transmission: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment fn fs_peel(in: FillOut {sample_arg}) -> PeelLayer {
    // These functions take derivatives, so evaluate them before discarding.
    let tint = fs_glass_tint_value(in);
    let light = fs_glass_light_value(in);
    let pixel = vec2<i32>(in.position.xy);
    let z = in.position.z;
    if peel_first == 0u && z <= textureLoad(peel_previous, pixel, {sample}) {
        discard;
    }
    // Store the same depth the next peel compares, including at MSAA edges.
    return PeelLayer(light, vec4<f32>(tint.rgb, 1.0 - light.a), z);
}
