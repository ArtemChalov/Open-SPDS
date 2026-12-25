//! Проверка до закрытия окна. Редактор сохраняет текущие значения и фокус.
use ocs_plugin_api::dialog::{
    DialogActionResponse as Reply, DialogControl, DialogDef, DialogEvent, DialogValue,
};
use std::collections::HashMap;

pub(crate) const HINT: &str = "spds_hint";
pub type Values = HashMap<String, DialogValue>;

pub fn checked(dialog: DialogDef, hint: &str) -> DialogDef {
    dialog
        .validate_on_submit(true)
        .with_control(DialogControl::Label {
            id: HINT.into(),
            text: hint.into(),
            align_h: None,
        })
}
pub fn validate<T, E: ToString>(
    e: DialogEvent,
    parse: impl FnOnce(Values) -> Result<T, E>,
) -> Reply {
    if e.action != "submit" || e.control_id != "accept" {
        return Reply::None;
    }
    match parse(e.current_values) {
        Ok(_) => Reply::Submit,
        Err(message) => Reply::UpdateValues(HashMap::from([(
            HINT.into(),
            DialogValue::Text(message.to_string()),
        )])),
    }
}
