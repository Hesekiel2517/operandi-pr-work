## What's new

- **Expression** formulas have more to work with: `atan2`, `hypot`, `pow`,
  `cbrt`, `round`, `trunc`, `frac`, `fmod`, factorials (`5!`) and the bit
  operators `&`, `|`, `<<` and `>>`. A new guide page, **Formulas**, lists
  everything a formula can use.

## Build log

- `rigging/rig_expression.rs`: new functions and operators, C's precedence
  for the bit operators. Whole numbers only for those and `!`; anything else
  gives no value. Existing formulas read and work out as before.
- Saved scenes: `expression_functions.feature`, only when a formula uses one.
- Tests: `rig_expression.rs`.
