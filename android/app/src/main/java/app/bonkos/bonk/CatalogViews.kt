// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class BrowseView(
    val title: String,
    val back: String,
    val waiting: String? = null,
    val notice: String? = null,
    val grid: BrowseGrid? = null,
    val system: SystemView? = null,
)

@Serializable
data class BrowseGrid(
    val search: String,
    @SerialName("search_hint") val searchHint: String,
    val filters: List<FilterView>,
    val cards: List<CardView>,
    val none: String,
)

@Serializable
data class FilterView(val kind: String, val all: String, val options: List<String>, val chosen: String? = null)

@Serializable
data class CardView(val name: String, val count: String, val icon: String? = null)

@Serializable
data class SystemView(
    val name: String,
    val icon: String? = null,
    val affiliation: String? = null,
    val back: String,
    val write: String,
    val download: String,
    val anyway: String,
    val busy: Boolean = false,
    val refusal: String? = null,
    val downloading: DownloadPanel? = null,
    val variants: List<VariantView>,
)

@Serializable
data class DownloadPanel(
    val title: String,
    val line: String,
    val fraction: Float? = null,
    val button: String,
    val action: String,
    val enabled: Boolean,
)

@Serializable
data class VariantView(
    val title: String,
    val facts: String,
    val id: String? = null,
    val download: String? = null,
    val anyway: String? = null,
    val note: String? = null,
)
