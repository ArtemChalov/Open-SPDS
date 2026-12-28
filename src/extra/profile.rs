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

pub(crate) fn editor_dir() -> Option<PathBuf> {
    Some(config_base()?.join("OpenCADStudio"))
}

pub(super) fn profile(file: &str) -> Result<PathBuf> {
    Ok(editor_dir()
        .ok_or("Недоступен каталог настроек Open CAD Studio.")?
        .join("OpenSPDS")
        .join(file))
}

// Дополнительные формы подключаются явно через каталог личного профиля.
pub(crate) fn user_template(file: &str) -> Option<PathBuf> {
    let path = profile("Templates").ok()?.join(file);
    path.is_file().then_some(path)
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
