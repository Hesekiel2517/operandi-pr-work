# LWO3 import checks

Use a generated LWO3 object with a disconnected red Standard node, a connected grey Principled BSDF and a Scalar wired to Roughness.

1. Open the object. Verify the grey material in the Shader Tree and check its smoothing and vertex normal map.
2. Compare copies with node evaluation on and off. The first uses the constant Scalar, the second the stored roughness. Change roughness in the Shader Tree and check the viewport follows it (UIC-244).
3. Save an .opscene copy and reopen. Check the edit and the material group’s LWO3 source tags survive.
4. Import into a second scene. Check selection, undo and redo. Cancel a file choice and check a damaged file leaves the scene unchanged.
5. Open an LWS scene referring to the same object. Check the same surface and UV seams. Export LWO2 to a new name and check the original is untouched.
