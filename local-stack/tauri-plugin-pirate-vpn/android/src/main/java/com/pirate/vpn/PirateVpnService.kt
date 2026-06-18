package com.pirate.vpn

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.core.app.NotificationCompat

class PirateVpnService : VpnService() {
    companion object {
        const val ACTION_START = "com.pirate.vpn.START"
        const val ACTION_STOP = "com.pirate.vpn.STOP"
        const val EXTRA_BOARD_ID = "board_id"
        const val EXTRA_CONFIG_JSON = "config_json"
        private const val CHANNEL_ID = "pirate_vpn_tunnel"
        private const val NOTIFICATION_ID = 42

        @Volatile
        var instance: PirateVpnService? = null
    }

    private var vpnInterface: ParcelFileDescriptor? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopTunnel()
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_START, null -> {
                val boardId = intent?.getStringExtra(EXTRA_BOARD_ID) ?: ""
                val configJson = intent?.getStringExtra(EXTRA_CONFIG_JSON) ?: ""
                startForeground(NOTIFICATION_ID, buildNotification())
                startTunnel(boardId, configJson)
            }
        }
        return START_STICKY
    }

    private fun startTunnel(boardId: String, configJson: String) {
        stopTunnel()
        try {
            val builder = Builder()
            builder.setSession("PirateVPN")
            builder.setMtu(1400)
            builder.addAddress("172.19.0.1", 30)
            builder.addRoute("0.0.0.0", 0)
            builder.addDnsServer("127.0.0.1")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                builder.setMetered(false)
            }
            vpnInterface = builder.establish()
            val fd = vpnInterface?.fd ?: throw IllegalStateException("VpnService establish failed")
            val rc = PirateVpnNative.startTunnel(boardId, fd, configJson)
            if (rc != 0) {
                val err = PirateVpnNative.lastError()
                Log.e("PirateVpnService", "native start failed: $err")
                stopTunnel()
                stopSelf()
            }
            instance = this
        } catch (e: Exception) {
            Log.e("PirateVpnService", "startTunnel failed", e)
            stopTunnel()
            stopSelf()
        }
    }

    private fun stopTunnel() {
        PirateVpnNative.stopTunnel()
        vpnInterface?.close()
        vpnInterface = null
        instance = null
    }

    override fun onDestroy() {
        stopTunnel()
        super.onDestroy()
    }

    private fun buildNotification(): Notification {
        val mgr = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "PirateVPN",
                NotificationManager.IMPORTANCE_LOW
            )
            mgr.createNotificationChannel(channel)
        }
        val pending = PendingIntent.getService(
            this,
            0,
            Intent(this, PirateVpnService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("PirateVPN")
            .setContentText("VPN connected")
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .addAction(0, "Disconnect", pending)
            .setOngoing(true)
            .build()
    }
}
