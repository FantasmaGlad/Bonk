// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import android.os.ParcelFileDescriptor
import android.util.Log
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

object Bridge {
    private val worker = Executors.newSingleThreadExecutor()

    @Volatile var listener: ((String) -> Unit)? = null

    @Volatile var language = "en"

    val written: MutableSet<String> = ConcurrentHashMap.newKeySet()

    private var picked: ParcelFileDescriptor? = null

    private var pickedName: String? = null

    fun send(message: ToRust) {
        val text = Protocol.encode(message)
        worker.execute {
            runCatching { Native.dispatch(text) }
                .onSuccess { answer -> listener?.invoke(answer) }
                .onFailure { Log.e("Bonk", "native dispatch failed", it) }
        }
    }

    @Synchronized
    fun pick(file: ParcelFileDescriptor?, name: String? = null): String? {
        picked?.close()
        picked = file
        pickedName = name
        return file?.let { "/proc/self/fd/${it.fd}" }
    }

    @Synchronized
    fun nameOf(path: String): String = pickedName.takeIf { picked?.let { "/proc/self/fd/${it.fd}" } == path }.orEmpty()
}
