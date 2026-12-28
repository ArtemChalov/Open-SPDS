//! У API 108 нет операции создания анонимного блока. Штатная COPY
//! даёт каждому размеру собственный *D с копией всех его примитивов.
//! Нулевое смещение сохраняет МСК и не требует переключения листа.
use super::*;
use ocs_plugin_api::host::{CommandRequest, TableOperation};
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct Blocks(pub(super) Vec<(usize, String)>);

impl Blocks {
    pub(crate) fn remove(self, host: &mut dyn HostApi) {
        for (_, name) in self.0 {
            let _ = host.table_operation(TableOperation::BlockDelete { name });
        }
    }

    pub(crate) fn finish(self, host: &mut dyn HostApi, added: &[Handle]) {
        if self.0.is_empty() {
            return;
        }
        let originals: Vec<_> = self.0.iter().map(|(i, _)| added[*i]).collect();
        if !copy_in_place(host, &originals) {
            host.push_output("Геометрия размеров сохранена в именованных блоках.");
            return;
        }
        self.remove(host);
    }
}

fn dimensions(doc: &CadDocument) -> BTreeSet<Handle> {
    doc.entities()
        .filter_map(|e| match e {
            E::Dimension(d) => Some(d.base().common.handle),
            _ => None,
        })
        .collect()
}

// Сравниваем всю DIMENSION, включая пространство, привязки и ACAD/DSTYLE.
// Различаться могут только собственный дескриптор и имя нового блока.
fn same(doc: &CadDocument, original: Handle, copy: Handle) -> bool {
    let (Some(E::Dimension(a)), Some(E::Dimension(b))) =
        (doc.get_entity(original), doc.get_entity(copy))
    else {
        return false;
    };
    let Some(block) = doc.block_records.get(&b.base().block_name) else {
        return false;
    };
    if !block.flags.anonymous
        || !block.name.starts_with("*D")
        || !doc
            .block_records
            .get(&a.base().block_name)
            .is_some_and(|r| r.entity_handles.len() == block.entity_handles.len())
    {
        return false;
    }
    let mut normalized = b.clone();
    normalized.base_mut().common.handle = original;
    normalized
        .base_mut()
        .block_name
        .clone_from(&a.base().block_name);
    &normalized == a
}

fn copy_in_place(host: &mut dyn HostApi, originals: &[Handle]) -> bool {
    // В COPY передаём только что созданные размеры. Если выделение
    // недоступно, в чертеже остаются готовые именованные определения.
    if host.set_selection(originals).is_err() || host.selection() != originals {
        return false;
    }
    let before = dimensions(host.document());
    let result = host.run_command(CommandRequest::RunQuiet {
        line: "COPY 0,0,0 0,0,0".into(),
    });
    if result.as_ref().is_ok_and(|r| {
        r.blocked_by.as_deref() == Some("command") && r.command.eq_ignore_ascii_case("COPY")
    }) {
        let _ = host.run_command(CommandRequest::Cancel);
    }
    let _ = host.set_selection(&[]);
    let doc = host.document();
    let copies: Vec<_> = dimensions(doc).difference(&before).copied().collect();
    if copies.is_empty() {
        return false;
    }
    if !result.is_ok_and(|r| r.error.is_none() && r.blocked_by.is_none())
        || copies.len() != originals.len()
        || !originals
            .iter()
            .zip(&copies)
            .all(|(&a, &b)| same(doc, a, b))
    {
        host.remove_entities(copies);
        return false;
    }
    let removed = host.remove_entities(originals.to_vec());
    let redundant: Vec<_> = copies
        .into_iter()
        .enumerate()
        .filter_map(|(i, h)| (!removed.get(i).copied().unwrap_or(false)).then_some(h))
        .collect();
    if !redundant.is_empty() {
        host.remove_entities(redundant);
        return false;
    }
    true
}
