pub(crate) mod style;
use ocs_plugin_api::host::HostApi;
use std::{fs, path::PathBuf};
type Result<T> = std::result::Result<T, String>;
pub(crate) const APP: &str = "OPEN_SPDS";
fn profile(file: &str) -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("APPDATA").ok_or("Недоступен профиль Windows.")?)
            .join("OpenCADStudio")
            .join("OpenSPDS")
            .join(file),
    )
}
fn load<T: serde::de::DeserializeOwned + Default>(name: &str) -> Result<T> {
    let p = profile(name)?;
    match fs::read(&p) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|e| format!("Проверьте {} · {e}", p.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.to_string()),
    }
}
