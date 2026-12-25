use super::*;
use ocs_plugin_api::host::PreviewWire;

fn axis() -> Axis {
    Axis {
        handle: Handle::NULL,
        points: [[0.; 3], [8000., 0., 0.]],
        bulge: 0.,
        name: "А".into(),
        both: true,
        ends: [
            End {
                extension: 5.,
                reach: 5.,
                angle: 0.,
            },
            End {
                extension: 10.,
                reach: 15.,
                angle: 0.,
            },
        ],
        radius: 5.,
        height: 3.5,
        font: Font::standard(),
        annotative: true,
        scale: 1.,
        paper: 100.,
        style: DEFAULT.into(),
        raw: String::new(),
    }
}
#[test]
fn preview_and_print_share_both_marker_centres() {
    for paper in [1., 75., 100.] {
        let mut a = axis();
        a.paper = paper;
        let g = a.graphics(Some(24));
        assert_eq!(g["mode"], "append");
        assert_eq!(g["expected_rev"], 24);
        let circles: Vec<_> = a
            .wires()
            .into_iter()
            .filter_map(|w| match w {
                PreviewWire::Circle { center, radius, .. } => Some((center, radius)),
                _ => None,
            })
            .collect();
        assert_eq!(
            circles,
            vec![
                ([-10. * paper, 0., 0.], 5. * paper),
                ([8000. + 25. * paper, 0., 0.], 5. * paper)
            ]
        );
        let parts = g["parts"].as_array().unwrap();
        for (pt, r) in circles {
            assert!(parts.iter().any(|v| v["kind"] == "arc"
                && v["center"] == serde_json::json!(pt)
                && v["radius"] == r));
        }
    }
}
#[test]
fn angled_label_stays_horizontal_after_rotation() {
    let mut m = axis();
    m.both = false;
    m.points = [[0., 6000., 0.], [0.; 3]];
    m.ends[1].angle = 30_f64.to_radians();
    let g = m.graphics(None);
    let parts = g["parts"].as_array().unwrap();
    let arc = parts.iter().find(|v| v["kind"] == "arc").unwrap();
    let x = arc["center"][0].as_f64().unwrap();
    assert!((x - 1500. / 3f64.sqrt()).abs() < 1e-8);
    assert_eq!(arc["center"][1], -2500.);
    assert_eq!(parts.last().unwrap()["rotation_deg"], 0.);
    assert_eq!(parts.iter().filter(|v| v["kind"] == "text").count(), 1);
}
#[test]
fn patch_is_local_preserves_unknown_and_precise_fields() {
    let mut m = axis();
    m.raw = m.encode(697).unwrap().replace("|ie15|", "|ie15.0000|") + "|futureX";
    let mut next = m.clone();
    next.name = "Б".into();
    next.ends[1].angle = 0.25;
    assert_eq!(
        m.changed_record(&next, None).unwrap(),
        m.raw.replace("tn1А", "tn1Б").replace("mae0", "mae0.25")
    );
    assert!(m.raw.contains("tps697|tpr0"));
    next.name = "Б|tn2В".into();
    assert!(next.validate().is_err());
    assert!(m.changed_record(&next, None).is_err());
}
#[test]
fn rejects_broken_axes_and_nonfinite_scales() {
    let mut m = axis();
    assert!(m.validate().is_ok());
    m.points[1] = m.points[0];
    assert!(m.validate().is_err());
    m = axis();
    m.scale = f64::NAN;
    assert!(m.validate().is_err());
    m = axis();
    m.ends[0].angle = 46_f64.to_radians();
    assert!(m.validate().is_err());
    m = axis();
    m.annotative = false;
    m.scale = 2.;
    assert_eq!(m.factor(), 2.);
}
#[test]
#[ignore = "Нужен DWG с четырьмя осями в SPDS_AXIS_SAMPLE"]
fn dwg_records_match_writer_without_changing_original() {
    use ocs_plugin_api::host::document::acadrust::DwgReader;
    let doc = DwgReader::from_file(std::env::var("SPDS_AXIS_SAMPLE").unwrap())
        .unwrap()
        .read()
        .unwrap();
    let mut axes: Vec<_> = doc
        .model_space_entities()
        .filter_map(|e| read(&doc, e))
        .collect();
    axes.sort_by_key(|a| a.handle.value());
    assert_eq!(axes.len(), 4);
    for (a, (name, both)) in
        axes.into_iter()
            .zip([("1", false), ("2", false), ("3", true), ("А", false)])
    {
        assert_eq!(a.name, name);
        assert_eq!(a.both, both);
        assert_eq!(a.style, DEFAULT);
        assert_eq!(a.raw, a.encode(697).unwrap());
        assert_eq!(a.factor(), 75.);
    }
}

#[test]
fn radius_larger_than_first_reach_starts_at_bend() {
    let mut m = axis();
    m.radius = 9.;
    let wire = m
        .wires()
        .into_iter()
        .find(|w| matches!(w, PreviewWire::Circle { .. }))
        .unwrap();
    let PreviewWire::Circle { center, radius, .. } = wire else {
        unreachable!()
    };
    assert_eq!(radius, 900.);
    assert_eq!(center, [-1400., 0., 0.]);
}
#[test]
fn assigning_changes_style_reference_and_retains_marker_rotation() {
    let mut a = axis();
    a.ends[1].angle = 0.25;
    a.raw = a.encode(697).unwrap() + "|extraX";
    let mut b = a.clone();
    b.radius = 9.;
    b.style = patch(
        DEFAULT,
        &[
            ("id", "134426877089017270".into()),
            ("rd", "9".into()),
            ("as", "4".into()),
            ("fe", "6".into()),
            ("a2", "-20".into()),
        ],
    )
    .unwrap();
    b.ends[1].extension = 6.;
    let raw = a.changed_record(&b, None).unwrap();
    assert!(raw.contains("|si134426877089017270|r09|as4|"));
    assert!(raw.contains("|ef6|"));
    assert!(raw.contains("|mae0.25|"));
    assert!(raw.ends_with("|extraX"));
}

#[test]
fn arc_tangents_wrap_and_signed_sweeps() {
    let mut m = axis();
    m.bulge = (std::f64::consts::PI / 8.).tan();
    m.points = [[6000., 0., 0.], [0., 6000., 0.]];
    let near = |p, q| assert!(layout::norm(layout::delta(p, q)) < 1e-7, "{p:?} {q:?}");
    near(m.center(), [0.; 3]);
    near(m.tip(1).center, [-2500., 6000., 0.]);
    near(m.tip(0).center, [6000., -1000., 0.]);
    near(
        m.concentric([925., 3500., 0.]).unwrap().points[0],
        [3500., 0., 0.],
    );
    assert!(m.concentric([0., -10., 0.]).is_none());
    m.set_sweep(270_f64.to_radians()).unwrap();
    near(m.points[1], [0., -6000., 0.]);
    near(m.tip(1).center, [2500., -6000., 0.]);
    m.resize_arc(4000.).unwrap();
    m.set_sweep(-90_f64.to_radians()).unwrap();
    near(m.tip(1).center, [-2500., -4000., 0.]);
    assert!(m.set_sweep(0.).is_none());
    assert!(m.set_sweep(std::f64::consts::TAU).is_none());
    m.raw = m.encode(697).unwrap();
    let mut n = m.clone();
    n.ends[1].extension = 17.;
    assert_eq!(m.changed_record(&n, None).unwrap(), n.encode(697).unwrap());
}
