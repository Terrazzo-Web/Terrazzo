use nameth::NamedEnumValues as _;
use nameth::nameth;
use terrazzo_pty::OpenProcessError;
use terrazzo_pty::ProcessIO;
use terrazzo_pty::lease::LeaseProcessOutputError;
use terrazzo_pty::lease::ProcessIoEntry;
use terrazzo_pty::lease::ProcessOutputLease;
use tracing::info;

use super::LiveProcess;
use super::get_processes;
use crate::api::client_address::ClientAddress;
use crate::api::shared::terminal_schema::TerminalDef;
use crate::terminal_id::TerminalId;

#[cfg(test)]
mod tests;

pub async fn open_stream<F>(
    mut terminal_def: TerminalDef,
    rewind: bool,
    open_process: impl FnOnce(&TerminalId) -> F,
) -> Result<ProcessOutputLease, GetOrCreateProcessError>
where
    F: Future<Output = Result<ProcessIO, OpenProcessError>>,
{
    let processes = get_processes();
    terminal_def.address.via = ClientAddress::default();
    let terminal_id = &terminal_def.address.id;
    let existing = processes
        .get(terminal_id)
        .map(|live_process| live_process.entry.clone());
    if let Some(entry) = existing {
        info!("Found");
        return Ok(entry.lease_output(rewind).await?);
    }

    // Never hold a DashMap guard across an await: synchronous registry readers
    // can otherwise block the runtime workers needed to finish process startup.
    static CREATE_PROCESS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let creation = CREATE_PROCESS.lock().await;
    let existing = processes
        .get(terminal_id)
        .map(|live_process| live_process.entry.clone());
    let (entry, rewind) = if let Some(entry) = existing {
        (entry, rewind)
    } else {
        info!("Not found");
        let process = open_process(terminal_id).await?;
        let entry = ProcessIoEntry::new(process);
        processes.insert(
            terminal_id.clone(),
            LiveProcess::new(terminal_def, entry.clone()),
        );
        super::persistence::save();
        (entry, false)
    };
    drop(creation);
    Ok(entry.lease_output(rewind).await?)
}

#[nameth]
#[derive(thiserror::Error, Debug)]
pub enum GetOrCreateProcessError {
    #[error("[{n}] Failed to open the terminal process: {0}", n = self.name())]
    OpenProcessError(#[from] OpenProcessError),

    #[error("[{n}] Failed to lease the terminal process output: {0}", n = self.name())]
    LeaseProcessOutputError(#[from] LeaseProcessOutputError),
}
