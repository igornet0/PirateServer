package com.pirate.vpn

import android.app.Activity
import android.content.Intent
import android.net.VpnService
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@TauriPlugin
class PirateVpnPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun requestVpnPermission(invoke: Invoke) {
        val intent = VpnService.prepare(activity)
        if (intent != null) {
            activity.startActivityForResult(intent, REQUEST_VPN)
            invoke.resolve(JSObject().put("granted", false))
        } else {
            invoke.resolve(JSObject().put("granted", true))
        }
    }

    @Command
    fun startVpnService(invoke: Invoke) {
        val boardId = invoke.getString("boardId") ?: ""
        val configJson = invoke.getString("configJson") ?: ""
        val intent = Intent(activity, PirateVpnService::class.java).apply {
            action = PirateVpnService.ACTION_START
            putExtra(PirateVpnService.EXTRA_BOARD_ID, boardId)
            putExtra(PirateVpnService.EXTRA_CONFIG_JSON, configJson)
        }
        activity.startService(intent)
        invoke.resolve()
    }

    @Command
    fun stopVpnService(invoke: Invoke) {
        val intent = Intent(activity, PirateVpnService::class.java).apply {
            action = PirateVpnService.ACTION_STOP
        }
        activity.startService(intent)
        invoke.resolve()
    }

    companion object {
        const val REQUEST_VPN = 9001
    }
}
