// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
sealed interface Effect

@Serializable @SerialName("enumerate")
data class Enumerate(val burner: String? = null) : Effect

@Serializable @SerialName("catalog")
data object LoadCatalog : Effect

@Serializable @SerialName("pick")
data object PickImage : Effect

@Serializable @SerialName("proxy_test")
data object ProxyTest : Effect

@Serializable @SerialName("save_setting")
data class SaveSetting(val key: String, val value: String) : Effect

@Serializable @SerialName("relaunch")
data class Relaunch(val key: String, val value: String) : Effect

@Serializable @SerialName("write")
data class Write(
    @SerialName("disk_id") val diskId: String,
    val device: String?,
    val image: String,
    val hash: String,
    val raw: Boolean,
    val mbr: Boolean,
    val hybrid: Boolean = false,
    @SerialName("size_bytes") val sizeBytes: Long? = null,
) : Effect

@Serializable @SerialName("burn")
data class Burn(
    @SerialName("drive_id") val driveId: String,
    val device: String?,
    val image: String,
    val hash: String,
    val options: BurnOptions,
    @SerialName("size_bytes") val sizeBytes: Long? = null,
) : Effect

@Serializable
data class BurnOptions(
    val erase: Boolean,
    val test: Boolean,
    val speed: Int?,
    val copies: Int,
    val verify: Boolean,
)

@Serializable @SerialName("download_image")
data class DownloadImage(
    val url: String,
    val sha256: String,
    val name: String,
    @SerialName("size_bytes") val sizeBytes: Long? = null,
) : Effect

@Serializable @SerialName("open_link")
data class OpenLink(val url: String) : Effect

@Serializable @SerialName("vault_pick")
data object PickVaultIso : Effect

@Serializable @SerialName("vault")
data class VaultRun(
    val action: String,
    @SerialName("disk_id") val diskId: String,
    val device: String?,
    val iso: String? = null,
) : Effect
