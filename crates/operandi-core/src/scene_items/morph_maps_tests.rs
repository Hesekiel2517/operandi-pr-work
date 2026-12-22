use super::*;

/// Two points; an absolute morph moves point 1 and leaves point 0 unset.
fn two_points() -> Mesh {
    let mut m = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X],
        ..Mesh::default()
    };
    new_morph(&mut m, "A", MorphKind::Absolute).unwrap();
    m.attributes
        .relative_morphs
        .get_mut("A")
        .unwrap()
        .remove(&0);
    write_points(&mut m, "A", &[(1, DVec3::new(1., 2., 0.))]);
    m
}

#[test]
fn absolute_offsets_are_value_minus_base() {
    let m = two_points();
    let o = offsets(&m, "A").unwrap();
    assert_eq!(o.get(&1), Some(&DVec3::new(0., 2., 0.)));
    assert_eq!(o.get(&0), None);
    assert!(offsets(&m, "missing").is_none());
}

#[test]
fn unset_point_reads_as_base() {
    let m = two_points();
    assert_eq!(morphed_point(&m, "A", 0), DVec3::ZERO);
    assert_eq!(morphed_points(&m, "A").unwrap()[1], DVec3::new(1., 2., 0.));
}
