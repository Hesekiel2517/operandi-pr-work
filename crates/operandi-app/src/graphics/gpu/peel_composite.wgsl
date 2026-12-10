@group(0) @binding(0) var front_light: {color};
@group(0) @binding(1) var front_transmission: {color};
@group(0) @binding(2) var layer_light: {color};
@group(0) @binding(3) var layer_transmission: {color};

@vertex fn fullscreen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let xy = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 4.0 - 1.0;
    return vec4<f32>(xy, 0.0, 1.0);
}

struct Accumulation {
    @location(0) light: vec4<f32>,
    @location(1) transmission: vec4<f32>,
}

@fragment fn accumulate(@builtin(position) position: vec4<f32> {sample_arg}) -> Accumulation {
    let pixel = vec2<i32>(position.xy);
    let front = textureLoad(front_light, pixel, {sample});
    let through = textureLoad(front_transmission, pixel, {sample});
    let light = textureLoad(layer_light, pixel, {sample});
    let transmission = textureLoad(layer_transmission, pixel, {sample});
    return Accumulation(front + through * light, through * transmission);
}

@fragment fn tint(@builtin(position) position: vec4<f32> {sample_arg}) -> @location(0) vec4<f32> {
    return textureLoad(front_transmission, vec2<i32>(position.xy), {sample});
}

@fragment fn light(@builtin(position) position: vec4<f32> {sample_arg}) -> @location(0) vec4<f32> {
    return textureLoad(front_light, vec2<i32>(position.xy), {sample});
}


// A peel starts from the opaque depth at each sample. Hardware depth testing
// can then keep the nearest remaining transparent surface using a single
// additional sampled texture in the mesh pipeline.
@group(0) @binding(0) var opaque_depth: {depth};

@fragment fn seed_depth(@builtin(position) position: vec4<f32> {sample_arg}) -> @builtin(frag_depth) f32 {
    return textureLoad(opaque_depth, vec2<i32>(position.xy), {sample});
}
