# Falloffs on vertex map and UV steps

Built 2026-12-31 from MAP-FALLOFFS.md v1 (MFO-xx, #3074). Left out or ours:

- **MFO-Q01 (open).** Set RGB, RGBA with Additive on and Alpha Uses Falloff
  off: measured with an alpha of 1 only. Ours adds the alpha, as before.
- **MFO-Q02 (not built).** Set RGB's Weight Method Gradient (MFO-22) and
  Force Discontinuous (MFO-23): both are kept in files and hidden.
- **MFO-Q03 (not built).** Set Vertex Normals' method Falloff (MFO-41,
  MFO-42): its Method setting isn't built, and whether polygon size or corner
  angle counts is open.
- **MFO-Q04 (open, ours).** UV Relax in Spring mode blends at the end like
  the other modes; the reference's own rule isn't known (MFO-51).
- **MFO-Q05 (ours).** UV Unwrap and Relax: the falloff weighs the relax
  part. In the reference it switches that part off, which looks like a
  fault (MFO-53).
- Not measured: a Weight Container as the map type.
