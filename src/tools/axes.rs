use super::*;

// Пропускаем буквы, не применяемые для координационных осей.
const LETTERS: &str = "АБВГДЕЖИКЛМНПРСТУФШЭЮЯ";
pub fn serial(first: &str, offset: usize) -> String {
    if offset == 0 {
        return first.into();
    }
    let prefix = first.trim_end_matches(|c: char| c.is_ascii_digit());
    if let Ok(n) = first[prefix.len()..].parse::<u64>() {
        return format!("{prefix}{}", n.saturating_add(offset as u64));
    }
    let letters: Vec<_> = LETTERS.chars().collect();
    if let Some(i) = letters.iter().position(|c| first == c.to_string()) {
        let n = i + offset;
        return letters[n % letters.len()]
            .to_string()
            .repeat(1 + n / letters.len());
    }
    format!("{first}{}", offset + 1)
}
fn steps(v: &str) -> Result<Vec<f64>> {
    let bad = "Шаги задаются в мм через точку с запятой. Пример 2*6000;3000. До 99 пролётов.";
    let mut list = vec![0.];
    for term in v.split(';') {
        let term = term.replace(['×', 'х', 'x'], "*");
        let (n, value) = term.split_once('*').unwrap_or(("1", &term));
        let n = n.trim().parse::<usize>().map_err(|_| bad)?;
        let value = value
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| bad)?;
        if !(1..=99).contains(&n) || list.len() + n > 100 || !(0.001..=1e9).contains(&value) {
            return Err(bad);
        }
        for _ in 0..n {
            list.push(list.last().unwrap() + value)
        }
    }
    Ok(list)
}
pub fn validate(k: Kind, o: &Opt) -> Result<()> {
    steps(o.t("dy"))?;
    if k == Grid {
        steps(o.t("dx"))?;
    }
    Ok(())
}
fn straight(d: &mut Drawing, tag: &str, mark: &str, a: P, b: P, both: bool, dims: bool) {
    let u = (b - a).unit() * d.s;
    let r = d.s * 5.;
    let start = a - u * if dims { 12. } else { 5. };
    let end = b + u * 5.;
    d.axis(start, end);
    d.bubble(tag, mark, start - u * 5., r);
    if both {
        d.bubble(&format!("{tag}B"), mark, end + u * 5., r)
    }
}
fn curved(d: &mut Drawing, tag: &str, mark: &str, c: P, r: f64, angles: [f64; 2], both: bool) {
    let [a, b] = angles;
    let v = (b - a).signum() * 5. * d.s;
    if (b - a).abs() >= TAU - EPS {
        d.arc(c, r, 0., PI, true);
        d.arc(c, r, PI, TAU, true);
        let p = c + P::at(a) * r;
        let u = P::at(a) * (5. * d.s);
        d.line(p, p + u);
        d.bubble(tag, mark, p + u * 2., 5. * d.s);
    } else {
        d.arc(c, r, a.min(b), a.max(b), true);
        d.bubble(tag, mark, c + P::at(a) * r - P::at(a).n() * v, 5. * d.s);
        if both {
            d.bubble(
                &format!("{tag}B"),
                mark,
                c + P::at(b) * r + P::at(b).n() * v,
                5. * d.s,
            );
        }
    }
}
pub fn build(d: &mut Drawing, k: Kind, o: &Opt, p: &[P]) -> Result<()> {
    let base = p[0];
    let both = o.b("ends");
    match k {
        ArcAxis => {
            let r = (p[1] - base).len();
            let a = (p[1] - base).ang();
            let b = (p[2] - base).ang();
            let span = if o.b("reverse") {
                -((a - b).rem_euclid(TAU))
            } else {
                (b - a).rem_euclid(TAU)
            };
            if r < EPS || (p[2] - base).len() < EPS || !(EPS..TAU - EPS).contains(&span.abs()) {
                return Err("Укажите другой конец дуги.");
            }
            curved(d, "AXIS", o.t("mark"), base, r, [a, a + span], both)
        }
        Grid => {
            let x = steps(o.t("dx"))?;
            let y = steps(o.t("dy"))?;
            let u = P::at(o.n("angle").to_radians());
            for (key, t, v, list, len) in [
                ("x", u, u.n(), &x, *y.last().unwrap()),
                ("y", u.n(), u, &y, *x.last().unwrap()),
            ] {
                for (i, &dist) in list.iter().enumerate() {
                    let a = base + t * dist;
                    let mark = serial(o.t(key), i);
                    straight(
                        d,
                        &format!("{}{i}", key.to_uppercase()),
                        &mark,
                        a,
                        a + v * len,
                        both,
                        o.b("dims"),
                    );
                    if o.b("dims") && i > 0 {
                        let span = dist - list[i - 1];
                        let end = a - v * (8. * d.s);
                        let begin = end - t * span;
                        let tick = (t + v) * d.s;
                        d.line(begin, end);
                        d.line(end - tick, end + tick);
                        if i == 1 {
                            d.line(begin - tick, begin + tick)
                        }
                        let angle = (t.ang() + PI * 0.5).rem_euclid(PI) - PI * 0.5;
                        d.text(
                            &format!("DIM{}{i}", key.to_uppercase()),
                            &format!("{span}"),
                            (begin + end) * 0.5 + v * (2. * d.s),
                            2.5 * d.s,
                            span * 0.9,
                            angle,
                        );
                    }
                }
            }
        }
        Polar => {
            let a = o.n("angle").to_radians();
            let sweep = o.n("sweep").to_radians();
            let r = o.n("radius");
            let rings = steps(o.t("dy"))?;
            let n = o.count();
            let step = sweep / (if sweep >= TAU - EPS { n } else { n - 1 }) as f64;
            for i in 0..n {
                let u = P::at(a + i as f64 * step);
                let outer = base + u * (r + rings.last().unwrap());
                straight(
                    d,
                    &format!("R{i}"),
                    &serial(o.t("x"), i),
                    outer,
                    base + u * r,
                    both,
                    false,
                )
            }
            for (i, dr) in rings.iter().enumerate() {
                let start = if sweep >= TAU - EPS {
                    a + step * 0.5
                } else {
                    a
                };
                curved(
                    d,
                    &format!("C{i}"),
                    &serial(o.t("y"), i),
                    base,
                    r + dr,
                    [start, start + sweep],
                    both,
                )
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}
#[test]
fn spacing_and_marks() {
    assert_eq!(
        steps("2х6000;3000,5").unwrap(),
        vec![0., 6000., 12000., 15000.5]
    );
    for bad in ["0", "-2", "nan", "2*1;", "200*1", "1*1*1"] {
        assert!(steps(bad).is_err())
    }
    assert_eq!(serial("И", 1), "К");
    assert_eq!(serial("Я", 1), "АА");
    assert_eq!(serial("К-9", 1), "К-10");
}
