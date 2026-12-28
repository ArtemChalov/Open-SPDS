//! Личный профиль редактора и необязательные исходные шаблоны СПДС.
use super::Result;
use std::path::PathBuf;

#[cfg(windows)]
fn config_base() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

#[cfg(not(windows))]
fn config_base() -> Option<PathBuf> {
    xdg_base(
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

#[cfg(not(windows))]
fn xdg_base(config: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    // Пустой и относительный XDG_CONFIG_HOME не должны вести в каталог чертежа.
    config
        .filter(|p| p.is_absolute())
        .or_else(|| home.filter(|p| p.is_absolute()).map(|p| p.join(".config")))
}

pub(super) fn profile(file: &str) -> Result<PathBuf> {
    Ok(config_base()
        .ok_or("Недоступен каталог настроек Open CAD Studio.")?
        .join("OpenCADStudio")
        .join("OpenSPDS")
        .join(file))
}

// Дополнительные формы подключаются явно через каталог личного профиля.
pub(crate) fn user_template(file: &str) -> Option<PathBuf> {
    let path = profile("Templates").ok()?.join(file);
    path.is_file().then_some(path)
}

#[cfg(windows)]
pub(crate) fn template(file: &str) -> Option<PathBuf> {
    if let Some(p) = user_template(file) {
        return Some(p);
    }
    [
        ("APPDATA", r"Autodesk\SPDS Extension"),
        (
            "ProgramFiles",
            r"Autodesk\ApplicationPlugins\SPDSExtension2022.bundle\Contents\Template",
        ),
    ]
    .into_iter()
    .filter_map(|(var, dir)| std::env::var_os(var).map(|p| PathBuf::from(p).join(dir).join(file)))
    .find(|p| p.is_file())
}

#[cfg(not(windows))]
pub(crate) fn template(file: &str) -> Option<PathBuf> {
    let dir = profile("Templates").ok()?;
    let path = dir.join(file);
    if path.is_file() {
        return Some(path);
    }
    // В пользовательской копии словаря СПДС.NET первая буква бывает строчной.
    (file == "DictionaryNET.xml")
        .then(|| dir.join("dictionaryNET.xml"))
        .filter(|p| p.is_file())
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn config_precedes_home_and_works_without_it() {
        let config = PathBuf::from("/tmp/Мой профиль");
        for home in [Some(PathBuf::from("/home/test")), None] {
            assert_eq!(xdg_base(Some(config.clone()), home), Some(config.clone()));
        }
    }

    #[test]
    fn missing_empty_or_relative_config_uses_absolute_home() {
        for config in [None, Some(PathBuf::new()), Some("relative".into())] {
            assert_eq!(
                xdg_base(config.clone(), Some("/home/test".into())),
                Some("/home/test/.config".into())
            );
            assert_eq!(xdg_base(config.clone(), None), None);
            assert_eq!(xdg_base(config, Some("relative".into())), None);
        }
    }
}
