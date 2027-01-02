// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class PlaceTest {
    private var now = 0L
    private val place = Place { now }

    @Test
    fun aButtonThatMovedAnswersOnceItIsStill() {
        place.seen(400f)
        assertTrue(place.isStill())
        now = 5000
        place.seen(400.5f)
        assertTrue(place.isStill())
        place.seen(460f)
        now += STILL_MS - 1
        assertFalse(place.isStill())
        now += 1
        place.seen(460f)
        assertTrue(place.isStill())
    }
}
