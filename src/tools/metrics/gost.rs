//! Имена STYLE принадлежат чертежу. Файлы шрифтов выбираем только для новых записей.
use super::{Font, HostApi, LazyLock, TableOperation, TextStyleConfig, FONTS};

pub(crate) const BASE: &str = "GOST-2.304_Type-B";
pub(crate) const ITALIC: &str = "GOST-2.304_Type-B_italic";
pub(crate) const SHRINK: &str = "GOST-2.304_Type-B_shrink";

const BUNDLED: &str = "GOST Type B oSPDS";

// В старых DWG у обоих начертаний может быть одна и та же семья.
// Выбираем замену по файлу STYLE, не меняя саму запись в чертеже.
pub(super) fn legacy(file: &str) -> Option<(&'static str, bool)> {
    match file.strip_suffix(".ttf").unwrap_or(file) {
        "gost common" | "gostcommon" | "gostcommon-regular" => Some(("GOST Common", false)),
        "gost common italic" | "gostcommonitalic" | "gostcommon-italic" => {
            Some(("GOST Common", true))
        }
        "open spds type b" | "openspdstypeb-regular" => Some(("Open SPDS Type B", false)),
        "open spds type b italic" | "openspdstypeb-italic" => Some(("Open SPDS Type B", true)),
        _ => None,
    }
}

fn find<'a>(db: &'a fontdb::Database, family: &str, italic: bool) -> Option<&'a fontdb::FaceInfo> {
    let style = if italic {
        fontdb::Style::Italic
    } else {
        fontdb::Style::Normal
    };
    db.faces().find(|face| {
        face.style == style
            && face.weight == fontdb::Weight::NORMAL
            && face
                .families
                .iter()
                .any(|(s, _)| s.eq_ignore_ascii_case(family))
    })
}

pub(super) fn installed(db: &fontdb::Database, family: &str, italic: bool) -> Option<fontdb::ID> {
    find(db, family, italic).map(|face| face.id)
}

pub(super) fn metrics(db: &fontdb::Database, file: &str) -> Option<fontdb::ID> {
    let (_, italic) = legacy(file)?;
    installed(db, BUNDLED, italic)
}

fn file(db: &fontdb::Database, italic: bool) -> String {
    for family in ["GOST Common", BUNDLED] {
        if let Some(fontdb::Source::File(path)) = find(db, family, italic).map(|f| &f.source) {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                return name.into();
            }
        }
    }
    // Ручное копирование плагина без установки шрифтов. Сохраняем
    // переносимую ссылку, которая заработает после установки пакета.
    if italic {
        "GOSTTypeB-oSPDS-Italic.ttf"
    } else {
        "GOSTTypeB-oSPDS-Regular.ttf"
    }
    .into()
}

static STYLES: LazyLock<[Font; 3]> = LazyLock::new(|| {
    let regular = file(&FONTS, false);
    [
        (BASE, regular.clone(), 1.),
        (ITALIC, file(&FONTS, true), 1.),
        (SHRINK, regular, 0.8),
    ]
    .map(|(name, face, factor)| Font {
        name: name.into(),
        face,
        factor,
        slant: 0.,
    })
});

pub(super) fn choices() -> &'static [Font] {
    &*STYLES
}

// Сначала даём выбрать стили в диалоге, в чертёж записываем при подтверждении.
// Открытие DWG и отмена диалога не должны пачкать документ.
pub(crate) fn ensure(host: &mut dyn HostApi) -> Result<(), String> {
    for font in choices() {
        if host.document().text_styles.get(&font.name).is_some() {
            continue;
        }
        // API 108 не задаёт флаг курсива TrueType. По одному имени файла
        // редактор выбирает точное начертание. Имя семейства перекрыло бы его.
        host.table_operation(TableOperation::TextStyleCreate {
            config: TextStyleConfig {
                name: font.name.clone(),
                font_file: Some(font.face.clone()),
                height: Some(0.),
                width_factor: Some(font.factor),
                oblique_angle: Some(0.),
                ..Default::default()
            },
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gost_references_select_matching_bundled_metrics() {
        let mut db = fontdb::Database::new();
        db.load_fonts_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts"));
        for (reference, style) in [
            ("GOST Common", fontdb::Style::Normal),
            (r"C:\Fonts\GOST Common Italic.TTF", fontdb::Style::Italic),
            ("fonts/GOST Common.ttf", fontdb::Style::Normal),
            ("GOST Common Italic", fontdb::Style::Italic),
        ] {
            let key = super::super::file_key(reference);
            let face = db.face(metrics(&db, &key).unwrap()).unwrap();
            assert_eq!(face.style, style);
            assert_eq!(face.families[0].0, "GOST Type B oSPDS");
        }
        assert!(legacy("gost common.shx").is_none());
        assert!(legacy("custom.ttf").is_none());
    }

    #[test]
    fn reference_grid_labels_frames_and_dimensions() {
        let data = include_bytes!("../../../assets/fonts/GOSTTypeB-oSPDS-Regular.ttf");
        let face = ttf_parser::Face::parse(data, 0).unwrap();
        let cap = face
            .glyph_bounding_box(face.glyph_index('A').unwrap())
            .unwrap()
            .y_max;
        let measure = |text, height| {
            super::super::bounds(text, height / f64::from(cap), |ch| {
                let id = face.glyph_index(ch)?;
                let advance = f64::from(face.glyph_hor_advance(id)?);
                let b = face.glyph_bounding_box(id);
                Some([
                    b.map_or(0., |r| r.x_min.into()),
                    b.map_or(0., |r| r.x_max.into()),
                    advance,
                ])
            })
            .unwrap()
        };
        for (label, dx) in [
            ("А", 157.5),
            ("Б", 140.),
            ("В", 140.),
            ("Г", 122.5),
            ("1", 87.5),
            ("2", 122.5),
            ("3", 122.5),
        ] {
            assert!((measure(label, 350.).advance / 2. - dx).abs() < 1e-9);
        }
        for (text, h, expected) in [
            ("+3,000", 350., 1277.5),
            ("5000", 250., 650.),
            ("15000", 250., 775.),
        ] {
            assert!((measure(text, h).width - expected).abs() < 1e-9);
        }
        assert!((measure("4,217 м²", 3.5).advance - 16.77348484848).abs() < 1e-9);
    }

    #[test]
    fn bundled_faces_cover_engineering_symbols() {
        let regular = include_bytes!("../../../assets/fonts/GOSTTypeB-oSPDS-Regular.ttf");
        let italic = include_bytes!("../../../assets/fonts/GOSTTypeB-oSPDS-Italic.ttf");
        let normal = ttf_parser::Face::parse(regular, 0).unwrap();
        let sloped = ttf_parser::Face::parse(italic, 0).unwrap();
        assert!(!normal.is_italic() && sloped.is_italic());
        for ch in
            "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя0123456789±°Ø⌀№×²³‰"
                .chars()
                .chain('\u{e940}'..='\u{e944}')
                .chain('\u{e949}'..='\u{e94c}')
                .chain('\u{e951}'..='\u{e953}')
        {
            for face in [&normal, &sloped] {
                let id = face.glyph_index(ch).unwrap();
                assert!(face.glyph_hor_advance(id).unwrap() > 0);
                assert!(face.glyph_bounding_box(id).is_some());
            }
        }
        let mut db = fontdb::Database::new();
        db.load_fonts_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts"));
        assert_eq!(file(&db, false), "GOSTTypeB-oSPDS-Regular.ttf");
        assert_eq!(file(&db, true), "GOSTTypeB-oSPDS-Italic.ttf");
    }

    #[test]
    fn reference_slope_and_weld_metrics() {
        let data = include_bytes!("../../../assets/fonts/GOSTTypeB-oSPDS-Regular.ttf");
        let face = ttf_parser::Face::parse(data, 0).unwrap();
        // Шаг знака задаёт длину полки, нижний и верхний выносы — базовую линию.
        for (ch, advance, bottom, top) in [
            ('‰', 1452, -132, 1320),
            ('\u{e940}', 1800, -2, 1354),
            ('\u{e941}', 3136, -1, 884),
            ('\u{e942}', 2504, 29, 1308),
            ('\u{e943}', 1848, -30, 1320),
            ('\u{e944}', 3152, 425, 1310),
            ('\u{e951}', 1548, -1, 1324),
        ] {
            let id = face.glyph_index(ch).unwrap();
            let rect = face.glyph_bounding_box(id).unwrap();
            assert_eq!(face.glyph_hor_advance(id), Some(advance));
            assert_eq!((rect.y_min, rect.y_max), (bottom, top));
        }
    }

    #[test]
    fn italic_view_labels_include_overhang_and_descent() {
        let data = include_bytes!("../../../assets/fonts/GOSTTypeB-oSPDS-Italic.ttf");
        let face = ttf_parser::Face::parse(data, 0).unwrap();
        let cap = face
            .glyph_bounding_box(face.glyph_index('A').unwrap())
            .unwrap()
            .y_max;
        for (text, width, height) in [
            ("1", 3.333333333, 5.),
            ("AV-47", 21.450757576, 5.064393939),
            ("рБу-Бу", 23.121212121, 6.5),
        ] {
            let k = 5. / f64::from(cap);
            let measure = super::super::bounds(text, k, |ch| {
                let id = face.glyph_index(ch)?;
                let b = face.glyph_bounding_box(id)?;
                Some([
                    b.x_min.into(),
                    b.x_max.into(),
                    face.glyph_hor_advance(id)?.into(),
                ])
            })
            .unwrap();
            let boxes = text
                .chars()
                .filter_map(|ch| face.glyph_bounding_box(face.glyph_index(ch)?));
            assert!((measure.label_width() - width).abs() < 1e-8, "{text}");
            assert!(
                (super::super::label_height(boxes) * k - height).abs() < 1e-8,
                "{text}"
            );
        }
    }
}
