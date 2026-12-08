//! The Action Center menu's Part entry (beyond Modo, after Taz's
//! PartActionCenter kit; core in `part_action_center.rs`): each part turns
//! and scales about a spot on its own box. The submenu picks the spot and
//! what a part is; the choice is kept while Part stays the centre.
use crate::*;
use operandi_core::{PartBox, PartCenter, PartSource};

impl Operandi {
    pub(crate) fn part_center_menu(&mut self, ui: &mut Ui, current: ActionContext) {
        let chosen = match current.center {
            CenterMode::Part(part) => Some(part),
            _ => None,
        };
        let part = chosen.unwrap_or_default();
        // The tool's axes stay as they are, unless they were Local's
        // (Part's parts have no axes of their own; World then).
        let axis = match current.axis {
            AxisOrientation::Local => AxisOrientation::World,
            axis => axis,
        };
        let with = |part: PartCenter| ActionContext {
            center: CenterMode::Part(part),
            axis,
        };
        let label = if chosen.is_some() {
            format!("Part: {}", part.position.label())
        } else {
            "Part".to_owned()
        };
        ui.menu_button(label, |ui| {
            // UIC-04 tooltips.
            ui.weak("Box position");
            for position in PartBox::ALL {
                let tip = match position {
                    PartBox::Center => "Each part about the middle of its own bounding box",
                    PartBox::Bottom => "Each part about the middle of its box's bottom (lowest Y)",
                    PartBox::Top => "Each part about the middle of its box's top (highest Y)",
                    PartBox::Back => "Each part about the middle of its box's back (lowest Z)",
                    PartBox::Front => "Each part about the middle of its box's front (highest Z)",
                    PartBox::Left => "Each part about the middle of its box's left side (lowest X)",
                    PartBox::Right => "Each part about the middle of its box's right side (highest X)",
                };
                self.action_context_choice(
                    ui,
                    Button::selectable(
                        chosen.is_some_and(|p| p.position == position),
                        position.label(),
                    ),
                    with(PartCenter { position, ..part }),
                )
                .on_hover_text(tip);
            }
            ui.separator();
            ui.weak("Source");
            for source in PartSource::ALL {
                let tip = match source {
                    PartSource::Island => "A part is each piece of the selection (each connected piece with nothing selected)",
                    PartSource::PartTag => "A part is every polygon with the same Part tag",
                    PartSource::AllSelected => "One box round everything the tool moves",
                };
                self.action_context_choice(
                    ui,
                    Button::selectable(chosen.is_some_and(|p| p.source == source), source.label()),
                    with(PartCenter { source, ..part }),
                )
                .on_hover_text(tip);
            }
        });
    }
}
