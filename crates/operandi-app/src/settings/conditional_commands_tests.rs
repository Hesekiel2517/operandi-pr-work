//! Conditional commands (G12, IM-10): one key, a command by selection
//! mode and selected count.
use crate::settings::conditional_commands::{self as cc, Conditional};
use crate::tests::box_app;
use crate::*;

#[test]
fn cases_read_modes_counts_and_commands() {
    let case = cc::parse_case("polygon,edge 1+ => poly.bevel").unwrap();
    assert_eq!(case.modes, [false, true, true, false]);
    assert_eq!((case.min, case.max), (1, None));
    assert_eq!(case.command, "poly.bevel");
    let case = cc::parse_case("2-5 => Undo").unwrap();
    assert_eq!(case.modes, [true; 4]);
    assert_eq!((case.min, case.max), (2, Some(5)));
    let case = cc::parse_case("item 0 => Frame All").unwrap();
    assert_eq!((case.min, case.max), (0, Some(0)));
    assert!(cc::parse_case("faces => Undo").is_err());
    assert!(cc::parse_case("polygon Undo").is_err(), "needs =>");
    assert!(cc::parse_case("polygon =>").is_err());
    assert!(cc::parse_case("5-2 => Undo").is_err());
    // Comments and blank lines are left out.
    assert_eq!(
        cc::parse_cases("# flip or frame\n\npolygon 1+ => Flip\nany => Frame Selection")
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn the_first_matching_case_wins() {
    let cases = cc::parse_cases("polygon 1+ => Flip\npolygon => Frame All\nany => Frame Selection")
        .unwrap();
    assert_eq!(cc::pick(&cases, Mode::Polygon, 3), Some("Flip"));
    assert_eq!(cc::pick(&cases, Mode::Polygon, 0), Some("Frame All"));
    assert_eq!(cc::pick(&cases, Mode::Edge, 3), Some("Frame Selection"));
    let only_items = cc::parse_cases("item 2+ => Undo").unwrap();
    assert_eq!(cc::pick(&only_items, Mode::Item, 1), None);
}

#[test]
fn a_key_runs_the_case_for_the_selection_and_says_when_none_fits() {
    let mut a = box_app();
    let conditionals = vec![Conditional {
        name: "Mark".into(),
        cases: "polygon 1+ => select.all\npolygon 0 => Hide Selected".into(),
    }];
    std::fs::write(
        a.conditional_commands_path(),
        serde_json::to_vec(&conditionals).unwrap(),
    )
    .unwrap();
    a.run(Command::Mode(Mode::Polygon));
    a.execute("select.drop polygon");
    assert_eq!(a.selected_count(), 0);
    a.execute("operandi.key.conditional name:Mark");
    assert!(!a.status.contains("no case"), "{}", a.status);
    a.run(Command::Mode(Mode::Edge));
    a.execute("operandi.key.conditional name:Mark");
    assert!(a.status.contains("no case for Edge"), "{}", a.status);
    a.execute("operandi.key.conditional name:Nope");
    assert!(
        a.status.contains("no conditional command named Nope"),
        "{}",
        a.status
    );
}

#[test]
fn the_input_map_saves_conditionals_with_the_keys_and_refuses_bad_cases() {
    let mut a = Operandi::empty();
    a.open_input_map();
    a.input_map_ui.conditionals_draft = Some(vec![Conditional {
        name: "Bad".into(),
        cases: "faces => Undo".into(),
    }]);
    a.save_input_map();
    assert!(a.status.contains("Bad"), "{}", a.status);
    assert!(
        cc::load(&a.conditional_commands_path()).is_empty(),
        "nothing written"
    );
    a.input_map_ui.conditionals_draft = Some(vec![Conditional {
        name: "Good".into(),
        cases: "any => Undo".into(),
    }]);
    a.save_input_map();
    assert_eq!(cc::load(&a.conditional_commands_path())[0].name, "Good");
}
