//! API 104. Учитываем только подтверждённое жёсткое преобразование
//! целого владельца, относящееся к текущей операции MOVE, ROTATE или COPY.
use super::{HostApi, P};
use ocs_plugin_api::{
    drawing::OP_DRAWING_EDITS,
    ops::{OpItemOutcome, OpRequest},
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

type Matrix = [f64; 16];
pub(crate) type Changes = HashMap<u64, Matrix>;

// Для ортогонального поворота обратная матрица транспонирована.
// Масштаб, отражение и неоднозначные преобразования сюда не попадают.
pub(super) fn original(m: &Matrix, p: P) -> P {
    let (x, y) = (p.0 - m[3], p.1 - m[7]);
    P(m[0] * x + m[4] * y, m[1] * x + m[5] * y)
}
pub(crate) fn translation(m: &Matrix) -> Option<[f64; 2]> {
    ([m[0], m[1], m[4], m[5]] == [1., 0., 0., 1.]).then_some([m[3], m[7]])
}

#[derive(Deserialize)]
struct Page {
    complete: bool,
    next: Option<u64>,
    version: u64,
    edits: Vec<Edit>,
}
#[derive(Deserialize)]
struct Edit {
    version: u64,
    operation: String,
    matrix: Matrix,
    #[serde(default)]
    handles: Vec<String>,
    #[serde(default)]
    copies: Vec<[String; 2]>,
}

pub(super) fn apply(m: &Matrix, p: P) -> P {
    P(
        m[0] * p.0 + m[1] * p.1 + m[3],
        m[4] * p.0 + m[5] * p.1 + m[7],
    )
}

fn unique(page: Page, version: u64, copy: bool) -> HashMap<u64, Matrix> {
    let mut found = HashMap::new();
    if !page.complete || page.next.is_some() || page.version < version {
        return found;
    }
    let mut seen = HashSet::new();
    for edit in page.edits {
        // При Undo/Redo восстановлены и вершины, и записи. Действия
        // до границы истории нельзя применять к текущему объекту.
        // Если U внутри COPY уже отменил более позднее размещение,
        // оставшиеся копии проверяются по их дескрипторам при записи.
        if copy && edit.version > version && edit.operation == "history" {
            continue;
        }
        if edit.operation == "history" || (!copy && edit.version > version) {
            return HashMap::new();
        }
        let expected = if copy {
            edit.handles.is_empty() && !edit.copies.is_empty()
        } else {
            edit.copies.is_empty() && !edit.handles.is_empty()
        };
        if !expected || !matches!(edit.operation.as_str(), "move" | "rotate") {
            return HashMap::new();
        }
        let m = &edit.matrix;
        if !m.iter().all(|n| n.is_finite())
            || m[2] != 0.
            || m[6] != 0.
            || m[8] != 0.
            || m[9] != 0.
            || (m[0] * m[0] + m[4] * m[4] - 1.).abs() > 1e-9
            || (m[0] - m[5]).abs() > 1e-9
            || (m[1] + m[4]).abs() > 1e-9
        {
            return HashMap::new();
        }
        let ids = edit
            .handles
            .into_iter()
            .chain(edit.copies.into_iter().map(|[_, dst]| dst));
        for h in ids {
            let Ok(key) = u64::from_str_radix(&h, 16) else {
                return HashMap::new();
            };
            // Для нескольких преобразований за одну дельту сохраняем
            // проверенный расчёт по геометрии обеих полилиний.
            if seen.insert(key) {
                // Журнал мог уже увидеть следующую точку COPY. Матрицы
                // последующих копий будут прочитаны по их собственным дельтам.
                if edit.version <= version {
                    found.insert(key, edit.matrix);
                }
            } else {
                found.remove(&key);
            }
        }
    }
    found
}

pub(crate) type Copies = std::collections::BTreeMap<u64, u64>;
fn placement(edit: &Edit) -> Option<Copies> {
    let mut m = Copies::new();
    for [old, new] in &edit.copies {
        let a = u64::from_str_radix(old, 16).ok()?;
        let b = u64::from_str_radix(new, 16).ok()?;
        if a == 0 || b == 0 || a == b || m.insert(a, b).is_some() {
            return None;
        }
    }
    (!m.is_empty()).then_some(m)
}

pub(crate) fn changes(
    host: &mut dyn HostApi,
    (after, version): (u64, u64),
    copy: bool,
) -> (Changes, Vec<Copies>) {
    let req = OpRequest::new(
        1,
        OP_DRAWING_EDITS,
        1,
        serde_json::json!({"after":after}).to_string(),
    );
    let Ok(result) = host.op_invoke(&req) else {
        return Default::default();
    };
    let Some(OpItemOutcome::Applied { summary_json }) = result.results.first().map(|r| &r.outcome)
    else {
        return Default::default();
    };
    let Ok(page) = serde_json::from_str::<Page>(summary_json) else {
        return Default::default();
    };
    let mut copies: Vec<_> = if copy {
        page.edits
            .iter()
            .filter(|e| e.version <= version && e.version > after)
            .filter_map(placement)
            .collect()
    } else {
        Vec::new()
    };
    let found = unique(page, version, copy);
    copies.retain(|m| m.values().all(|h| found.contains_key(h)));
    if std::env::var_os("OPEN_SPDS_TRACE_EDITS").is_some() {
        eprintln!(
            "Open SPDS native after={after} version={version} copy={copy} mapped={}",
            found.len()
        );
    }
    (found, copies)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_handles_are_hex_and_local_to_a_placement() {
        let mut page = test_page();
        let edit = &mut page.edits[0];
        assert_eq!(placement(edit), Some(Copies::from([(0x9c, 0xa2)])));
        edit.copies.push(["9C".into(), "B0".into()]);
        assert_eq!(placement(edit), None);
    }
    fn test_page() -> Page {
        serde_json::from_value(serde_json::json!({"version":3,"complete":true,"next":null,"edits":[
            {"operation":"move","version":3,"matrix":[1,0,0,10,0,1,0,20,0,0,1,0,0,0,0,1],"copies":[["9C","A2"]]}]})).unwrap()
    }
    #[test]
    fn only_the_copy_gets_its_new_position() {
        let ids = unique(test_page(), 3, true);
        assert_eq!(ids.len(), 1);
        assert_eq!(apply(&ids[&0xA2], P(50., 130.)), P(60., 150.));
        assert!(unique(test_page(), 3, false).is_empty());
    }
    #[test]
    fn later_placements_and_undo_do_not_hide_the_current_copy() {
        let mut p = test_page();
        let mut second = test_page().edits.remove(0);
        second.version = 4;
        second.copies[0][1] = "B0".into();
        p.edits.push(second);
        let mut undo = test_page().edits.remove(0);
        undo.version = 5;
        undo.operation = "history".into();
        undo.copies.clear();
        p.edits.push(undo);
        p.version = 5;
        let found = unique(p, 3, true);
        assert_eq!(found.len(), 1);
        assert!(found.contains_key(&0xA2));
    }

    #[test]
    fn rotation_uses_the_world_origin_and_only_the_changed_owner() {
        let mut p = test_page();
        let e = &mut p.edits[0];
        e.copies.clear();
        e.handles.push("AA".into());
        e.operation = "rotate".into();
        e.matrix = [
            0., -1., 0., 0., 1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        assert_eq!(
            apply(&unique(p, 3, false)[&0xaa], P(50., 130.)),
            P(-130., 50.)
        );
    }
    #[test]
    fn recover_path_after_rotation_around_a_displaced_point() {
        let m = [
            0., -1., 0., 120., 1., 0., 0., 40., 0., 0., 1., 0., 0., 0., 0., 1.,
        ];
        assert_eq!(original(&m, apply(&m, P(25., -35.))), P(25., -35.));
        assert_eq!(translation(&m), None);
        let mut p = test_page();
        p.edits[0].matrix[0] = 2.;
        assert!(unique(p, 3, true).is_empty());
    }
    #[test]
    fn ambiguous_and_mixed_targets_are_not_applied_twice() {
        let mut page = test_page();
        page.edits[0].copies.push(["9C".into(), "B2".into()]);
        page.edits[0].copies.push(["AA".into(), "A2".into()]);
        let changes = unique(page, 3, true);
        assert!(changes.contains_key(&0xb2) && !changes.contains_key(&0xa2));
        let mut page = test_page();
        page.edits[0].handles.push("9C".into());
        assert!(unique(page, 3, true).is_empty());
    }
    #[test]
    fn uncertain_or_reverted_changes_use_the_previous_method() {
        let mut p = test_page();
        p.complete = false;
        assert!(unique(p, 3, true).is_empty());
        let mut p = test_page();
        p.next = Some(20);
        assert!(unique(p, 3, true).is_empty());
        let mut p = test_page();
        p.edits[0].operation = "history".into();
        assert!(unique(p, 3, true).is_empty());
        assert!(unique(test_page(), 2, true).is_empty());
    }
}
