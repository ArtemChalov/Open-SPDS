use super::*;
use ocs_plugin_api::dialog::DialogControl as C;

fn text(id: &str, label: &str, default: &str) -> C {
    C::Text {
        id: id.into(),
        label: label.into(),
        default: default.into(),
    }
}
fn num(id: &str, label: &str, default: f64, min: f64, max: f64) -> C {
    C::Number {
        id: id.into(),
        label: label.into(),
        default,
        min: Some(min),
        max: Some(max),
        step: None,
    }
}
fn check(id: &str, label: &str, default: bool) -> C {
    C::Checkbox {
        id: id.into(),
        label: label.into(),
        default,
    }
}
pub fn fields(k: Kind, scale: f64) -> Vec<C> {
    let mark = |s| text("mark", "Обозначение", s);
    let count = |label, n, min| num("count", label, n, min, 100.);
    let angle = || num("angle", "Поворот, °", 0., -360., 360.);
    let ends = || check("ends", "Марки с двух сторон", false);
    let mut list = match k {
        ArcAxis => vec![
            mark("А"),
            ends(),
            check("reverse", "По часовой стрелке", false),
        ],
        Grid => vec![
            text("dx", "Шаги по X, мм · например 2*6000;3000", "3*6000"),
            text("dy", "Шаги по Y, мм", "2*6000"),
            text("x", "Первая ось по X", "1"),
            text("y", "Первая ось по Y", "А"),
            angle(),
            ends(),
            check("dims", "Размеры между осями", true),
        ],
        Polar => vec![
            num("radius", "Начальный радиус, мм", 6000., 0.01, 1e9),
            text("dy", "Радиальные шаги, мм", "2*3000"),
            count("Число лучей", 5., 2.),
            num("sweep", "Угол сектора, °", 90., 0.01, 360.),
            angle(),
            text("x", "Первый луч", "1"),
            text("y", "Первая дуга", "А"),
            ends(),
        ],
        _ => unreachable!(),
    };
    list.push(num("scale", "Масштаб 1 :", scale, 0.01, 100000.));
    list
}
#[derive(Default)]
pub struct Opt(pub HashMap<String, V>);
impl Opt {
    pub fn t(&self, id: &str) -> &str {
        if let Some(V::Text(s)) = self.0.get(id) {
            s.trim()
        } else {
            ""
        }
    }
    pub fn n(&self, id: &str) -> f64 {
        if let Some(V::Number(n)) = self.0.get(id) {
            *n
        } else {
            0.
        }
    }
    pub fn b(&self, id: &str) -> bool {
        matches!(self.0.get(id), Some(V::Bool(true)))
    }
    pub fn count(&self) -> usize {
        self.n("count") as usize
    }
    pub fn check(&self, k: Kind) -> Result<()> {
        for c in fields(k, 1.) {
            let v = self.0.get(c.id().unwrap());
            let ok = match (&c, v) {
                (C::Text { id, .. }, Some(V::Text(s))) => {
                    (!s.trim().is_empty()
                        || !matches!(id.as_str(), "mark" | "x" | "y" | "dx" | "dy"))
                        && s.chars().count() <= 120
                        && !s.chars().any(char::is_control)
                }
                (C::Choice { options, .. }, Some(V::Choice { index, .. })) => {
                    *index < options.len()
                }
                (
                    C::Number {
                        id,
                        min: Some(a),
                        max: Some(b),
                        ..
                    },
                    Some(V::Number(n)),
                ) => n >= a && n <= b && (id != "count" || n.fract() == 0.),
                (C::Checkbox { .. }, Some(V::Bool(_))) => true,
                _ => false,
            };
            if !ok {
                return Err(match c.id().unwrap_or_default() {
                    "mark" => "Заполните обозначение. Введите до 120 знаков в одну строку.",
                    "dx" | "dy" => "Укажите шаги осей. Например 2*6000;3000.",
                    "x" | "y" => "Укажите первую марку оси.",
                    "scale" => "Масштаб должен быть от 0,01 до 100000.",
                    "count" => "Количество должно быть целым числом в указанном диапазоне.",
                    _ => "Проверьте заполнение полей и диапазоны значений.",
                });
            };
        }
        if matches!(k, Grid | Polar) {
            axes::validate(k, self)?;
        }
        Ok(())
    }
}
