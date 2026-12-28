//! Табличные формы из размеров и правил оформления. Нумерация строк и
//! столбцов от нуля, границы в порядке верх, право, низ, лево.
use super::{CellStyle, Grid, Result, Templates};
use ocs_plugin_api::host::document::{
    entities::table::{BorderPropertyFlags as Border, CellEdgeFlags as Edge},
    types::{Color, LineWeight},
};
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Catalog {
    formats: Vec<Format>,
    forms: Vec<Sheet>,
}

#[derive(Deserialize)]
struct Format {
    height: f64,
    align: i32,
    edges: [i16; 4],
    #[serde(default)]
    hide: Vec<usize>,
}
impl Format {
    fn style(&self) -> CellStyle {
        let mut s = CellStyle::new();
        s.alignment = self.align;
        s.text_height = self.height;
        s.text_style_name = "GOST-2.304_Type-B".into();
        s.content_color = Color::ByBlock;
        s.applied_border_edges = Edge::TOP | Edge::RIGHT | Edge::BOTTOM | Edge::LEFT;
        for (i, b) in [
            &mut s.top_border,
            &mut s.right_border,
            &mut s.bottom_border,
            &mut s.left_border,
        ]
        .into_iter()
        .enumerate()
        {
            b.color = Color::ByBlock;
            b.line_weight = LineWeight::from_value(self.edges[i]);
            b.invisible = self.hide.contains(&i);
            b.override_flags |= Border::LINE_WEIGHT | Border::INVISIBILITY | Border::COLOR;
        }
        s
    }
}

#[derive(Deserialize)]
struct Sheet {
    name: String,
    columns: Vec<f64>,
    rows: Vec<f64>,
    merged: Vec<[usize; 4]>,
    labels: Vec<(usize, usize, String)>,
    styles: Vec<Vec<usize>>,
}

impl Sheet {
    fn build(self, palette: &[CellStyle]) -> Result<(String, Grid)> {
        let bad = || format!("Проверьте описание формы «{}».", self.name);
        let (h, w) = (self.rows.len(), self.columns.len());
        let mut values = vec![vec![String::new(); w]; h];
        for (r, c, text) in self.labels {
            *values
                .get_mut(r)
                .and_then(|row| row.get_mut(c))
                .ok_or_else(bad)? = text;
        }
        if self.styles.len() != h || self.styles.iter().any(|row| row.len() != w) {
            return Err(bad());
        }
        let layout = self
            .styles
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|i| palette.get(i).cloned().ok_or_else(bad))
                    .collect()
            })
            .collect::<Result<_>>()?;
        let grid = Grid {
            widths: self.columns,
            heights: self.rows,
            merged: self.merged,
            values,
            layout,
        };
        grid.check()?;
        Ok((self.name, grid))
    }
}

pub(super) fn builtin() -> Result<Templates> {
    static FORMS: LazyLock<Result<Templates>> = LazyLock::new(|| {
        let data: Catalog = serde_json::from_str(include_str!("schedules.json"))
            .map_err(|e| format!("Каталог ведомостей — {e}"))?;
        let formats: Vec<_> = data.formats.iter().map(Format::style).collect();
        data.forms.into_iter().map(|s| s.build(&formats)).collect()
    });
    FORMS.clone()
}

#[test]
fn editable_forms() {
    let forms = builtin().unwrap();
    assert_eq!(forms.len(), 31);
    let mut total = 0;
    let mut merged = 0;
    for (_, grid) in forms {
        let table = grid.native(crate::tools::drawing::P(10., 20.), 0., 2., 2.5);
        assert_eq!(grid.merged.len(), table.merged_ranges.len());
        assert_eq!(table.row_count(), grid.heights.len());
        assert_eq!(table.column_count(), grid.widths.len());
        for (i, row) in grid.values.iter().enumerate() {
            for (j, text) in row.iter().enumerate() {
                assert_eq!(table.cell_text(i, j).unwrap_or_default(), text);
            }
        }
        total += table.row_count() * table.column_count();
        merged += table.merged_ranges.len();
    }
    assert_eq!((total, merged), (834, 63));
}
