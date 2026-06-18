package com.pirate.vpn

object PirateVpnNative {
    init {
        try {
            System.loadLibrary("vpn_mobile_core")
        } catch (_: UnsatisfiedLinkError) {
            // Rust staticlib linked into app; library name may vary per build.
        }
    }

    external fun setConfigDir(path: String): Int
    external fun startTunnel(boardId: String, tunFd: Int, configJson: String): Int
    external fun stopTunnel(): Int
    external fun lastError(): String
    external fun buildSingboxConfig(boardId: String): String
}
