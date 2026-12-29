## What's new

- A dialog with a very long text, such as **Install Kit** for a kit with
  hundreds of commands, stays inside the window: the text scrolls and the
  buttons are always in reach.

## Build log

- Dialogs taller than the window scroll their form (#2871, UIC-81, branch
  dialog-long-text). `form/layout.rs` `DialogLayout::fit_height`,
  `form/dialog.rs` `scrolled_rows`; the hand-built Import Forms, Import Pie
  and PSD layer dialogs use `dialog_place::long_part`. Tests:
  `a_text_longer_than_the_window_scrolls_beside_the_buttons`,
  `a_dialog_too_tall_for_the_window_scrolls_its_form_only`,
  `a_long_part_leaves_the_buttons_in_the_window`. Not hand-checked on macOS
  or Windows.
