//! `Tool::ALL` must list every built-in tool exactly once. The match below has no
//! wildcard, so adding a `Tool` variant breaks the build until it is listed.
use operandi_core::Tool;

fn position(tool: Tool) -> usize {
    match tool {
        Tool::Box => 0,
        Tool::Sphere => 1,
        Tool::Cylinder => 2,
        Tool::Bevel => 3,
        Tool::TwistBevel => 4,
        Tool::Chamfer => 5,
        Tool::PolyHaul => 6,
        Tool::SketchExtrude => 7,
        Tool::Extrude => 8,
        Tool::SmoothShift => 9,
        Tool::Thicken => 10,
        Tool::Transform => 11,
        Tool::Move => 12,
        Tool::Rotate => 13,
        Tool::Scale => 14,
        Tool::EdgeExtend => 15,
        Tool::EdgeExtrude => 16,
        Tool::EdgeSlide => 17,
        Tool::EdgeCrease => 18,
        Tool::EdgeBevel => 19,
        Tool::EdgeChamfer => 20,
        Tool::EdgeRelax => 21,
        Tool::VertexCreate => 22,
        Tool::VertexBevel => 23,
        Tool::VertexExtrude => 24,
        Tool::VertexMerge => 25,
        Tool::VertexTear => 26,
        Tool::VertexSlide => 27,
        Tool::Tweak => 28,
        Tool::Push => 29,
        Tool::Smooth => 30,
        Tool::Jitter => 31,
        Tool::Quantize => 32,
        Tool::RadialAlign => 33,
        Tool::LinearAlign => 34,
        Tool::Bend => 35,
        Tool::BendBox => 36,
        Tool::LoopSlice => 37,
        Tool::EdgeSlice => 38,
        Tool::PolygonSlice => 39,
        Tool::Inset => 40,
        Tool::Shift => 41,
        Tool::SmartInset => 42,
        Tool::CurveSlice => 43,
        Tool::PenSlice => 44,
        Tool::PrimitiveSlice => 45,
        Tool::AxisSlice => 46,
        Tool::Contour => 47,
        Tool::Mirror => 48,
        Tool::Lathe => 49,
        Tool::Clone => 50,
        Tool::Array => 51,
        Tool::RadialArray => 52,
        Tool::CurveExtrude => 53,
        Tool::CurveClone => 54,
        Tool::ScatterClone => 55,
        Tool::Symmetrize => 56,
        Tool::UvProject => 58,
        Tool::UvViewProject => 59,
        Tool::UvUnwrap => 60,
        Tool::UvRelax => 61,
        Tool::UvPelt => 62,
        Tool::UvPeeler => 63,
        Tool::UvBoxTransform => 64,
        Tool::SymmetryTool => 57,
        Tool::VertexColor => 65,
        // Tools of the kits that are on are registered, never listed.
        Tool::Kit(_) => unreachable!(),
    }
}

#[test]
fn all_lists_every_tool() {
    for (index, &tool) in Tool::ALL.iter().enumerate() {
        assert_eq!(position(tool), index, "{}", tool.label());
    }
}
