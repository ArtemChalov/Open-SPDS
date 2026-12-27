//! У контура и шва фиксированы обе вершины. Масштабирование всего
//! рисунка вокруг одной точки изменило бы длину и сохранило число штрихов.
use super::*;
use ocs_plugin_api::ops::{MAX_GRAPHICS_SCALES, MAX_OP_JSON_BYTES};
use serde_json::{json, Value};

#[derive(Default)]
pub(crate) struct ViewScales {
    model: Option<Handle>,
    values: Vec<f64>,
}

// Та же точность, с которой graphics_set отличает два масштаба.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-5 * a.max(b)
}

impl ViewScales {
    pub(crate) fn new(doc: &CadDocument) -> Self {
        let mut values = Vec::new();
        // Один обход листов на снимок документа. Видовой экран №1
        // принадлежит бумаге. У окна модели масштаб аннотаций может
        // отличаться от отношения view_height / height.
        for b in doc.block_records.iter().filter(|b| {
            b.name
                .get(..12)
                .is_some_and(|p| p.eq_ignore_ascii_case("*Paper_Space"))
        }) {
            for e in doc.entities_in_block(&b.name) {
                let E::Viewport(vp) = e else { continue };
                if vp.id == 1 {
                    continue;
                }
                let scale = doc
                    .viewport_annotation_scale(vp.common.handle)
                    .and_then(|id| match doc.objects.get(&id)? {
                        ObjectType::Scale(s) => Some(s.drawing_units / s.paper_units),
                        _ => None,
                    })
                    .unwrap_or(vp.view_height / vp.height);
                if (EPS..1e10).contains(&scale) && !values.iter().any(|&v| same(v, scale)) {
                    values.push(scale);
                }
            }
        }
        values.sort_by(f64::total_cmp);
        Self {
            model: doc.block_records.get("*Model_Space").map(|b| b.handle),
            values,
        }
    }
    pub(crate) fn for_entity(&self, e: &E) -> &[f64] {
        let owner = e.common().owner_handle;
        if owner.is_null() || Some(owner) == self.model {
            &self.values
        } else {
            &[]
        }
    }
    pub(crate) fn model_scales(&self) -> &[f64] {
        &self.values
    }
}

impl Sign {
    fn outline(&self) -> Vec<Value> {
        let mut v = vec![];
        for (a, b, g) in self.path.edges() {
            if let Some((c, r, t, span)) = geometry::curvature(a, b, g) {
                draw::arc(&mut v, c, r, t, span);
            } else {
                draw::line(&mut v, a, b);
            }
        }
        v
    }

    pub(crate) fn for_views(&self, rev: Option<u64>, scales: &[f64]) -> Option<Value> {
        let base = self.display_graphics(rev);
        if !matches!(self.kind, Boundary | Weld | Joint)
            || self.val("an") != "True"
            || scales.is_empty()
        {
            return base;
        }
        // Даже если на вкладке модели штрихов слишком много, на бумаге
        // рисунок может поместиться. В такой модели оставляем сам контур.
        let has_base = base.is_some();
        let mut g=base.unwrap_or_else(||{
            let mut item=json!({"owner":format!("{:X}",self.handle.value()),"mode":"replace","parts":self.outline()});
            if let Some(r)=rev {item["expected_rev"]=json!(r)}
            item
        });
        if !Self::fits(&g) {
            return None;
        }
        let mut bytes = g.to_string().len() + 96;
        let mut entries = Vec::new();
        let mut other = self.clone();
        for &scale in scales {
            if same(scale, self.paper) {
                continue;
            }
            if entries.len() == MAX_GRAPHICS_SCALES {
                break;
            }
            other.paper = scale;
            if !(EPS..1e10).contains(&other.factor()) {
                continue;
            }
            let mut parts = other.layout();
            if parts.is_empty() || parts.len() > ocs_plugin_api::ops::MAX_GRAPHICS_PARTS {
                parts = self.outline();
                if parts.is_empty() || parts.len() > ocs_plugin_api::ops::MAX_GRAPHICS_PARTS {
                    continue;
                }
            }
            let item = json!({"scale":scale,"parts":parts});
            let cost = item.to_string().len() + 1;
            if bytes + cost > MAX_OP_JSON_BYTES {
                eprintln!(
                    "[Open SPDS] Для объекта {:X} не поместился масштаб 1:{scale}",
                    self.handle.value()
                );
                continue;
            }
            bytes += cost;
            entries.push(item);
        }
        if !entries.is_empty() {
            g["scales"] = Value::Array(entries);
        } else if !has_base {
            return None;
        }
        Some(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn object(kind: Kind) -> Sign {
        let doc = CadDocument::new();
        let mut m = Sign::fresh(&doc, kind, kind.catalog(&doc).unwrap().current()).unwrap();
        m.paper = 100.;
        m.path = Path::new(vec![P::default(), X * 6000.], false);
        m
    }
    #[test]
    fn strip_changes_density_without_moving_endpoints() {
        let mut m = object(Boundary);
        m.set("ft", 4).unwrap();
        let g = m.for_views(Some(4), &[50., 100.]).unwrap();
        assert_eq!(g["expected_rev"], 4);
        assert_eq!(g["scales"].as_array().unwrap().len(), 1);
        assert_eq!(g["scales"][0]["scale"], 50.);
        for (view, n) in [(&g, 11), (&g["scales"][0], 23)] {
            let parts = view["parts"].as_array().unwrap();
            assert_eq!(parts.iter().filter(|p| p["a"][0] == p["b"][0]).count(), n);
            assert!(parts.iter().any(|p| p["b"][0] == 6000.));
        }
    }

    #[test]
    fn model_density_does_not_hide_a_valid_view() {
        let mut m = object(Weld);
        m.paper = 1.;
        let g = m.for_views(None, &[1., 50., 100.]).unwrap();
        assert_eq!(g["parts"].as_array().unwrap().len(), 1);
        assert_eq!(g["scales"][0]["parts"].as_array().unwrap().len(), 60);
        assert_eq!(g["scales"][1]["parts"].as_array().unwrap().len(), 30);
        m.set("an", "False").unwrap();
        assert!(m.for_views(None, &[50.]).is_none());
    }
    #[test]
    fn joint_respects_annotative_switch_and_budget() {
        let mut m = object(Joint);
        let views: Vec<_> = (1..60).map(|k| k as f64).collect();
        let g = m.for_views(None, &views).unwrap();
        assert_eq!(g["scales"].as_array().unwrap().len(), MAX_GRAPHICS_SCALES);
        assert!(Sign::fits(&g));
        m.set("an", "False").unwrap();
        assert!(m.for_views(None, &views).unwrap().get("scales").is_none());
    }
}
