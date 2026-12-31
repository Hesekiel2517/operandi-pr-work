//! Key sets (KEY-SETS.md, KYS-01..11).
use operandi_core::animation::ChannelKey;
use operandi_core::*;

fn editor() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let a = e.scene.add_group_locator().unwrap();
    let b = e.scene.add_group_locator().unwrap();
    (e, a, b)
}
fn run(e: &mut Editor, line: &str) -> Result<()> {
    command_line::run_line(e, line)
        .expect("headless")
        .map(|_| ())
}
fn channels(e: &Editor) -> Vec<String> {
    let set = e.scene.current_key_set().unwrap();
    set.channels.iter().map(ChannelKey::text).collect()
}

/// KYS-01, KYS-03, KYS-04: making, picking, renaming and deleting.
#[test]
fn a_new_set_is_current_and_a_deleted_one_leaves_none() {
    let (mut e, a, b) = editor();
    e.select_channels(&[ChannelKey::new(a, "pos.X")], false);
    run(&mut e, "operandi.keySet.new name:Empty").unwrap();
    assert!(channels(&e).is_empty(), "empty, also with a channel picked");
    assert!(e.anim.selected_channels.is_empty());
    let first = e.scene.current_key_set().unwrap().id;

    e.select_channels(&[ChannelKey::new(a, "pos.X")], false);
    run(&mut e, "operandi.keySet.new name:Hero from:channels").unwrap();
    assert_eq!(channels(&e), [format!("{a}:pos.X")]);
    run(
        &mut e,
        &format!("operandi.keySet.new name:Hero items:{a},{b}"),
    )
    .unwrap();
    let set = e.scene.current_key_set().unwrap();
    assert!(set.channels.is_empty() && set.items.len() == 2);
    assert_ne!(set.name, "Hero", "names stay apart");
    run(&mut e, "operandi.keySet.rename name:Hands").unwrap();
    assert_eq!(e.scene.current_key_set().unwrap().name, "Hands");
    run(&mut e, "operandi.keySet.delete").unwrap();
    assert!(e.scene.current_key_set().is_none());
    assert_eq!(e.scene.animation.key_sets.len(), 2);
    assert!(e.scene.item(a).is_some());
    // Picking one is no undo step.
    let steps = e.history.undo.len();
    run(&mut e, &format!("operandi.keySet.current set:{first}")).unwrap();
    assert_eq!(e.scene.current_key_set().unwrap().id, first);
    run(&mut e, "operandi.keySet.current set:none").unwrap();
    assert_eq!(e.history.undo.len(), steps);
    assert!(run(&mut e, "operandi.keySet.current set:9999").is_err());
}

/// KYS-05: with no set current nothing is made; nothing new is a message.
#[test]
fn adding_needs_a_current_set() {
    let (mut e, a, _) = editor();
    let add = format!("operandi.keySet.add channels:{a}:pos.X");
    assert!(run(&mut e, &add).is_err());
    assert!(e.scene.animation.key_sets.is_empty());
    run(&mut e, "operandi.keySet.new").unwrap();
    run(&mut e, &add).unwrap();
    let steps = e.history.undo.len();
    assert!(run(&mut e, &add).is_err());
    assert_eq!(e.history.undo.len(), steps);
    // A channel can be in several sets.
    run(&mut e, "operandi.keySet.new").unwrap();
    run(&mut e, &add).unwrap();
    assert_eq!(channels(&e), [format!("{a}:pos.X")]);
    run(
        &mut e,
        &format!("operandi.keySet.remove channels:{a}:pos.X"),
    )
    .unwrap();
    assert!(channels(&e).is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(channels(&e), [format!("{a}:pos.X")]);
}

/// KYS-10, KYS-11: Key keys the set's channels and nothing else, and the
/// ordinary key command doesn't look at the set.
#[test]
fn the_key_button_keys_the_member_channels() {
    let (mut e, a, b) = editor();
    assert!(run(&mut e, "operandi.keySet.key").is_err(), "no set");
    run(&mut e, &format!("operandi.keySet.new items:{b}")).unwrap();
    assert!(run(&mut e, "operandi.keySet.key").is_err(), "only items");
    assert!(e.scene.animation.channels.is_empty());
    run(
        &mut e,
        &format!("operandi.keySet.add channels:{a}:pos.X,{a}:rot.Y"),
    )
    .unwrap();
    e.dispatch(Command::SelectItem(Some(b))).unwrap();
    run(&mut e, "operandi.keySet.key").unwrap();
    let keyed = |e: &Editor| -> Vec<String> {
        e.scene
            .animation
            .channels
            .keys()
            .map(ChannelKey::text)
            .collect()
    };
    assert_eq!(keyed(&e), [format!("{a}:pos.X"), format!("{a}:rot.Y")]);
    e.dispatch(Command::Undo).unwrap();
    assert!(keyed(&e).is_empty());
    run(&mut e, &format!("operandi.key.set channels:{b}:scl.Z")).unwrap();
    assert_eq!(keyed(&e), [format!("{b}:scl.Z")]);
}

#[test]
fn sets_save_and_lose_members_that_are_deleted() {
    let (mut e, a, b) = editor();
    run(
        &mut e,
        &format!("operandi.keySet.new name:Rig channels:{a}:pos.X,{b}:pos.X"),
    )
    .unwrap();
    run(&mut e, &format!("operandi.keySet.add items:{a},{b}")).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.animation.key_sets, e.scene.animation.key_sets);
    assert_eq!(back.current_key_set(), e.scene.current_key_set());
    e.dispatch(Command::SelectItems(vec![b])).unwrap();
    e.dispatch(Command::DeleteItem).unwrap();
    assert_eq!(channels(&e), [format!("{a}:pos.X")]);
    assert!(e.scene.current_key_set().unwrap().items.iter().eq([&a]));
}
