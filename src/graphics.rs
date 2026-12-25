use ocs_plugin_api::host::{
    document::acadrust::{CadDocument, DwgReader},
    EntityType as E, Handle, HostApi,
};
use std::{fs, io::Cursor};
type Result<T> = std::result::Result<T, String>;
fn read_doc(bytes: &[u8]) -> Result<CadDocument> {
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .map_err(|e| format!("Не удалось прочитать DWG — {e}"))
}
pub(crate) fn net_properties(
    host: &dyn HostApi,
    ids: &[Handle],
) -> Vec<crate::level::properties::Values> {
    let doc = host.document();
    let collect = |src: &CadDocument| {
        ids.iter()
            .filter_map(|id| {
                let e = src.get_entity(*id)?;
                let (E::LwPolyline(src_line), Some(E::LwPolyline(current))) =
                    (e, doc.get_entity(*id))
                else {
                    return None;
                };
                if current.vertices != src_line.vertices
                    || current.common.layer != src_line.common.layer
                {
                    return None;
                }
                crate::level::series::net::read(src, e)
                    .ok()
                    .flatten()
                    .map(|m| m.values())
            })
            .collect::<Vec<_>>()
    };
    let rows = collect(doc);
    if !rows.is_empty() {
        return rows;
    }
    // В компактном IPC-снимке могут отсутствовать словари отдельных объектов.
    let Some(path) = host.document_path(host.tab_id()) else {
        return vec![];
    };
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("dwg"))
    {
        return vec![];
    }
    fs::read(path)
        .ok()
        .and_then(|b| read_doc(&b).ok())
        .map(|saved| collect(&saved))
        .unwrap_or_default()
}
