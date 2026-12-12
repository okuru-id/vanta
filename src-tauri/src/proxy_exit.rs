//! In-memory exit selection for public metadata and explicitly launched browser sessions.

use crate::{
    i18n::tr,
    proxy_finder::{check_proxy, proxy_client, ProxyCheck, ProxyEndpoint},
};
use serde::Serialize;
use std::{sync::Mutex, time::Duration};
use tauri::{ipc::Channel, State};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyExitStatus {
    endpoint: ProxyEndpoint,
    exit_ip: String,
    checked_at: u64,
    latency_ms: u64,
    supports_https: Option<bool>,
}

struct Selection<T> {
    revision: u64,
    active: Option<T>,
}

impl<T> Default for Selection<T> {
    fn default() -> Self {
        Self { revision: 0, active: None }
    }
}

impl<T> Selection<T> {
    fn begin(&mut self) -> u64 {
        self.revision = self.revision.wrapping_add(1);
        self.revision
    }

    fn complete(&mut self, revision: u64, next: T) -> bool {
        if self.revision != revision {
            return false;
        }
        self.active = Some(next);
        true
    }

    fn disconnect(&mut self) {
        self.begin();
        self.active = None;
    }
}

struct Exit {
    info: ProxyExitStatus,
    client: reqwest::Client,
}

#[derive(Default)]
pub struct ProxyExit(Mutex<Selection<Exit>>);

impl ProxyExit {
    fn selection(&self) -> Result<std::sync::MutexGuard<'_, Selection<Exit>>, String> {
        self.0.lock().map_err(|_| tr("Status Proxy Exit tidak tersedia.", "Proxy Exit state is unavailable.").into())
    }

    pub(crate) fn client_for_metadata(&self) -> Result<Option<reqwest::Client>, String> {
        Ok(self.selection()?.active.as_ref().map(|exit| exit.client.clone()))
    }

    pub(crate) fn active_endpoint(&self) -> Result<Option<ProxyEndpoint>, String> {
        Ok(self.selection()?.active.as_ref().map(|exit| exit.info.endpoint.clone()))
    }
}

#[tauri::command]
pub fn proxy_exit_status(exit: State<'_, ProxyExit>) -> Result<Option<ProxyExitStatus>, String> {
    Ok(exit.selection()?.active.as_ref().map(|exit| exit.info.clone()))
}

#[tauri::command]
pub(crate) async fn proxy_exit_connect(
    exit: State<'_, ProxyExit>,
    endpoint: ProxyEndpoint,
    progress: Channel<ProxyCheck>,
) -> Result<ProxyExitStatus, String> {
    let endpoint = endpoint.normalized()?;
    let revision = exit.selection()?.begin();
    let result = check_proxy(&endpoint).await?;
    let _ = progress.send(result.clone());
    let Some(exit_ip) = result.exit_ip.filter(|_| result.alive) else {
        return Err(result.reason.unwrap_or("unexpected_response").into());
    };
    if result.supports_https != Some(true) {
        return Err("proxy_exit_requires_https".into());
    }
    let client = proxy_client(&endpoint, Duration::from_secs(12))?;
    let info = ProxyExitStatus {
        endpoint,
        exit_ip,
        checked_at: result.checked_at,
        latency_ms: result.latency_ms,
        supports_https: result.supports_https,
    };
    if !exit.selection()?.complete(revision, Exit { info: info.clone(), client }) {
        return Err(tr("Pemilihan proxy dibatalkan.", "Proxy selection was canceled.").into());
    }
    Ok(info)
}

#[tauri::command]
pub fn proxy_exit_disconnect(exit: State<'_, ProxyExit>) -> Result<(), String> {
    exit.selection()?.disconnect();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Selection;

    #[test]
    fn disconnect_invalidates_pending_connect() {
        let mut selection = Selection::<u8>::default();
        let first = selection.begin();
        assert!(selection.complete(first, 1));
        let pending = selection.begin();
        selection.disconnect();
        assert!(!selection.complete(pending, 2));
        assert_eq!(selection.active, None);
    }

    #[test]
    fn a_new_selection_supersedes_older_pending_work() {
        let mut selection = Selection::<u8>::default();
        let previous = selection.begin();
        assert!(selection.complete(previous, 1));
        let older = selection.begin();
        let newer = selection.begin();
        assert_eq!(selection.active, Some(1)); // keeps the old route until verification succeeds
        assert!(!selection.complete(older, 2));
        assert!(selection.complete(newer, 3));
        assert_eq!(selection.active, Some(3));
    }
}
