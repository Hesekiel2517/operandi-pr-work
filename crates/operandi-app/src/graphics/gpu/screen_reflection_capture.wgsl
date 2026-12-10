@group(0) @binding(0) var scene_color: {color};
@group(0) @binding(1) var scene_depth: {depth};

@group(0) @binding(2) var<storage, read_write> snapshot: array<vec2<u32>>;

@compute @workgroup_size({tile}, {tile})
fn capture(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(scene_depth);
    if any(id.xy >= size) { return; }
    if all(id.xy == vec2<u32>(0u)) { snapshot[0] = size; }
    let pixel = vec2<i32>(id.xy);
    var nearest = 1.0;
    var chosen = 0;
    for (var sample = 0; sample < {samples}; sample++) {
        let depth = textureLoad(scene_depth, pixel, sample);
        if depth < nearest {
            nearest = depth;
            chosen = sample;
        }
    }
    // Keep the color and depth from the same sample at silhouettes.
    let color = textureLoad(scene_color, pixel, chosen);
    snapshot[1u + id.y * size.x + id.x] = vec2<u32>(pack4x8unorm(color), bitcast<u32>(nearest));
}
