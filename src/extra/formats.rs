mod layout;
pub(super) mod report;
use super::*;
use ocs_plugin_api::host::document::acadrust::DwgReader;
use serde::{Deserialize, Serialize};
const STAMPS: [&str; 20] = [
    "00 · Рабочий чертёж",
    "01 · Текст, первый лист",
    "02 · Разрешение на изменения",
    "03 · Изделия и текст, продолжение",
    "04 · Конструкторские документы",
    "05 · ЕСКД, продолжение",
    "06 · ЕСКД, первый лист",
    "07 · Строительные изделия",
    "08 · Графа 26",
    "09 · Графы 26–29",
    "10 · Согласование",
    "11 · Строительные изделия, боковая",
    "12 · Согласование СПДС",
    "13 · Согласование, двойное",
    "14 · Инвентарный номер ЕСКД",
    "15 · Графы 24–25",
    "16 · Графа 26, боковая",
    "17 · Графы 26–29, боковая",
    "18 · Инвентарный номер СПДС",
    "19 · Нумерация листов",
];
type Templates = Vec<(String, Grid)>;
const FILE: &str = "stamps.json";
#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Grid {
    widths: Vec<f64>,
    heights: Vec<f64>,
    values: Vec<Vec<String>>,
    merged: Vec<[usize; 4]>,
    #[serde(skip)]
    layout: Vec<Vec<CellStyle>>,
}
fn plain(src: &str) -> String {
    static CODE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\\[AaCcFfHhQqTtWwp][^;]*;|\\[LlOoKk]|[{}]").unwrap()
    });
    CODE.replace_all(src, "")
        .replace(r"\P", " ")
        .replace(r"\~", " ")
        .replace(r"\S2^ ;", "²")
        .replace(r"\S2^;", "²")
        .replace(r"\S3^ ;", "³")
        .replace(r"\S3^;", "³")
        .trim()
        .to_owned()
}
fn schedules() -> Result<Templates> {
    let Some(path) = template("TableNotes.dwg") else {
        return Ok([
            (
                "Ведомость рабочих чертежей",
                "Лист|Наименование|Примечание",
                vec![15., 140., 30.],
            ),
            (
                "Экспликация помещений",
                "№|Наименование|Площадь, м²|Кат.",
                vec![15., 80., 25., 15.],
            ),
            (
                "Спецификация",
                "Поз.|Обозначение|Наименование|Кол.|Масса|Примечание",
                vec![15., 60., 65., 10., 15., 20.],
            ),
        ]
        .into_iter()
        .map(|(name, line, widths)| {
            let cols = widths.len();
            let mut values = vec![vec![String::new(); cols]; 5];
            values[0][0] = name.into();
            values[1] = line.split('|').map(String::from).collect();
            (
                name.into(),
                Grid {
                    values,
                    widths,
                    heights: vec![10., 12., 8., 8., 8.],
                    layout: vec![],
                    merged: vec![[0, 0, 0, cols - 1]],
                },
            )
        })
        .collect());
    };
    let doc = DwgReader::from_file(path)
        .and_then(|mut r| r.read())
        .map_err(|e| e.to_string())?;
    let labels: Vec<_> = doc
        .model_space_entities()
        .filter_map(|e| {
            if let E::Text(t) = e {
                Some((
                    P::from(t.insertion_point),
                    t.value.split(';').nth(1)?.to_owned(),
                ))
            } else {
                None
            }
        })
        .collect();
    let mut out = vec![];
    for e in doc.model_space_entities() {
        let E::Table(t) = e else { continue };
        let p = P::from(t.insertion_point);
        let name = labels
            .iter()
            .min_by(|a, b| (a.0 - p).len().total_cmp(&(b.0 - p).len()))
            .map(|t| t.1.clone())
            .unwrap_or_else(|| format!("Таблица {}", out.len() + 1));
        let grid = Grid {
            widths: t.columns.iter().map(|c| c.width).collect(),
            heights: t.rows.iter().map(|r| r.height).collect(),
            values: (0..t.row_count())
                .map(|r| {
                    (0..t.column_count())
                        .map(|c| plain(t.cell_text(r, c).unwrap_or("")))
                        .collect()
                })
                .collect(),
            layout: layout::styles(&doc, t),
            merged: t
                .merged_ranges
                .iter()
                .map(|m| [m.top_row, m.left_col, m.bottom_row, m.right_col])
                .collect(),
        };
        grid.check()?;
        out.push((name, grid))
    }
    if out.is_empty() {
        return Err("Нет таблиц в локальной библиотеке.".into());
    }
    Ok(out)
}
pub(super) fn setup(o: &mut Op, host: &dyn HostApi, s: f64) -> Result<(Form, &'static str)> {
    let cmd = o.cmd;
    let d = form(cmd, "Указать точку");
    Ok(match cmd {
        Stamp => {
            o.data.grids = load(FILE)?;
            let mut labels = STAMPS.map(str::to_string).to_vec();
            labels.extend(o.data.grids.iter().map(|x| format!("Мои · {}", x.0)));
            (
                d.with_control(choice("stamp", "Основная или боковая надпись", &labels, 0))
                    .searchable("stamp")
                    .with_row(row(vec![
                        txt("code", "Обозначение", ""),
                        txt("title", "Наименование", ""),
                    ]))
                    .with_row(row(vec![
                        txt("sheet", "Лист", ""),
                        txt("total", "Листов", ""),
                        txt("stage", "Стадия", ""),
                        scale(s),
                    ]))
                    .with_row(row(vec![
                        txt("author", "Разработал", ""),
                        txt("company", "Организация", ""),
                    ])),
                "Для своих форм заполните ячейки через «Правка → Атрибуты блока».",
            )
        }
        Schedule => {
            o.data.grids = schedules()?;
            let labels = o.data.grids.iter().map(|a| a.0.clone()).collect::<Vec<_>>();
            (
                d.with_control(choice(
                    "template",
                    "Ведомость, спецификация или штамп",
                    &labels,
                    0,
                ))
                .searchable("template")
                .with_row(row(vec![
                    num("more", "Добавить строк снизу", 0., 0., 100.),
                    scale(s),
                ])),
                "Укажите верхний левый угол. Ячейки сохраняются в таблице AutoCAD.",
            )
        }
        Collect => {
            let selected = !o.sel.is_empty();
            o.data.geometry = crate::frame::paper::current(host)
                .filter(|e| {
                    matches!(e, E::LwPolyline(_) | E::Line(_) | E::Text(_) | E::MText(_))
                        && (!selected || o.sel.contains(&e.common().handle))
                })
                .cloned()
                .collect();
            if selected {
                o.grid = Some(recognize(&o.data.geometry, None)?.0)
            }
            (
                form(
                    cmd,
                    if selected {
                        "Указать точку"
                    } else {
                        "Указать окно"
                    },
                )
                .with_control(num(
                    "height",
                    "Высота текста в чертеже",
                    2.5 * s,
                    0.01,
                    100000.,
                )),
                if selected {
                    "Выбранные объекты сохраняются. Укажите точку для новой таблицы."
                } else {
                    "Обведите сетку и текст окном, затем укажите точку для копии."
                },
            )
        }
        NewStamp | Table => {
            let stamp = cmd == NewStamp;
            let mut d = if stamp {
                form(cmd, "Сохранить и вставить")
                    .with_control(txt("name", "Имя новой формы", ""))
                    .with_control(toggle(
                        "saveas",
                        "Обновить одноимённую форму в моей библиотеке",
                        false,
                    ))
            } else {
                o.data.report = report::read(host, &o.sel);
                report::form_fields(d, &o.data.report)?
            };
            if stamp && !o.sel.is_empty() {
                let doc = host.document();
                let mut geometry = crate::frame::paper::current(host)
                    .filter(|e| o.sel.contains(&e.common().handle))
                    .cloned()
                    .collect::<Vec<_>>();
                if let [E::Insert(b)] = geometry.as_slice() {
                    if b.common.extended_data.get_record("SPDS.NET").is_some() {
                        return Err("Для новой формы выберите блок без данных СПДС.".into());
                    }
                    geometry = doc.entities_in_block(&b.block_name).cloned().collect();
                }
                o.grid = Some(recognize(&geometry, None)?.0);
                d = d.with_control(info("За основу взята выбранная сетка с текстами."));
            } else {
                d = d
                    .with_control(txt(
                        "widths",
                        "Ширина столбцов в мм через пробел",
                        if stamp {
                            "15 30 55 65 20"
                        } else {
                            "15 85 25 30"
                        },
                    ))
                    .with_row(row(vec![
                        num("rows", "Строк с заголовками", 5., 1., 200.),
                        num("row_h", "Высота строки, мм", 8., 1., 500.),
                    ]))
                    .with_control(txt(
                        "header",
                        "Первая строка · разделяйте ячейки знаком |",
                        if stamp {
                            "Изм.|Лист|№ документа|Подпись|Дата"
                        } else {
                            "Поз.|Наименование|Кол.|Примечание"
                        },
                    ))
                    .with_control(area(
                        "cells",
                        "Данные · Enter для новой строки, | между ячейками",
                        "",
                        3,
                    ))
                    .with_control(toggle("merge", "Объединить ячейки первой строки", false));
            }
            (
                d.with_row(row(vec![
                    num("height", "Высота текста, мм", 2.5, 0.1, 100.),
                    scale(if o.grid.is_some() { 1. } else { s }),
                ])),
                if stamp {
                    "Своя форма появится в списке «Основная надпись»."
                } else {
                    "Пустые поля можно заполнить после вставки."
                },
            )
        }
        _ => unreachable!(),
    })
}
fn integer(v: &Values, key: &str, min: usize, max: usize) -> Result<usize> {
    let x = n(v, key);
    if x.fract() != 0. || x < min as f64 || x > max as f64 {
        return Err(format!("Введите целое число строк от {min} до {max}."));
    }
    Ok(x as usize)
}
fn from_fields(v: &Values) -> Result<Grid> {
    let widths = text(v, "widths")
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|s| !s.is_empty())
        .map(|x| {
            x.replace(',', ".")
                .parse::<f64>()
                .map_err(|_| "Проверьте ширину столбцов.")
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let cols = widths.len();
    let rows = integer(v, "rows", 1, 200)?;
    if !(1..=32).contains(&cols) || cols * rows > 1000 {
        return Err("От 1 до 32 столбцов, не более 1000 ячеек.".into());
    }
    let h = n(v, "row_h");
    if n(v, "height") > h * 0.9 {
        return Err("Уменьшите высоту текста или увеличьте высоту строки.".into());
    }
    let mut g = Grid {
        widths,
        heights: vec![h; rows],
        values: vec![vec![String::new(); cols]; rows],
        layout: vec![],
        merged: vec![],
    };
    if yes(v, "merge") && cols > 1 {
        g.merged.push([0, 0, 0, cols - 1])
    }
    let src = match v.get("cells") {
        Some(V::Text(s)) => s.as_str(),
        _ => "",
    };
    for (r, line) in std::iter::once(text(v, "header"))
        .chain(src.lines())
        .enumerate()
    {
        if r >= rows {
            return Err("Увеличьте число строк для введённого текста.".into());
        }
        for (c, val) in line.split(['|', '\t']).enumerate() {
            if c >= cols || r == 0 && yes(v, "merge") && c > 0 && !val.trim().is_empty() {
                return Err(format!("В строке {} больше значений, чем ячеек.", r + 1));
            }
            g.values[r][c] = val.trim().into();
        }
    }
    g.check()?;
    Ok(g)
}
pub(super) fn validate(o: &Op, v: &Values) -> Result<()> {
    match o.cmd {
        Collect if o.data.geometry.is_empty() => {
            return Err("Нужны линии или полилинии исходной таблицы в модели.".into())
        }
        Table if idx(v, "mode") == 1 => {
            report::grid(&o.data.report, v)?;
        }
        NewStamp | Table => {
            if o.cmd == NewStamp {
                let name = text(v, "name");
                if name.is_empty() || name.chars().count() > 80 {
                    return Err("Дайте форме имя до 80 символов.".into());
                }
                if !yes(v, "saveas") && load::<Templates>(FILE)?.iter().any(|a| a.0 == name) {
                    return Err(
                        "Это имя занято. Переименуйте форму или разрешите обновление.".into(),
                    );
                }
            }
            if o.grid.is_none() {
                from_fields(v)?;
            }
        }
        Schedule => {
            let count = integer(v, "more", 0, 100)?;
            let g = &o
                .data
                .grids
                .get(idx(v, "template"))
                .ok_or("Выберите ведомость.")?
                .1;
            if (g.heights.len() + count) * g.widths.len() > 1000 {
                return Err("Не более 1000 ячеек.".into());
            }
        }
        Stamp if idx(v, "stamp") >= 20 + o.data.grids.len() => {
            return Err("Выберите надпись.".into())
        }
        _ => (),
    }
    Ok(())
}
pub(super) fn edit_cells(o: &mut Op, v: Values) -> Result<Reply> {
    o.validate(&v)?;
    if o.cmd == Stamp && idx(&v, "stamp") < 20 {
        return Err(
            "Выберите свою форму в конце списка. Для стандартного штампа заполните поля окна."
                .into(),
        );
    }
    o.v = v;
    prepare(o)?;
    let g = o.grid.as_ref().ok_or("Нет таблицы.")?;
    let widths = g.widths.iter().map(|w| w.clamp(18., 65.) as u16).collect();
    let mut form = form(o.cmd, "Указать точку")
        .width(780.)
        .with_control(C::Table {
            id: "matrix".into(),
            label: Some("Значения ячеек".into()),
            headers: (1..=g.widths.len()).map(|i| format!("Ст. {i}")).collect(),
            rows: g.values.clone(),
            allow_add: false,
            allow_delete: false,
        })
        .column_widths("matrix", widths);
    if g.widths.len() > 8 {
        form = form.width(1100.)
    }
    Ok(Reply::ReplaceDialog(Box::new(crate::form::checked(
        form,
        if g.merged.is_empty() {
            "Щёлкните в ячейке и введите текст."
        } else {
            "В объединённой области заполняйте только верхнюю левую ячейку."
        },
    ))))
}
pub(super) fn edited(o: &Op, values: &Values) -> Result<Grid> {
    let mut grid = o.grid.clone().ok_or("Нет исходных ячеек.")?;
    let Some(V::Table(rows)) = values.get("matrix") else {
        return Err("Проверьте значения ячеек.".into());
    };
    grid.values = rows.clone();
    grid.check()?;
    for &[i, j, a, b] in &grid.merged {
        for r in i..=a {
            for c in j..=b {
                if (r, c) != (i, j) && !grid.values[r][c].is_empty() {
                    return Err(format!(
                        "Объединённая область. Введите значение в строку {}, столбец {}.",
                        i + 1,
                        j + 1
                    ));
                }
            }
        }
    }
    Ok(grid)
}
pub(super) fn prepare(o: &mut Op) -> Result<()> {
    let v = &o.v;
    match o.cmd {
        Table if idx(v, "mode") == 1 => o.grid = Some(report::grid(&o.data.report, v)?),
        Table | NewStamp if o.grid.is_none() => o.grid = Some(from_fields(v)?),
        Schedule => {
            let mut g = o.data.grids[idx(v, "template")].1.clone();
            for _ in 0..integer(v, "more", 0, 100)? {
                g.heights.push(*g.heights.last().unwrap());
                g.values.push(vec![String::new(); g.widths.len()])
            }
            o.grid = Some(g)
        }
        Stamp if idx(v, "stamp") >= 20 => {
            o.grid = Some(o.data.grids[idx(v, "stamp") - 20].1.clone())
        }
        _ => (),
    }
    if let Some(g) = &o.grid {
        g.check()?
    }
    Ok(())
}
impl Grid {
    fn check(&self) -> Result<()> {
        let (r, c) = (self.heights.len(), self.widths.len());
        if r == 0
            || c == 0
            || r * c > 1000
            || self
                .heights
                .iter()
                .chain(&self.widths)
                .any(|n| !n.is_finite() || *n <= EPS || *n > 1e8)
            || self.values.len() != r
            || self
                .values
                .iter()
                .any(|x| x.len() != c || x.iter().any(|s| s.chars().count() > 255))
            || self
                .merged
                .iter()
                .any(|&[a, b, i, j]| a > i || b > j || i >= r || j >= c)
        {
            return Err(
                "Проверьте размеры таблицы, объединённые ячейки и длину текста (до 255 знаков)."
                    .into(),
            );
        }
        Ok(())
    }
    fn draw(&self, q: P, z: f64, s: f64, h: f64) -> Drawing {
        let mut d = Drawing::new(q, z, s);
        let coords = |sizes: &[f64]| {
            let mut a = vec![0.];
            for n in sizes {
                a.push(a.last().unwrap() + n * s)
            }
            a
        };
        let x = coords(&self.widths);
        let y = coords(&self.heights);
        let pos = |i: usize, j: usize| q + X * x[j] - Y * y[i];
        for (r, line) in self.values.iter().enumerate() {
            for (c, value) in line.iter().enumerate() {
                let [i, j, a, b] = self
                    .merged
                    .iter()
                    .copied()
                    .find(|&[i, j, a, b]| i <= r && r <= a && j <= c && c <= b)
                    .unwrap_or([r, c, r, c]);
                if i != r || j != c {
                    continue;
                }
                let p = pos(i, j);
                let end = pos(a + 1, b + 1);
                d.line(pos(a + 1, j), p);
                d.line(p, pos(i, b + 1));
                if a + 1 == self.heights.len() {
                    d.line(pos(a + 1, j), end)
                }
                if b + 1 == self.widths.len() {
                    d.line(pos(i, b + 1), end)
                }
                let w = (end.0 - p.0) * 0.9;
                let ht = (h * s)
                    .min((p.1 - end.1) * 0.65)
                    .min(w * 5. / value.chars().count().max(1) as f64);
                d.cell(
                    format!("R{:02}C{:02}", i + 1, j + 1),
                    value.clone(),
                    (p + end) * 0.5,
                    ht,
                    w,
                );
            }
        }
        d
    }
}
fn sizes(o: &Op) -> (f64, f64) {
    let s = if o.cmd == Collect {
        1.
    } else {
        n(&o.v, "scale")
    };
    let h = if o.v.contains_key("height") {
        n(&o.v, "height")
    } else {
        2.5
    };
    (s, h)
}
pub(super) fn preview(o: &Op, q: P, z: f64) -> Vec<PreviewWire> {
    let (s, h) = sizes(o);
    if let Some(g) = &o.grid {
        return g.draw(q, z, s, h).preview();
    }
    if o.cmd == Collect && !o.pts.is_empty() {
        let a = o.pts[0];
        return vec![PreviewWire::new(
            [a, P(a.0, q.1), q, P(q.0, a.1), a]
                .map(|p| p.pt(z))
                .to_vec(),
        )];
    }
    if o.cmd == Stamp && !o.v.is_empty() {
        let id = idx(&o.v, "stamp");
        let (w, h) = match id {
            0 => (185., 55.),
            1 => (185., 40.),
            3 | 5 => (185., 15.),
            _ => return vec![],
        };
        return vec![PreviewWire::new(
            [
                q,
                q - X * (w * s),
                q - X * (w * s) + Y * (h * s),
                q + Y * (h * s),
                q,
            ]
            .map(|p| p.pt(z))
            .to_vec(),
        )];
    }
    vec![]
}
pub(super) fn place(mut o: Op, host: &mut dyn HostApi) -> Result<()> {
    let q = o.pts[0];
    let (s, h) = sizes(&o);
    if o.cmd == Stamp && o.grid.is_none() {
        return crate::frame::place_stamp(host, idx(&o.v, "stamp") as u8, q.pt(o.z), o.v);
    }
    let g = o.grid.take().ok_or("Нет ячеек таблицы.")?;
    if o.cmd == NewStamp {
        let name = text(&o.v, "name");
        let mut bank: Templates = load(FILE)?;
        if !yes(&o.v, "saveas") && bank.iter().any(|t| t.0 == name) {
            return Err("Имя шаблона занято.".into());
        }
        bank.retain(|t| t.0 != name);
        bank.push((name.into(), g.clone()));
        store(FILE, &bank)?;
    }
    if matches!(o.cmd, NewStamp | Stamp) {
        let d = g.draw(q, o.z, s, h);
        crate::level::place_block(host, "SPDS_STAMP", o.cmd.item().1, |name| {
            d.block(name, None)
        });
    } else {
        let mut table = g.native(q, o.z, s, h);
        if o.cmd == Schedule {
            layout::apply(host, &mut table, &g, s)?;
        }
        if o.cmd == Table && idx(&o.v, "mode") == 1 {
            if let Some(style) = &mut table.rows[0].cells[0].style {
                style.alignment = [5, 4, 6][idx(&o.v, "align").min(2)];
            }
        }
        let doc = host.document();
        table.common.layer = doc.header.current_layer_name.clone();
        if doc
            .layers
            .get(&table.common.layer)
            .is_some_and(|l| l.is_locked())
        {
            return Err("Слой таблицы заблокирован.".into());
        }
        let id = host.add_entity(E::Table(Box::new(table)));
        if id.is_null() {
            return Err("Редактор не создал таблицу.".into());
        }
        if o.cmd == Schedule && !g.layout.is_empty() {
            layout::borders(host, id)
        }
        host.set_dirty();
    }
    Ok(())
}
use ocs_plugin_api::host::document::entities::table::{
    CellRange, CellStyle, CellStylePropertyFlags as Flags, Table as NativeTable,
};
impl Grid {
    fn native(&self, q: P, z: f64, s: f64, h: f64) -> NativeTable {
        let mut table = NativeTable::new(q.v(z), self.heights.len(), self.widths.len());
        for (c, w) in self.widths.iter().enumerate() {
            table.set_column_width(c, w * s)
        }
        for (r, values) in self.values.iter().enumerate() {
            table.set_row_height(r, self.heights[r] * s);
            for (c, value) in values.iter().enumerate() {
                // У незаполненных ячеек библиотечной формы есть стиль,
                // но нет содержимого. В отчёте пустой заголовок явный.
                if self.layout.is_empty() || !value.is_empty() {
                    table.set_cell_text(r, c, value);
                }
                let mut style = CellStyle::new();
                style.text_height = h * s;
                style.alignment = 5;
                style.property_flags = Flags::TEXT_HEIGHT | Flags::ALIGNMENT;
                style.override_flags = style.property_flags.bits() as i32;
                table.rows[r].cells[c].style = Some(style);
            }
        }
        for &[a, b, c, d] in &self.merged {
            table.merge_cells(CellRange::new(a, b, c, d))
        }
        table
    }
}
pub(super) fn window(o: &mut Op, q: P) -> Result<()> {
    let (g, _) = recognize(&o.data.geometry, Some((o.pts[0], q)))?;
    o.grid = Some(g);
    o.pts.clear();
    Ok(())
}
fn recognize(entities: &[E], bounds: Option<(P, P)>) -> Result<(Grid, P)> {
    let inside = |p: P| {
        bounds.is_none_or(|(a, b)| {
            p.0 >= a.0.min(b.0) - EPS
                && p.0 <= a.0.max(b.0) + EPS
                && p.1 >= a.1.min(b.1) - EPS
                && p.1 <= a.1.max(b.1) + EPS
        })
    };
    let mut xs = vec![];
    let mut ys = vec![];
    let mut lines = vec![];
    let mut texts = vec![];
    let mut add = |a: P, b: P| {
        if !inside(a) || !inside(b) || (a - b).len() < EPS {
            return;
        }
        if (a.0 - b.0).abs() < EPS {
            xs.push(a.0)
        } else if (a.1 - b.1).abs() < EPS {
            ys.push(a.1)
        } else {
            return;
        }
        lines.push((a, b));
    };
    for e in entities {
        match e {
            E::Line(l) => add(l.start.into(), l.end.into()),
            E::LwPolyline(l) if l.vertices.len() > 1 => {
                for (a, b) in l
                    .vertices
                    .iter()
                    .zip(l.vertices.iter().cycle().skip(1))
                    .take(l.vertices.len() - 1 + usize::from(l.is_closed))
                {
                    if a.bulge.abs() < EPS {
                        add(P(a.location.x, a.location.y), P(b.location.x, b.location.y))
                    }
                }
            }
            E::Text(t) => texts.push((
                P::from(t.alignment_point.unwrap_or(t.insertion_point)),
                t.value.clone(),
            )),
            E::AttributeDefinition(a) => texts.push((
                P::from(if a.horizontal_alignment as i32 == 0 {
                    a.insertion_point
                } else {
                    a.alignment_point
                }),
                a.default_value.clone(),
            )),
            E::MText(t) => texts.push((P::from(t.insertion_point), plain(&t.value))),
            _ => (),
        }
    }
    // Крайние координаты нужны даже при пропуске одной внешней границы.
    if !lines.is_empty() {
        for values in [true, false] {
            let coords =
                lines
                    .iter()
                    .flat_map(|&(a, b)| [a, b])
                    .map(|p| if values { p.0 } else { p.1 });
            let limits = [
                coords.clone().fold(f64::INFINITY, f64::min),
                coords.fold(f64::NEG_INFINITY, f64::max),
            ];
            if values {
                xs.extend(limits)
            } else {
                ys.extend(limits)
            }
        }
    }
    for v in [&mut xs, &mut ys] {
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-5)
    }
    ys.reverse();
    if xs.len() < 2 || ys.len() < 2 || (xs.len() - 1) * (ys.len() - 1) > 1000 || lines.len() > 8000
    {
        return Err(
            "Обведите сетку с вертикальными и горизонтальными границами до 1000 ячеек.".into(),
        );
    }
    let (rows, cols) = (ys.len() - 1, xs.len() - 1);
    let mut grid = Grid {
        widths: xs.windows(2).map(|p| p[1] - p[0]).collect(),
        heights: ys.windows(2).map(|p| p[0] - p[1]).collect(),
        values: vec![vec![String::new(); cols]; rows],
        layout: vec![],
        merged: vec![],
    };
    let edge = |i: usize, j: usize, vert: bool| {
        let p = if vert {
            P(xs[j], (ys[i] + ys[i + 1]) * 0.5)
        } else {
            P((xs[j] + xs[j + 1]) * 0.5, ys[i])
        };
        lines.iter().any(|&(a, b)| {
            (vert == ((a.0 - b.0).abs() < EPS)) && (p - p.project(a, b)).len() < 1e-5
        })
    };
    let mut origin = vec![vec![None; cols]; rows];
    for i in 0..rows {
        for j in 0..cols {
            if origin[i][j].is_some() {
                continue;
            }
            let mut b = j;
            while b + 1 < cols && !edge(i, b + 1, true) {
                b += 1
            }
            let mut a = i;
            while a + 1 < rows && !edge(a + 1, j, false) {
                a += 1
            }
            for r in i..=a {
                for c in j..=b {
                    if origin[r][c].is_some()
                        || edge(r, c, true) != (c == j)
                        || edge(r, c, false) != (r == i)
                        || edge(r, c + 1, true) != (c == b)
                        || edge(r + 1, c, false) != (r == a)
                    {
                        return Err("Проверьте замыкание и прямоугольность ячеек.".into());
                    }
                    origin[r][c] = Some((i, j));
                }
            }
            if i != a || j != b {
                grid.merged.push([i, j, a, b])
            }
        }
    }
    texts.sort_by(|a, b| b.0 .1.total_cmp(&a.0 .1).then(a.0 .0.total_cmp(&b.0 .0)));
    for (p, s) in texts {
        let Some(c) = xs.windows(2).position(|w| w[0] <= p.0 && p.0 < w[1]) else {
            continue;
        };
        let Some(r) = ys.windows(2).position(|w| w[0] >= p.1 && p.1 > w[1]) else {
            continue;
        };
        if let Some((r, c)) = origin[r][c] {
            let field = &mut grid.values[r][c];
            if !field.is_empty() {
                field.push(' ')
            }
            field.push_str(&s)
        }
    }
    grid.check()?;
    Ok((grid, P(xs[0], ys[0])))
}
#[cfg(test)]
mod tests {
    use super::*;
    use ocs_plugin_api::host::document::types::Vector3;
    #[test]
    fn volume_and_area_units() {
        assert_eq!(plain(r"м{\H0.7x;\S2^ ;} / м{\H0.7x;\S3^ ;}"), "м² / м³");
    }
    #[test]
    fn merged_header_from_lines() {
        use ocs_plugin_api::host::document::entities::{Line, Text};
        let mut es: Vec<_> = [
            (0., 0., 20., 0.),
            (0., 10., 20., 10.),
            (0., 20., 20., 20.),
            (0., 0., 0., 20.),
            (10., 0., 10., 10.),
            (20., 0., 20., 20.),
        ]
        .map(|(x, y, u, v)| E::Line(Line::from_coords(x, y, 0., u, v, 0.)))
        .into();
        es.push(E::Text(Text::with_value("Щит", Vector3::new(15., 15., 0.))));
        let grid = recognize(&es, None).unwrap().0;
        assert_eq!(grid.merged, [[0, 0, 0, 1]]);
        assert_eq!(grid.values[0][0], "Щит");
        es.remove(0);
        assert!(recognize(&es, None).is_err());
    }
    #[test]
    fn catalog() {
        let forms = schedules().unwrap();
        if template("TableNotes.dwg").is_some() {
            assert_eq!(forms.len(), 31)
        }
        for (_, g) in forms {
            let (parts, insert) = g.draw(P(0., 0.), 0., 1., 2.5).block("TEST", None);
            assert!(!insert.attributes.is_empty() && parts.len() > insert.attributes.len())
        }
    }
}
