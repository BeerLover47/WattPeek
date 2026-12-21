use super::DaemonBackend;
use crate::ipc::{constant_time_eq, ClientMsg, ServerMsg};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tracing::warn;

const IPC_MAX_LINE_BYTES: usize = 64 * 1024;
const IPC_MAX_CONCURRENT_CLIENTS: usize = 32;
const IPC_AUTH_TIMEOUT_SECS: u64 = 2;
const IPC_OUTBOUND_QUEUE_CAP: usize = 32;

impl DaemonBackend {
    pub(super) async fn serve_ipc_loop(self: Arc<Self>, listener: TcpListener) {
        let ipc_slots = Arc::new(Semaphore::new(IPC_MAX_CONCURRENT_CLIENTS));
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let Ok(permit) = ipc_slots.clone().try_acquire_owned() else {
                warn!("Rejecting IPC connection: too many concurrent clients");
                drop(stream);
                continue;
            };
            let b = self.clone();
            tokio::spawn(async move {
                Self::handle_ipc_client(b, stream).await;
                drop(permit);
            });
        }
    }

    /// Reads one LF-terminated UTF-8 line capped at `max_bytes` so a rogue client
    /// cannot exhaust memory by streaming megabytes without a newline.
    async fn read_capped_line<R: tokio::io::AsyncBufRead + Unpin>(
        reader: &mut R,
        max_bytes: usize,
    ) -> Result<Option<String>, ()> {
        let mut buf = Vec::new();
        loop {
            let available = reader.fill_buf().await.map_err(|_| ())?;
            if available.is_empty() {
                if buf.is_empty() {
                    return Ok(None);
                }
                break;
            }
            if let Some(nl_pos) = available.iter().position(|&b| b == b'\n') {
                let to_take = nl_pos + 1;
                if buf.len() + to_take > max_bytes {
                    return Err(());
                }
                buf.extend_from_slice(&available[..nl_pos]);
                reader.consume(to_take);
                break;
            }
            let len = available.len();
            if buf.len() + len > max_bytes {
                return Err(());
            }
            buf.extend_from_slice(available);
            reader.consume(len);
        }
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
        String::from_utf8(buf).map(Some).map_err(|_| ())
    }

    async fn handle_ipc_client(backend: Arc<Self>, stream: tokio::net::TcpStream) {
        let (read_half, mut write_half) = stream.into_split();
        let mut reader = BufReader::new(read_half);

        // Require the very first line within 2s to authenticate with our session token.
        // Rejects cross-protocol HTTP requests (e.g. browser CSRF) and unauthorized local clients immediately.
        let auth_line = match tokio::time::timeout(
            std::time::Duration::from_secs(IPC_AUTH_TIMEOUT_SECS),
            Self::read_capped_line(&mut reader, IPC_MAX_LINE_BYTES),
        )
        .await
        {
            Ok(Ok(Some(line))) => line,
            _ => return,
        };
        let authorized = match serde_json::from_str::<ClientMsg>(&auth_line) {
            Ok(ClientMsg::Auth(token)) => {
                constant_time_eq(token.as_bytes(), backend.ipc_token.as_bytes())
            }
            _ => false,
        };
        if !authorized {
            warn!("Rejected unauthorized IPC connection");
            return;
        }
        if let Ok(ack) = serde_json::to_string(&ServerMsg::AuthOk) {
            if write_half.write_all(ack.as_bytes()).await.is_err()
                || write_half.write_all(b"\n").await.is_err()
                || write_half.flush().await.is_err()
            {
                return;
            }
        }

        let mut rx = backend.server_tx.subscribe();

        let (tx_out, mut rx_out) = tokio::sync::mpsc::channel::<ServerMsg>(IPC_OUTBOUND_QUEUE_CAP);
        let writer_task = tokio::spawn(async move {
            while let Some(msg) = rx_out.recv().await {
                if let Ok(json) = serde_json::to_string(&msg) {
                    if write_half.write_all(json.as_bytes()).await.is_err()
                        || write_half.write_all(b"\n").await.is_err()
                        || write_half.flush().await.is_err()
                    {
                        break;
                    }
                }
            }
        });

        let fwd_tx = tx_out.clone();
        let broadcast_task = tokio::spawn(async move {
            while let Ok(msg) = rx.recv().await {
                match fwd_tx.try_send(msg) {
                    Ok(()) | Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {}
                    Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => break,
                }
            }
        });

        let mut subscribed = false;
        while let Ok(Some(line)) = Self::read_capped_line(&mut reader, IPC_MAX_LINE_BYTES).await {
            let Ok(cmd) = serde_json::from_str::<ClientMsg>(&line) else {
                warn!("Closing IPC connection after malformed message");
                break;
            };
            match cmd {
                ClientMsg::Auth(_) => {}
                ClientMsg::Subscribe => {
                    subscribed = true;
                    let _ = tx_out.try_send(ServerMsg::Snapshot(Box::new(backend.snapshot())));
                }
                ClientMsg::ShowHud => backend.show_hud(),
                ClientMsg::ToggleHud => backend.toggle_hud(),
                ClientMsg::UpdateConfig(cfg) => backend.set_config(*cfg),
                ClientMsg::SetAutostart(enable) => {
                    if let Err(err) = crate::autostart::set_enabled(enable) {
                        warn!("Failed to update autostart: {err}");
                    }
                    let _ = tx_out.try_send(ServerMsg::Snapshot(Box::new(backend.snapshot())));
                }
                ClientMsg::SetTaskbarReposition(active) => {
                    backend.set_taskbar_repositioning(active);
                }
                ClientMsg::SetMiniReposition(active) => {
                    backend.set_mini_repositioning(active);
                }
                ClientMsg::RefreshNow => backend.trigger_refresh(),
                ClientMsg::CheckUpdatesNow => backend.trigger_manual_update_check(),
                ClientMsg::InstallUpdate => crate::updater::spawn_install_update(backend.clone()),
                ClientMsg::HideToTray => backend.hide_hud(),
                ClientMsg::QuitAll => backend.quit_all(),
            }
        }

        if subscribed {
            backend.set_taskbar_repositioning(false);
            backend.set_mini_repositioning(false);
        }
        broadcast_task.abort();
        writer_task.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::DaemonBackend;

    #[tokio::test]
    async fn read_capped_line_accepts_normal_and_rejects_oversized() {
        let mut cursor = std::io::Cursor::new(b"hello\nworld\r\n".as_slice());
        assert_eq!(
            DaemonBackend::read_capped_line(&mut cursor, 32).await,
            Ok(Some("hello".to_string()))
        );
        assert_eq!(
            DaemonBackend::read_capped_line(&mut cursor, 32).await,
            Ok(Some("world".to_string()))
        );
        assert_eq!(
            DaemonBackend::read_capped_line(&mut cursor, 32).await,
            Ok(None)
        );

        let mut big = std::io::Cursor::new(b"0123456789abcdef\n".as_slice());
        assert_eq!(DaemonBackend::read_capped_line(&mut big, 8).await, Err(()));
    }
}
