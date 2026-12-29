use super::*;
use ocs_plugin_api::host::document::acadrust::DwgReader;
fn example(k: Kind) -> Sign {
    let doc = CadDocument::new();
    let c = k.catalog(&doc).unwrap();
    let mut m = Sign::fresh(&doc, k, c.current()).unwrap();
    m.paper = 1.;
    m.path = match k {
        Room => Path::new(vec![P(0., 0.), P(70., 0.), P(70., 57.), P(0., 57.)], true),
        Range => Path::new(vec![P(0., -10.), P(0., 0.), P(0., 12.)], false),
        _ => Path::new(vec![P(0., 0.), P(30., 10.)], false),
    };
    m.resize();
    m.place(P(12., 15.)).unwrap();
    m
}
#[test]
fn nine_catalogs_and_owner_shapes() {
    for k in KINDS {
        let mut m = example(k);
        assert_eq!(by_slot(k.slot()), Some(k));
        assert_eq!(m.val("si"), k.slot().to_string());
        assert_eq!(m.val("xd"), k.code());
        assert_eq!(matches!(m.shape(), Shape::Circle { .. }), k.circle());
        m.raw.push_str("|zzБудущее");
        m.set("us", "2").unwrap();
        assert!(m.raw.ends_with("|zzБудущее"));
        m.check().unwrap();
        assert!(m.set("us", "3|bad").is_err());
        assert!(m.graphics(None)["parts"].as_array().unwrap().len() >= 1)
    }
}
#[test]
fn room_units_arc_and_marker_follow_vertices() {
    let mut m = example(Room);
    assert_eq!(m.area_label(), "3,990 м²");
    m.set("ms", 1000000).unwrap();
    assert_eq!(m.area_label(), "0,004 м²");
    let p = m.marker().unwrap();
    for q in &mut m.path.pts {
        *q = *q + X * 12.
    }
    assert_eq!(m.marker().unwrap(), p + X * 12.);
    let c = Path {
        pts: vec![P(2., 0.), P(-2., 0.)],
        bulges: vec![1., 1.],
        closed: true,
    };
    assert!((c.area() - 4. * PI).abs() < EPS);
    assert!(geometry::crosses(
        &[P(0., 0.), P(10., 10.), P(10., 0.)],
        P(0., 10.),
        false
    ))
}
#[test]
fn copy_preview_keeps_the_source_and_already_updated_labels_unchanged() {
    let source = example(Slope);
    let mut dst = source.clone();
    dst.handle = Handle::new(0xAF);
    let mut next = dst.clone();
    next.place(P(12., 195.)).unwrap();
    let mut copies = CopyEdits::default();
    copies.extend(vec![(dst.clone(), next.clone())]);
    assert_eq!(copies.preview(&dst), Some(&next));
    assert_eq!(copies.preview(&source), None);
    assert_eq!(copies.preview(&next), None);
    dst.path.pts[0].0 += 1.;
    assert_eq!(copies.preview(&dst), None);
}

#[test]
fn slope_label_and_hole_quadrants() {
    let mut m = example(Slope);
    for (i, want) in ["1:3.00", "0.33", "33%", "333‰", "18°26'"]
        .into_iter()
        .enumerate()
    {
        m.set("vt", i).unwrap();
        assert!(m.graphics(None)["parts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["value"] == want || p["value"] == format!("\u{e949}{want}")))
    }
    let mut m = example(Hole);
    for i in 1..=4 {
        for j in 1..=4 {
            m.set(&format!("q{j}"), usize::from(i == j)).unwrap()
        }
        let g = m.graphics(None);
        let pts = g["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["kind"] == "fill")
            .collect::<Vec<_>>();
        let mid = &pts[pts.len() / 2]["points"][2];
        assert_eq!(mid[0].as_f64().unwrap() > 0., i == 2 || i == 3);
        assert_eq!(mid[1].as_f64().unwrap() > 0., i <= 2)
    }
}
#[test]
fn full_hole_fits_graphics_budget() {
    let mut m = example(Hole);
    for key in ["q1", "q2", "q3", "q4", "th"] {
        m.set(key, 1).unwrap();
    }
    m.set("rt", 0.71645).unwrap();
    m.budget().unwrap();
}

#[test]
fn fragment_leader_joins_nearest_end_of_shelf() {
    let mut m = example(Fragment);
    m.path = Path::new(vec![P(0., 0.), P(40., 0.)], false);
    m.set("fv", "Фрагмент 1").unwrap();
    for (x, left) in [(16., true), (-4., false)] {
        m.place(P(x, -25.)).unwrap();
        let g = m.graphics(None);
        let lines: Vec<_> = g["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["kind"] == "line")
            .collect();
        let (shelf, leader) = (lines[lines.len() - 1], lines[lines.len() - 2]);
        assert_eq!(leader["b"], shelf[if left { "a" } else { "b" }]);
    }
}

#[test]
fn invalid_scales_text_and_degenerate_shapes_are_rejected() {
    let mut m = example(Node);
    m.set("nn", "").unwrap();
    assert!(m.check().is_err());
    let mut m = example(Marker);
    m.set("sh", 4).unwrap();
    assert!(m.check().is_err());
    let mut m = example(Range);
    m.path.pts[1] = m.path.pts[0];
    assert!(m.check().is_err());
    let mut m = example(Fragment);
    m.set("us", 0).unwrap();
    assert!(m.check().is_err());
}
#[test]
fn endings_and_offsets_follow_the_inward_tangent() {
    let mut m = example(End);
    m.path = Path::new(vec![P(0., 0.), P(35., 0.)], false);
    for code in 0..29 {
        m.set("st", code).unwrap();
        m.set("et", code).unwrap();
        m.check().unwrap();
        let g = m.graphics(None);
        let parts = g["parts"].as_array().unwrap();
        assert_eq!(parts.len() == 1, code == 0);
        if code == 11 {
            assert_eq!(parts[1]["a"][0], 3.5);
            assert_eq!(parts[2]["a"][0], 31.5)
        }
        if code == 15 {
            assert_eq!(parts[1]["center"][0], -1.5);
            assert_eq!(parts.last().unwrap()["center"][0], 36.5)
        }
    }
}

#[test]
fn geometry_at_one_to_one_hundred() {
    for (kind, len) in [(Node, 6.), (Marker, 1200.), (Hole, 5.)] {
        let mut m = example(kind);
        m.paper = 100.;
        m.resize();
        assert!(((m.path.pts[1] - m.path.pts[0]).len() - len).abs() < EPS);
        assert_eq!(m.graphics(None)["mode"], "replace");
    }
}
fn sample(key: &str) -> Vec<Sign> {
    let doc = DwgReader::from_file(std::env::var(key).unwrap())
        .unwrap()
        .read()
        .unwrap();
    let items = doc
        .model_space_entities()
        .filter_map(|e| read(&doc, e))
        .collect::<Vec<_>>();
    assert_eq!(items.len(), 12);
    for k in KINDS {
        assert_eq!(
            items.iter().filter(|m| m.kind == k).count(),
            if matches!(k, Marker | Room | Hole) {
                2
            } else {
                1
            }
        )
    }
    items
}
#[test]
#[ignore]
fn reference_and_two_round_trips() {
    let first = sample("SPDS_SIGNS");
    let edited = sample("SPDS_SIGNS_EDITED");
    let back = sample("SPDS_SIGNS_BACK");
    for m in first {
        let returned = edited.iter().find(|x| x.handle == m.handle).unwrap();
        assert_eq!(returned.kind, m.kind);
        assert_eq!(returned.style, m.style);
        if m.kind == Node {
            assert_eq!(returned.val("sn"), "9")
        }
        if m.kind == Room {
            assert_eq!(returned.area_label(), m.area_label())
        }
    }
    let node = back.iter().find(|m| m.kind == Node).unwrap();
    assert_eq!(node.val("nn"), "8");
    assert!((node.path.pts[0] - P(41., 81.)).len() > 1.);
    assert!(back.iter().any(|m| m.kind == Room && m.val("rm") == "4"));
}

#[test]
fn split_crossing_tee_and_spur() {
    use geometry::Scene;
    let outer = Path::new(
        vec![P(10., 10.), P(90., 10.), P(90., 70.), P(10., 70.)],
        true,
    );
    let island = Path::new(
        vec![P(14., 14.), P(24., 14.), P(24., 24.), P(14., 24.)],
        true,
    );
    for (lo, hi) in [(1., 80.), (10., 70.)] {
        let lines = outer
            .edges()
            .chain(island.edges())
            .chain([
                (P(50., lo), P(50., hi), 0.),
                (P(50., 40.), P(40., 40.), 0.),
                (P(20., 10.), P(55., 10.), 0.),
            ])
            .collect::<Vec<_>>();
        let scene = Scene::boundaries(&lines);
        for (pt, area) in [
            (P(17., 17.), 100.),
            (P(26., 26.), 2400.),
            (P(75., 21.), 2400.),
        ] {
            assert!((scene.room(pt).unwrap().area() - area).abs() < EPS);
        }
        assert!(scene.room(P(17., 8.)).is_none());
    }
    let mut broken = outer.edges().collect::<Vec<_>>();
    broken[3].1 .1 += 3.;
    assert!(Scene::boundaries(&broken).room(P(20., 20.)).is_none())
}
#[test]
fn split_curves_preserve_circular_segments() {
    use geometry::Scene;
    let mut edges = vec![(P(34., 0.), P(-34., 0.), 1.), (P(-34., 0.), P(34., 0.), 1.)];
    assert!(Scene::boundaries(&edges).room(P(0., 0.)).is_none());
    edges.push((P(0., -50.), P(0., 50.), 0.));
    let scene = Scene::boundaries(&edges);
    for x in [-33.999, 33.999] {
        let p = scene.room(P(x, 0.)).unwrap();
        assert_eq!(p.pts.len(), 3);
        assert!((p.area() - PI * 578.).abs() < EPS);
        assert_eq!(
            p.bulges
                .iter()
                .filter(|g| (**g - (PI / 8.).tan()).abs() < EPS)
                .count(),
            2
        )
    }
    assert!(scene.room(P(33.999, 1.)).is_none());
    edges.pop();
    edges.extend([(P(68., 0.), P(0., 0.), 1.), (P(0., 0.), P(68., 0.), 1.)]);
    let lens = Scene::boundaries(&edges).room(P(17., 0.)).unwrap();
    assert!((lens.area() - 34f64.powi(2) * (2. * PI / 3. - 3f64.sqrt() / 2.)).abs() < EPS);
}

#[test]
#[ignore]
fn reference_curved_rooms_and_rotated_hatch() {
    let open = |key| {
        DwgReader::from_file(std::env::var(key).unwrap())
            .unwrap()
            .read()
            .unwrap()
    };
    let doc = open("SPDS_SIGN_PATHS");
    let mut areas = doc
        .model_space_entities()
        .filter_map(|e| read(&doc, e))
        .map(|m| m.area_label())
        .collect::<Vec<_>>();
    areas.sort();
    assert_eq!(areas, ["1,816 м²", "1,925 м²", "3,814 м²"]);
    let doc = open("SPDS_SIGN_VARIANTS");
    let signs = doc
        .model_space_entities()
        .filter_map(|e| read(&doc, e))
        .collect::<Vec<_>>();
    assert_eq!(signs.len(), 10);
    let m = signs.iter().find(|m| m.kind == Hole).unwrap();
    assert!((m.n("rt") - 0.770126608397603).abs() < EPS);
    let g = m.graphics(None);
    let point = &g["parts"][2]["b"];
    let u = P(point[0].as_f64().unwrap(), point[1].as_f64().unwrap()) - m.path.pts[0];
    assert!((u.ang() - m.n("rt") - PI / 2.).abs() < EPS);
    assert_eq!(
        signs
            .iter()
            .filter(|m| m.kind == Change && m.n("at") == 3.)
            .count(),
        2
    );
}

#[test]
fn ending_arcs_and_tail_offsets_match_control_dimensions() {
    let mut m = example(End);
    m.path = Path::new(vec![P(91., 90.), P(126., 90.)], false);
    m.set("a1", 5).unwrap();
    m.set("a2", 2).unwrap();
    m.set("st", 14).unwrap();
    m.set("et", 14).unwrap();
    let g = m.graphics(None);
    let parts = g["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 5);
    for (i, p) in parts.iter().enumerate().skip(1) {
        let size = if i <= 2 { 5. } else { 2. };
        let radius = p["radius"].as_f64().unwrap();
        let angle = p["end_deg"].as_f64().unwrap() - p["start_deg"].as_f64().unwrap();
        assert!((radius * 3f64.sqrt() - size / 2.).abs() < EPS);
        assert!((angle - 120.).abs() < EPS)
    }
    m.set("st", 25).unwrap();
    m.set("et", 26).unwrap();
    let g = m.graphics(None);
    for (i, x, y, tx) in [(1, 96., 89.47, 93.69), (2, 124., 89.47, 123.31)] {
        let pts = &g["parts"][i]["points"];
        assert!((pts[1][0].as_f64().unwrap() - x).abs() < EPS);
        assert!((pts[1][1].as_f64().unwrap() - y).abs() < EPS);
        assert!((pts[2][0].as_f64().unwrap() - tx).abs() < EPS);
    }
}
#[test]
fn all_room_categories_and_angle_minutes() {
    let mut m = example(Room);
    m.set("rm", 4).unwrap();
    for (i, cat) in ["А", "Б", "В1", "В2", "В3", "В4", "Г", "Д"]
        .iter()
        .enumerate()
    {
        m.set("et", i + 1).unwrap();
        assert!(m.graphics(None)["parts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["value"] == *cat))
    }
    let mut m = example(Slope);
    m.path = Path::new(vec![P(5., 90.), P(55., 105.)], false);
    m.set("vt", 4).unwrap();
    let label = if m.font.name.starts_with("GOST-2.304") && m.font.has_glyph('\u{e949}') {
        "\u{e949}16°41'"
    } else {
        "16°41'"
    };
    assert!(m.graphics(None)["parts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["value"] == label))
}

#[test]
fn node_number_retains_main_text_height_with_sheet() {
    let mut m = example(Node);
    m.set("sn", 9).unwrap();
    let g = m.graphics(None);
    let heights = g["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["height"].as_f64())
        .collect::<Vec<_>>();
    assert_eq!(heights, [3.5, 2.5])
}

#[test]
fn room_value_respects_separator_without_changing_area() {
    let mut m = example(Room);
    let area = m.area_label();
    for (input, expected) in [("1.23", "1,23 м²"), ("1,23", "1,23 м²"), ("7", "7 м²")] {
        m.set("tv", input).unwrap();
        assert_eq!(m.area_label(), area);
        let g = m.graphics(None);
        let parts = g["parts"].as_array().unwrap();
        assert!(parts.iter().any(|v| v["value"] == expected));
        let center = parts.iter().find(|p| p["kind"] == "arc").unwrap()["center"][1]
            .as_f64()
            .unwrap();
        let delta = if input == "7" {
            11.302651515151515
        } else {
            12.
        };
        assert!((center - 15. - delta).abs() < EPS);
    }
}

#[test]
fn anchor_history_requires_unambiguous_group() {
    let a = example(Slope);
    let mut b = a.clone();
    b.place(P(33., 22.)).unwrap();
    let history = || AnchorHistory {
        old: Anchors(vec![a.clone()]),
        new: Anchors(vec![b.clone()]),
    };
    let mut late = a.clone();
    late.path.pts[0] = P(15., 10.);
    assert_eq!(history().state(&Anchors(vec![late])).unwrap().0[0], a);
    assert_eq!(history().state(&Anchors(vec![b.clone()])).unwrap().0[0], b);
    let mut changed = a.clone();
    changed.set("vt", 4).unwrap();
    assert!(history().state(&Anchors(vec![changed])).is_none());
    assert!(history().state(&Anchors(vec![])).is_none());
    let ambiguous = AnchorHistory {
        old: Anchors(vec![a.clone()]),
        new: Anchors(vec![a.clone()]),
    };
    assert!(ambiguous.state(&Anchors(vec![a])).is_none());
}

#[test]
fn first_sign_supplies_all_catalogs_in_one_batch() {
    let doc = CadDocument::new();
    let cat = Marker.catalog(&doc).unwrap();
    let records = creation_records(&doc, &cat, 10);
    let mut names = vec![];
    for change in records {
        let DrawingChange::Record(r) = change else {
            panic!()
        };
        names.push(r.name);
    }
    assert_eq!(names.len(), KINDS.len() + 1);
    assert!(names.iter().any(|key| key == "spds.net.defstyles"));
    for k in KINDS {
        assert!(names.iter().any(|key| key == k.style_key()));
    }
    let minimal = creation_records(&doc, &cat, 1);
    assert_eq!(minimal.len(), 1);
    assert!(matches!(&minimal[0], DrawingChange::Record(r) if r.name==Marker.style_key()));
}

#[test]
fn view_catalogs_owner_keys_and_unknown_data() {
    let doc = CadDocument::new();
    let catalogs = creation_records(&doc, &View.catalog(&doc).unwrap(), 10);
    assert_eq!(catalogs.len(), 4);
    assert_eq!(Caption.key(), "spds.net.viewlabel");
    assert_eq!(Caption.style_key(), "spds.net.viewlable");
    for k in VIEWS {
        let mut m = example(k);
        assert_eq!(by_slot(k.slot()), Some(k));
        assert_eq!(m.val("xd"), k.code());
        assert_eq!(m.val("si"), k.slot().to_string());
        m.raw.push_str("|zzИсходные данные");
        m.set("sm", "12-а").unwrap();
        m.check().unwrap();
        assert!(m.raw.ends_with("|zzИсходные данные"));
        assert!(m.set("sm", "1|xx").is_err());
    }
}

#[test]
fn blank_section_and_degenerate_contour_rejected() {
    let mut m = example(Cut);
    assert!(m.check().is_err());
    m.set("sm", "1").unwrap();
    m.path = Path::new(vec![P::default(), X], false);
    m.check().unwrap();
    m.path.pts.push(X);
    assert!(m.check().is_err());
}

#[test]
fn sheet_and_prefix_on_one_end_only() {
    let mut m = example(Cut);
    m.set("pr", "p").unwrap();
    m.set("sh", "2").unwrap();
    m.set("sm", "А").unwrap();
    let labels = |m: &Sign| {
        m.graphics(None)["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p["value"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(&m), ["pА", " (2)", "А"]);
    m.set("ss", "False").unwrap();
    assert_eq!(labels(&m), ["А", "pА", " (2)"]);
    let mut c = example(Caption);
    c.set("pr", "p").unwrap();
    c.set("v2", 1).unwrap();
    assert_eq!(labels(&c), ["pА-А"]);
}

#[test]
fn view_direction_and_section_paper_scale() {
    let mut m = example(Cut);
    m.path = Path::new(vec![P::default(), X * 30., P(30., 15.), P(60., 15.)], false);
    m.set("sm", "2").unwrap();
    m.paper = 100.;
    m.set("us", "1.5").unwrap();
    m.check().unwrap();
    let g = m.graphics(None);
    let p = g["parts"].as_array().unwrap();
    assert_eq!(p.len(), 12);
    assert_eq!(p[1]["a"], serde_json::json!([-1200., 0., 0.]));
    assert_eq!(p[1]["b"], serde_json::json!([-1200., -1500., 0.]));
    let grips = m.grip_points();
    let label = grips.iter().find(|g| g.grip.grip_id == 98).unwrap();
    assert_eq!(label.grip.point, [-1799.1, -1498.5, 0.]);
    m.set("dr", 6).unwrap();
    assert_eq!(m.graphics(None)["parts"][1]["b"][1], 1500.);
    m.set("an", "False").unwrap();
    assert_eq!(m.graphics(None)["parts"][1]["b"][1], 15.);
}

#[test]
fn exported_section_preserves_stroke_width_and_corners() {
    let mut m = example(Cut);
    m.path = Path::new(vec![P(0., 0.), P(30., 0.), P(30., 40.), P(60., 80.)], false);
    for scale in [1., 100.] {
        m.paper = scale;
        let parts = m.export_parts(&CadDocument::new()).unwrap();
        let lines: Vec<_> = parts
            .iter()
            .filter_map(|p| p["vertices"].as_array())
            .collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].len(), 2);
        assert_eq!(lines[1].len(), 2);
        let arm = 8. * scale;
        let width = 0.5 * scale;
        let vertex = |x: f64, y: f64| serde_json::json!([x, y, 0., width, width]);
        assert_eq!(
            lines[2],
            &[vertex(30. - arm, 0.), vertex(30., 0.), vertex(30., arm)]
        );
        assert_eq!(
            lines[3],
            &[
                vertex(30., 40. - arm),
                vertex(30., 40.),
                vertex(30. + 0.6 * arm, 40. + 0.8 * arm)
            ]
        );
    }
}

#[test]
#[ignore]
fn reference_views_and_captions() {
    let doc = DwgReader::from_file(std::env::var("SPDS_VIEWS").unwrap())
        .unwrap()
        .read()
        .unwrap();
    let items = doc
        .model_space_entities()
        .filter_map(|e| read(&doc, e))
        .collect::<Vec<_>>();
    assert_eq!(items.len(), 6);
    for m in items {
        assert_eq!(m.style, m.kind.base());
        assert_eq!(m.font.name, "GOST-2.304_Type-B");
        match m.handle.value() {
            235 => assert_eq!(m.val("dr"), "6"),
            247 => assert!((m.n("x1") + 3.48216209948286).abs() < EPS),
            275 => assert_eq!(m.val("pr"), "p"),
            301 => assert_eq!(m.val("sh"), "3"),
            327 => assert_eq!(m.val("v2"), "1"),
            355 => assert_eq!(m.path.pts.len(), 4),
            _ => panic!(),
        }
    }
}

/// Сравнение в координатах модели до округления при выводе SVG.
#[test]
#[ignore]
fn reference_views_fonts_at_100() {
    let load_doc = |key| {
        DwgReader::from_file(std::env::var(key).unwrap())
            .unwrap()
            .read()
            .unwrap()
    };
    let source = load_doc("SPDS_VIEWS_FONTS");
    let exploded = load_doc("SPDS_VIEWS_PRIMITIVES");
    let mut labels: Vec<_> = exploded
        .model_space_entities()
        .filter_map(|e| if let E::Text(t) = e { Some(t) } else { None })
        .collect();
    assert_eq!(labels.len(), 236);
    let mut styles = std::collections::BTreeSet::new();
    let mut count = 0;
    let mut worst = 0_f64;
    for m in source
        .model_space_entities()
        .filter_map(|e| read(&source, e))
    {
        assert!((m.paper - 100.).abs() < 1e-8);
        count += 1;
        if m.kind == Cut {
            styles.insert((
                m.font.name.clone(),
                field(&m.style, "ta").unwrap().to_owned(),
            ));
        }
        let g = m.graphics(None);
        for part in g["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["kind"] == "text")
        {
            let xy = &part["at"];
            let (x, y) = (xy[0].as_f64().unwrap(), xy[1].as_f64().unwrap());
            let (i, delta) = labels
                .iter()
                .enumerate()
                .filter(|(_, t)| part["value"] == t.value && part["style"] == t.style)
                .map(|(i, t)| {
                    let d = (t.insertion_point.x - x)
                        .abs()
                        .max((t.insertion_point.y - y).abs())
                        .max((t.height - part["height"].as_f64().unwrap()).abs());
                    assert!((t.width_factor - part["width_factor"].as_f64().unwrap()).abs() < 1e-9);
                    (i, d)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or_else(|| panic!("Нет текста для {part}"));
            labels.swap_remove(i);
            worst = worst.max(delta);
            assert!(
                delta < 1e-5,
                "{:X} {part} отклонение {delta}",
                m.handle.value()
            );
        }
    }
    assert_eq!(count, 90);
    assert_eq!(styles.len(), 21);
    assert!(labels.is_empty());
    println!("236 TEXT, 21 сочетание стиля и выравнивания, наибольшее отклонение в модели {worst:.12} мм");
}
