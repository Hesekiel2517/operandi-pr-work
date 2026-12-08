//! Cycles tells the Render window which tile it is rendering when a big
//! picture is split into tiles (`OcControl.on_tile`, OC_ABI_VERSION 30);
//! a picture that fits one tile reports none.
use super::*;
use operandi_core::Mesh;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Bigger than one of Cycles' automatic tiles (2048 × 2048 px), so it
/// renders in tiles.
const WIDE: u32 = 2600;
const TALL: u32 = 2100;
/// Cycles' automatic tile size.
const TILE: u32 = 2048;

fn box_meshes() -> Vec<RenderMesh> {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    scene_meshes(&scene).unwrap()
}

/// Renders `width` × `height` and returns every tile seen while it ran.
fn tiles_seen(width: u32, height: u32) -> Vec<[u32; 4]> {
    let view = View::perspective(DVec3::new(0., 0., 5.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let mut settings = Settings::studio(width, height, view);
    settings.samples = 2;
    settings.gpu = false;
    settings.denoise = false;
    let control = Arc::new(RenderControl::default());
    let done = Arc::new(AtomicBool::new(false));
    let watcher = {
        let (control, done) = (control.clone(), done.clone());
        std::thread::spawn(move || {
            let mut seen = Vec::new();
            while !done.load(Ordering::Acquire) {
                for t in control.tiles() {
                    if !seen.contains(&t) {
                        seen.push(t);
                    }
                }
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            seen
        })
    };
    let image = render_live(&box_meshes(), &settings, None, &control).unwrap();
    // The whole picture arrives, tiled or not (main had no picture at
    // all over 2048 x 2048 before the tile file was read back).
    assert_eq!((image.width, image.height), (width, height));
    done.store(true, Ordering::Release);
    assert!(control.tiles().is_empty(), "no tile once the render ends");
    watcher.join().unwrap()
}

#[test]
fn a_picture_wider_than_a_tile_reports_its_tiles() {
    let seen = tiles_seen(WIDE, TALL);
    assert!(!seen.is_empty(), "Cycles rendered in tiles");
    for [x, y, w, h] in seen {
        assert!(
            w <= TILE && h <= TILE && x + w <= WIDE && y + h <= TALL,
            "{x},{y},{w},{h}"
        );
    }
}

#[test]
fn a_picture_in_one_tile_reports_none() {
    assert!(tiles_seen(256, 64).is_empty());
}
