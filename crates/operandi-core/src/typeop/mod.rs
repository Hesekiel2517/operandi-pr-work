//! The `typeop` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod typeop_document;
pub mod typeop_docx;
pub mod typeop_effect;
pub mod typeop_fonts;
pub mod typeop_hyphen;
pub mod typeop_layout;
pub mod typeop_markup;
pub mod typeop_op;
pub mod typeop_tessellate;
