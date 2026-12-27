## Build log

- `materialx/baked.rs` `bake`: a tree surface with Gabor Noise, Occlusion
  (all but Reflection) and Stitch Holes replaced by pictures, so the standard
  MaterialX form can carry them. Pictures are named by a hash of what is in
  them and reused. Occlusion follows Cycles' `svm_ao`; Gabor Noise follows
  `Pattern::value`, not Cycles' Gabor Texture. Nothing calls it yet.
- `tree_standard.rs`: a picture whose Colorspace is Linear or Raw is no
  longer marked sRGB on a colour input, as Cycles reads it.
  Tests: `materialx::baked`. Not compared with a Cycles render.
