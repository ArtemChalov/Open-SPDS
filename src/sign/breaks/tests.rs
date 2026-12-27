use super::*;

pub(super) fn sample() -> Sign {
    let doc = CadDocument::new();
    let mut m = Sign::fresh(&doc, Break, Break.base()).unwrap();
    m.handle = Handle::new(27);
    m.paper = 1.;
    m.path = m.break_path(&[P(0., 0.), P(40., 0.)], P(50., 12.)).unwrap();
    m.check().unwrap();
    m
}
#[test]
fn fields_and_style_match_net() {
    let mut m = sample();
    assert_eq!(m.raw,"xd27|si27|ft0|fl0|ln5|ht10|hh12|of3|wr10|irFalse|dh10|dv10|sd0|ha1.5707963267949|hl40|anTrue|us1");
    assert_eq!(by_slot(27), Some(Break));
    m.raw.push_str("|zzРезерв");
    m.assign(&m.style.replace("wa10", "wa8").replace("zh10", "zh7"), &[])
        .unwrap();
    assert_eq!((m.n("wr"), m.n("ht")), (8., 7.));
    assert!(m.raw.ends_with("|zzРезерв"));
    assert_eq!(m.far(), (P(0., 12.), P(40., 12.)));
    let peak = m.profile().ink[3].at(1.);
    assert_eq!(peak.1, 3.5);
    m.set("ht", 19).unwrap();
    assert_eq!(m.profile().ink[3].at(1.), peak);
    m.style = m.style.replace("zh7", "zh12");
    assert_eq!(m.profile().ink[3].at(1.).1, 6.);
    assert_eq!(m.n("ht"), 19.);
}
#[test]
fn offset_and_independent_far_grips() {
    let mut m = sample();
    m.drag_break(102, P(-5., 31.)).unwrap();
    m.drag_break(103, P(52., 50.)).unwrap();
    assert_eq!(m.n("hh"), 13.);
    assert_eq!(m.n("hl"), 57.);
    assert!(m.n("ha") > PI / 2.);
    let (a, b) = m.far();
    assert!((a - P(-5., 12.)).len() < EPS && (b - P(52., 12.)).len() < EPS);
    let angle = m.n("ha");
    m.drag_break(105, P(18.5, -24.)).unwrap();
    assert_eq!(m.val("sd"), "0");
    assert_eq!((m.n("hh"), m.n("ha"), m.n("hl")), (26., angle, 57.));
    assert!((m.far().0 - P(-10., 24.)).len() < EPS);
    m.drag_break(104, P(25., 5.)).unwrap();
    assert!((m.far().0 - P(-5., 29.)).len() < EPS);
    m.drag_break(103, P(-6., 0.)).unwrap();
    assert!(m.check().is_err());
}
#[test]
fn wave_and_cylinder_meet_at_half_length() {
    let mut m = sample();
    m.set("ft", 1).unwrap();
    for dir in [X, Y, P(-0.6, 0.8)] {
        m.path.pts[1] = dir * 40.;
        let g = m.profile();
        for (i, s) in [(0, 1.), (1, -1.)] {
            let expected = dir * (10. + 20. * i as f64) + dir.n() * (2. * s);
            assert!((g.ink[i].at(0.5) - expected).len() < EPS);
        }
    }
    m.set("ft", 2).unwrap();
    for sd in [0, 1] {
        m.set("sd", sd).unwrap();
        let g = m.profile();
        for pair in g.ink[2..].windows(2) {
            assert!((pair[0].at(1.) - pair[1].at(0.)).len() < EPS)
        }
        assert!((g.ink[0].at(1.) - g.ink[1].at(0.)).len() < EPS);
        assert!((g.ink[1].at(1.) - m.path.pts[1] * 0.5).len() < EPS);
        assert!((g.ink.last().unwrap().at(1.) - m.path.pts[1]).len() < EPS);
    }
}
#[test]
fn paper_size_does_not_move_owners_or_far_line() {
    let mut m = sample();
    m.set("fl", 2).unwrap();
    let far = m.far();
    m.paper = 100.;
    m.path.pts[1] = X * 4000.;
    let g = m.profile();
    assert_eq!(g.ink[0].at(0.), P(-300., 0.));
    assert_eq!(g.ink[3].at(1.), P(1875., 500.));
    assert_eq!(m.far(), far);
    m.set("an", "False").unwrap();
    assert_eq!(m.profile().ink[0].at(0.), P(-3., 0.));
    m.set("ir", "True").unwrap();
    assert!(m.check().is_err());
    m.drag_break(101, P(40., -30.)).unwrap();
    m.drag_break(104, P(-4., -25.)).unwrap();
    m.drag_break(107, P(50., -37.)).unwrap();
    assert_eq!(m.outer(), (P(-4., 7.), P(44., -37.)));
}

#[test]
fn cylinder_endpoints_and_loop_directions() {
    for sd in [0, 1] {
        let mut m = sample();
        m.set("ft", 2).unwrap();
        m.set("fl", 2).unwrap();
        m.set("sd", sd).unwrap();
        for (id, p) in [(100, P(14., 3.)), (101, P(27., -12.))] {
            let raw = m.raw.clone();
            m.drag_break(id, p).unwrap();
            assert_eq!(m.raw, raw);
            let (c, d) = m.far();
            let ink = m.profile().ink;
            assert_eq!(ink.len(), 12);
            assert!((ink[0].at(0.) - m.path.pts[0]).len() < EPS);
            assert!((ink[6].at(0.) - d).len() < EPS);
            assert!((ink[11].at(1.) - c).len() < EPS);
        }
    }
}

#[test]
fn cylinder_unequal_boundaries_use_the_first_height_and_local_inset() {
    let mut m = sample();
    m.set("ft", 2).unwrap();
    m.set("fl", 2).unwrap();
    m.set("hl", 64).unwrap();
    m.set("hh", 25).unwrap();
    m.set("ha", 2.214297435588181).unwrap();
    m.style = m.style.replace("wa10", "wa4");
    for (sd, sign) in [(0, 1.), (1, -1.)] {
        m.set("sd", sd).unwrap();
        let g = m.profile();
        let (c, d) = m.far();
        // Каждая кромка имеет собственные 5 % отступа и общую полувысоту 5.
        for (i, start, end, offset) in [
            (0, P(0., 0.), P(40., 0.), P(2., 5. * sign)),
            (6, d, c, P(-3.2, -5. * sign)),
        ] {
            assert!((g.ink[i].at(1.) - start - offset).len() < EPS);
            assert!((g.ink[i + 5].at(0.) - end + P(offset.0, -offset.1)).len() < EPS);
            let Arc(_, _, _, turn) = g.ink[i + 1] else {
                panic!()
            };
            assert!((turn + sign * 2. * (1.0_f64 / 3.).atan()).abs() < EPS);
        }
    }
}

#[test]
fn dimensions_use_the_precision_of_xd27_after_dragging() {
    let mut m = sample();
    m.drag_break(102, P(6., 15.)).unwrap();
    assert_eq!(m.val("hh"), "13.4164078649987");
    assert_eq!(m.val("ha"), "1.10714871779409");
    m.set_break_dimension("hl", 0.0000125).unwrap();
    assert_eq!(m.val("hl"), "1.25E-05");
    m.set_break_dimension("hl", 0.0001).unwrap();
    assert_eq!(m.val("hl"), "0.0001");
    assert!(m.set_break_dimension("hl", f64::NAN).is_err());
}

#[test]
fn grip_uses_stored_angle_while_graphics_align_to_grid() {
    // Цилиндр 1:100. Контрольная правка ручки в AutoCAD 2024 со СПДС.NET.
    let mut m = sample();
    m.paper = 100.;
    m.set("ft", 2).unwrap();
    m.set("sd", 1).unwrap();
    m.path.pts = vec![P(22500., 10500.), P(22500., 6000.)];
    m.set_break_dimension("hl", 4500.).unwrap();
    m.set_break_dimension("hh", 2300.).unwrap();
    assert_eq!(m.far(), (P(20200., 10500.), P(20200., 6000.)));
    m.drag_break(102, P(20000., 11000.)).unwrap();
    assert_eq!(m.val("hh"), "2353.72045918796");
    assert_eq!(m.val("ha"), "1.78485701035872");
    assert_eq!(m.val("hl"), "4999.99999999999");
}
