# Starting an edit on a many-part scene is fast again

- **Fixed:** grabbing a tool handle in a scene with thousands of items had
  become about twice as slow since 25 December. Every check of whether the
  pointer is over a handle asked several times for the active item, and each
  ask walked the whole item list. The ask now goes through the scene's id
  map (`Scene::active`), so it costs the same in a big scene as in a small
  one. No behaviour change.
- Found through the huge-scene test: scene b `move_point` and `first_edit`
  went from about 1.0 s to 2.2 s on the Mac between 24 and 27 December.
- Guard: `scene_budget::asking_for_the_active_item_does_not_walk_a_big_scene`.
