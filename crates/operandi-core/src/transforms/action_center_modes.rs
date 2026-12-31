//! The one table of Action Center modes (AC-RULES v6, section 3 "The
//! menu"). An Action Center is one centre rule plus one axis rule. The
//! named modes, the Center and Axis lists, their order and separators,
//! their names for menus, pies, presets, preferences and the bridge, the
//! tick on the mode in force and the toolbar label all come from here, so
//! every way of choosing an Action Center lands on the same pair.
//!
//! The rules are a view of [`ActionContext`], which holds the state the
//! pivot service reads (an Element pick, a Screen placement, a Part box):
//!
//! - C-AUTO is `CenterMode::Automatic`; with A-NONE it is the default
//!   context (`CenterMode::None`, the (none) entry).
//! - C-SEL is `CenterMode::Selection` (and `SelectionAutoAxis`, the older
//!   state for Selection Center Auto Axis).
//! - A-AUTO and A-NONE are `AxisOrientation::World`; A-ORIGIN is
//!   `AxisOrientation::Origin` (World, or a fixed work plane's frame); A-PIVOT is `Item`.
//! - `CenterMode::Part` and `AxisOrientation::Workplane` are outside the
//!   sheet: no rule, their own names.
use crate::{ActionContext, AxisOrientation, CenterMode, PickedFrame, PickedPoint};

/// A centre rule of the rule sheet (C-), in the Center list's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CentreRule {
    Auto,
    Selection,
    Border,
    Element,
    Screen,
    Origin,
    Parent,
    Local,
    Pivot,
}

/// An axis rule of the rule sheet (A-), in the Axis list's order after
/// `None` ((none)'s own, which the list doesn't offer).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisRule {
    None,
    Auto,
    Selection,
    Element,
    Screen,
    Origin,
    Parent,
    Local,
    Pivot,
}

impl CentreRule {
    /// The Center list (the menu's Center submenu, the preferences' list).
    pub const LIST: [Self; 9] = [
        Self::Auto,
        Self::Selection,
        Self::Border,
        Self::Element,
        Self::Screen,
        Self::Origin,
        Self::Parent,
        Self::Local,
        Self::Pivot,
    ];
    /// The name shown in menus and on the toolbar.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "Automatic",
            Self::Selection => "Selection",
            Self::Border => "Selection Border",
            Self::Element => "Element",
            Self::Screen => "Screen",
            Self::Origin => "Origin",
            Self::Parent => "Parent",
            Self::Local => "Local",
            Self::Pivot => "Pivot",
        }
    }
    /// The word commands, presets, preferences and the bridge use.
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "automatic",
            Self::Selection => "selection",
            Self::Border => "selection_border",
            Self::Element => "element",
            Self::Screen => "screen",
            Self::Origin => "origin",
            Self::Parent => "parent",
            Self::Local => "local",
            Self::Pivot => "pivot",
        }
    }
    /// The rule a word names: its key, with spaces or underscores, any
    /// case, and the words older files and scripts used.
    pub fn named(word: &str) -> Option<Self> {
        let word = normal(word);
        Self::LIST
            .into_iter()
            .find(|c| c.key() == word)
            .or(match word.as_str() {
                "auto" | "none" => Some(Self::Auto),
                "border" => Some(Self::Border),
                "selection_auto_axis" | "selection_center_auto_axis" => Some(Self::Selection),
                _ => None,
            })
    }
    /// The axis rule of the named mode that bears this centre's name: the
    /// one the toolbar label leaves unsaid.
    pub fn own_axis(self) -> AxisRule {
        match self {
            Self::Auto => AxisRule::Auto,
            Self::Selection | Self::Border => AxisRule::Selection,
            Self::Element => AxisRule::Element,
            Self::Screen => AxisRule::Screen,
            Self::Origin => AxisRule::Origin,
            Self::Parent => AxisRule::Parent,
            Self::Local => AxisRule::Local,
            Self::Pivot => AxisRule::Pivot,
        }
    }
}

impl CentreRule {
    /// The state that puts this rule in force. `kept` is the centre in
    /// force now: an Element pick or a Screen placement already made
    /// stays.
    pub fn mode(self, kept: CenterMode, view: &ViewAnswers) -> CenterMode {
        match (self, kept) {
            (Self::Auto, _) => CenterMode::Automatic,
            (Self::Selection, _) => CenterMode::Selection,
            (Self::Border, _) => CenterMode::SelectionBorder,
            (Self::Element, kept @ CenterMode::Element(_)) => kept,
            (Self::Element, _) => CenterMode::Element(PickedPoint::ORIGIN),
            (Self::Screen, kept @ CenterMode::Screen(_)) => kept,
            (Self::Screen, _) => CenterMode::Screen(view.screen_centre),
            (Self::Origin, _) => CenterMode::Origin,
            (Self::Parent, _) => CenterMode::Parent,
            (Self::Local, _) => CenterMode::Local,
            (Self::Pivot, _) => CenterMode::Pivot,
        }
    }
}

impl AxisRule {
    /// The state that puts this rule in force. `kept` is the axis in
    /// force now: an Element pick or a Screen frame already taken stays.
    pub fn orientation(self, kept: AxisOrientation, view: &ViewAnswers) -> AxisOrientation {
        match (self, kept) {
            (Self::None | Self::Auto, _) => AxisOrientation::World,
            (Self::Selection, _) => AxisOrientation::Selection,
            (Self::Element, kept @ AxisOrientation::Element(_)) => kept,
            (Self::Element, _) => AxisOrientation::Element(PickedFrame::WORLD),
            (Self::Screen, kept @ AxisOrientation::Screen(_)) => kept,
            (Self::Screen, _) => AxisOrientation::Screen(view.screen_axes),
            (Self::Origin, _) => AxisOrientation::Origin,
            (Self::Parent, _) => AxisOrientation::Parent,
            (Self::Local, _) => AxisOrientation::Local,
            (Self::Pivot, _) => AxisOrientation::Item,
        }
    }
}

impl AxisRule {
    /// The Axis list (the menu's Axis submenu, the preferences' list).
    pub const LIST: [Self; 8] = [
        Self::Auto,
        Self::Selection,
        Self::Element,
        Self::Screen,
        Self::Origin,
        Self::Parent,
        Self::Local,
        Self::Pivot,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Auto => "Automatic",
            Self::Selection => "Selection",
            Self::Element => "Element",
            Self::Screen => "Screen",
            Self::Origin => "Origin",
            Self::Parent => "Parent",
            Self::Local => "Local",
            Self::Pivot => "Pivot",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Auto => "automatic",
            Self::Selection => "selection",
            Self::Element => "element",
            Self::Screen => "screen",
            Self::Origin => "origin",
            Self::Parent => "parent",
            Self::Local => "local",
            Self::Pivot => "pivot",
        }
    }
    /// The rule a word names (as [`CentreRule::named`]). "world" is
    /// Origin's axes (World, or a fixed work plane's); "item" the older word for Pivot's.
    pub fn named(word: &str) -> Option<Self> {
        let word = normal(word);
        Self::LIST
            .into_iter()
            .find(|a| a.key() == word)
            .or(match word.as_str() {
                "auto" => Some(Self::Auto),
                "world" => Some(Self::Origin),
                "item" => Some(Self::Pivot),
                _ => None,
            })
    }
}

/// Read by key (a tool preset's `center = "selection_border"`).
impl<'de> serde::Deserialize<'de> for CentreRule {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let word = String::deserialize(d)?;
        Self::named(&word)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown action centre {word}")))
    }
}

/// A word as the keys are written: trimmed, lower case, underscores for
/// spaces and hyphens.
fn normal(word: &str) -> String {
    word.trim().to_ascii_lowercase().replace([' ', '-'], "_")
}

/// One named Action Center: a row of the menu table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamedMode {
    /// The menu entry.
    pub name: &'static str,
    /// The word commands, pies, presets and the bridge use.
    pub key: &'static str,
    pub centre: CentreRule,
    pub axis: AxisRule,
    /// The tooltip (UIC-04).
    pub tip: &'static str,
}

/// Every named mode, in menu order: the twelve modes, then the three item
/// modes below the Center and Axis lists.
pub const MODES: [NamedMode; 15] = [
    NamedMode {
        name: "(none)",
        key: "none",
        centre: CentreRule::Auto,
        axis: AxisRule::None,
        tip: "No Action Center: the middle of what the tool moves, with the World axes. Press in the view to move the center",
    },
    NamedMode {
        name: "Automatic",
        key: "automatic",
        centre: CentreRule::Auto,
        axis: AxisRule::Auto,
        tip: "The middle of the box round what the tool moves (the whole mesh with nothing selected), with the World axes. Press in the view to move the center",
    },
    NamedMode {
        name: "Selection",
        key: "selection",
        centre: CentreRule::Selection,
        axis: AxisRule::Selection,
        tip: "The middle of the selection, with axes that follow its shape: X along its longest direction, Z through its thinnest (a flat patch's normal)",
    },
    NamedMode {
        name: "Selection Border",
        key: "selection_border",
        centre: CentreRule::Border,
        axis: AxisRule::Selection,
        tip: "The middle of the edges where the selected polygons meet the rest of the mesh, with axes that follow the selection's shape",
    },
    NamedMode {
        name: "Selection Center Auto Axis",
        key: "selection_center_auto_axis",
        centre: CentreRule::Selection,
        axis: AxisRule::Auto,
        tip: "The middle of the selection, with the World axes",
    },
    NamedMode {
        name: "Element",
        key: "element",
        centre: CentreRule::Element,
        axis: AxisRule::Element,
        tip: "The polygon, edge or point you press with a transform tool on, with axes from its normal. Press another to move there",
    },
    NamedMode {
        name: "Screen",
        key: "screen",
        centre: CentreRule::Screen,
        axis: AxisRule::Screen,
        tip: "Where you press in the view with a transform tool on, with axes that face the view",
    },
    NamedMode {
        name: "Origin",
        key: "origin",
        centre: CentreRule::Origin,
        axis: AxisRule::Origin,
        tip: "The world origin with the World axes, or the fixed work plane's center and axes",
    },
    NamedMode {
        name: "Parent",
        key: "parent",
        centre: CentreRule::Parent,
        axis: AxisRule::Parent,
        tip: "The parent item's pivot, with the parent's axes",
    },
    NamedMode {
        name: "Local",
        key: "local",
        centre: CentreRule::Local,
        axis: AxisRule::Local,
        tip: "Each connected piece about its own middle, with axes from its own polygons",
    },
    NamedMode {
        name: "Pivot",
        key: "pivot",
        centre: CentreRule::Pivot,
        axis: AxisRule::Pivot,
        tip: "The item's own pivot, with the item's axes",
    },
    NamedMode {
        name: "Pivot Center Parent Axis",
        key: "pivot_center_parent_axis",
        centre: CentreRule::Pivot,
        axis: AxisRule::Parent,
        tip: "The item's own pivot, with the parent's axes",
    },
    NamedMode {
        name: "Item World",
        key: "item_world",
        centre: CentreRule::Pivot,
        axis: AxisRule::Origin,
        tip: "The item's own pivot, with the World axes",
    },
    NamedMode {
        name: "Item Local",
        key: "item_local",
        centre: CentreRule::Pivot,
        axis: AxisRule::Local,
        tip: "The item's own pivot, with each piece's own axes (the item's own axes in Items mode)",
    },
    NamedMode {
        name: "Item Parent",
        key: "item_parent",
        centre: CentreRule::Pivot,
        axis: AxisRule::Parent,
        tip: "The item's own pivot, with the parent's axes",
    },
];

/// Every phrase the `action center` command takes, for its argument's
/// choice list: each mode, `center <rule>` and `axis <rule>` for the two
/// lists, the older "selection auto axis", and "part", "world axis" and "local axis"
/// (the World button), outside the sheet.
/// `the_command_phrases_are_the_tables` keeps it in step with the table.
pub const PHRASES: [&str; 36] = [
    "none",
    "automatic",
    "selection",
    "selection border",
    "selection center auto axis",
    "element",
    "screen",
    "origin",
    "parent",
    "local",
    "pivot",
    "pivot center parent axis",
    "item world",
    "item local",
    "item parent",
    "center automatic",
    "center selection",
    "center selection border",
    "center element",
    "center screen",
    "center origin",
    "center parent",
    "center local",
    "center pivot",
    "axis automatic",
    "axis selection",
    "axis element",
    "axis screen",
    "axis origin",
    "axis parent",
    "axis local",
    "axis pivot",
    "selection auto axis",
    "part",
    "world axis",
    "local axis",
];

/// One row of the Action Center menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRow {
    /// A named mode: picking it sets both parts.
    Mode(&'static NamedMode),
    Separator,
    /// The Center submenu ([`CentreRule::LIST`]): changes the centre only.
    Centres,
    /// The Axis submenu ([`AxisRule::LIST`]): changes the axis only.
    Axes,
}

/// The Action Center menu, top to bottom: the twelve modes, a separator,
/// Center and Axis, a separator, the three item modes.
pub fn menu() -> Vec<MenuRow> {
    let (modes, item_modes) = MODES.split_at(12);
    modes
        .iter()
        .map(MenuRow::Mode)
        .chain([
            MenuRow::Separator,
            MenuRow::Centres,
            MenuRow::Axes,
            MenuRow::Separator,
        ])
        .chain(item_modes.iter().map(MenuRow::Mode))
        .collect()
}

impl NamedMode {
    /// The mode a word names: its key or its menu name, with spaces or
    /// underscores, any case, and the words older files used.
    pub fn named(word: &str) -> Option<&'static Self> {
        let word = normal(word);
        MODES
            .iter()
            .find(|m| m.key == word || normal(m.name) == word)
            .or(match word.as_str() {
                "auto" => MODES.iter().find(|m| m.key == "automatic"),
                "selection_auto_axis" => {
                    MODES.iter().find(|m| m.key == "selection_center_auto_axis")
                }
                _ => None,
            })
    }
    /// The mode as it reads in commands and pies: its key with spaces
    /// ("selection border").
    pub fn phrase(&self) -> String {
        self.key.replace('_', " ")
    }
    /// The Action Center this mode puts in force. `view` answers what
    /// Screen needs from the view it is chosen in.
    pub fn context(&self, current: ActionContext, view: &ViewAnswers) -> ActionContext {
        match (self.centre, self.axis) {
            (_, AxisRule::None) => ActionContext::default(),
            // Element is in force at once, before anything is picked: the
            // world origin with World axes. Chosen again, its pick stays.
            (CentreRule::Element, AxisRule::Element) => {
                let picked = matches!(current.center, CenterMode::Element(_))
                    && matches!(current.axis, AxisOrientation::Element(_));
                if picked {
                    current
                } else {
                    ActionContext::ELEMENT_UNPICKED
                }
            }
            // Screen starts where the view says, each time it is chosen.
            (CentreRule::Screen, AxisRule::Screen) => ActionContext {
                center: CenterMode::Screen(view.screen_centre),
                axis: AxisOrientation::Screen(view.screen_axes),
            },
            _ => current
                .with_centre(self.centre, view)
                .with_axis(self.axis, view),
        }
    }
}

/// What choosing Screen takes from the view: where its centre starts (the
/// sheet's "before any press: as C-AUTO") and the view's axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewAnswers {
    pub screen_centre: PickedPoint,
    pub screen_axes: PickedFrame,
}

impl Default for ViewAnswers {
    /// The world origin, World axes: for callers with no view.
    fn default() -> Self {
        Self {
            screen_centre: PickedPoint::ORIGIN,
            screen_axes: PickedFrame::WORLD,
        }
    }
}

impl ActionContext {
    /// The centre rule in force; `None` for Part and the World button's
    /// `LastItem`, which the sheet lacks.
    pub fn centre_rule(self) -> Option<CentreRule> {
        Some(match self.center {
            CenterMode::None | CenterMode::Automatic => CentreRule::Auto,
            CenterMode::Selection | CenterMode::SelectionAutoAxis => CentreRule::Selection,
            CenterMode::SelectionBorder => CentreRule::Border,
            CenterMode::Element(_) => CentreRule::Element,
            CenterMode::Screen(_) => CentreRule::Screen,
            CenterMode::Origin => CentreRule::Origin,
            CenterMode::Parent => CentreRule::Parent,
            CenterMode::Local => CentreRule::Local,
            CenterMode::Pivot => CentreRule::Pivot,
            CenterMode::Part(_) | CenterMode::LastItem => return None,
        })
    }
    /// The axis rule in force; `None` for an explicit Work Plane frame,
    /// which the sheet lacks.
    pub fn axis_rule(self) -> Option<AxisRule> {
        Some(match self.axis {
            AxisOrientation::World if self.center == CenterMode::None => AxisRule::None,
            AxisOrientation::World => AxisRule::Auto,
            AxisOrientation::Selection => AxisRule::Selection,
            AxisOrientation::Element(_) => AxisRule::Element,
            AxisOrientation::Screen(_) => AxisRule::Screen,
            AxisOrientation::Origin => AxisRule::Origin,
            AxisOrientation::Parent => AxisRule::Parent,
            AxisOrientation::Local => AxisRule::Local,
            AxisOrientation::Item => AxisRule::Pivot,
            AxisOrientation::Workplane(_) => return None,
        })
    }
    /// Whether named mode `mode` is the one in force (its tick): both of
    /// its rules are. Two modes with the same pair (Pivot Center Parent
    /// Axis and Item Parent) are in force together.
    pub fn is(self, mode: &NamedMode) -> bool {
        self.centre_rule() == Some(mode.centre) && self.axis_rule() == Some(mode.axis)
    }
    /// The named mode in force, the first in menu order; `None` for a
    /// mixed pair.
    pub fn named_mode(self) -> Option<&'static NamedMode> {
        MODES.iter().find(|m| self.is(m))
    }
    /// This Action Center with centre rule `rule` and the axis kept (the
    /// Center list). A pick or placement already made is kept. From
    /// (none), whose axis rule goes with its centre, the axis reads as
    /// Automatic's afterwards.
    pub fn with_centre(self, rule: CentreRule, view: &ViewAnswers) -> Self {
        Self {
            center: rule.mode(self.center, view),
            ..self
        }
    }
    /// This Action Center with axis rule `rule` and the centre kept (the
    /// Axis list). (none)'s centre becomes Automatic's, the same rule:
    /// the default context is the only one with (none)'s axis.
    pub fn with_axis(self, rule: AxisRule, view: &ViewAnswers) -> Self {
        if rule == AxisRule::None {
            return Self::default();
        }
        let center = match self.center {
            CenterMode::None => CenterMode::Automatic,
            other => other,
        };
        Self {
            center,
            axis: rule.orientation(self.axis, view),
        }
    }
    /// The centre's name for the toolbar and the menu's header.
    pub fn centre_name(self) -> &'static str {
        match self.centre_rule() {
            Some(rule) => rule.name(),
            None => self.center.label(),
        }
    }
    /// The axis's name for the menu's header.
    pub fn axis_name(self) -> &'static str {
        match self.axis_rule() {
            Some(rule) => rule.name(),
            None => self.axis.label(),
        }
    }
    /// The toolbar label: the centre's name, plus the axis when it isn't
    /// the one the mode of that name has ("Pivot · Parent Axis"). `None`
    /// for (none).
    pub fn toolbar_label(self) -> Option<String> {
        if self == Self::default() {
            return None;
        }
        let own = match self.centre_rule() {
            Some(rule) => self.axis_rule() == Some(rule.own_axis()),
            // The World button's axes go unsaid too.
            None if self == Self::LOCAL_AXIS => return Some("Local".into()),
            None if self.center == CenterMode::LastItem => self.axis == AxisOrientation::Origin,
            // Part: World (Automatic's) axes go unsaid.
            None => self.axis_rule() == Some(AxisRule::Auto),
        };
        Some(if own {
            self.centre_name().to_owned()
        } else {
            format!("{} · {} Axis", self.centre_name(), self.axis_name())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: ViewAnswers = ViewAnswers {
        screen_centre: PickedPoint::ORIGIN,
        screen_axes: PickedFrame::WORLD,
    };

    /// The sheet's table, row for row.
    #[test]
    fn the_table_is_the_rule_sheets() {
        use AxisRule as A;
        use CentreRule as C;
        let sheet = [
            ("(none)", C::Auto, A::None),
            ("Automatic", C::Auto, A::Auto),
            ("Selection", C::Selection, A::Selection),
            ("Selection Border", C::Border, A::Selection),
            ("Selection Center Auto Axis", C::Selection, A::Auto),
            ("Element", C::Element, A::Element),
            ("Screen", C::Screen, A::Screen),
            ("Origin", C::Origin, A::Origin),
            ("Parent", C::Parent, A::Parent),
            ("Local", C::Local, A::Local),
            ("Pivot", C::Pivot, A::Pivot),
            ("Pivot Center Parent Axis", C::Pivot, A::Parent),
            ("Item World", C::Pivot, A::Origin),
            ("Item Local", C::Pivot, A::Local),
            ("Item Parent", C::Pivot, A::Parent),
        ];
        let table: Vec<_> = MODES.iter().map(|m| (m.name, m.centre, m.axis)).collect();
        assert_eq!(table, sheet);
        let names = |rows: &[CentreRule]| rows.iter().map(|c| c.name()).collect::<Vec<_>>();
        assert_eq!(
            names(&CentreRule::LIST),
            [
                "Automatic",
                "Selection",
                "Selection Border",
                "Element",
                "Screen",
                "Origin",
                "Parent",
                "Local",
                "Pivot"
            ]
        );
        assert_eq!(
            AxisRule::LIST.map(|a| a.name()),
            [
                "Automatic",
                "Selection",
                "Element",
                "Screen",
                "Origin",
                "Parent",
                "Local",
                "Pivot"
            ]
        );
    }

    #[test]
    fn the_menu_has_the_sheets_order_and_separators() {
        let rows: Vec<String> = menu()
            .into_iter()
            .map(|row| match row {
                MenuRow::Mode(m) => m.name.to_owned(),
                MenuRow::Separator => "―".to_owned(),
                MenuRow::Centres => "Center ▸".to_owned(),
                MenuRow::Axes => "Axis ▸".to_owned(),
            })
            .collect();
        assert_eq!(
            rows.join(" · "),
            "(none) · Automatic · Selection · Selection Border · \
             Selection Center Auto Axis · Element · Screen · Origin · Parent · Local · Pivot · \
             Pivot Center Parent Axis · ― · Center ▸ · Axis ▸ · ― · Item World · Item Local · \
             Item Parent"
        );
    }

    /// Every named mode puts its own pair in force, from any start, and
    /// reads back as itself (or as the earlier mode with the same pair).
    #[test]
    fn every_mode_sets_both_parts_and_reads_back() {
        let starts = [
            ActionContext::default(),
            ActionContext::LOCAL,
            ActionContext::ELEMENT_UNPICKED,
            ActionContext {
                center: CenterMode::Part(Default::default()),
                axis: AxisOrientation::Workplane(1),
            },
        ];
        for mode in &MODES {
            for start in starts {
                let context = mode.context(start, &VIEW);
                assert_eq!(context.centre_rule(), Some(mode.centre), "{}", mode.name);
                assert_eq!(context.axis_rule(), Some(mode.axis), "{}", mode.name);
                assert!(context.is(mode));
                let back = context.named_mode().unwrap();
                assert_eq!((back.centre, back.axis), (mode.centre, mode.axis));
                // Its key, its phrase and its menu name all find it.
                for word in [mode.key.to_owned(), mode.phrase(), mode.name.to_owned()] {
                    assert_eq!(NamedMode::named(&word), Some(mode), "{word}");
                }
            }
        }
        // (none) is the default context, and only it.
        assert_eq!(
            MODES[0].context(ActionContext::LOCAL, &VIEW),
            ActionContext::default()
        );
        // The one pair two entries share.
        let shared: Vec<_> = MODES
            .iter()
            .filter(|m| MODES[11].context(ActionContext::default(), &VIEW).is(m))
            .map(|m| m.name)
            .collect();
        assert_eq!(shared, ["Pivot Center Parent Axis", "Item Parent"]);
    }

    #[test]
    fn the_lists_change_one_part_only() {
        for start in MODES
            .iter()
            .map(|m| m.context(ActionContext::default(), &VIEW))
        {
            for centre in CentreRule::LIST {
                let next = start.with_centre(centre, &VIEW);
                assert_eq!(next.centre_rule(), Some(centre));
                assert_eq!(next.axis, start.axis, "the axis is kept");
            }
            for axis in AxisRule::LIST {
                let next = start.with_axis(axis, &VIEW);
                assert_eq!(next.axis_rule(), Some(axis));
                assert_eq!(
                    next.centre_rule(),
                    start.centre_rule(),
                    "the centre is kept"
                );
            }
        }
        // A pick already made survives choosing Element again.
        let picked = ActionContext {
            center: CenterMode::Element(PickedPoint::new(glam::DVec3::new(1., 2., 3.))),
            axis: AxisOrientation::World,
        };
        assert_eq!(picked.with_centre(CentreRule::Element, &VIEW), picked);
        // Part keeps its box when only the axis changes.
        let part = ActionContext {
            center: CenterMode::Part(Default::default()),
            axis: AxisOrientation::World,
        };
        assert_eq!(part.with_axis(AxisRule::Parent, &VIEW).center, part.center);
    }

    /// The mixing rule: Element in either part makes presses pick.
    #[test]
    fn element_in_either_list_makes_presses_pick() {
        use crate::element_center::CenterPress;
        let pivot = MODES[10].context(ActionContext::default(), &VIEW);
        assert_eq!(pivot.press(), CenterPress::Stay);
        assert_eq!(
            pivot.with_centre(CentreRule::Element, &VIEW).press(),
            CenterPress::Pick
        );
        assert_eq!(
            pivot.with_axis(AxisRule::Element, &VIEW).press(),
            CenterPress::Pick
        );
    }

    #[test]
    fn the_toolbar_label_names_the_centre_and_an_axis_that_is_not_its_own() {
        let of = |key: &str| {
            NamedMode::named(key)
                .unwrap()
                .context(ActionContext::default(), &VIEW)
        };
        assert_eq!(of("none").toolbar_label(), None);
        for (key, label) in [
            ("automatic", "Automatic"),
            ("selection", "Selection"),
            ("selection border", "Selection Border"),
            ("selection center auto axis", "Selection · Automatic Axis"),
            ("element", "Element"),
            ("screen", "Screen"),
            ("origin", "Origin"),
            ("parent", "Parent"),
            ("local", "Local"),
            ("pivot", "Pivot"),
            ("pivot center parent axis", "Pivot · Parent Axis"),
            ("item world", "Pivot · Origin Axis"),
            ("item local", "Pivot · Local Axis"),
            ("item parent", "Pivot · Parent Axis"),
        ] {
            assert_eq!(of(key).toolbar_label().as_deref(), Some(label), "{key}");
        }
        assert_eq!(
            of("selection")
                .with_axis(AxisRule::Screen, &VIEW)
                .toolbar_label()
                .as_deref(),
            Some("Selection · Screen Axis")
        );
        // Outside the sheet: Part and an explicit Work Plane frame.
        let part = ActionContext {
            center: CenterMode::Part(Default::default()),
            axis: AxisOrientation::World,
        };
        assert_eq!(part.toolbar_label().as_deref(), Some("Part"));
        let plane = ActionContext {
            center: CenterMode::Origin,
            axis: AxisOrientation::Workplane(0),
        };
        assert_eq!(
            plane.toolbar_label().as_deref(),
            Some("Origin · Work Plane XZ Axis")
        );
    }

    #[test]
    fn the_command_phrases_are_the_tables() {
        let spaced = |key: &str| key.replace('_', " ");
        let mut expected: Vec<String> = MODES.iter().map(NamedMode::phrase).collect();
        expected.extend(CentreRule::LIST.map(|c| format!("center {}", spaced(c.key()))));
        expected.extend(AxisRule::LIST.map(|a| format!("axis {}", spaced(a.key()))));
        expected
            .extend(["selection auto axis", "part", "world axis", "local axis"].map(str::to_owned));
        assert_eq!(PHRASES.to_vec(), expected);
    }

    #[test]
    fn older_words_still_name_their_rules() {
        assert_eq!(
            CentreRule::named("Selection Border"),
            Some(CentreRule::Border)
        );
        assert_eq!(
            CentreRule::named("selection_auto_axis"),
            Some(CentreRule::Selection)
        );
        assert_eq!(AxisRule::named("world"), Some(AxisRule::Origin));
        assert_eq!(AxisRule::named("item"), Some(AxisRule::Pivot));
        assert_eq!(AxisRule::named("auto"), Some(AxisRule::Auto));
        assert_eq!(
            NamedMode::named("selection auto axis").map(|m| m.name),
            Some("Selection Center Auto Axis")
        );
        assert_eq!(NamedMode::named("sideways"), None);
    }
}
