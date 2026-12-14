package app.bonkos.bonk

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier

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
        OneLine(panel.imageLine)
        Body(panel.driveLine)
        Body(panel.discLine)
        Warning(panel.warning)
        panel.refusal?.let { Small(it) }
        Primary(panel.button, enabled = panel.enabled) { send(Start) }
    }
}
