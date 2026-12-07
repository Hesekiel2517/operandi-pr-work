use super::*;

// Keep the original implementation as the reference for the split.
fn project_form_before(app: &Operandi, p: &Parameters, f: &mut Form) {
    let o = &p.uv_project;
    let kinds: Vec<(ProjectionKind, &str)> = ProjectionKind::ALL
        .iter()
        .map(|&k| (k, k.label()))
        .collect();
    f.field(map_field(
        app,
        "uvmap",
        |p| p.uv_project.uv_map.clone(),
        |p, m| p.uv_project.uv_map = m,
    ))
    .field(
        pick(
            "proj",
            "Projection Type",
            &kinds,
            |p| p.uv_project.kind,
            |p, k| p.uv_project.kind = k,
        )
        .tip("Planar, Cylindrical, Spherical, Barycentric or Cubic"),
    )
    .field(
        pick(
            "axis",
            "Axis",
            &AXES,
            |p| p.uv_project.axis,
            |p, a| p.uv_project.axis = a,
        )
        .enabled_if(o.kind.uses_axis(), "Barycentric has no direction"),
    )
    .field(
        pick(
            "mode",
            "Settings",
            &[(false, "Automatic"), (true, "Manual")],
            |p| p.uv_project.manual,
            |p, m| p.uv_project.manual = m,
        )
        .enabled_if(o.kind.uses_frame(), "Barycentric has no shape to size")
        .tip("Automatic fits the selection; Manual uses Size, Center and Rotation"),
    );
    let manual = o.manual && o.kind.uses_frame();
    let why = "Settings: Manual sizes the shape by hand";
    for (key, label, get, set) in [
        (
            "size",
            "Size",
            (|p: &Parameters| p.uv_project.size) as fn(&Parameters) -> glam::DVec3,
            (|p: &mut Parameters, a: usize, v: f64| p.uv_project.size[a] = v.max(1e-6))
                as fn(&mut Parameters, usize, f64),
        ),
        (
            "cen",
            "Center",
            |p: &Parameters| p.uv_project.center,
            |p: &mut Parameters, a: usize, v: f64| p.uv_project.center[a] = v,
        ),
    ] {
        let fields = tf::vector(key, label, Unit::Distance, get, move |p, a, v| {
            set(p, a, v);
            Ok(())
        });
        f.fields_from(
            fields
                .into_iter()
                .map(|x| x.enabled_if(manual, why))
                .collect(),
        );
    }
    let fields = tf::vector(
        "rot",
        "Rotation",
        Unit::Angle,
        |p: &Parameters| p.uv_project.rotation,
        |p, a, v| {
            p.uv_project.rotation[a] = v;
            Ok(())
        },
    );
    f.fields_from(
        fields
            .into_iter()
            .map(|x| x.enabled_if(manual, why))
            .collect(),
    );
    f.field(
        tf::number(
            "seam",
            "Seam Angle",
            Unit::Angle,
            |p: &Parameters| p.uv_project.seam_angle,
            |p, v| {
                p.uv_project.seam_angle = v;
                Ok(())
            },
        )
        .enabled_if(
            o.kind.uses_seam(),
            "Only Cylindrical and Spherical wrap round",
        ),
    );
    // Atlas types (UVT §2.3).
    let atlas = o.kind.is_atlas();
    let atlas2 = o.kind == ProjectionKind::Atlas2;
    let why = "Only the Atlas types make charts";
    f.field(
        plain(
            "gaps",
            "Relative Gap Size",
            |p| p.uv_project.atlas.relative_gap,
            |p, v| p.uv_project.atlas.relative_gap = if v.is_finite() { v.max(0.) } else { 0. },
        )
        .enabled_if(atlas, why),
    )
    .field(
        check(
            "matr",
            "Segment by Material",
            |p| p.uv_project.atlas.segment_by_material,
            |p, on| p.uv_project.atlas.segment_by_material = on,
        )
        .enabled_if(atlas, why),
    )
    .field(
        check(
            "part",
            "Segment by Part",
            |p| p.uv_project.atlas.segment_by_part,
            |p, on| p.uv_project.atlas.segment_by_part = on,
        )
        .enabled_if(atlas, why),
    )
    .field(
        check(
            "orient",
            "Orientation",
            |p| p.uv_project.atlas.orientation || p.uv_project.kind == ProjectionKind::Atlas2,
            |p, on| p.uv_project.atlas.orientation = on,
        )
        .enabled_if(
            o.kind == ProjectionKind::Atlas,
            "Always on for Atlas 2; only the Atlas types make charts",
        )
        .tip("Turn each chart so up in the model runs up V"),
    )
    .field(
        whole(
            "segments",
            "Segments",
            (1., 10_000.),
            "Segments must be a whole number of one or more",
            |p| p.uv_project.atlas.segments as f64,
            |p, n| p.uv_project.atlas.segments = n.max(1),
        )
        .enabled_if(atlas2, "Atlas 2 only: roughly how many charts"),
    )
    .field(
        whole(
            "iterations",
            "Iterations",
            (1., 1000.),
            "Iterations must be a whole number of one or more",
            |p| p.uv_project.atlas.iterations as f64,
            |p, n| p.uv_project.atlas.iterations = n.max(1),
        )
        .enabled_if(atlas2, "Atlas 2 only: more gives less stretch and more charts"),
    )
    .note("Projects the selected polygons (all visible ones with none selected) straight away; changing a field projects again. Drop the tool to keep it.");
}

fn value(field: &tf::Field<Parameters>, p: &Parameters) -> crate::form::Value {
    use crate::form::Value;

    match &field.bind {
        tf::Bind::Number { get, .. } => Value::Number(get(p)),
        tf::Bind::Check { get, .. } => Value::Bool(get(p)),
        tf::Bind::Choice { get, .. } => Value::Choice(get(p)),
        _ => panic!("Unexpected Project binding for {}", field.row.key),
    }
}

#[test]
fn project_form_rows_match_original() {
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    for kind in ProjectionKind::ALL {
        for manual in [false, true] {
            for orientation in [false, true] {
                let mut p = Parameters::default();
                let o = &mut p.uv_project;
                o.kind = kind;
                o.manual = manual;
                o.axis = Axis3::Z;
                o.size = DVec3::new(2., 3., 4.);
                o.center = DVec3::new(5., 6., 7.);
                o.rotation = DVec3::new(15., 30., 45.);
                o.seam_angle = 60.;
                o.atlas.relative_gap = 0.125;
                o.atlas.segment_by_material = true;
                o.atlas.segment_by_part = false;
                o.atlas.orientation = orientation;
                o.atlas.segments = 3;
                o.atlas.iterations = 2;

                let mut before = Form::new();
                let mut after = Form::new();
                project_form_before(&app, &p, &mut before);
                project_form(&app, &p, &mut after);
                assert_eq!(after.items.len(), before.items.len(), "{kind:?}");
                for (actual, expected) in after.items.iter().zip(&before.items) {
                    match (actual, expected) {
                        (tf::Item::Field(a), tf::Item::Field(b)) => {
                            assert_eq!(a.row, b.row, "{kind:?}, manual={manual}");
                            assert_eq!(a.disabled_tip, b.disabled_tip, "{}", a.row.key);
                            assert_eq!(a.link_axis, b.link_axis, "{}", a.row.key);
                            assert_eq!(a.suffix, b.suffix, "{}", a.row.key);
                            assert_eq!(value(a, &p), value(b, &p), "{}", a.row.key);
                        }
                        (tf::Item::Note(a), tf::Item::Note(b)) => assert_eq!(a, b),
                        _ => panic!("Unexpected Project form item for {kind:?}"),
                    }
                }
            }
        }
    }
}
