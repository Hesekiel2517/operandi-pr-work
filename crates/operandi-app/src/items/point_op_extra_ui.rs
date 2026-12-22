//! Properties rows of the test-build point operators (point_op_extra.rs in
//! core): Point Attribute, Variant, Time, Filter, Align and Expression, and
//! the Instancer stack's "More" menu that adds them. Provisional: users try
//! them in the test build, then the maintainer decides which stay.
use super::point_op_ui::{number_row, vector_rows};
use crate::*;
use operandi_core::duplication::point_op::OpKind;
use operandi_core::duplication::point_op_extra::{
    AlignOp, AlignTo, AttributeMode, AttributeOp, ExpressionOp, FilterBy, FilterOp, TimeOp,
    VariantBy, VariantOp,
};

/// The test-build kinds the stack's menu adds: (menu label, command word).
const MORE: [(&str, &str); 6] = [
    ("Attribute", "attribute"),
    ("Variant", "variant"),
    ("Time", "time"),
    ("Filter", "filter"),
    ("Align", "align"),
    ("Expression", "expression"),
];

/// The stack's "More" menu; the picked kind's command word.
pub(super) fn add_menu(ui: &mut Ui) -> Option<&'static str> {
    let mut picked = None;
    ui.menu_button("More", |ui| {
        for (label, word) in MORE {
            if ui.button(label).clicked() {
                picked = Some(word);
                ui.close();
            }
        }
    })
    .response
    .on_hover_text("More operators (test build)");
    picked
}

/// The rows of a test-build kind; Transform and Shade draw their own.
pub(super) fn extra_rows(ui: &mut Ui, kind: &mut OpKind, items: &[(u64, String)]) {
    match kind {
        OpKind::Attribute(a) => attribute_rows(ui, a),
        OpKind::Variant(v) => variant_rows(ui, v),
        OpKind::Time(t) => time_rows(ui, t),
        OpKind::Filter(f) => filter_rows(ui, f),
        OpKind::Align(a) => align_rows(ui, a, items),
        OpKind::Expression(e) => expression_rows(ui, e),
        OpKind::Transform(_) | OpKind::Shade(_) => {}
    }
}

/// A warning shown under the rows, if the settings can't run.
pub(super) fn problem(kind: &OpKind) -> Option<String> {
    match kind {
        OpKind::Expression(e) => e.problem(),
        _ => None,
    }
}

fn text_row(ui: &mut Ui, label: &str, text: &mut String, hint: &str) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, label);
        crate::option_row::fill(ui, |ui| {
            let r = ui.add(crate::controls::field_edit::singleline(text));
            crate::numeric_tab::register(ui, &r, Some(text.as_str()));
            r.on_hover_text(hint);
        });
    });
}

fn range_rows(ui: &mut Ui, low: &mut f64, high: &mut f64, what: &str) {
    number_row(
        ui,
        "Low",
        low,
        "",
        &format!("This value gives the {what}'s start"),
    );
    number_row(
        ui,
        "High",
        high,
        "",
        &format!("This value gives the {what}'s end"),
    );
}

fn attribute_rows(ui: &mut Ui, a: &mut AttributeOp) {
    text_row(
        ui,
        "Attribute",
        &mut a.name,
        "The number attribute written, e.g. weight, age, time_scale or your own name",
    );
    let modes: Vec<(AttributeMode, &str)> =
        AttributeMode::ALL.iter().map(|m| (*m, m.label())).collect();
    crate::option_row::choice(ui, "point-attr-mode", "Mode", &mut a.mode, &modes)
        .response
        .on_hover_text("What happens to the value; the weight blends it in");
    if a.mode == AttributeMode::Random {
        range_rows(ui, &mut a.low, &mut a.high, "random range");
    } else {
        number_row(
            ui,
            "Value",
            &mut a.value,
            "",
            "The value set, added or multiplied by",
        );
    }
}

fn variant_rows(ui: &mut Ui, v: &mut VariantOp) {
    let modes: Vec<(VariantBy, &str)> = VariantBy::ALL.iter().map(|m| (*m, m.label())).collect();
    crate::option_row::choice(ui, "point-variant-by", "Pick By", &mut v.by, &modes)
        .response
        .on_hover_text("What picks each point's variant");
    ui.horizontal(|ui| {
        crate::option_row::label(ui, "Variants");
        crate::option_row::fill(ui, |ui| {
            ui.add(crate::numeric_tab::DragValue::new(&mut v.count).range(1..=256))
                .on_hover_text("How many of the Instancer's variants to pick among");
        });
    });
    ui.horizontal(|ui| {
        crate::option_row::label(ui, "First Variant");
        crate::option_row::fill(ui, |ui| {
            ui.add(crate::numeric_tab::DragValue::new(&mut v.first).range(0..=255))
                .on_hover_text("0 is the Instancer's first variant");
        });
    });
    if v.by == VariantBy::Attribute {
        text_row(
            ui,
            "Attribute",
            &mut v.attribute,
            "A number attribute the points carry",
        );
        range_rows(ui, &mut v.low, &mut v.high, "variant range");
    }
    crate::form::rows::note(
        ui,
        "The Instancer's Variant Pick must be Point Map (adding from its stack sets it).",
    );
}

fn time_rows(ui: &mut Ui, t: &mut TimeOp) {
    number_row(
        ui,
        "Offset",
        &mut t.offset,
        " s",
        "Each copy's animation starts this much later",
    );
    number_row(
        ui,
        "Random Offset",
        &mut t.random_offset,
        " s",
        "Up to this much more either way, per copy",
    );
    number_row(
        ui,
        "Speed",
        &mut t.speed,
        " %",
        "How fast each copy's animation plays",
    );
    number_row(
        ui,
        "Random Speed",
        &mut t.random_speed,
        " %",
        "Up to this much faster or slower, per copy",
    );
}

fn filter_rows(ui: &mut Ui, f: &mut FilterOp) {
    let modes: Vec<(FilterBy, &str)> = FilterBy::ALL.iter().map(|m| (*m, m.label())).collect();
    crate::option_row::choice(ui, "point-filter-by", "Filter By", &mut f.by, &modes)
        .response
        .on_hover_text("What decides which points stay");
    match f.by {
        FilterBy::Falloff => number_row(
            ui,
            "Threshold",
            &mut f.threshold,
            "",
            "Points with less weight than this are hidden",
        ),
        FilterBy::Random => number_row(ui, "Keep", &mut f.keep, " %", "Share of points kept"),
        FilterBy::Attribute => {
            text_row(
                ui,
                "Attribute",
                &mut f.attribute,
                "A number attribute the points carry",
            );
            range_rows(ui, &mut f.low, &mut f.high, "kept range");
        }
    }
    crate::option_row::check(ui, "Invert", &mut f.invert)
        .on_hover_text("Hides the points that would stay, keeps the others");
}

fn align_rows(ui: &mut Ui, a: &mut AlignOp, items: &[(u64, String)]) {
    let modes: Vec<(AlignTo, &str)> = AlignTo::ALL.iter().map(|m| (*m, m.label())).collect();
    crate::option_row::choice(ui, "point-align-to", "Align To", &mut a.to, &modes)
        .response
        .on_hover_text("What the points turn towards");
    match a.to {
        AlignTo::Item => {
            let names: Vec<(u64, &str)> = items.iter().map(|(id, n)| (*id, n.as_str())).collect();
            crate::option_row::choice(ui, "point-align-target", "Target", &mut a.target, &names)
                .response
                .on_hover_text("The item the points aim at");
        }
        AlignTo::Direction => {
            vector_rows(
                ui,
                "Direction",
                &mut a.direction,
                "",
                "Aim direction, points' space",
            );
        }
        AlignTo::Velocity | AlignTo::Outward => {}
    }
    let axes = [(0u8, "X"), (1, "Y"), (2, "Z")];
    crate::option_row::choice(ui, "point-align-axis", "Axis", &mut a.axis, &axes)
        .response
        .on_hover_text("The copy's own axis that is aimed");
    vector_rows(
        ui,
        "Up",
        &mut a.up,
        "",
        "The next axis stays close to this direction",
    );
}

fn expression_rows(ui: &mut Ui, e: &mut ExpressionOp) {
    text_row(
        ui,
        "Attribute",
        &mut e.attribute,
        "Written by the expression: x, y, z move the point, scale scales it, \
         any other name is a number attribute",
    );
    ui.horizontal(|ui| {
        crate::option_row::label(ui, "Expression");
        crate::option_row::fill(ui, |ui| {
            let r = ui.add(crate::controls::field_edit::multiline(&mut e.text).desired_rows(2));
            crate::numeric_tab::register(ui, &r, Some(e.text.as_str()));
            r.on_hover_text(
                "Simulation rule language: @name reads an attribute, @x @y @z @id @age, \
                 frame, time, rand(), near(Item), if(a, b, c), smoothstep(...)",
            );
        });
    });
}
