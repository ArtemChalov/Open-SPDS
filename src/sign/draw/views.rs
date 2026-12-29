//! Угол взгляда берём из вершин владельца. Текст остаётся горизонтальным.
//! Графика и ручки используют один расчёт конца стрелки и центра марки.
use super::*;

struct Arrow {
    root: P,
    outward: P,
    tip: P,
    tail: P,
    label: P,
}

fn stroke(v: &mut Parts, a: P, b: P, width: f64) {
    let n = (b - a).unit().n() * (width * 0.5);
    fill(v, &[a + n, b + n, b - n, a - n])
}

// В DWG храним осевую линию штриха. У экранных трапеций на изломе
// скошенные торцы, из их середин нельзя восстановить исходный угол.
fn cut_stroke(v: &mut Parts, path: &[P], width: f64) {
    let vertices: Vec<_> = path.iter().map(|p| [p.0, p.1, 0., width, width]).collect();
    v.push(json!({"kind":"polyline","vertices":vertices}));
}

impl Sign {
    fn view_arrow(&self, second: bool) -> Arrow {
        let path = &self.path.pts;
        let s = self.factor();
        let last = path.len() - 1;
        let (root, u) = if second {
            (path[last], (path[last] - path[last - 1]).unit())
        } else {
            (path[0], (path[0] - path[1]).unit())
        };
        let (tip, dir, away) = if self.kind == Cut {
            let side = if self.val("dr") == "5" { -1. } else { 1. };
            (
                root + u * ((self.st("m1") - self.st("ao")) * s),
                u.n() * (if second { side } else { -side }),
                u,
            )
        } else {
            (root, u * (-1.), u.n())
        };
        let tail = tip + dir * (self.st("al") * s);
        let offset = if second {
            P(self.n("x2"), self.n("y2"))
        } else {
            P(self.n("x1"), self.n("y1"))
        };
        // x1, y1 и x2, y2 записаны в единицах модели, отдельно от
        // базового выноса марки на 4 мм на бумаге.
        let label = tail + away * (4. * s) + offset;
        Arrow {
            root,
            outward: u,
            tip,
            tail,
            label,
        }
    }

    fn view_text(&self, v: &mut Parts, center: P, details: bool) {
        let s = self.factor();
        let mark = self.val("sm");
        let mut title = if details {
            format!("{}{mark}", self.val("pr"))
        } else {
            mark.to_owned()
        };
        if self.kind == Caption && self.val("v2") == "1" {
            title.push('-');
            title.push_str(mark);
        }
        let h = self.n("th1") * s;
        let (w, height) = self.font.label_size(&title, h);
        let baseline = center - P(w, height) * 0.5;
        let mut emit = |at: P, value: &str, height: f64| {
            v.push(json!({"kind":"text","at":at.pt(0.),"value":value,"height":height,
            "rotation_deg":0.,"style":self.font.name,"anchor":"baseline_left","width_factor":self.font.factor}))
        };
        emit(baseline, &title, h);
        let sh = self.val("sh");
        if details && !sh.is_empty() {
            emit(baseline + X * w, &format!(" ({sh})"), self.n("th2") * s);
        }
    }

    pub(in crate::sign) fn draw_view(&self, v: &mut Parts, export: bool) {
        let path = &self.path.pts;
        if self.kind == Caption {
            self.view_text(v, path[0], true);
            return;
        }
        let s = self.factor();
        let width = self.st("tn") * s;
        let size = self.st("as") * s;
        for second in [false, true] {
            let Arrow {
                root,
                outward,
                tip,
                tail,
                label,
            } = self.view_arrow(second);
            if self.kind == Cut {
                let end = root + outward * (self.st("m1") * s);
                if export {
                    cut_stroke(v, &[root, end], width);
                } else {
                    stroke(v, root, end, width);
                }
            }
            line(v, tip, tail);
            let u = (tail - tip).unit();
            let base = tip + u * size;
            let half = u.n() * (size * 10f64.to_radians().tan());
            fill(v, &[tip, base + half, base - half]);
            self.view_text(
                v,
                label,
                self.kind == View || (self.val("ss") == "True") != second,
            );
            if self.kind == View {
                return;
            }
        }
        let arm = self.st("m2") * s;
        for w in path.windows(3) {
            let a = w[1];
            let u = (w[0] - a).unit();
            let t = (w[2] - a).unit();
            if export {
                cut_stroke(v, &[a + u * arm, a, a + t * arm], width);
                continue;
            }
            // Соединение двух широких штрихов по биссектрисе поворота.
            let nu = u.n() * (width / 2.);
            let nt = t.n() * (width / 2.);
            let join = (nu - nt) * (1. / (1. - u.dot(t)).max(EPS));
            if join.len() < arm && u.dot(t) < 1. - EPS {
                let b = a + u * arm;
                let c = a + t * arm;
                fill(v, &[b + nu, b - nu, a - join, a + join]);
                fill(v, &[c + nt, c - nt, a + join, a - join]);
            } else {
                stroke(v, a, a + u * arm, width);
                stroke(v, a, a + t * arm, width);
            }
        }
    }

    pub(super) fn view_grips(&self, mut v: Vec<(u64, P, G)>) -> Vec<(u64, P, G)> {
        if self.kind == Caption {
            v.truncate(1);
            return v;
        }
        let first = self.view_arrow(false);
        v.push((98, first.label, G::Circle));
        if self.kind == View {
            v[1].1 = first.tail;
        } else {
            v.push((99, self.view_arrow(true).label, G::Circle));
            for (i, (a, b, _)) in self.path.edges().enumerate() {
                v.push((1000 + i as u64, (a + b) * 0.5, G::Triangle))
            }
        }
        v
    }

    pub(super) fn move_label(&mut self, grip: u64, point: P) -> Result<(), String> {
        let second = grip == 99;
        let delta = point - self.view_arrow(second).label;
        let (x, y) = if second { ("x2", "y2") } else { ("x1", "y1") };
        self.set(x, self.n(x) + delta.0)?;
        self.set(y, self.n(y) + delta.1)
    }
}
