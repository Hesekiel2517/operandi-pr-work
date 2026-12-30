## Build log

- Mesh Paint's panel (`mesh_paint_form`, 313 lines) split into one function per group of rows, in its own file `painting_ui/mesh_paint_form.rs`, ahead of the Geometry Source work (#2211, #53). No behaviour change: every row's text, limits and effect on the settings came out identical before and after, in all seven paint modes. Test: `mesh_paint_form_tests.rs`.
