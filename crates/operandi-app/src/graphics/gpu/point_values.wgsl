// Values per point (point_values.rs): layer 0 by point number, layer 1 by
// polygon number.
@group(2) @binding({binding}) var op_point_values: texture_2d_array<f32>;
struct OpTints { w: vec4<f32>, d: vec4<f32> };
// A corner whose second tint's alpha is 1 (a point) or 2 (a polygon) brings
// that number in its first tint's four bytes (gpu_scene.rs `Tint::of_point`).
fn op_point_tint(tw: vec4<f32>, td: vec4<f32>) -> OpTints {
  let kind = u32(round(td.a * 255.0));
  if (kind == 0u || kind > {polygon}) { return OpTints(tw, td); }
  let b = vec4<u32>(round(tw * 255.0));
  let number = b.x | (b.y << 8u) | (b.z << 16u) | (b.w << 24u);
  let size = textureDimensions(op_point_values);
  let at = vec2<u32>(number % size.x, number / size.x);
  var value = {none} / 255.0;
  // Not `textureNumLayers`: on DirectX 12 wgpu gives the number of mip levels
  // for it (naga 27), so the polygons' layer always looked missing.
  if (at.y < size.y) {
    value = textureLoad(op_point_values, at, kind - 1u, 0).r;
  }
  // As `Tint::falloff` spells a falloff's weight.
  return OpTints(vec4<f32>(value, 1.0, 0.0, 1.0), vec4<f32>(td.rgb, 0.0));
}
