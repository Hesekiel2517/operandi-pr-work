//! LXO import of rig logic: Logic, Math, Math Multi and Switch nodes wired
//! to each other, to several channels and to Visible, and a camera
//! switched through channel bundles.
//!
//! Every file is written by this test from the format's layout.
use operandi_core::{Editor, animation, evaluate, lxo};

type Record = ([u8; 4], Vec<u8>);

fn text(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    if !(s.len() + 1).is_multiple_of(2) {
        out.push(0);
    }
}
fn u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn f32(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&(v as f32).to_be_bytes());
}

fn chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(id);
    u32(out, data.len() as u32);
    out.extend_from_slice(data);
    if !data.len().is_multiple_of(2) {
        out.push(0);
    }
}

fn record(id: &[u8; 4], fill: impl FnOnce(&mut Vec<u8>)) -> Record {
    let mut d = Vec::new();
    fill(&mut d);
    (*id, d)
}

fn link(graph: &str, target: u32) -> Record {
    record(b"LINK", |d| {
        text(d, graph);
        u32(d, target);
        u32(d, 0);
    })
}

/// A wire from this item's `channel`; `place` counts the inputs of a
/// channel that takes several.
fn wire_at(channel: &str, to: u32, input: &str, place: u32) -> Record {
    channel_link("chanLinks", channel, to, input, place)
}

fn channel_link(graph: &str, channel: &str, to: u32, input: &str, place: u32) -> Record {
    record(b"CLNK", |d| {
        text(d, graph);
        text(d, channel);
        u32(d, to);
        text(d, input);
        u32(d, 0);
        u32(d, place);
    })
}

fn wire(channel: &str, to: u32, input: &str) -> Record {
    wire_at(channel, to, input, 0)
}

fn word(channel: &str, value: &str) -> Record {
    record(b"CHNS", |d| {
        text(d, channel);
        text(d, value);
    })
}

const NAMES: [&str; 12] = [
    "input1",
    "input2",
    "valueTrue",
    "valueFalse",
    "Option",
    "Set",
    "focalLen",
    "visible",
    "switch",
    "enable",
    "inputs",
    "min",
];

fn value(channel: &str, v: f64) -> Record {
    let index = NAMES.iter().position(|n| *n == channel).expect("named");
    record(b"CHAN", |d| {
        u16(d, index as u16);
        u16(d, 2);
        f32(d, v);
    })
}

fn user(name: &str) -> Record {
    record(b"UCHN", |d| {
        text(d, name);
        text(d, "integer");
    })
}

fn xyz(base: &str, v: [f64; 3]) -> Record {
    record(b"CHNV", |d| {
        text(d, base);
        u16(d, 2);
        u16(d, 3);
        for (axis, x) in ["X", "Y", "Z"].iter().zip(v) {
            text(d, axis);
            f32(d, x);
        }
    })
}

struct File(Vec<u8>);

impl File {
    fn new() -> File {
        let mut f = File(Vec::new());
        f.add(b"VRSN", |d| {
            u32(d, 16);
            u32(d, 0);
            text(d, "Test writer");
        });
        f.add(b"ENCO", |d| u32(d, 2));
        f.add(b"IASS", |_| ());
        f.add(b"TAGS", |d| text(d, "Default"));
        f.add(b"CHNM", |d| {
            u32(d, NAMES.len() as u32);
            NAMES.iter().for_each(|n| text(d, n));
        });
        f
    }
    fn add(&mut self, id: &[u8; 4], fill: impl FnOnce(&mut Vec<u8>)) {
        let mut d = Vec::new();
        fill(&mut d);
        chunk(&mut self.0, id, &d);
    }
    fn item(&mut self, kind: &str, id: u32, name: &str, records: &[Record]) {
        self.add(b"ITEM", |d| {
            text(d, kind);
            text(d, name);
            u32(d, id);
            for (rid, data) in records {
                d.extend_from_slice(rid);
                u16(d, data.len() as u16);
                d.extend_from_slice(data);
                if !data.len().is_multiple_of(2) {
                    d.push(0);
                }
            }
        });
    }
    /// A translation or rotation of item `of`.
    fn transform(&mut self, kind: &str, id: u32, of: u32, v: [f64; 3], more: &[Record]) {
        let base = if kind == "translation" { "pos" } else { "rot" };
        let mut all = vec![word("type", "core"), xyz(base, v), link("xfrmCore", of)];
        all.extend_from_slice(more);
        self.item(kind, id, "", &all);
    }
    fn import(mut self) -> lxo::Candidate {
        self.add(b"ACTN", |d| {
            text(d, "setup");
            text(d, "setup");
            u32(d, 2);
        });
        let mut out = b"FORM".to_vec();
        u32(&mut out, self.0.len() as u32 + 4);
        out.extend_from_slice(b"LXOB");
        out.extend_from_slice(&self.0);
        let mut go = |_: &str| true;
        lxo::parse(&out, &mut lxo::Control::new(&mut go)).expect("imports")
    }
}

struct Opened {
    editor: Editor,
    report: lxo::Report,
}

impl Opened {
    fn new(c: lxo::Candidate) -> Opened {
        Opened {
            editor: Editor {
                scene: c.scene,
                ..Default::default()
            },
            report: c.report,
        }
    }
    fn id(&self, name: &str) -> u64 {
        let mut all = self.editor.scene.items.iter();
        all.find(|i| i.name == name).expect("imported").id
    }
    fn choose(&mut self, channel: &str, v: f64) {
        let key = animation::ChannelKey::new(self.id("Panel"), channel);
        animation::write(&mut self.editor.scene, &key, v).unwrap();
    }
    fn read(&self, item: &str, channel: &str) -> f64 {
        let s = self.editor.evaluated(evaluate::Purpose::Final);
        let key = animation::ChannelKey::new(self.id(item), channel);
        animation::read(&s, &key).unwrap()
    }
    fn shown(&self, item: &str) -> bool {
        let s = self.editor.evaluated(evaluate::Purpose::Final);
        s.shows(s.item(self.id(item)).unwrap())
    }
    fn kinds(&self) -> Vec<&str> {
        let pieces = &self.editor.scene.animation.rig.pieces;
        pieces.iter().map(|p| p.kind.as_str()).collect()
    }
}

#[test]
fn logic_shows_and_hides_groups_by_an_option() {
    let mut f = File::new();
    // A schematic points at the channels it shows; that's no wire.
    let shows = |node, channel| channel_link("schmChan", "(none)", node, channel, 0);
    let shown: Vec<Record> = [20, 21]
        .into_iter()
        .flat_map(|n| ["input1", "input2", "valueTrue", "output"].map(|c| shows(n, c)))
        .collect();
    f.item("schmNode", 30, "", &shown);
    f.item(
        "locator",
        1,
        "Panel",
        &[
            user("Option"),
            value("Option", 1.),
            wire("Option", 20, "input1"),
            wire("Option", 21, "input1"),
        ],
    );
    // Saved hidden, as a file is that was last set to another option.
    f.item("groupLocator", 2, "Small", &[value("visible", 3.)]);
    f.item("groupLocator", 3, "Large", &[value("visible", 3.)]);
    f.item("locator", 4, "Part", &[link("parent", 3)]);
    f.item("groupLocator", 5, "Large Too", &[]);
    for (id, option, targets) in [(20, 1., &[2][..]), (21, 2., &[3, 5])] {
        let mut records = vec![
            word("operation", "equal"),
            value("input2", option),
            word("optionTrue", "outputTrue"),
            value("valueTrue", 1.),
            word("optionFalse", "outputFalse"),
            value("valueFalse", 3.),
        ];
        records.extend(targets.iter().map(|t| wire("output", *t, "visible")));
        f.item("cmLogic", id, "", &records);
    }
    let mut o = Opened::new(f.import());
    assert_eq!(o.kinds(), ["mod.logic", "mod.logic", "link"]);
    for (option, small, large) in [(1., true, false), (2., false, true), (3., false, false)] {
        o.choose("Option", option);
        let seen = ["Small", "Large", "Part", "Large Too"].map(|i| o.shown(i));
        assert_eq!(seen, [small, large, large, large], "option {option}");
    }
    assert!(o.report.omissions.is_empty(), "{:?}", o.report.omissions);
}

#[test]
fn nodes_keep_their_wires_to_each_other() {
    // (Option > 2 ? Option : 7) + 10 moves A, twice that moves B; the
    // first node's yes/no turns C.
    let mut f = File::new();
    f.item(
        "locator",
        1,
        "Panel",
        &[user("Option"), wire("Option", 20, "input1")],
    );
    for (id, name) in [(2, "A"), (3, "B"), (4, "C")] {
        f.item("locator", id, name, &[]);
        f.transform("translation", id + 10, id, [0.; 3], &[]);
    }
    f.item(
        "cmLogic",
        20,
        "",
        &[
            word("operation", "greaterThan"),
            value("input2", 2.),
            word("optionTrue", "outputA"),
            word("optionFalse", "outputFalse"),
            value("valueFalse", 7.),
            wire("output", 21, "input1"),
            wire("result", 14, "pos.X"),
        ],
    );
    f.item(
        "cmMathBasic",
        21,
        "",
        &[
            word("operation", "add"),
            value("input2", 10.),
            wire("output", 12, "pos.X"),
            wire_at("output", 22, "inputs", 0),
            wire_at("output", 22, "inputs", 1),
        ],
    );
    f.item(
        "cmMathMulti",
        22,
        "",
        &[word("operation", "add"), wire("result", 13, "pos.X")],
    );
    // Nothing reads this one.
    f.item("cmMathBasic", 23, "", &[word("operation", "mul")]);
    let mut o = Opened::new(f.import());
    for (option, a, c) in [(2., 17., 0.), (5., 15., 1.)] {
        o.choose("Option", option);
        let all = [("A", a), ("B", 2. * a), ("C", c)];
        for (item, want) in all {
            assert_eq!(o.read(item, "pos.X"), want, "{item} at option {option}");
        }
    }
    let left = &o.report.omissions;
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left["modifiers that drive nothing not imported"], 1);
}

#[test]
fn a_switch_takes_its_inputs_in_the_files_order_counting_from_one() {
    let mut f = File::new();
    f.item(
        "locator",
        1,
        "Panel",
        &[user("Option"), wire("Option", 20, "switch")],
    );
    f.item("locator", 2, "Out", &[]);
    f.transform("translation", 12, 2, [0.; 3], &[]);
    // Written in another order than their places.
    for (id, name, place) in [(3, "Third", 2), (4, "First", 0), (5, "Second", 1)] {
        f.item("locator", id, name, &[]);
        let at = [f64::from(place) + 1., 0., 0.];
        f.transform(
            "translation",
            id + 10,
            id,
            at,
            &[wire_at("pos.X", 20, "inputs", place)],
        );
    }
    f.item("cmSwitch", 20, "", &[wire("output", 12, "pos.X")]);
    let mut o = Opened::new(f.import());
    for option in 1..=3 {
        o.choose("Option", f64::from(option));
        assert_eq!(o.read("Out", "pos.X"), f64::from(option));
    }
}

#[test]
fn bundled_cameras_switch_place_direction_and_lens() {
    let mut f = File::new();
    f.item(
        "locator",
        1,
        "Panel",
        &[
            user("Option"),
            user("Set"),
            wire("Option", 40, "switch"),
            wire("Option", 41, "switch"),
            wire("Set", 42, "switch"),
        ],
    );
    let cameras = [
        ([1., 2., 3.], [0.3, -0.5, 0.2], 0.035),
        ([-4., 1., 6.], [-0.2, 0.9, 0.1], 0.05),
        ([0., 9., 2.], [-1.2, 0.1, -0.4], 0.085),
        ([5., 5., 5.], [0.4, 2.5, 0.6], 0.024),
    ];
    for (n, (at, turned, lens)) in (0u32..).zip(cameras) {
        let (id, bundle) = (2 + n, 30 + n);
        f.item(
            "camera",
            id,
            &format!("Camera {n}"),
            &[
                value("focalLen", lens),
                wire("wposMatrix", bundle, "A"),
                wire("wrotMatrix", bundle, "B"),
                wire("focalLen", bundle, "C"),
            ],
        );
        f.transform("translation", 10 + n, id, at, &[]);
        f.transform("rotation", 20 + n, id, turned, &[]);
        f.item(
            "shChannelBundle",
            bundle,
            "",
            &[wire_at("Out", 40 + n / 2, "inputs", n % 2)],
        );
    }
    f.item(
        "cmGenericSwitch",
        40,
        "",
        &[wire_at("output", 42, "inputs", 0)],
    );
    f.item(
        "cmGenericSwitch",
        41,
        "",
        &[wire_at("output", 42, "inputs", 1)],
    );
    f.item("cmGenericSwitch", 42, "", &[wire("output", 43, "In")]);
    f.item(
        "shChannelUnbundle",
        43,
        "",
        &[
            wire("A", 6, "wposMatrix"),
            wire("B", 6, "wrotMatrix"),
            wire("C", 6, "focalLen"),
        ],
    );
    // The switched camera sits in a group that stays at the origin.
    f.item("groupLocator", 7, "Shots", &[]);
    f.transform("translation", 50, 7, [0.; 3], &[]);
    f.item("camera", 6, "Shot", &[link("parent", 7)]);
    let mut o = Opened::new(f.import());
    assert!(o.report.omissions.is_empty(), "{:?}", o.report.omissions);
    for n in 0..4 {
        o.choose("Set", f64::from(n / 2 + 1));
        o.choose("Option", f64::from(n % 2 + 1));
        let s = o.editor.evaluated(evaluate::Purpose::Final);
        let place = |name: &str| s.world_matrix(o.id(name)).unwrap();
        let (want, got) = (place(&format!("Camera {n}")), place("Shot"));
        assert!(got.abs_diff_eq(want, 1e-6), "camera {n}: {got} / {want}");
        let lens = o.read(&format!("Camera {n}"), "focalLength");
        assert!((o.read("Shot", "focalLength") - lens).abs() < 1e-9);
    }
    // One Switch for each of seven numbers and three switches, and one
    // Math for each of the two options.
    let kinds = o.kinds();
    let count = |k: &str| kinds.iter().filter(|p| **p == k).count();
    assert_eq!((count("mod.switch"), count("mod.math")), (21, 2));
}

#[test]
fn a_world_place_wired_into_a_moved_group_is_left_out() {
    let mut f = File::new();
    f.item("locator", 4, "Lead", &[wire("wposMatrix", 30, "A")]);
    f.item(
        "shChannelBundle",
        30,
        "",
        &[wire_at("Out", 31, "inputs", 0)],
    );
    f.item("cmGenericSwitch", 31, "", &[wire("output", 32, "In")]);
    f.item("shChannelUnbundle", 32, "", &[wire("A", 5, "wposMatrix")]);
    f.item("groupLocator", 2, "Moved", &[]);
    f.transform("translation", 12, 2, [1., 0., 0.], &[]);
    f.item("locator", 5, "Follower", &[link("parent", 2)]);
    f.transform("translation", 15, 5, [0., 2., 0.], &[]);
    let o = Opened::new(f.import());
    assert_eq!(o.read("Follower", "pos.Y"), 2.);
    assert!(!o.kinds().contains(&"mod.switch"), "{:?}", o.kinds());
    let left = &o.report.omissions;
    let what = "modifiers driving channels Operandi doesn't have not imported";
    assert!(left.contains_key(what), "{left:?}");
}

#[test]
fn a_loop_or_an_unknown_input_leaves_the_channel_alone() {
    let mut f = File::new();
    f.item("locator", 1, "Panel", &[user("Option")]);
    f.item("locator", 2, "Out", &[]);
    f.transform("translation", 12, 2, [4., 5., 0.], &[]);
    let two = |a: Record, b: Record| vec![word("operation", "add"), a, b];
    f.item(
        "cmMathBasic",
        20,
        "",
        &two(wire("output", 21, "input1"), wire("output", 12, "pos.X")),
    );
    f.item("cmMathBasic", 21, "", &[wire("output", 20, "input1")]);
    f.item("cmSomethingNew", 22, "", &[wire("output", 23, "input1")]);
    f.item("cmMathBasic", 23, "", &[wire("output", 12, "pos.Y")]);
    let o = Opened::new(f.import());
    assert!(o.kinds().is_empty(), "{:?}", o.kinds());
    assert_eq!((o.read("Out", "pos.X"), o.read("Out", "pos.Y")), (4., 5.));
    let left = &o.report.omissions;
    assert_eq!(
        left["wires from nodes Operandi can't read not imported"], 2,
        "{left:?}"
    );
}
