// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import android.content.Context
import android.util.Log
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread

private const val TAG = "Bonk"
private const val ICON_WORKERS = 8
private const val ICONS_TIMEOUT_S = 120L

internal class CatalogSync(private val context: Context, private val send: (ToRust) -> Unit) {
    fun catalog() {
        thread {
            val directory = File(context.filesDir, "catalog").path
            val answer =
                runCatching { Protocol.outcome(Native.syncCatalog(directory)) }
                    .getOrElse { Outcome(error = it.message ?: it.toString()) }
            send(answer.error?.let(::CatalogFailed) ?: Refresh)
            if (answer.error == null) icons(directory)
        }
    }

    private fun icons(directory: String) {
        val wanted = runCatching { Protocol.icons(Native.missingIcons(directory)) }.getOrDefault(emptyList())
        if (wanted.isEmpty()) return
        val pool = Executors.newFixedThreadPool(ICON_WORKERS)
        val stored = AtomicInteger()
        wanted.forEach { sha256 ->
            pool.execute {
                Protocol.outcome(Native.fetchIcon(directory, sha256)).error?.let { Log.w(TAG, it) }
                if (stored.incrementAndGet() % ICON_WORKERS == 0) send(Refresh)
            }
        }
        pool.shutdown()
        pool.awaitTermination(ICONS_TIMEOUT_S, TimeUnit.SECONDS)
        send(Refresh)
    }
}
