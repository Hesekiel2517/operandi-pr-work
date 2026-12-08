use super::*;
use crate::gpu::ViewportGpu;

// Isolate geometry traffic from texture allocations and rendering. On a card
// also sample the driver immediately after submission and after completion.
fn frame(
    cache: &mut Resident,
    scene: &Scene,
    gpu: Option<&mut ViewportGpu>,
) -> (Vec<u64>, Option<u64>) {
    let meshes = || scene.items.iter().filter(|i| i.is_mesh());
    cache.begin_items(
        meshes().map(|i| (i.id, i.mesh.cache_id(), i.id)),
        std::iter::empty(),
        false,
    );
    cache.sync_materials(scene, false);
    cache.carry_looks_of(meshes());
    let items: Vec<_> = meshes()
        .map(|item| {
            let (geometry, generation, patch, matrix) =
                cache.item_placed(item, DMat4::IDENTITY, None, None, &scene.smoothing, false);
            (
                item.id,
                generation,
                geometry,
                patch,
                crate::gpu::LookGroup::Inactive,
                matrix,
            )
        })
        .collect();
    let generations = items.iter().map(|(_, g, ..)| *g).collect();
    let Some(gpu) = gpu else {
        return (generations, None);
    };
    let before = gpu.uploaded_bytes();
    gpu.upload(&items);
    let submitted = crate::gpu_memory::sample(&gpu.state);
    gpu.state
        .device
        .poll(egui_wgpu::wgpu::PollType::wait_indefinitely())
        .unwrap();
    let settled = crate::gpu_memory::sample(&gpu.state);
    let sent = gpu.uploaded_bytes() - before;
    println!(
        "geometry uploaded {sent} B, held {} B, driver after submit {submitted:?}, after completion {settled:?}",
        gpu.held_bytes()
    );
    (generations, Some(sent))
}

fn load_opaque_presets(scene: Scene, mut gpu: Option<ViewportGpu>) {
    use operandi_core::preset::PresetSource;
    let mut cache = Resident::default();
    let target = scene.items[0].id;
    let id = scene.shader_tree.material_for_tag("Paint").unwrap();
    let mut source = Scene {
        shader_tree: scene.shader_tree.clone(),
        ..Default::default()
    };
    let mut editor = Editor {
        scene,
        ..Default::default()
    };
    let (before, _) = frame(&mut cache, &editor.scene, gpu.as_mut());
    for roughness in [0.2, 0.7, 0.3] {
        let mut node = source.shader_tree.get(id).unwrap().clone();
        let NodeKind::Material(material) = &mut node.kind else {
            unreachable!()
        };
        material.roughness = roughness;
        material.specular_amount = 0.8;
        source.shader_tree.replace(node).unwrap();
        let preset = PresetSource::Material(id).build(&source).unwrap().preset;
        let previous = cache.gpu_materials().unwrap();
        editor
            .dispatch(Command::ApplyMaterialPreset {
                preset: Box::new(preset),
                item: target,
                faces: vec![0],
            })
            .unwrap();
        let (current, sent) = frame(&mut cache, &editor.scene, gpu.as_mut());
        assert_eq!(
            current, before,
            "a uniform finish edit preserves every mesh"
        );
        if let Some(sent) = sent {
            assert_eq!(sent, 0);
        }
        let next = cache.gpu_materials().unwrap();
        let roughness_row = |table: &GpuMaterials, tag: &str| {
            let slot = table.diffuse_slots[tag] as usize;
            let start = table.instances[slot][2] as usize;
            table.params[start + 1][0]
        };
        assert_ne!(
            roughness_row(&previous, "Paint"),
            roughness_row(&next, "Paint")
        );
        assert_eq!(
            roughness_row(&previous, "Other"),
            roughness_row(&next, "Other")
        );
    }
}

#[test]
fn opaque_preset_loads_change_material_rows_without_rebuilding_meshes() {
    load_opaque_presets(scene(&["Paint", "Other", "Paint"]), None);
}

#[test]
#[ignore = "generated many-part material-load probe; run with --ignored --nocapture"]
fn many_part_opaque_preset_loads() {
    let gpu = crate::performance_tests::headless_gpu().map(ViewportGpu::new);
    load_opaque_presets(many_parts(&["Paint", "Paint", "Other"]), gpu);
}

fn many_parts(tags: &[&str]) -> Scene {
    let tags: Vec<_> = tags.iter().copied().cycle().take(48).collect();
    let mut scene = scene(&tags);
    for (item, tag) in scene.items.iter_mut().zip(tags) {
        item.mesh = operandi_core::preset::matcap::sphere(64, 32, tag)
            .unwrap()
            .into();
    }
    scene
}

#[test]
#[ignore = "generated many-part texture preset probe; run with --ignored --nocapture"]
fn many_part_texture_preset_loads() {
    use operandi_core::preset::library::{ResolutionChoice, texture_sets};
    let dir = std::env::temp_dir().join(format!("operandi-budget-presets-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut editor = Editor {
        scene: many_parts(&["Paint", "Rubber", "Other"]),
        ..Default::default()
    };
    let mut cache = Resident::default();
    let mut gpu = crate::performance_tests::headless_gpu().map(ViewportGpu::new);
    let (mut prior, _) = frame(&mut cache, &editor.scene, gpu.as_mut());
    let parts = prior.len();
    for (n, target) in [0, 1, 0].into_iter().enumerate() {
        let path = dir.join(format!("finish{n}_color.png"));
        image::save_buffer(
            &path,
            &[64 + n as u8 * 40; 12],
            2,
            2,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
        let rough = dir.join(format!("finish{n}_rough.png"));
        std::fs::copy(&path, &rough).unwrap();
        let (preset, _) = texture_sets(&[&path, &rough])[0]
            .material_preset(ResolutionChoice::Highest, &|_| Some((2, 2)))
            .unwrap();
        editor
            .dispatch(Command::ApplyMaterialPreset {
                preset: Box::new(preset),
                item: editor.scene.items[target].id,
                faces: vec![0],
            })
            .unwrap();
        let (current, _) = frame(&mut cache, &editor.scene, gpu.as_mut());
        let changed = current.iter().zip(&prior).filter(|(a, b)| a != b).count();
        println!(
            "texture preset {}: {changed}/{parts} mesh generations replaced",
            n + 1
        );
        assert!(!cache.gpu_materials().unwrap().images.is_empty());
        prior = current;
    }
    std::fs::remove_dir_all(dir).unwrap();
}
