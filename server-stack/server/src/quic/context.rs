//! Per-tunnel state moved from gRPC task to QUIC accept path.

use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use crate::metrics_http::ProxyTunnelMetrics;
use crate::proxy_session;
use crate::session_active::SessionActiveHandle;
use crate::tunnel_admission::AdmissionGuard;
use crate::tunnel_flush::ManagedTunnelCheckpoint;
use deploy_db::DbStore;
use uuid::Uuid;

#[allow(dead_code)]
pub struct QuicRawContext {
    pub expected_host: String,
    pub expected_port: u16,
    pub tunnel_id: Uuid,
    pub admission_guard: AdmissionGuard,
    pub managed_checkpoint: Option<ManagedTunnelCheckpoint>,
    pub bytes_in: Arc<AtomicU64>,
    pub bytes_out: Arc<AtomicU64>,
    pub metrics: Arc<ProxyTunnelMetrics>,
    pub db_opt: Option<Arc<DbStore>>,
    pub client_pubkey_for_traffic: Option<String>,
    pub stream_correlation_id: String,
    pub session_id_for_task: Option<String>,
    pub pk_for_task: Option<String>,
    pub policy_for_task: Option<proxy_session::StoredPolicy>,
    pub base_in: u64,
    pub base_out: u64,
    pub session_active: Option<Arc<SessionActiveHandle>>,
    pub completion: tokio::sync::oneshot::Sender<()>,
}
