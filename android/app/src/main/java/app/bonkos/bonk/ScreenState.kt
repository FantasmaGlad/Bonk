// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator

@Serializable
data class Answer(val state: ScreenState = ScreenState(), val effects: List<Effect> = emptyList())

@Serializable
data class ScreenState(
    @SerialName("settings_button") val settingsButton: String = "",
    val settings: SettingsView? = null,
    val incognito: IncognitoView? = null,
    @SerialName("catalog_button") val catalogButton: String? = null,
    val browse: BrowseView? = null,
    val lang: String = "en",
    val status: String = "",
    val notice: String? = null,
    val empty: String = "",
    val disks: List<DiskView> = emptyList(),
    val burners: BurnersView? = null,
    val panel: Panel? = null,
    val vault: VaultView? = null,
    val running: Boolean = false,
)

@Serializable
data class IncognitoView(
    val available: Boolean,
    val on: Boolean,
    val label: String,
    val link: String,
    val note: String? = null,
)

@Serializable
data class VaultView(
    @SerialName("disk_id") val diskId: String,
    val stands: Boolean,
    val title: String,
    val busy: Boolean,
    val lines: List<String>,
    val warning: String? = null,
    val note: String? = null,
    val fraction: Float? = null,
    val images: List<VaultImage>,
    val buttons: List<VaultAction>,
)

@Serializable
data class VaultImage(val name: String, val size: String)

@Serializable
data class VaultAction(val label: String, val action: String, val primary: Boolean, val enabled: Boolean)

@Serializable
data class SettingsView(
    val title: String,
    val back: String,
    val enabled: Boolean,
    val sections: List<SettingsSection>,
    @SerialName("disks_title") val disksTitle: String,
    @SerialName("show_all") val showAll: Boolean,
    @SerialName("show_all_label") val showAllLabel: String,
    @SerialName("network_title") val networkTitle: String = "",
    val offline: Boolean = false,
    @SerialName("offline_label") val offlineLabel: String = "",
    @SerialName("offline_note") val offlineNote: String = "",
    @SerialName("incognito_at_start") val incognitoAtStart: Boolean = false,
    @SerialName("incognito_available") val incognitoAvailable: Boolean = false,
    @SerialName("incognito_label") val incognitoLabel: String = "",
    @SerialName("incognito_note") val incognitoNote: String = "",
    val proxy: ProxyView? = null,
    @SerialName("notifications_title") val notificationsTitle: String = "",
    val notify: Boolean = true,
    @SerialName("notify_label") val notifyLabel: String = "",
    @SerialName("notify_note") val notifyNote: String = "",
    val about: AboutView,
)

@Serializable
data class AboutView(
    val title: String,
    val privacy: String,
    val licenses: String,
    @SerialName("licenses_title") val licensesTitle: String,
)

@Serializable
data class ProxyView(
    val title: String,
    val description: String,
    @SerialName("in_use") val inUse: String,
    val address: String,
    val user: String,
    val password: String,
    @SerialName("address_hint") val addressHint: String,
    @SerialName("user_hint") val userHint: String,
    @SerialName("password_hint") val passwordHint: String,
    val editable: Boolean,
    val buttons: List<ProxyButton>,
    val notice: String? = null,
    val status: String? = null,
)

@Serializable
data class ProxyButton(val label: String, val action: String, val enabled: Boolean)

@Serializable
data class SettingsSection(val title: String, val note: String, val menu: Boolean, val options: List<SettingsOption>)

@Serializable
data class SettingsOption(val label: String, val action: String, val value: String, val chosen: Boolean)

@Serializable
data class DiskView(
    val id: String,
    val device: String,
    val model: String,
    val facts: String,
    val badge: String,
    val state: String,
    val selected: Boolean,
    val details: List<String> = emptyList(),
    @SerialName("details_button") val detailsButton: String? = null,
)

@Serializable
data class BurnersView(val heading: String, val cards: List<DiskView>)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("kind")
sealed interface Panel

@Serializable @SerialName("draft")
data class DraftPanel(
    val title: String,
    val summary: String? = null,
    @SerialName("image_line") val imageLine: String = "",
    @SerialName("boot_line") val bootLine: String? = null,
    val warning: String,
    val anyway: String? = null,
    val menu: MenuView,
    val advanced: Boolean,
    @SerialName("advanced_button") val advancedButton: String,
    val image: String,
    @SerialName("image_hint") val imageHint: String,
    val pick: String,
    val hash: String,
    @SerialName("hash_hint") val hashHint: String,
    val raw: Boolean,
    @SerialName("raw_label") val rawLabel: String,
    val mbr: Boolean,
    @SerialName("mbr_label") val mbrLabel: String,
    val button: String,
    val enabled: Boolean,
    val refusal: String? = null,
    @SerialName("vault_button") val vaultButton: String,
    @SerialName("vault_enabled") val vaultEnabled: Boolean,
) : Panel

@Serializable @SerialName("burn_draft")
data class BurnDraftPanel(
    val title: String,
    @SerialName("image_line") val imageLine: String,
    @SerialName("drive_line") val driveLine: String,
    @SerialName("disc_line") val discLine: String,
    val warnings: List<String>,
    val menu: MenuView,
    val advanced: Boolean,
    @SerialName("advanced_button") val advancedButton: String,
    val pick: String,
    val hash: String,
    @SerialName("hash_hint") val hashHint: String,
    val erase: Boolean,
    @SerialName("erase_label") val eraseLabel: String,
    val options: BurnOptionsView? = null,
    val button: String,
    val enabled: Boolean,
    val refusal: String? = null,
) : Panel

@Serializable
data class BurnOptionsView(
    val test: Boolean,
    @SerialName("test_label") val testLabel: String,
    val speed: String,
    @SerialName("speed_label") val speedLabel: String,
    @SerialName("speed_hint") val speedHint: String,
    val copies: String,
    @SerialName("copies_label") val copiesLabel: String,
    @SerialName("copies_hint") val copiesHint: String,
    val verify: Boolean,
    @SerialName("verify_label") val verifyLabel: String,
)

@Serializable @SerialName("running")
data class RunningPanel(
    val image: String = "",
    val target: String = "",
    val note: String,
    val disc: String? = null,
    val line: String,
    @SerialName("awaits_disc") val awaitsDisc: Boolean = false,
    val fraction: Float? = null,
    val cancel: String,
    @SerialName("cancel_enabled") val cancelEnabled: Boolean,
) : Panel

@Serializable @SerialName("finished")
data class FinishedPanel(val report: ReportView, val close: String) : Panel

@Serializable
data class ReportView(
    val title: String,
    val state: String? = null,
    val next: String? = null,
    val details: List<String>,
)

@Serializable
data class MenuView(
    val ready: Boolean,
    val line: String = "",
    val open: Boolean = false,
    val button: String = "",
    @SerialName("all_categories") val allCategories: String = "",
    @SerialName("all_bases") val allBases: String = "",
    @SerialName("all_systems") val allSystems: String = "",
    val category: String? = null,
    val base: String? = null,
    val system: String? = null,
    val categories: List<String> = emptyList(),
    val bases: List<String> = emptyList(),
    val systems: List<String> = emptyList(),
    val search: String = "",
    @SerialName("search_hint") val searchHint: String = "",
    @SerialName("all_arches") val allArches: String = "",
    val arch: String? = null,
    val arches: List<String> = emptyList(),
    val rows: List<MenuRow> = emptyList(),
)

@Serializable
data class MenuRow(val title: String, val note: String? = null, val index: Int? = null)
