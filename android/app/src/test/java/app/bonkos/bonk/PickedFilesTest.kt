// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import java.io.Closeable
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class PickedFilesTest {
    private class Opened(val number: Int) : Closeable {
        var closed = false

        override fun close() {
            closed = true
        }
    }

    private val files = PickedFiles<Opened> { "/proc/self/fd/${it.number}" }

    @Test
    fun theImageOfTheVaultLeavesTheImageToWriteOpenAndNamed() {
        val image = Opened(42)
        val path = files.pick(Slot.WRITE, image, "debian.iso")
        files.pick(Slot.VAULT, Opened(43), "arch.iso")
        assertFalse(image.closed)
        assertEquals("debian.iso", files.nameOf(path))
        assertEquals("arch.iso", files.nameOf("/proc/self/fd/43"))
    }

    @Test
    fun anotherImageForTheSameUseClosesTheFirst() {
        val first = Opened(42)
        files.pick(Slot.VAULT, first, "debian.iso")
        files.pick(Slot.VAULT, Opened(43), null)
        assertTrue(first.closed)
        assertEquals("", files.nameOf("/proc/self/fd/42"))
        assertEquals("", files.nameOf("/proc/self/fd/43"))
    }
}
