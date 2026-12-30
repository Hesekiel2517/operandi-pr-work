//! A refused line fails for the script that ran it: every line here only
//! wrote the refusal on the status line, so `operandi.run` answered True.
use crate::tests::box_app;
use crate::*;
use operandi_core::Source;

/// Each line names something that isn't there, or a value the command
/// doesn't take.
const REFUSED: [&str; 46] = [
    "operandi.pen.create json:{zz_none}",
    "operandi.uv.preset id:{zz_none}",
    "poly.drill mode:{zz_none} axis:{zz_none}",
    "poly.solidDrill mode:{zz_none}",
    "poly.subdivide type:{zz_none}",
    "scale.absolute mode:{zz_none}",
    "vert.center axis:{zz_none}",
    "vert.new x:{zz_none} y:{zz_none} z:{zz_none}",
    "vert.reorder mode:{zz_none}",
    "tool.handleStyle style:{zz_none}",
    "layout.restore name:{zz_none}",
    "operandi.form.revert form:{zz_none}",
    "operandi.layout.move layout:{zz_none} index:999999",
    "operandi.layout.setKey action:{zz_none}",
    "operandi.layout.zone zone:{zz_none}",
    "operandi.panel.kind kind:{zz_none}",
    "operandi.panel.popover panel:{zz_none}",
    "operandi.panel.show kind:{zz_none}",
    "operandi.viewport.delete name:{zz_none}",
    "operandi.viewport.use name:{zz_none}",
    "backdrop.size width:{zz_none}",
    "item.pattern action:{zz_none}",
    "operandi.graph.openLevel level:{zz_none}",
    "operandi.nodeMaterial.import filename:{/zz/none.png}",
    "operandi.nodeMaterial.setDefault graph:999999 input:{zz_none} value:{zz_none}",
    "operandi.paint.psdLayer layer:999999",
    "operandi.texture.loadImage layer:999999",
    "dircache.copy source:{/zz/none.png}",
    "file.duplicate newName:{zz_none}",
    "file.rename newName:{zz_none}",
    "layout.window hash:{zz_none}",
    "operandi.pbview.kindFilter kind:{zz_none}",
    "operandi.toolPreset.delete preset:{zz_none}",
    "operandi.toolPreset.duplicate preset:{zz_none}",
    "operandi.toolPreset.save preset:{zz_none} row:{zz_none}",
    "pbview.basePathAdd path:{/zz/none.png}",
    "pbview.mode mode:{zz_none}",
    "pbview.sortMode mode:{zz_none}",
    "operandi.lwFile action:{zz_none} file:{/zz/none.png}",
    "operandi.scene.current index:999999",
    "usd.setVariant set:{zz_none} variant:{zz_none}",
    "operandi.key.bind key:{zz_none} command:{zz_none}",
    "operandi.key.conditional name:{zz_none}",
    "operandi.key.query key:{zz_none}",
    "operandi.key.unbind key:{zz_none}",
    "pref.value name:{zz_none} value:{zz_none}",
];

#[test]
fn a_refused_line_fails_for_the_script_that_ran_it() {
    let mut a = box_app();
    let mut wrong = Vec::new();
    for line in REFUSED {
        match a.execute_reporting(Source::Script, line) {
            Ok(()) => wrong.push(format!("{line} passed: {}", a.status)),
            Err(why) if why == "Unknown command" => wrong.push(format!("{line}: {why}")),
            // The person reads the same words on the status line.
            Err(why) if why != a.status => wrong.push(format!("{line}: {why} / {}", a.status)),
            Err(_) => {}
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_line_after_a_refused_one_still_works() {
    let mut a = box_app();
    for line in [
        "vert.center axis:x",
        "tool.handleStyle style:basic",
        "layout.restore name:Model",
        "pbview.mode mode:list",
        "pref.value input.tooltipDelay ?",
    ] {
        assert!(
            a.execute_reporting(Source::Script, "vert.center axis:nowhere")
                .is_err()
        );
        assert_eq!(a.execute_reporting(Source::Script, line), Ok(()), "{line}");
    }
}
