// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

private const val CONFIRM = "confirm"

@Composable
internal fun Vault(vault: VaultView, send: (ToRust) -> Unit) {
    Boxed {
        Body(vault.title)
        vault.lines.forEach { Small(it, LocalPalette.current.ink) }
        vault.warning?.let { Warning(it) }
        if (vault.busy) {
            Small(stringResource(R.string.do_not_unplug))
            ProgressBar(vault.fraction)
        }
        vault.images.forEach { image ->
            Row(horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp)) {
                Small(image.size)
                OneLine(image.name, size = Tokens.TEXT_SMALL)
            }
        }
        vault.buttons.forEach { button ->
            if (button.action == CONFIRM) {
                Steady(button.label, button.enabled, Page::vault) { send(VaultButton(button.action)) }
            } else if (button.primary) {
                Primary(button.label, enabled = button.enabled) { send(VaultButton(button.action)) }
            } else {
                Secondary(button.label, enabled = button.enabled) { send(VaultButton(button.action)) }
            }
        }
        vault.note?.let { Small(it) }
    }
}
