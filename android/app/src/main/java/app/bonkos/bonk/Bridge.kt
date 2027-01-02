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

    private val picked = PickedFiles<ParcelFileDescriptor> { "/proc/self/fd/${it.fd}" }

    fun send(message: ToRust) {
        val text = Protocol.encode(message)
        worker.execute {
            runCatching { Native.dispatch(text) }
                .onSuccess { answer -> listener?.invoke(answer) }
                .onFailure { Log.e("Bonk", "native dispatch failed", it) }
        }
    }

    fun pick(slot: Slot, file: ParcelFileDescriptor, name: String?): String = picked.pick(slot, file, name)

    fun nameOf(path: String): String = picked.nameOf(path)
}
