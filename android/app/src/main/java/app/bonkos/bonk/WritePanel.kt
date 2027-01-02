// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Checkbox
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun Draft(panel: DraftPanel, send: (ToRust) -> Unit) {
    Boxed {
        Body(panel.title)
        Menu(panel.menu, send)
        panel.anyway?.let { Warning(it) }
        Secondary(panel.advancedButton) { send(ToggleAdvanced) }
        if (panel.advanced) {
            TextInput(panel.image, { send(ImageInput(it)) }, Modifier.fillMaxWidth(), label = panel.imageHint)
            Secondary(panel.pick) { send(Browse) }
            TextInput(panel.hash, { send(HashInput(it)) }, Modifier.fillMaxWidth(), label = panel.hashHint)
            Choice(panel.raw, panel.rawLabel) { send(Raw(it)) }
            Choice(panel.mbr, panel.mbrLabel) { send(Mbr(it)) }
        }
        OneLine(panel.imageLine)
        panel.bootLine?.let { Body(it) }
        panel.summary?.let { Body(it) }
        Warning(panel.warning)
        Steady(panel.button, panel.enabled, Page::erase) { send(Start) }
        panel.refusal?.let { Small(it) }
        Secondary(panel.vaultButton, enabled = panel.vaultEnabled) { send(VaultButton("open")) }
    }
}

@Composable
internal fun Choice(checked: Boolean, label: String, change: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth()
            .heightIn(min = TOUCH_DP.dp)
            .toggleable(checked, role = Role.Checkbox, onValueChange = change),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
    ) {
        Checkbox(checked, onCheckedChange = null)
        Small(label, LocalPalette.current.ink)
    }
}

@Composable
internal fun Warning(text: String) {
    Text(
        text,
        fontSize = Tokens.TEXT_SMALL.sp,
        color = Color(LocalPalette.current.warn),
        modifier =
            Modifier.fillMaxWidth()
                .background(Color(LocalPalette.current.warnSoft))
                .padding(Tokens.SPACE_MEDIUM.dp),
    )
}

@Composable
internal fun Running(panel: RunningPanel, send: (ToRust) -> Unit) {
    Boxed {
        listOf(panel.image, panel.target).filter { it.isNotEmpty() }.forEach { Body(it) }
        Small(panel.note, LocalPalette.current.ink)
        Step(panel)
        Small(stringResource(R.string.can_leave))
        ProgressBar(panel.fraction)
        Primary(panel.cancel, enabled = panel.cancelEnabled) { send(Cancel) }
    }
}

@Composable
internal fun Report(report: ReportView) {
    Body(report.title)
    report.state?.let { Body(it) }
    report.next?.let { Body(it) }
    report.details.forEach { Small(it) }
}

@Composable
private fun Step(panel: RunningPanel) {
    Column(
        Modifier.semantics(mergeDescendants = true) {
            if (panel.awaitsDisc) liveRegion = LiveRegionMode.Polite
        },
    ) {
        panel.disc?.let { Body(it) }
        Body(panel.line)
    }
}

@Composable
internal fun ProgressBar(fraction: Float?) {
    if (fraction == null) {
        LinearProgressIndicator(modifier = Modifier.fillMaxWidth(), color = Color(LocalPalette.current.ink))
    } else {
        LinearProgressIndicator(
            progress = { fraction },
            modifier = Modifier.fillMaxWidth(),
            color = Color(LocalPalette.current.ink),
        )
    }
}
