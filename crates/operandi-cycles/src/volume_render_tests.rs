//! Smoke and fire in Cycles (volumes.rs): a ball of smoke darkens what is
//! behind it, a hot or burning ball glows, and a ball read from a .vdb file
//! renders like the same voxels handed over in memory.
#![cfg_attr(not(feature = "cycles"), allow(dead_code))]
use super::volumes::{RenderVolume, VolumeGrids, VolumeLook};
use super::*;
use std::sync::Arc;

const N: u32 = 24;

/// A ball of `value` filling an N³ box 1 m wide around the origin (soft
/// edge), zero outside.
fn ball(value: f32) -> Vec<f32> {
    let n = N as usize;
    let mut v = vec![0.0; n * n * n];
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let p = [x, y, z].map(|c| (c as f32 + 0.5) / N as f32 - 0.5);
                let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                let w = ((0.45 - r) / 0.05).clamp(0.0, 1.0);
                v[x + n * (y + n * z)] = value * w;
            }
        }
    }
    v
}

fn identity() -> [f32; 12] {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]
}

fn dense(density: f32, temperature: f32, flame: f32) -> VolumeGrids {
    let grid = |v: f32| Arc::new(if v > 0.0 { ball(v) } else { Vec::new() });
    VolumeGrids::Dense {
        dims: [N; 3],
        origin: [-0.5; 3],
        voxel_size: 1.0 / N as f32,
        density: grid(density),
        temperature: grid(temperature),
        flame: grid(flame),
    }
}

fn volume(grids: VolumeGrids, look: VolumeLook) -> RenderVolume {
    RenderVolume {
        grids,
        cutoff: 1.0e-4,
        transform: identity(),
        look,
        name: "Smoke".into(),
    }
}

/// A white wall behind the origin, seen straight on, lit by the studio sun.
fn wall() -> Vec<RenderMesh> {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.mesh = operandi_core::mesh::Mesh::box_mesh(DVec3::ZERO, DVec3::new(6.0, 6.0, 0.1), 1)
        .unwrap()
        .into();
    item.transform.translation = DVec3::new(0.0, 0.0, -1.5);
    scene_meshes(&scene).unwrap()
}

fn settings(volumes: Vec<RenderVolume>) -> Settings {
    let eye = DVec3::new(0.0, 0.0, 4.0);
    let mut s = Settings::studio(
        32,
        32,
        View::perspective(eye, DVec3::X, DVec3::Y, DVec3::NEG_Z, 0.2),
    );
    s.samples = 16;
    s.gpu = false;
    s.denoise = false;
    s.threads = 2;
    s.volumes = volumes;
    s
}

/// Mean RGB of the picture's middle 8 x 8 pixels.
fn middle(image: &Image) -> [f32; 3] {
    let w = image.width as usize;
    let mut sum = [0.0; 3];
    for y in 12..20 {
        for x in 12..20 {
            let i = (y * w + x) * 4;
            for (c, s) in sum.iter_mut().enumerate() {
                *s += image.rgba[i + c];
            }
        }
    }
    sum.map(|v| v / 64.0)
}

/// True (and says so) when the library renders without volumes: built
/// without OpenVDB and NanoVDB. An out-of-date library fails the test.
#[cfg(feature = "cycles")]
fn no_volumes() -> bool {
    super::ffi::check_abi().unwrap();
    let none = !volumes_supported();
    if none {
        eprintln!("skipped: this Cycles library has no OpenVDB/NanoVDB");
    }
    none
}

fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

#[cfg(feature = "cycles")]
#[test]
fn smoke_darkens_the_wall_behind_it() {
    if no_volumes() {
        return;
    }
    let meshes = wall();
    let clear = middle(&render(&meshes, &settings(Vec::new())).unwrap());
    let look = VolumeLook {
        density: 20.0,
        color: [0.2, 0.2, 0.2],
        ..VolumeLook::default()
    };
    let smoky =
        middle(&render(&meshes, &settings(vec![volume(dense(1.0, 0.0, 0.0), look)])).unwrap());
    assert!(
        luminance(smoky) < 0.5 * luminance(clear),
        "smoke {smoky:?} vs clear {clear:?}"
    );
}

#[cfg(feature = "cycles")]
#[test]
fn heat_and_flame_glow() {
    if no_volumes() {
        return;
    }
    // Nothing else in the scene: only the volume can light the picture.
    let mut s = settings(Vec::new());
    s.sun_strength = 0.0;
    s.world.clear();
    let dark = middle(&render(&[], &s).unwrap());
    let hot = VolumeLook {
        density: 2.0,
        blackbody_intensity: 1.0,
        ..VolumeLook::default()
    };
    s.volumes = vec![volume(dense(1.0, 1500.0, 0.0), hot)];
    let glow = middle(&render(&[], &s).unwrap());
    assert!(
        luminance(glow) > luminance(dark) + 0.01,
        "heat {glow:?} vs {dark:?}"
    );
    // Blackbody at ~1800 K is red over blue.
    assert!(glow[0] > glow[2], "{glow:?}");
    let burning = VolumeLook {
        density: 2.0,
        flame_strength: 5.0,
        flame_color: [1.0, 0.5, 0.1],
        ..VolumeLook::default()
    };
    s.volumes = vec![volume(dense(1.0, 0.0, 1.0), burning)];
    let flame = middle(&render(&[], &s).unwrap());
    assert!(luminance(flame) > luminance(dark) + 0.05, "flame {flame:?}");
    assert!(flame[0] > flame[1] && flame[1] > flame[2], "{flame:?}");
    // The viewport's fire: the temperature grid through a hot range.
    let fire = VolumeLook {
        density: 2.0,
        fire: super::volumes::Fire {
            strength: 4.0,
            low: 100.0,
            high: 1000.0,
            color: [1.0, 0.45, 0.12],
            blackbody: 1.0,
        },
        ..VolumeLook::default()
    };
    s.volumes = vec![volume(dense(1.0, 800.0, 0.0), fire)];
    let warm = middle(&render(&[], &s).unwrap());
    s.volumes = vec![volume(dense(1.0, 50.0, 0.0), fire)];
    let cold = middle(&render(&[], &s).unwrap());
    assert!(luminance(warm) > luminance(dark) + 0.05, "fire {warm:?}");
    assert!(
        luminance(cold) < luminance(dark) + 0.01,
        "below the range {cold:?}"
    );
    // Half flat colour, half blackbody: Cycles keeps the blend node, which
    // once crashed its volume optimiser.
    let half = VolumeLook {
        fire: super::volumes::Fire {
            blackbody: 0.5,
            ..fire.fire
        },
        ..fire
    };
    s.volumes = vec![volume(dense(1.0, 800.0, 0.0), half)];
    let blend = middle(&render(&[], &s).unwrap());
    assert!(
        luminance(blend) > luminance(dark) + 0.05,
        "half blackbody {blend:?}"
    );
}

/// Mean RGB of a 6 x 8 patch of the picture's middle rows, from column `x`.
fn patch(image: &Image, x: usize) -> [f32; 3] {
    let w = image.width as usize;
    let mut sum = [0.0; 3];
    for y in 12..20 {
        for x in x..x + 6 {
            let i = (y * w + x) * 4;
            for (c, s) in sum.iter_mut().enumerate() {
                *s += image.rgba[i + c];
            }
        }
    }
    sum.map(|v| v / 48.0)
}

/// 1 in the voxels left of the middle (x < 0), 0 elsewhere: x is the
/// fastest index in memory, so a mix-up of axes moves it.
fn left_half() -> Vec<f32> {
    let n = N as usize;
    let mut v = vec![0.0; n * n * n];
    for z in 0..n {
        for y in 0..n {
            for x in 0..n / 2 {
                v[x + n * (y + n * z)] = 1.0;
            }
        }
    }
    v
}

/// The N³ box around the origin with `density` and no heat or flame.
fn smoke_only(density: Vec<f32>) -> VolumeGrids {
    VolumeGrids::Dense {
        dims: [N; 3],
        origin: [-0.5; 3],
        voxel_size: 1.0 / N as f32,
        density: Arc::new(density),
        temperature: Arc::new(Vec::new()),
        flame: Arc::new(Vec::new()),
    }
}

#[cfg(feature = "cycles")]
#[test]
fn smoke_stays_where_its_voxels_are() {
    if no_volumes() {
        return;
    }
    // Seen from the front, the left of the wall is darker than the right.
    let grids = smoke_only(left_half());
    let look = VolumeLook {
        density: 4.0,
        ..VolumeLook::default()
    };
    let s = settings(vec![volume(grids, look)]);
    let image = render(&wall(), &s).unwrap();
    let (dark, light) = (patch(&image, 8), patch(&image, 18));
    assert!(
        luminance(dark) + 0.05 < luminance(light),
        "left {dark:?} vs right {light:?}"
    );
}

#[cfg(feature = "cycles")]
#[test]
fn a_vdb_file_renders_like_the_same_voxels_in_memory() {
    if no_volumes() {
        return;
    }
    use operandi_core::vdb_write::{DenseGrid, write_vdb};
    // Lopsided on purpose: both paths must agree on which axis is which.
    let density = left_half();
    let dir = std::env::temp_dir().join(format!("operandi-volume-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ball.vdb");
    let grids = [DenseGrid {
        name: "density",
        dims: [N; 3],
        values: &density,
        background: 0.0,
    }];
    write_vdb(
        &path,
        DVec3::splat(-0.5),
        1.0 / f64::from(N),
        &grids,
        1.0e-4,
    )
    .unwrap();
    let look = VolumeLook {
        density: 20.0,
        color: [0.2, 0.2, 0.2],
        ..VolumeLook::default()
    };
    let meshes = wall();
    let memory = render(
        &meshes,
        &settings(vec![volume(smoke_only(density.clone()), look)]),
    )
    .unwrap();
    let file = VolumeGrids::File {
        path: path.to_string_lossy().into_owned(),
        density: "density".into(),
        temperature: String::new(),
        flame: String::new(),
    };
    let read = render(&meshes, &settings(vec![volume(file, look)])).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    for x in [8, 18] {
        let (a, b) = (patch(&memory, x), patch(&read, x));
        assert!(
            (luminance(a) - luminance(b)).abs() < 0.02,
            "column {x}: memory {a:?} vs file {b:?}"
        );
    }
}

fn fixture(name: &str) -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/volumes")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// A shown VDB Volume renders from its file with the grids, placement and
/// density the viewport uses; a hidden one and one without a file don't,
/// and one that can't be read is named.
#[test]
fn scene_volumes_follow_the_viewport() {
    use operandi_core::volume::Volume;
    let mut scene = Scene::default();
    let shown = Volume {
        file: fixture("sphere.vdb"),
        density: 2.0,
        unit_scale: 0.5,
        emission: 3.0,
        ..Volume::default()
    };
    let id = scene.add_volume(shown.clone()).unwrap();
    scene.item_mut(id).unwrap().transform.translation = DVec3::new(1.0, 2.0, 3.0);
    let hidden = scene.add_volume(shown.clone()).unwrap();
    scene.item_mut(hidden).unwrap().visible = false;
    scene
        .add_volume(Volume {
            file: String::new(),
            ..Volume::default()
        })
        .unwrap();
    let broken = scene
        .add_volume(Volume {
            file: fixture("no-such-file.vdb"),
            ..Volume::default()
        })
        .unwrap();
    let (volumes, failed) = super::volumes::scene_volumes(&scene);
    assert_eq!(volumes.len(), 1, "{volumes:?}");
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].starts_with(&scene.item(broken).unwrap().name));
    let v = &volumes[0];
    assert_eq!(v.name, scene.item(id).unwrap().name);
    let VolumeGrids::File {
        path,
        density,
        temperature,
        flame,
    } = &v.grids
    else {
        panic!("{:?}", v.grids);
    };
    assert_eq!(path, &fixture("sphere.vdb"));
    assert_eq!(
        (density.as_str(), temperature.as_str()),
        ("density", "temperature")
    );
    assert!(flame.is_empty());
    // The item's move and Unit Scale: row-major, translation last per row.
    assert_eq!([v.transform[0], v.transform[5], v.transform[10]], [0.5; 3]);
    assert_eq!(
        [v.transform[3], v.transform[7], v.transform[11]],
        [1.0, 2.0, 3.0]
    );
    // The fixture's voxels are 0.1 wide: 2 * 4 / 0.1 per unit of density.
    assert!((v.look.density - 80.0).abs() < 1e-3, "{}", v.look.density);
    assert!(v.look.fire.strength > 0.0 && v.look.fire.high > v.look.fire.low);
}
