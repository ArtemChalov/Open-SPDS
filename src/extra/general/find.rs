use super::*;
use ocs_plugin_api::{
    drawing::{DrawingChange, DrawingObject, RecordValue},
    host::XRecordValue,
};
use regex::{Regex, RegexBuilder};
use std::collections::BTreeMap;

#[derive(Default, Clone, PartialEq)]
struct Query {
    text: String,
    case: bool,
    whole: bool,
}
impl Query {
    fn pattern(&self) -> Result<Regex> {
        if self.text.is_empty() {
            return Err("Введите текст для поиска.".into());
        }
        let mut pattern = regex::escape(&self.text);
        if self.whole {
            // Границы слов Unicode, в том числе у кириллических обозначений.
            let word = Regex::new(r"\w").unwrap();
            if word.is_match(&self.text.chars().next().unwrap().to_string()) {
                pattern.insert_str(0, r"\b");
            }
            if word.is_match(&self.text.chars().next_back().unwrap().to_string()) {
                pattern.push_str(r"\b");
            }
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.case)
            .build()
            .map_err(|e| e.to_string())
    }
}

#[derive(Default, Clone)]
pub(super) struct History {
    query: Query,
    replacement: String,
    results: bool,
    pairs: Vec<(String, String)>,
}
// История остаётся в памяти процесса, в чертёж и на диск не попадает.
static HISTORY: Mutex<Option<History>> = Mutex::new(None);
#[derive(Default)]
pub(super) struct Search {
    history: History,
    hits: Vec<(usize, usize)>,
    selected: Vec<usize>,
    message: String,
    preview: Option<String>,
}
impl Search {
    pub(super) fn restore() -> Self {
        Self {
            history: HISTORY.lock().unwrap().clone().unwrap_or_default(),
            ..Self::default()
        }
    }
    fn remember(&mut self) {
        let h = &mut self.history;
        let pair = (h.query.text.clone(), h.replacement.clone());
        h.pairs.retain(|p| p != &pair);
        h.pairs.insert(0, pair);
        h.pairs.truncate(12);
        *HISTORY.lock().unwrap() = Some(h.clone());
    }
    pub(super) fn has_preview(&self) -> bool {
        self.preview.is_some()
    }
    pub(super) fn clear(&mut self) {
        self.hits.clear();
        self.selected.clear();
        self.message.clear();
        self.preview = None;
    }
}
fn literal(v: &Values, id: &str) -> String {
    match v.get(id) {
        Some(V::Text(s)) => s.clone(),
        _ => String::new(),
    }
}
impl Session {
    pub(super) fn search_form(&self) -> Form {
        let s = &self.search;
        let h = &s.history;
        let mut d = Form::new("Поиск и замена текста в СПДС объектах")
            .width(735.)
            .with_row(row(vec![
                txt("find", "Найти", &h.query.text),
                choice(
                    "scope",
                    "Область поиска",
                    &[
                        "Весь чертеж",
                        "Текущее пространство / лист",
                        "Выбранные объекты",
                    ],
                    self.scope,
                ),
                button("pick", "Выбрать…"),
            ]))
            .with_row(row(vec![
                txt("replace", "Заменить на", &h.replacement),
                toggle("case", "Учитывать регистр", h.query.case),
                toggle("whole", "Слово целиком", h.query.whole),
            ]));
        let mut history = vec!["История поиска и замены".to_string()];
        history.extend(h.pairs.iter().map(|(a, b)| format!("{a} → {b}")));
        d = d.with_row(row(vec![
            toggle("results", "Результаты", h.results),
            choice("history", "", &history, 0),
        ]));
        d = d.with_row(row(vec![
            button("one", "Заменить"),
            button("all", "Заменить все"),
            button(
                "next",
                if s.hits.is_empty() || h.results {
                    "Найти"
                } else {
                    "Найти далее"
                },
            ),
        ]));
        if h.results && !s.hits.is_empty() {
            let options = s
                .hits
                .iter()
                .map(|&(i, j)| {
                    let m = &self.items[i];
                    let p = &m.fields[j];
                    format!(
                        "{}  ·  {}  ·  {}  ·  {}{}",
                        m.space,
                        m.kind,
                        p.label,
                        p.value,
                        if m.locked { "  🔒" } else { "" }
                    )
                })
                .collect();
            d = d
                .with_control(C::ListBox {
                    id: "hits".into(),
                    label: format!(
                        "Расположение  ·  Тип объекта  ·  Свойство  ·  Текст   ({})",
                        s.hits.len()
                    ),
                    options,
                    default_selected: s.selected.clone(),
                    multi_select: true,
                    height: Some(155.),
                })
                .with_row(row(vec![
                    button("show", "Показать"),
                    button("select_rows", "Выбрать отмеченные"),
                    button("select_all", "Выбрать все найденные"),
                ]));
        }
        if let Some(svg) = &s.preview {
            d = d.with_control(C::Svg {
                id: "preview".into(),
                svg: svg.clone(),
                height: Some(124.),
            });
        }

        if s.selected.is_empty() {
            d = d.disabled("one");
            if h.results && !s.hits.is_empty() {
                d = d.disabled("show").disabled("select_rows");
            }
        }
        crate::form::checked(d.submit_label("Готово").cancel_label("Закрыть"), &s.message)
    }
    pub(super) fn search_change(&mut self, v: &Values, action: &str) -> Result<Reply> {
        let s = &mut self.search;
        let query = Query {
            text: literal(v, "find"),
            case: yes(v, "case"),
            whole: yes(v, "whole"),
        };
        let results = yes(v, "results");
        let scope = idx(v, "scope");
        let changed = query != s.history.query || scope != self.scope;
        let resized = results != s.history.results;
        let rebuild = changed && !s.hits.is_empty();
        self.scope = scope;
        s.history.query = query;
        s.history.results = results;
        s.history.replacement = literal(v, "replace");
        if changed {
            s.clear()
        } else if let Some(V::MultiChoice { indices, .. }) = v.get("hits") {
            s.selected = indices
                .iter()
                .copied()
                .filter(|&i| i < s.hits.len())
                .collect();
        }
        match action {
            "history" if idx(v, "history") > 0 => {
                if let Some((a, b)) = s.history.pairs.get(idx(v, "history") - 1).cloned() {
                    s.history.query.text = a;
                    s.history.replacement = b;
                    s.clear();
                }
            }
            "next" => {
                let later = !results && !s.hits.is_empty();
                let previous = if later {
                    s.selected.first().and_then(|i| s.hits.get(*i)).copied()
                } else {
                    None
                };
                self.find_hits()?;
                if !self.search.hits.is_empty() {
                    let i = previous
                        .and_then(|key| self.search.hits.iter().position(|p| *p > key))
                        .unwrap_or(0);
                    self.search.selected = vec![i];
                    if !results {
                        return self.schedule(Action::Show);
                    }
                    // На изменении флажка SDK сохраняет размер окна. После
                    // поиска открываем список с рассчитанной по нему высотой.
                    return self.schedule(Action::Resume);
                }
            }
            "show" | "select_rows" | "select_all" => {
                if action != "select_all" && s.selected.is_empty() {
                    return Err("Отметьте строку в результатах.".into());
                }
                if action == "show" {
                    return self.schedule(Action::Show);
                }
                let ids = self.result_ids(action == "select_all");
                if ids.is_empty() {
                    return Err("Нет объектов для выбора.".into());
                }
                return self.schedule(Action::Select(ids));
            }
            "one" | "all" => {
                if s.history.replacement.is_empty() {
                    return Err("Заполните поле «Заменить на».".into());
                }
                if s.history.replacement.contains('|')
                    || s.history.replacement.chars().any(char::is_control)
                {
                    return Err("В записи СПДС нельзя использовать | и переносы строк.".into());
                }
                if action == "one" && s.selected.is_empty() {
                    return Err("Сначала найдите и отметьте строку.".into());
                }
                if s.hits.is_empty() {
                    self.find_hits()?;
                }
                if !self.search.hits.is_empty() {
                    self.search.remember();
                    return self.schedule(Action::Replace(action == "all"));
                }
            }
            _ if !rebuild && !resized && action != "hits" => return Ok(Reply::None),
            _ => {}
        }
        Ok(Reply::ReplaceDialog(Box::new(self.search_form())))
    }
    fn find_hits(&mut self) -> Result<()> {
        if self.scope == 2 && self.base.is_empty() {
            return Err("Выберите объекты на чертеже.".into());
        }
        let re = self.search.history.query.pattern()?;
        self.search.clear();
        for (i, m) in self.items.iter().enumerate() {
            if !self.in_scope(m) {
                continue;
            }
            for (j, p) in m.fields.iter().enumerate() {
                if p.span.is_some() && re.is_match(&p.value) {
                    self.search.hits.push((i, j))
                }
            }
        }
        self.search.message = format!(
            "Найдено объектов {} · полей {}",
            self.result_count(),
            self.search.hits.len()
        );
        self.search.remember();
        Ok(())
    }
    fn result_count(&self) -> usize {
        self.search
            .hits
            .iter()
            .map(|p| p.0)
            .collect::<BTreeSet<_>>()
            .len()
    }
    fn targets(&self, all: bool) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.search
            .hits
            .iter()
            .enumerate()
            .filter(move |(n, _)| all || self.search.selected.contains(n))
            .map(|(_, pair)| *pair)
    }
    fn result_ids(&self, all: bool) -> Vec<Handle> {
        self.targets(all)
            .map(|(i, _)| self.items[i].id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
    pub(super) fn activate(&mut self, host: &mut dyn HostApi, target: usize) -> Result<()> {
        if self.items[target].here {
            return Ok(());
        }
        let name = self.items[target].space.clone();
        host.table_operation(ocs_plugin_api::host::TableOperation::LayoutSetCurrent {
            name: name.clone(),
        })?;
        let current = paper::active(host).map_or("Model", |l| l.name.as_str());
        for item in &mut self.items {
            item.here = item.space.eq_ignore_ascii_case(current);
        }
        if !self.items[target].here {
            return Err(format!("Не удалось перейти на лист «{name}»."));
        }
        Ok(())
    }
    pub(super) fn show(&mut self, host: &mut dyn HostApi, zoom: bool) -> Result<()> {
        let (i, j) = self.targets(false).next().ok_or("Выберите строку.")?;
        if zoom {
            self.activate(host, i)?;
        }
        let m = &self.items[i];
        let f = &m.fields[j];
        let preview = preview::render(host.document(), m.id);
        self.search.preview = None;
        if let Some((svg, [x, y, a, b])) = preview {
            if m.here && zoom {
                let _ = host.run_command(ocs_plugin_api::host::CommandRequest::RunQuiet {
                    line: format!("ZOOM W {x},{y} {a},{b}"),
                });
            }
            self.search.preview = Some(svg);
        }
        self.search.message = format!(
            "{} из {} · {} · {} · {} · {}",
            self.search.selected[0] + 1,
            self.search.hits.len(),
            m.space,
            m.kind,
            f.label,
            f.value
        );
        if m.here {
            host.set_selection(&[m.id])?;
        }
        Ok(())
    }
    pub(super) fn message(&mut self, msg: String) {
        self.search.message = msg;
    }
    pub(super) fn replace(&mut self, host: &mut dyn HostApi, all: bool) -> Result<()> {
        let re = self.search.history.query.pattern()?;
        let new = &self.search.history.replacement;
        let mut changes = BTreeMap::new();
        let mut count = 0;
        let mut locked = BTreeSet::new();
        for (i, j) in self.targets(all) {
            let m = &self.items[i];
            if m.locked {
                locked.insert(i);
                continue;
            }
            let f = &m.fields[j];
            if matches!(m.key, "spds.net.axislinegrid" | "spds.net.axisarcgrid")
                && new.contains(['!', '~'])
            {
                return Err("В марке массива нельзя использовать ! или ~.".into());
            }
            let n = re.find_iter(&f.value).count();
            if n == 0 {
                continue;
            }
            if new.len().saturating_mul(n) > 16384 {
                return Err("Слишком длинная замена.".into());
            }
            let value = re.replace_all(&f.value, regex::NoExpand(new));
            if f.value != value {
                count += n;
                changes
                    .entry(i)
                    .or_insert_with(Vec::new)
                    .push((f.span.clone().ok_or(STALE)?, value.into_owned()));
            }
        }
        let mut writes = vec![];
        let mut graphics = vec![];
        if !changes.is_empty() {
            // Один пробный снимок на весь пакет. Декодеры проверяют длины,
            // разделители, обязательные строки, формат и бюджет графики.
            let mut doc = host.document().clone();
            let scales = crate::sign::ViewScales::new(&doc);
            for (i, mut edits) in changes {
                let m = &self.items[i];
                let e = doc.get_entity(m.id).ok_or(STALE)?;
                if doc
                    .layers
                    .get(&e.common().layer)
                    .is_none_or(|l| l.is_locked())
                {
                    return Err(STALE.into());
                }
                let ObjectType::XRecord(rec) = doc.objects.get_mut(&m.record).ok_or(STALE)? else {
                    return Err(STALE.into());
                };
                if crate::level::series::net::record(rec) != Some(m.raw.as_str()) {
                    return Err(STALE.into());
                }
                let mut raw = m.raw.clone();
                edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
                for (range, value) in edits {
                    raw.replace_range(range, &value);
                }
                rec.entries[0].value = XRecordValue::String(raw.clone());
                let e = doc.get_entity(m.id).ok_or(STALE)?;
                let g = display::spds_graphics(&scales, None, &doc, e, None).ok_or_else(|| {
                    format!(
                        "{} · проверьте длину и формат замены. Изменения не внесены.",
                        m.kind
                    )
                })?;
                graphics.push((m.id.value(), g));
                writes.push(DrawingChange::Update(DrawingObject {
                    handle: Some(format!("{:X}", m.id.value())),
                    records: vec![source::data_record(m.key, 1, RecordValue::Text(raw))],
                    ..Default::default()
                }));
            }
            // Перечитать поля с новыми смещениями, в том числе последующие
            // строки одного владельца. Результаты остаются на месте.
            let next = catalog::read(&doc, paper::active(host).map(|l| l.block_record));
            if self.items.len() != next.len()
                || self.items.iter().zip(&next).any(|(a, b)| {
                    a.id != b.id || a.fields.len() != b.fields.len() || a.record != b.record
                })
            {
                return Err(STALE.into());
            }
            source::write(host, "Замена текста СПДС", writes, &[])?;
            display::publish_written(host, graphics.into_iter());
            self.items = next;
            if self.search.preview.is_some() {
                let _ = self.show(host, false);
            }
        }
        let msg = format!(
            "Найдено объектов {} · изменено совпадений {count} · заблокировано {}",
            self.result_count(),
            locked.len()
        );
        host.push_output(&msg);
        self.message(msg);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_whole_words_literal_patterns_and_replacement() {
        let mut q = Query {
            text: "Уз.1".into(),
            whole: true,
            case: false,
        };
        let r = q.pattern().unwrap();
        assert_eq!(
            r.replace_all("УЗ.1, уз.1 Узx1 Уз.10 аУз.1", regex::NoExpand("$1")),
            "$1, $1 Узx1 Уз.10 аУз.1"
        );
        q.case = true;
        assert!(!q.pattern().unwrap().is_match("уз.1"));
    }
}
