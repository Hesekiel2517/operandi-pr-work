//! Where pictures go in the stacks, and that the card holds the right
//! pixels there.
use super::*;

fn wanted(sizes: &[[u32; 2]]) -> Vec<Wanted> {
    (sizes.iter().enumerate())
        .map(|(k, &size)| Wanted {
            id: k as u64,
            key: 1000 + k as u64,
            size,
            painted: false,
            plain: false,
        })
        .collect()
}

/// What every plan must keep: no two pictures in one place, every place
/// inside its stack, no more than the card has room for.
fn checked(wanted: &[Wanted], room: &Room) -> Plan {
    let plan = Plan::new(wanted, room);
    assert!(plan.stacks.len() <= STACKS);
    let mut taken = HashMap::new();
    for w in wanted {
        let Some(&[stack, layer]) = plan.places.get(&w.id) else {
            continue;
        };
        assert!(layer < plan.stacks[stack as usize].layers);
        assert_eq!(*taken.entry([stack, layer]).or_insert(w.key), w.key);
    }
    for s in &plan.stacks {
        assert!(s.layers <= room.layers);
    }
    plan
}

fn bytes(plan: &Plan) -> u64 {
    let of = |s: &Stack| picture_bytes(s.size) * u64::from(s.layers);
    plan.stacks.iter().map(of).sum()
}

#[test]
fn hundreds_of_pictures_all_get_a_place() {
    let sizes = [[2048, 2048], [1024, 1024], [1024, 512], [256, 256]];
    for n in [65, 200, 500] {
        let list: Vec<_> = (0..n).map(|k| sizes[k % 4]).collect();
        let room = Room {
            budget: 16 << 30,
            ..Default::default()
        };
        let plan = checked(&wanted(&list), &room);
        assert_eq!(plan.places.len(), n);
        for (k, size) in list.iter().enumerate() {
            let stack = plan.places[&(k as u64)][0] as usize;
            assert_eq!(plan.stacks[stack].size, *size, "nothing is resized");
        }
    }
}

#[test]
fn pictures_shrink_only_when_they_would_not_fit() {
    let list = wanted(&[[4096, 4096]; 50]);
    let mut room = Room {
        budget: 16 << 30,
        ..Default::default()
    };
    assert!(
        checked(&list, &room)
            .stacks
            .iter()
            .all(|s| s.size == [4096; 2])
    );
    room.budget = 2 << 30;
    let plan = checked(&list, &room);
    assert_eq!(plan.places.len(), 50);
    assert!(plan.stacks.iter().all(|s| s.size == [2048; 2]));
    assert!(bytes(&plan) <= room.budget);
    // One being painted keeps its size.
    let mut list = list;
    list[7].painted = true;
    let plan = checked(&list, &room);
    let stack = plan.places[&7][0] as usize;
    assert_eq!(plan.stacks[stack].size, [4096; 2]);
}

#[test]
fn many_sizes_share_stacks() {
    for n in [13u32, 40, 300] {
        let list: Vec<_> = (0..n).map(|k| [100 + k * 7, 900 - k * 2]).collect();
        let plan = checked(&wanted(&list), &Room::default());
        assert_eq!(plan.places.len(), n as usize);
        let own: u64 = list.iter().map(|&s| picture_bytes(s)).sum();
        assert!(bytes(&plan) < own * 2, "{n}: {} of {own}", bytes(&plan));
    }
}

#[test]
fn images_reading_one_file_share_a_place() {
    let mut list = wanted(&[[64, 64]; 3]);
    list[2].key = list[0].key;
    let plan = checked(&list, &Room::default());
    assert_eq!(plan.places[&0], plan.places[&2]);
    assert_eq!(plan.stacks[0].layers, 2);
}

#[test]
fn a_wandering_budget_does_not_resize_pictures() {
    let limits = wgpu::Limits::default();
    let mut room = Room::new(&limits, Some(10 << 30));
    let first = room;
    room.follow(Room::new(&limits, Some(11 << 30)));
    assert_eq!(room, first);
    room.follow(Room::new(&limits, Some(5 << 30)));
    assert_eq!(room.budget, (5 << 30) / 5 * 2);
}

fn picture(size: [u32; 2], shade: u8) -> Arc<ImageData> {
    let pixel = |i: u32| [shade, (i % 251) as u8, (i / 7 % 256) as u8, 255];
    let rgba = (0..size[0] * size[1]).flat_map(pixel).collect();
    Arc::new(ImageData::new(size[0], size[1], rgba))
}

/// `images` in the places a plan gives them; those at `painted` painted.
fn placed(images: &[Arc<ImageData>], painted: &[usize]) -> GpuMaterials {
    let list: Vec<Wanted> = (images.iter().enumerate())
        .map(|(k, i)| Wanted {
            id: k as u64,
            key: i.key,
            size: [i.width, i.height],
            painted: painted.contains(&k),
            plain: false,
        })
        .collect();
    let plan = Plan::new(&list, &Room::default());
    let mut m = GpuMaterials::for_pictures();
    m.images = images.to_vec();
    m.places = list.iter().map(|w| plan.places[&w.id]).collect();
    m.painted = painted.iter().map(|&k| (k as u64, images[k].key)).collect();
    m.stacks = plan.stacks;
    m
}

/// Level `level` of the picture at `place`, read back from the card.
fn read(
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    stacks: &Stacks,
    [stack, layer]: [u32; 2],
    level: u32,
) -> Vec<u8> {
    let held = &stacks.held[stack as usize];
    let (w, h) = (
        (held.size[0] >> level).max(1),
        (held.size[1] >> level).max(1),
    );
    let row = (w * 4).next_multiple_of(256);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &held.texture,
            mip_level: level,
            origin: wgpu::Origin3d {
                x: 0,
                y: 0,
                z: layer,
            },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(h),
            },
        },
        extent(w, h, 1),
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let mapped = slice.get_mapped_range();
    let rows = mapped.chunks(row as usize);
    rows.flat_map(|r| r[..(w * 4) as usize].to_vec()).collect()
}

/// Every picture of `m` is in its place with all its levels.
fn holds(gpu: (&wgpu::Device, &wgpu::Queue), stacks: &Stacks, m: &GpuMaterials) {
    for (image, &place) in m.images.iter().zip(&m.places) {
        let Stack { size, plain, .. } = m.stacks[place[0] as usize];
        let levels = fitted([image.width, image.height], &image.rgba, size, plain);
        assert_eq!(levels.len() as u32, levels_of(size));
        for (k, level) in levels.iter().enumerate() {
            assert!(
                read(gpu, stacks, place, k as u32) == level.2,
                "{image:?} level {k}"
            );
        }
    }
}

/// Pictures come, go, change places and are painted on: the card holds the
/// right pixels each time, and one it has at the right size isn't sent
/// again.
#[test]
fn the_card_holds_every_picture_in_its_place() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device; skipped");
        return;
    };
    let gpu = (&state.device, &state.queue);
    let mut stacks = Stacks::new(gpu.0, gpu.1, false);
    let a: Vec<_> = (0..9)
        .map(|k| picture(if k % 3 == 0 { [32, 16] } else { [33, 20] }, k * 20))
        .collect();
    let m = placed(&a, &[]);
    stacks.sync(gpu.0, gpu.1, &m);
    holds(gpu, &stacks, &m);
    assert_eq!(stacks.uploads, 9);
    // Two gone from the middle, the order turned round, one new.
    let mut b: Vec<_> = a.iter().rev().cloned().collect();
    b.drain(3..5);
    b.push(picture([33, 20], 7));
    let m = placed(&b, &[7]);
    stacks.sync(gpu.0, gpu.1, &m);
    holds(gpu, &stacks, &m);
    assert_eq!(stacks.uploads, 10, "only the new one is sent");
    // A stroke on the new one, then it moves with its strokes.
    let stroke = [250, 1, 2, 255].repeat(6);
    let mut painted = (*b[7]).clone();
    for (row, y) in (18..20).enumerate() {
        let to = ((y * 33 + 30) * 4) as usize;
        painted.rgba[to..to + 12].copy_from_slice(&stroke[row * 12..(row + 1) * 12]);
    }
    assert!(stacks.patch(gpu.1, painted.key, (30, 18, 32, 19), &stroke));
    b[7] = Arc::new(painted);
    let m = placed(&b, &[7]);
    holds(gpu, &stacks, &m);
    b.swap(0, 7);
    let m = placed(&b, &[0]);
    stacks.sync(gpu.0, gpu.1, &m);
    holds(gpu, &stacks, &m);
    assert_eq!(stacks.uploads, 10);
    assert_eq!(stacks.painted_pixels(b[0].key), Some(&b[0].rgba[..]));
}

/// Fourteen sizes on twelve stacks: a painted picture sharing a stack of
/// another size still takes strokes.
#[test]
fn a_stretched_picture_takes_strokes() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device; skipped");
        return;
    };
    let gpu = (&state.device, &state.queue);
    let mut stacks = Stacks::new(gpu.0, gpu.1, false);
    let mut images: Vec<_> = (0..14)
        .map(|k| picture([16 + k, 40 - k], (k * 9) as u8))
        .collect();
    let all: Vec<usize> = (0..14).collect();
    let mut m = placed(&images, &all);
    stacks.sync(gpu.0, gpu.1, &m);
    holds(gpu, &stacks, &m);
    let k = (0..14)
        .find(|&k| m.stacks[m.places[k][0] as usize].size != [images[k].width, images[k].height])
        .expect("one is stretched");
    let mut painted = (*images[k]).clone();
    painted.rgba[..4].copy_from_slice(&[255, 0, 0, 255]);
    assert!(stacks.patch(gpu.1, painted.key, (0, 0, 0, 0), &[255, 0, 0, 255]));
    images[k] = Arc::new(painted);
    m.images = images;
    holds(gpu, &stacks, &m);
}

/// A picture read as a colour and as plain numbers is on the card twice,
/// each with its own mip levels, and a stroke reaches both.
#[test]
fn a_picture_read_both_ways_is_held_both_ways() {
    let mut list = wanted(&[[40, 24]; 3]);
    list[2] = Wanted {
        id: 2,
        plain: true,
        ..list[0]
    };
    let plan = checked_reads(&list);
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device; skipped");
        return;
    };
    let gpu = (&state.device, &state.queue);
    let mut stacks = Stacks::new(gpu.0, gpu.1, false);
    let a = picture([40, 24], 90);
    let mut m = GpuMaterials::for_pictures();
    m.images = vec![a.clone(), picture([40, 24], 30), a.clone()];
    m.places = (0..3).map(|k| plan.places[&k]).collect();
    m.painted = vec![(0, a.key)];
    m.stacks = plan.stacks;
    stacks.sync(gpu.0, gpu.1, &m);
    holds(gpu, &stacks, &m);
    let mut painted = (*a).clone();
    painted.rgba[..4].copy_from_slice(&[255, 0, 0, 255]);
    assert!(stacks.patch(gpu.1, a.key, (0, 0, 0, 0), &[255, 0, 0, 255]));
    assert_eq!(stacks.patches, 1);
    let painted = Arc::new(painted);
    (m.images[0], m.images[2]) = (painted.clone(), painted);
    holds(gpu, &stacks, &m);
}

fn checked_reads(list: &[Wanted]) -> Plan {
    let plan = Plan::new(list, &Room::default());
    for w in list {
        let stack = plan.stacks[plan.places[&w.id][0] as usize];
        assert_eq!(stack.plain, w.plain, "a stack decodes all or none");
    }
    plan
}

/// Colours and plain numbers in more sizes than there are stacks still
/// never share one.
#[test]
fn numbers_and_colours_never_share_a_stack() {
    let sizes: Vec<_> = (0..40).map(|k| [100 + k * 7, 900 - k * 2]).collect();
    let mut list = wanted(&sizes);
    for w in list.iter_mut().step_by(3) {
        w.plain = true;
    }
    checked(&list, &Room::default());
    assert_eq!(checked_reads(&list).places.len(), 40);
}

/// A read the plan didn't expect gets a place without moving the others,
/// even with every stack taken.
#[test]
fn a_late_picture_gets_a_place() {
    let sizes: Vec<_> = (0..11).map(|k| [64 << (k % 4), 64 + k]).collect();
    let list = wanted(&sizes);
    let mut plan = checked(&list, &Room::default());
    let before = plan.places.clone();
    for (n, plain) in [(100, true), (101, true), (102, false)] {
        let late = Wanted {
            id: n,
            key: n,
            size: [500, 300],
            painted: false,
            plain,
        };
        let [stack, layer] = plan.add(&late).unwrap();
        let stack = plan.stacks[stack as usize];
        assert_eq!(stack.plain, plain);
        assert_eq!(layer + 1, stack.layers);
        assert_eq!(plan.add(&late), Some([plan.places[&n][0], layer]));
    }
    assert_eq!(plan.stacks.len(), STACKS);
    assert!(before.iter().all(|(id, place)| plan.places[id] == *place));
}
