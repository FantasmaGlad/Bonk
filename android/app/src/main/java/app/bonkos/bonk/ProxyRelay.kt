// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

@Composable
internal fun ProxyRelay(proxy: ProxyView, send: (ToRust) -> Unit) {
    val palette = LocalPalette.current
    Column(verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_SMALL.dp)) {
        Body(proxy.title)
        Small(proxy.description)
        Small(proxy.inUse, palette.ink)
        val field = Modifier.fillMaxWidth()
        TextInput(
            proxy.address,
            { send(ProxyAction("address", it)) },
            field,
            placeholder = proxy.addressHint,
            enabled = proxy.editable,
            keyboard = KeyboardType.Uri,
        )
        TextInput(proxy.user, { send(ProxyAction("user", it)) }, field, placeholder = proxy.userHint, enabled = proxy.editable)
        TextInput(
            proxy.password,
            { send(ProxyAction("password", it)) },
            field,
            placeholder = proxy.passwordHint,
            enabled = proxy.editable,
            keyboard = KeyboardType.Password,
        )
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
            verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_SMALL.dp),
        ) {
            proxy.buttons.forEach { button ->
                Secondary(button.label, enabled = button.enabled) { send(ProxyAction(button.action)) }
            }
        }
        proxy.notice?.let { Small(it) }
        proxy.status?.let { Small(it, palette.ink) }
    }
}
