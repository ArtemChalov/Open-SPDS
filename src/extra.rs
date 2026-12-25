pub(crate) mod style;
use ocs_plugin_api::host::{
    document::acadrust::xdata::{ExtendedDataRecord, XDataValue},
    HostApi,
};
use std::{fs, path::PathBuf};
type Result<T> = std::result::Result<T, String>;
pub(crate) const APP: &str = "OPEN_SPDS";
pub(crate) fn tag(e: &mut ocs_plugin_api::host::document::entities::EntityCommon, kind: &str) {
    let mut rec = ExtendedDataRecord::new(APP);
    rec.add_value(XDataValue::String(kind.into()));
    e.extended_data.upsert_record(rec);
}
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
