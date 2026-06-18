//! TLS profile names for gRPC (`BoardConfig.tls_profile`).
//!
//! **Limitation:** `tonic::transport::ClientTlsConfig` does not expose raw `rustls::ClientConfig`
//! (cipher order, extension order, JA3). Profiles only vary **trust stores**: WebPKI roots vs
//! WebPKI + OS native roots (`compat`).

use crate::settings::BoardConfig;
use tonic::transport::ClientTlsConfig;

/// `modern` — WebPKI roots only. `compat` — OS native roots (broader trust; default).
///
/// Default is `compat` because many servers (e.g. Let's Encrypt YR1 / ISRG Root YR) are trusted
/// by the OS store before they appear in Mozilla's WebPKI bundle used by tonic.
pub fn client_tls_config(board: &BoardConfig) -> ClientTlsConfig {
    let profile = board
        .tls_profile
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("compat");
    if profile.eq_ignore_ascii_case("modern") {
        ClientTlsConfig::new().with_webpki_roots()
    } else {
        ClientTlsConfig::new().with_native_roots()
    }
}
