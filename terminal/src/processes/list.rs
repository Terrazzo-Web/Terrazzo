use super::get_processes;
use crate::api::shared::terminal_schema::TerminalDef;

pub fn list() -> Vec<TerminalDef> {
    let mut processes = get_processes()
        .iter()
        .map(|entry| entry.value().def.clone())
        .collect::<Vec<_>>();
    processes.sort_by_key(|t| t.order);
    return processes;
}
