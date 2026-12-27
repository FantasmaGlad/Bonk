// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.PointMode
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

private const val GLYPH_DP = 16
private val UNFOLD = listOf(Offset(0.19f, 0.34f), Offset(0.5f, 0.66f), Offset(0.81f, 0.34f))
private val FOLD = listOf(Offset(0.19f, 0.66f), Offset(0.5f, 0.34f), Offset(0.81f, 0.66f))
private val CHECK = listOf(Offset(0.16f, 0.53f), Offset(0.41f, 0.78f), Offset(0.84f, 0.25f))

@Composable
internal fun ChoiceMenu(options: List<SettingsOption>, enabled: Boolean, send: (ToRust) -> Unit) {
    var open by remember(enabled) { mutableStateOf(false) }
    Box {
        Secondary(
            options.firstOrNull { it.chosen }?.label.orEmpty(),
            Modifier.dropdown(open, enabled) { open = it },
            enabled = enabled,
            trailing = { Glyph(if (open) FOLD else UNFOLD, Modifier.padding(start = Tokens.SPACE_MEDIUM.dp)) },
        ) { open = !open }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            options.forEach { option ->
                DropdownMenuItem(
                    text = { Body(option.label) },
                    onClick = {
                        open = false
                        send(SettingsAction(option.action, option.value))
                    },
                    modifier = Modifier.semantics { selected = option.chosen },
                    leadingIcon = { if (option.chosen) Glyph(CHECK) },
                )
            }
        }
    }
}

private fun Modifier.dropdown(open: Boolean, enabled: Boolean, set: (Boolean) -> Unit): Modifier =
    semantics {
        role = Role.DropdownList
        if (enabled && open) {
            collapse {
                set(false)
                true
            }
        } else if (enabled) {
            expand {
                set(true)
                true
            }
        }
    }

@Composable
private fun Glyph(corners: List<Offset>, modifier: Modifier = Modifier) {
    val color = LocalContentColor.current
    Canvas(modifier.size(GLYPH_DP.dp)) {
        val points = corners.map { Offset(it.x * size.width, it.y * size.height) }
        drawPoints(points, PointMode.Polygon, color, strokeWidth = 1.5.dp.toPx(), cap = StrokeCap.Round)
    }
}
