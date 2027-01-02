// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType

@Composable
internal fun BurnDraft(panel: BurnDraftPanel, send: (ToRust) -> Unit) {
    Boxed {
        Body(panel.title)
        Menu(panel.menu, send)
        Secondary(panel.advancedButton) { send(ToggleAdvanced) }
        if (panel.advanced) {
            Secondary(panel.pick) { send(Browse) }
            TextInput(panel.hash, { send(HashInput(it)) }, Modifier.fillMaxWidth(), label = panel.hashHint)
        }
        Choice(panel.erase, panel.eraseLabel) { send(Erase(it)) }
        panel.options?.let { BurnFields(it, send) }
        OneLine(panel.imageLine)
        Body(panel.driveLine)
        Body(panel.discLine)
        Warning(panel.warnings.joinToString("\n"))
        Steady(panel.button, panel.enabled, Page::erase) { send(Start) }
        panel.refusal?.let { Small(it) }
    }
}

@Composable
private fun BurnFields(options: BurnOptionsView, send: (ToRust) -> Unit) {
    Choice(options.test, options.testLabel) { send(TestBurn(it)) }
    NumberInput(options.speed, options.speedLabel, options.speedHint) { send(Speed(it)) }
    NumberInput(options.copies, options.copiesLabel, options.copiesHint) { send(Copies(it)) }
    Choice(options.verify, options.verifyLabel) { send(Verify(it)) }
}

@Composable
private fun NumberInput(value: String, label: String, hint: String, change: (String) -> Unit) {
    TextInput(
        value,
        change,
        Modifier.fillMaxWidth(),
        placeholder = hint,
        support = label,
        keyboard = KeyboardType.Number,
    )
}
