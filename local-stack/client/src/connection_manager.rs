//! Per-endpoint gRPC channel reuse, optional concurrency limit, and semaphore.

use crate::grpc_transport::{endpoint_channel, grpc_channel_cache_key};
use crate::settings::BoardConfig;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::Semaphore;
use tonic::transport::Channel;

const DEFAULT_GRPC_CHANNELS: usize = 2;

#[derive(Clone)]
pub struct ConnectionManager {
    inner: Arc<Mutex<Inner>>,
    default_max: usize,
    channel_count: usize,
}

struct Inner {
    semaphores: HashMap<String, Arc<Semaphore>>,
    channels: HashMap<String, Vec<Channel>>,
    channel_rr: HashMap<String, AtomicUsize>,
}

pub fn grpc_channel_count_from_env() -> usize {
    std::env::var("PIRATE_GRPC_CHANNELS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_GRPC_CHANNELS)
        .max(1)
}

impl ConnectionManager {
    pub fn new(default_max: usize) -> Self {
        Self::new_with_channels(default_max, grpc_channel_count_from_env())
    }

    pub fn new_with_channels(default_max: usize, channel_count: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                semaphores: HashMap::new(),
                channels: HashMap::new(),
                channel_rr: HashMap::new(),
            })),
            default_max: default_max.max(1),
            channel_count: channel_count.max(1),
        }
    }

    pub fn semaphore_for(&self, endpoint: &str, max: Option<usize>) -> Arc<Semaphore> {
        let cap = max.unwrap_or(self.default_max).max(1);
        let mut g = self.inner.lock();
        g.semaphores
            .entry(endpoint.to_string())
            .or_insert_with(|| Arc::new(Semaphore::new(cap)))
            .clone()
    }

    /// Cached lazy `Channel` for this endpoint + board TLS settings; round-robin across N shards.
    pub fn channel_for(
        &self,
        endpoint: &str,
        board: &BoardConfig,
    ) -> Result<Channel, String> {
        let key = grpc_channel_cache_key(endpoint, board);
        let mut g = self.inner.lock();
        {
            let entry = g.channels.entry(key.clone()).or_default();
            while entry.len() < self.channel_count {
                entry.push(endpoint_channel(endpoint, board)?);
            }
        }
        let len = g.channels.get(&key).map(|v| v.len()).unwrap_or(1);
        let idx = g
            .channel_rr
            .entry(key.clone())
            .or_insert_with(|| AtomicUsize::new(0))
            .fetch_add(1, Ordering::Relaxed)
            % len;
        Ok(g.channels.get(&key).expect("channel shard")[idx].clone())
    }

    /// Drop cached channels (e.g. after RPC failure); next call rebuilds all shards.
    pub fn invalidate_channel(&self, endpoint: &str, board: &BoardConfig) {
        let key = grpc_channel_cache_key(endpoint, board);
        let mut g = self.inner.lock();
        g.channels.remove(&key);
        g.channel_rr.remove(&key);
    }
}
