// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.annotation.RequiresApi
import androidx.core.content.ContextCompat
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread

private const val REQUEST = "request"
private const val ACTION_CANCEL = "app.bonkos.bonk.CANCEL"
private const val NOTICE_MS = 1000L

private const val WAKE_LOCK_MS = 10 * 60 * 1000L

private const val END_WAIT_MS = 3000L

abstract class OperationService : Service() {
    private var wakeLock: PowerManager.WakeLock? = null
    private val running = AtomicBoolean(false)

    private val idleStart = AtomicInteger(0)

    protected abstract val channel: String
    protected abstract val notificationId: Int
    protected abstract val genericTitle: Int
    protected abstract val icon: Int

    @RequiresApi(Build.VERSION_CODES.Q)
    protected abstract fun serviceType(): Int
    protected abstract fun cancelOf(request: Effect?): ToRust

    protected abstract fun jobOf(request: Effect?): String

    @Volatile private var current: Effect? = null

    protected abstract fun perform(request: Effect)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(notificationId, build(null), serviceType())
        } else {
            startForeground(notificationId, build(null))
        }
        if (intent?.action == ACTION_CANCEL) {
            Bridge.send(cancelOf(current))
            launchedNothing(startId)
            return START_NOT_STICKY
        }
        val request = intent?.getStringExtra(REQUEST)?.let(Protocol::decodeTask)
        if (request == null || !running.compareAndSet(false, true)) {
            launchedNothing(startId)
            return START_NOT_STICKY
        }
        current = request
        wakeLock = holdWakeLock()
        thread { follow() }
        thread { run(request, startId) }
        return START_NOT_STICKY
    }

    private fun launchedNothing(startId: Int) {
        idleStart.accumulateAndGet(startId, ::maxOf)
        if (!running.get()) stopSelf(startId)
    }

    private fun run(request: Effect, startId: Int) {
        try {
            perform(request)
        } finally {
            running.set(false)
            end()
            stopSelf(maxOf(startId, idleStart.get()))
        }
    }

    private fun follow() {
        while (running.get()) {
            wakeLock?.acquire(WAKE_LOCK_MS)
            Bridge.send(Clock)
            Thread.sleep(NOTICE_MS)
            if (running.get()) show(currentNotice())
        }
    }

    private fun end() {
        val deadline = System.currentTimeMillis() + END_WAIT_MS
        var notice: Notice? = null
        while (System.currentTimeMillis() < deadline) {
            Bridge.send(Clock)
            Thread.sleep(NOTICE_MS / 4)
            notice = currentNotice()
            if (notice?.last == true) break
        }
        if (notice?.last == true) {
            stopForeground(STOP_FOREGROUND_DETACH)
            show(notice)
        } else {
            stopForeground(STOP_FOREGROUND_REMOVE)
        }
    }

    private fun currentNotice(): Notice? = runCatching { Protocol.notice(Native.notice(jobOf(current))) }.getOrNull()

    private fun show(notice: Notice?) {
        getSystemService(NotificationManager::class.java).notify(notificationId, build(notice))
    }

    private fun build(notice: Notice?): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        val localized = inLanguage(Bridge.language)
        val generic = localized.getString(genericTitle)
        manager.createNotificationChannel(NotificationChannel(channel, generic, NotificationManager.IMPORTANCE_LOW))
        val open =
            PendingIntent.getActivity(
                this,
                0,
                Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                PendingIntent.FLAG_IMMUTABLE,
            )
        val ongoing = notice?.last != true
        val builder =
            Notification.Builder(this, channel)
                .setContentTitle(notice?.title ?: generic)
                .setSmallIcon(icon)
                .setContentIntent(open)
                .setOngoing(ongoing)
                .setOnlyAlertOnce(true)
        notice?.body?.let(builder::setContentText)
        if (ongoing) {
            notice?.let { builder.setProgress(100, it.percent ?: 0, it.percent == null) }
            val stop =
                PendingIntent.getService(
                    this,
                    0,
                    Intent(this, javaClass).setAction(ACTION_CANCEL),
                    PendingIntent.FLAG_IMMUTABLE,
                )
            builder.addAction(Notification.Action.Builder(null as Icon?, localized.getString(R.string.cancel), stop).build())
        } else {
            builder.setAutoCancel(true)
        }
        return builder.build()
    }

    private fun holdWakeLock(): PowerManager.WakeLock =
        wakeLock
            ?: getSystemService(PowerManager::class.java)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "bonk:$channel")
                .apply {
                    setReferenceCounted(false)
                    acquire(WAKE_LOCK_MS)
                }

    override fun onTimeout(
        startId: Int,
        fgsType: Int,
    ) {
        Bridge.send(cancelOf(current))
    }

    override fun onDestroy() {
        wakeLock?.release()
        super.onDestroy()
    }

    companion object {
        fun start(
            context: Context,
            service: Class<out OperationService>,
            request: Effect,
        ) {
            val intent = Intent(context, service).putExtra(REQUEST, Protocol.encodeTask(request))
            ContextCompat.startForegroundService(context, intent)
        }
    }
}
