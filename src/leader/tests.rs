use super::*;
use ocs_plugin_api::host::document::acadrust::DwgReader;

fn item(kind: Kind) -> Leader {
    let extra = match kind {
        Position => "vr2|t1А-1|t2|tr0|tp23.5|or0|at5|as3",
        Multi => "txА|txБ|or0|at5|as3",
        Linear => "t112|t2|so50",
        Node => "nn1|sn2|naАС|tph22.5|to0|rh8|rv5",
        Comb => "t1А|t2|or0|at5|as3|ls0|la0.785398163397448",
        Chain => "t1А|t2|or0|at5|as3|ap5",
        Cut => "vr2|nn1|sn|na|tph22.5|to1|hf20|ll30|ht0",
    };
    Leader {
        kind,
        handle: Handle::NULL,
        pts: vec![[0.; 3], [30., 30., 0.]],
        raw: format!(
            "xd{}|si134427085659982113|{}|{}3.5|ta2|anTrue|us1|zzСохранить",
            kind as usize,
            extra,
            kind.height()
        ),
        style: "oh1.5|ov0.9|ho3|hl10|ht1|ot2|on1".into(),
        font: Font::standard(),
        small: Font::standard(),
        paper: 1.,
    }
}
#[test]
fn short_comb_and_chain_shelves_match_the_exported_reference() {
    for kind in [Comb, Chain] {
        let mut m = item(kind);
        for k in [1., 100.] {
            m.paper = k;
            let g = m.graphics(None);
            let line = g["parts"].as_array().unwrap().iter().rev()
                .find(|p| p["kind"] == "line").unwrap();
            let length = (line["b"][0].as_f64().unwrap() - line["a"][0].as_f64().unwrap()).abs();
            assert!((length - 10.7 * k).abs() < 1e-8);
        }
    }
}

#[test]
fn seven_owners_have_valid_parts_and_scale_text_only_when_annotative() {
    for k in KINDS {
        let mut m = item(k);
        let at = m.pts.clone();
        for (paper, an, h) in [
            (1., "True", 3.5),
            (100., "True", 350.),
            (100., "False", 3.5),
        ] {
            m.paper = paper;
            m.set("an", an).unwrap();
            m.check().unwrap();
            let g = m.graphics(None);
            assert_eq!(
                g["mode"],
                if matches!(k, Linear | Cut) {
                    "replace"
                } else {
                    "append"
                }
            );
            assert_eq!(
                g["parts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|p| p["kind"] == "text")
                    .unwrap()["height"],
                h
            );
            assert_eq!(m.pts, at);
            assert_eq!(m.val("si"), "134427085659982113");
            assert_eq!(m.val("zz"), "Сохранить");
        }
    }
}
#[test]
fn multiline_keeps_order_empty_lines_and_adjacent_fields() {
    let mut m = item(Multi);
    m.many("tx", vec!["А".into(), String::new(), "Б".into()])
        .unwrap();
    assert!(m.raw.contains("|txА|tx|txБ|or0|"));
    m.check().unwrap();
    let before = m.clone();
    assert!(m.many("tx", vec!["А|Б".into()]).is_err());
    assert_eq!(m, before);
    m.many("tx", vec!["null %%p %%d %%c".into()]).unwrap();
    m.check().unwrap();
    assert!(m.graphics(None).to_string().contains("null ± ° Ø"));
}
#[test]
fn eight_arrowheads_have_supported_fill_sizes() {
    let mut m = item(Position);
    for i in 0..ARROWS.len() {
        m.set("at", i).unwrap();
        m.check().unwrap();
        for part in m.graphics(None)["parts"].as_array().unwrap() {
            if part["kind"] == "fill" {
                assert!(matches!(part["points"].as_array().unwrap().len(), 3 | 4));
            }
        }
    }
}
#[test]
fn rejects_both_limits_before_commit() {
    let mut m = item(Position);
    m.save_vectors((1..=128).map(|i| [i as f64, 1., 0.]).collect())
        .unwrap();
    assert!(m.check().unwrap_err().contains("256"));
    let mut m = item(Multi);
    m.many("tx", vec!["Ж".repeat(2000); 18]).unwrap();
    assert!(m.check().unwrap_err().contains("64"));
}
#[test]
fn parallel_mark_projects_and_preserves_readability() {
    let mut m = item(Linear);
    m.shift(102, [4., 11., 0.]).unwrap();
    assert!((m.n("so") - 25.).abs() < 1e-10);
    assert_eq!(m.graphics(None)["parts"][0]["rotation_deg"], 45.);
    m.pts.reverse();
    assert!(
        (m.graphics(None)["parts"][0]["rotation_deg"]
            .as_f64()
            .unwrap()
            - 45.)
            .abs()
            < 1e-8
    );
}
#[test]
fn position_branch_tip_fixed_on_move_and_angle_in_degrees() {
    let mut m = item(Position);
    m.shift(104, [12., 0., 0.]).unwrap();
    m.shift(101, [50., 60., 0.]).unwrap();
    assert_eq!(m.vectors().unwrap(), [[-38., -60., 0.]]);
    m.shift(103, [60., 70., 0.]).unwrap();
    assert!((m.n("tr") - 45.).abs() < 1e-10);
    m.flip().unwrap();
    assert!(m.left());
    assert_eq!(m.pts[1], [-50., 60., 0.]);
}
#[test]
fn node_radius_hits_arc_and_straight_sides() {
    assert_eq!(draw::radius([1., 0., 0.], 8., 5.), 8.);
    assert_eq!(draw::radius([0., 1., 0.], 8., 5.), 5.);
    let mut m = item(Node);
    assert!(m.node_at([0.; 3], [1., 0., 0.]).is_err());
    m.node_at([0.; 3], [30., 30., 0.]).unwrap();
    m.shift(102, [6., 14., 0.]).unwrap();
    assert!(norm(m.node_center()) < 1e-8);
}
#[test]
fn additional_tips_have_different_origins() {
    let mut c = item(Comb);
    c.shift(104, [10., 0., 0.]).unwrap();
    assert_eq!(c.vectors().unwrap(), [[10., 0., 0.]]);
    assert!((c.pts[2][0] - 40.).abs() < 1e-10);
    let mut m = item(Chain);
    m.shift(104, [10., 0., 0.]).unwrap();
    assert!((m.distances().unwrap()[1] - 5. * 2f64.sqrt()).abs() < 1e-10);
    let mut cut = item(Cut);
    cut.shift(101, [0., 40., 0.]).unwrap();
    assert_eq!(cut.pts[1], [0., 1., 0.]);
    assert_eq!(cut.n("hf"), 40.);
    cut.paper = 100.;
    cut.shift(102, [0., 3040., 0.]).unwrap();
    assert_eq!(cut.n("ll"), 30.);
}
fn fixture(key: &str) -> Vec<Leader> {
    let doc = DwgReader::from_file(std::env::var(key).unwrap())
        .unwrap()
        .read()
        .unwrap();
    let mut items: Vec<_> = doc
        .model_space_entities()
        .filter_map(|e| read(&doc, e))
        .collect();
    items.sort_by_key(|m| m.kind as usize);
    assert_eq!(items.iter().map(|m| m.kind).collect::<Vec<_>>(), KINDS);
    for m in &items {
        assert_eq!(m.val("si"), catalog::id(&m.style));
    }
    items
}
#[test]
#[ignore]
fn seven_returned_texts_styles_and_angles() {
    let a = fixture("SPDS_LEADERS_RETURN");
    let b = fixture("SPDS_LEADERS_STYLE");
    for (m, n) in a.iter().zip(&b) {
        assert_eq!(m.handle, n.handle);
        assert_eq!(m.pts, n.pts);
        assert_eq!(m.rows(), n.rows());
        assert_eq!(m.val("si"), n.val("si"));
        assert_eq!(n.val("si").len(), 18);
        assert_eq!(n.val("ta"), "1");
        assert_eq!(m.param("oh"), 2.);
        assert_eq!(n.param("oh"), if n.kind == Position { 4. } else { 2. });
    }
    assert_eq!(b[0].n("tr"), 30.);
    assert_eq!(b[1].rows(), ["Плитка 10", "Стяжка 50", "Бетон 120"]);
    assert_eq!(b[4].vectors().unwrap(), [[21., 0., 0.], [44., 5., 0.]]);
    assert_eq!(b[5].distances().unwrap().len(), 2);
}
#[test]
#[ignore]
fn seven_original_and_edited_dwg() {
    let a = fixture("SPDS_LEADERS");
    let b = fixture("SPDS_LEADERS_BACK");
    for (i, (m, n)) in a.iter().zip(&b).enumerate() {
        assert_eq!(n.rows()[0], (31 + i).to_string());
        assert_eq!(m.val("si"), n.val("si"));
        assert_eq!(n.val("ta"), "0");
        assert_eq!(m.pts.len(), n.pts.len());
        for (u, v) in m.pts.iter().zip(&n.pts) {
            assert!(norm(delta(*u, *v)) < 1e-9);
        }
    }
    let more = fixture("SPDS_LEADERS_EXTRA");
    assert_eq!(more[0].vectors().unwrap().len(), 1);
    assert_eq!(more[4].n("ls"), 2.);
    assert_eq!(more[6].n("ht"), 1.);
}
