// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun SettingsPage(settings: SettingsView, send: (ToRust) -> Unit) {
    var licenses by rememberSaveable { mutableStateOf(false) }
    if (licenses) {
        LicensesPage(settings.about.licensesTitle, settings.back) { licenses = false }
        return
    }
    BackHandler { send(SettingsAction("close")) }
    Column(
        Modifier.safeDrawingPadding()
            .padding(Tokens.SPACE_PAGE.dp)
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_LARGE.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
        ) {
            Text(settings.title, fontSize = Tokens.TEXT_TITLE.sp, modifier = Modifier.weight(1f))
            Secondary(settings.back) { send(SettingsAction("close")) }
        }
        settings.sections.forEach { section -> Section(section, settings.enabled, send) }
        Column(verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_SMALL.dp)) {
            Body(settings.disksTitle)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Checkbox(settings.showAll, { send(ShowAll(it)) })
                Small(settings.showAllLabel, LocalPalette.current.ink)
            }
        }
        Column(verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_SMALL.dp)) {
            Body(settings.networkTitle)
            Toggle(settings.offline, settings.offlineLabel) { send(SettingsAction("offline", it.toString())) }
            Small(settings.offlineNote)
            Toggle(settings.incognitoAtStart, settings.incognitoLabel, settings.incognitoAvailable) {
                send(SettingsAction("incognito_at_start", it.toString()))
            }
            Small(settings.incognitoNote)
        }
        settings.proxy?.let { ProxyRelay(it, send) }
        Column(verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_SMALL.dp)) {
            Body(settings.notificationsTitle)
            Toggle(settings.notify, settings.notifyLabel) { send(SettingsAction("notifications", it.toString())) }
            Small(settings.notifyNote)
        }
        Column(verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_SMALL.dp)) {
            Body(settings.about.title)
            Secondary(settings.about.privacy) { send(SettingsAction("privacy")) }
            Secondary(settings.about.licenses) { licenses = true }
        }
    }
}

@Composable
private fun Toggle(on: Boolean, label: String, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
    ) {
        Switch(on, onChange, enabled = enabled)
        Small(label, LocalPalette.current.ink)
    }
}

@Composable
private fun Section(section: SettingsSection, enabled: Boolean, send: (ToRust) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_SMALL.dp)) {
        Body(section.title)
        Small(section.note)
        if (section.menu) {
            ChoiceMenu(section.options, enabled, send)
            return@Column
        }
        section.options.forEach { option ->
            Column(Modifier.fillMaxWidth()) {
                Secondary(option.label, chosen = option.chosen, enabled = enabled) {
                    send(SettingsAction(option.action, option.value))
                }
            }
        }
    }
}
