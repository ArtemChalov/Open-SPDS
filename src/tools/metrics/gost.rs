//! Имена STYLE принадлежат чертежу. Файлы шрифтов выбираем только для новых записей.
use super::{Font, HostApi, LazyLock, TableOperation, TextStyleConfig, FONTS};

pub(crate) const BASE: &str = "GOST-2.304_Type-B";
pub(crate) const ITALIC: &str = "GOST-2.304_Type-B_italic";
pub(crate) const SHRINK: &str = "GOST-2.304_Type-B_shrink";

fn file(db: &fontdb::Database, italic: bool) -> String {
    let style = if italic {
        fontdb::Style::Italic
    } else {
        fontdb::Style::Normal
    };
    for family in ["GOST Common", "Open SPDS Type B"] {
        if let Some(name) = db.faces().find_map(|face| {
            if face.style != style
                || face.weight != fontdb::Weight::NORMAL
                || !face
                    .families
                    .iter()
                    .any(|(s, _)| s.eq_ignore_ascii_case(family))
            {
                return None;
            }
            let fontdb::Source::File(path) = &face.source else {
                return None;
            };
            path.file_name()?.to_str().map(str::to_owned)
        }) {
            return name;
        }
    }
    // Ручное копирование плагина без установки шрифтов. Сохраняем
    // переносимую ссылку, которая заработает после установки пакета.
    if italic {
        "OpenSPDSTypeB-Italic.ttf"
    } else {
        "OpenSPDSTypeB-Regular.ttf"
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
    fn bundled_faces_have_matching_metrics_and_engineering_symbols() {
        let regular = include_bytes!("../../../assets/fonts/OpenSPDSTypeB-Regular.ttf");
        let italic = include_bytes!("../../../assets/fonts/OpenSPDSTypeB-Italic.ttf");
        let normal = ttf_parser::Face::parse(regular, 0).unwrap();
        let sloped = ttf_parser::Face::parse(italic, 0).unwrap();
        assert!(!normal.is_italic() && sloped.is_italic());
        for ch in
            "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя0123456789±°Ø⌀№×²³"
                .chars()
        {
            assert_eq!(
                normal.glyph_hor_advance(normal.glyph_index(ch).unwrap()),
                sloped.glyph_hor_advance(sloped.glyph_index(ch).unwrap())
            );
        }
        let mut db = fontdb::Database::new();
        db.load_fonts_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts"));
        assert_eq!(file(&db, false), "OpenSPDSTypeB-Regular.ttf");
        assert_eq!(file(&db, true), "OpenSPDSTypeB-Italic.ttf");
    }
}
