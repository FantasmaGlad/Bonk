// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import android.os.SystemClock
import androidx.compose.foundation.ScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import kotlin.math.abs

internal const val STILL_MS = 1000L

internal class Place(private val clock: () -> Long = SystemClock::uptimeMillis) {
    private var known: Float? = null
    private var moved: Long? = null

    fun seen(top: Float) {
        val before = known
        if (before != null && abs(before - top) > 1f) moved = clock()
        known = top
    }

    fun isStill(): Boolean = moved?.let { clock() - it >= STILL_MS } ?: true
}

internal class Page(val scroll: ScrollState, val erase: Place = Place(), val vault: Place = Place())

internal val LocalPage = compositionLocalOf<Page?> { null }

@Composable
internal fun Steady(label: String, enabled: Boolean, place: (Page) -> Place, onClick: () -> Unit) {
    val page = LocalPage.current
    val still = page?.let(place)
    val modifier =
        Modifier.onGloballyPositioned { still?.seen(it.positionInRoot().y + page.scroll.value) }
    Primary(label, modifier, enabled) { if (still?.isStill() != false) onClick() }
}
