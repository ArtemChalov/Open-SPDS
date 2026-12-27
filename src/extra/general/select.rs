use super::*;
use catalog::Field;

const MANY: &str = "Несколько";
const ALL: &str = "Выбрать все";
const EQ: &str = "= Равно";
const NE: &str = "<> Не равно";
const GT: &str = "> Больше";
const LT: &str = "< Меньше";

#[derive(Default)]
pub(super) struct Filter {
    kind: String,
    field: String,
    operator: String,
    value: String,
    exclude: bool,
    add: bool,
}

fn number(s: &str) -> Result<f64> {
    s.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| "Введите число. В качестве разделителя допустимы запятая и точка.".into())
}
fn matches(f: &Field, op: &str, v: &str) -> bool {
    if op == ALL {
        return true;
    }
    if !f.numeric {
        return match op {
            EQ => f.value == v,
            NE => f.value != v,
            _ => false,
        };
    }
    let (Ok(x), Ok(y)) = (number(&f.value), number(v)) else {
        return false;
    };
    let same = (x - y).abs() <= 1e-9;
    match op {
        EQ => same,
        NE => !same,
        GT => x > y && !same,
        LT => x < y && !same,
        _ => false,
    }
}
fn chosen<'a>(v: &'a Values, id: &str) -> &'a str {
    if let Some(V::Choice { text, .. }) = v.get(id) {
        text
    } else {
        ""
    }
}
fn index(options: &[&str], v: &str) -> usize {
    options.iter().position(|s| *s == v).unwrap_or_default()
}

impl Session {
    fn kinds(&self) -> Vec<&'static str> {
        if self.scope == 2 {
            let set: BTreeSet<_> = self.candidates().map(|m| m.kind).collect();
            if !set.is_empty() {
                return (set.len() > 1)
                    .then_some(MANY)
                    .into_iter()
                    .chain(set)
                    .collect();
            }
        }
        catalog::types()
            .into_iter()
            .map(|t| t.2)
            .chain([MANY])
            .collect()
    }
    fn applicable(&self) -> impl Iterator<Item = &Item> {
        self.candidates()
            .filter(|m| self.filter.kind == MANY || self.filter.kind == m.kind)
    }
    fn fields(&self) -> Vec<&Field> {
        let mut iter = self.applicable();
        let Some(first) = iter.next() else {
            return vec![];
        };
        let mut fields: Vec<_> = first.fields.iter().collect();
        if self.filter.kind == MANY {
            // Список стилей относится к определённому классу объектов.
            fields.retain(|f| f.label != "Стиль");
            for item in iter {
                fields.retain(|f| {
                    item.fields
                        .iter()
                        .any(|g| f.label == g.label && f.numeric == g.numeric)
                });
            }
        } else {
            for item in iter {
                for f in &item.fields {
                    if !fields.iter().any(|g| g.label == f.label) {
                        fields.push(f)
                    }
                }
            }
        }
        fields.sort_by_key(|f| &f.label);
        fields
    }
    pub(super) fn reset_filter(&mut self) {
        let kinds = self.kinds();
        self.filter.kind = if self.scope == 2 {
            kinds[0]
        } else {
            kinds
                .iter()
                .find(|k| self.candidates().any(|m| m.kind == **k))
                .copied()
                .unwrap_or(kinds[0])
        }
        .into();
        self.reset_property()
    }
    fn reset_property(&mut self) {
        self.filter.field = self
            .fields()
            .first()
            .map(|f| f.label.clone())
            .unwrap_or_default();
        self.reset_value()
    }
    fn reset_value(&mut self) {
        let f = self
            .fields()
            .into_iter()
            .find(|f| f.label == self.filter.field);
        let value = f
            .and_then(|f| f.choices.first())
            .cloned()
            .unwrap_or_default();
        self.filter.operator = if f.is_some() { EQ } else { ALL }.into();
        self.filter.value = value;
    }
    pub(super) fn select_form(&self) -> Form {
        let f = &self.filter;
        let kinds = self.kinds();
        let fields = self.fields();
        let names: Vec<_> = fields.iter().map(|p| p.label.as_str()).collect();
        let prop = fields.iter().find(|p| p.label == f.field);
        let ops = match prop {
            Some(p) if p.numeric => vec![EQ, NE, GT, LT, ALL],
            Some(_) => vec![EQ, NE, ALL],
            None => vec![ALL],
        };
        let mut d = Form::new("Быстрый выбор СПДС объектов")
            .width(420.)
            .with_row(row(vec![
                choice(
                    "scope",
                    "Применить",
                    &[
                        "Ко всему чертежу",
                        "К текущему пространству / листу",
                        "К текущему набору",
                    ],
                    self.scope,
                ),
                button("pick", "Выбрать…"),
            ]))
            .with_control(choice(
                "kind",
                "Тип объектов",
                &kinds,
                index(&kinds, &f.kind),
            ))
            .with_control(C::ListBox {
                id: "field".into(),
                label: "Свойства".into(),
                options: names.iter().map(|s| s.to_string()).collect(),
                default_selected: if names.is_empty() {
                    vec![]
                } else {
                    vec![index(&names, &f.field)]
                },
                multi_select: false,
                height: Some(152.),
            })
            .with_control(choice(
                "operator",
                "Оператор",
                &ops,
                index(&ops, &f.operator),
            ));
        if f.operator != ALL {
            if let Some(p) = prop.filter(|p| !p.choices.is_empty()) {
                let list: Vec<_> = p.choices.iter().map(String::as_str).collect();
                d = d.with_control(choice("option", "Значение", &list, index(&list, &f.value)))
            } else {
                d = d.with_control(txt("value", "Значение", &f.value))
            }
        }
        d = d
            .with_control(C::RadioGroup {
                id: "exclude".into(),
                label: "Отобранные объекты".into(),
                options: vec![
                    "Включить в новый набор".into(),
                    "Исключить из нового набора".into(),
                ],
                default_index: f.exclude as usize,
                horizontal: false,
            })
            .with_control(toggle("add", "Добавить в текущий набор", f.add))
            .submit_label("ОК")
            .cancel_label("Отмена");
        crate::form::checked(d, &self.select_hint())
    }
    fn select_hint(&self) -> String {
        match self.filtered() {
            Ok(v) => format!(
                "В наборе {} · исходное выделение {}",
                v.len(),
                self.base.len()
            ),
            Err(e) => e,
        }
    }
    pub(super) fn filtered(&self) -> Result<Vec<Handle>> {
        let f = &self.filter;
        if self.scope == 2 && self.base.is_empty() {
            return Err("Выберите объекты на чертеже.".into());
        }
        if f.operator != ALL {
            let props = self.fields();
            let p = props
                .iter()
                .find(|p| p.label == f.field)
                .ok_or("Укажите свойство.")?;
            if f.value.trim().is_empty() {
                return Err("Укажите значение для сравнения.".into());
            }
            if p.numeric {
                number(&f.value)?;
            }
        }
        let mut result = if f.add {
            self.base.clone()
        } else {
            BTreeSet::new()
        };
        for m in self.candidates() {
            let matched = (m.kind == f.kind || f.kind == MANY)
                && (f.operator == ALL
                    || m.fields
                        .iter()
                        .any(|p| p.label == f.field && matches(p, &f.operator, &f.value)));
            if matched != f.exclude {
                result.insert(m.id);
            }
        }
        Ok(result.into_iter().collect())
    }
    pub(super) fn select_change(&mut self, v: &Values) -> Reply {
        self.filter.exclude = idx(v, "exclude") == 1;
        self.filter.add = yes(v, "add");
        let kind = chosen(v, "kind");
        let prop = chosen(v, "field");
        let op = chosen(v, "operator");
        if self.scope != idx(v, "scope") {
            self.scope = idx(v, "scope");
            self.reset_filter();
        } else if kind != self.filter.kind && !kind.is_empty() {
            self.filter.kind = kind.into();
            self.reset_property();
        } else if prop != self.filter.field && !prop.is_empty() {
            self.filter.field = prop.into();
            self.reset_value();
        } else if !op.is_empty() && op != self.filter.operator {
            self.filter.operator = op.into();
        } else {
            if v.contains_key("option") {
                self.filter.value = chosen(v, "option").into()
            }
            if let Some(V::Text(s)) = v.get("value") {
                self.filter.value = s.clone()
            }
            return hint(self.select_hint());
        }
        Reply::ReplaceDialog(Box::new(self.select_form()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_comparison_handles_angles_and_comma() {
        let f = Field {
            label: "Поворот".into(),
            value: "29.999999999999996".into(),
            choices: vec![],
            numeric: true,
            span: None,
        };
        assert!(matches(&f, EQ, "30,0"));
        assert!(!matches(&f, LT, "30"));
        assert!(matches(&f, GT, "-45,01"));
        assert!(number("NaN").is_err());
    }
}
