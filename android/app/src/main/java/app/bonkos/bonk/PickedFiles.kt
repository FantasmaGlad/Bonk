// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import java.io.Closeable

enum class Slot { WRITE, VAULT }

internal class PickedFiles<F : Closeable>(private val pathOf: (F) -> String) {
    private class Picked<F>(val file: F, val name: String?)

    private val kept = HashMap<Slot, Picked<F>>()

    @Synchronized
    fun pick(slot: Slot, file: F, name: String?): String {
        kept.put(slot, Picked(file, name))?.file?.close()
        return pathOf(file)
    }

    @Synchronized
    fun nameOf(path: String): String = kept.values.firstOrNull { pathOf(it.file) == path }?.name.orEmpty()
}
