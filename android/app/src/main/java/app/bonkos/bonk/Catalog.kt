// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private const val CARD_MIN_DP = 150
private const val CARD_LOGO_DP = 48
private const val PAGE_LOGO_DP = 64

@Composable
internal fun CatalogPage(view: BrowseView, send: (ToRust) -> Unit) {
    val system = view.system
    BackHandler { send(CatalogAction(if (system != null) "close_system" else "close")) }
    Column(
        Modifier.safeDrawingPadding().padding(Tokens.SPACE_PAGE.dp),
        verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_LARGE.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
        ) {
            Text(view.title, fontSize = Tokens.TEXT_TITLE.sp, modifier = Modifier.weight(1f))
            Secondary(view.back) { send(CatalogAction("close")) }
        }
        view.notice?.let { Small(it) }
        val grid = view.grid
        when {
            system != null -> SystemPage(system, send)
            grid != null -> Grid(grid, send)
            else -> Small(view.waiting.orEmpty())
        }
    }
}

@Composable
private fun Grid(grid: BrowseGrid, send: (ToRust) -> Unit) {
    LazyVerticalGrid(
        columns = GridCells.Adaptive(CARD_MIN_DP.dp),
        horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
        verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
    ) {
        item(span = { GridItemSpan(maxLineSpan) }) { Tools(grid, send) }
        if (grid.cards.isEmpty()) item(span = { GridItemSpan(maxLineSpan) }) { Small(grid.none) }
        items(grid.cards, key = { it.name }) { card -> Card(card, send) }
    }
}

@Composable
private fun Tools(grid: BrowseGrid, send: (ToRust) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp)) {
        TextInput(grid.search, { send(CatalogSearch(it)) }, Modifier.fillMaxWidth(), placeholder = grid.searchHint)
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
            verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
        ) {
            grid.filters.forEach { filter ->
                Picker(filter.chosen.orEmpty(), filter.options, filter.all, { CatalogFilter(filter.kind, it) }, send)
            }
        }
    }
}

@Composable
private fun Card(card: CardView, send: (ToRust) -> Unit) {
    Boxed(Modifier.heightIn(min = TOUCH_DP.dp).clickable { send(CatalogSystem(card.name)) }) {
        Logo(card.icon, CARD_LOGO_DP)
        OneLine(card.name)
        Small(card.count)
    }
}

@Composable
private fun SystemPage(system: SystemView, send: (ToRust) -> Unit) {
    LazyColumn(verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp)) {
        item { Secondary(system.back) { send(CatalogAction("close_system")) } }
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Logo(system.icon, PAGE_LOGO_DP)
                Text(system.name, fontSize = Tokens.TEXT_TITLE.sp, modifier = Modifier.padding(start = Tokens.SPACE_LARGE.dp))
            }
        }
        system.affiliation?.let { note -> item { Small(note) } }
        system.downloading?.let { panel -> item { Downloading(panel, send) } }
        system.refusal?.let { reason -> item { Small(reason) } }
        items(system.variants) { variant -> Variant(variant, system, send) }
    }
}

@Composable
private fun Downloading(panel: DownloadPanel, send: (ToRust) -> Unit) {
    Boxed {
        Body(panel.title)
        Small(panel.line, LocalPalette.current.ink)
        val fraction = panel.fraction
        if (fraction != null) {
            LinearProgressIndicator(
                progress = { fraction },
                modifier = Modifier.fillMaxWidth(),
                color = Color(LocalPalette.current.ink),
            )
        } else if (panel.action == "cancel") {
            LinearProgressIndicator(modifier = Modifier.fillMaxWidth(), color = Color(LocalPalette.current.ink))
        }
        Primary(panel.button, enabled = panel.enabled) { send(CatalogDownload(panel.action)) }
    }
}

@Composable
private fun Variant(variant: VariantView, system: SystemView, send: (ToRust) -> Unit) {
    Boxed {
        Body(variant.title)
        if (variant.facts.isNotEmpty()) Small(variant.facts)
        val id = variant.id
        if (id != null) {
            Row(horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp)) {
                Secondary(system.download, Modifier.weight(1f), enabled = !system.busy) { send(CatalogDownload("start", id)) }
                Primary(system.write, Modifier.weight(1f)) { send(CatalogWrite(id)) }
            }
            return@Boxed
        }
        Small(variant.note.orEmpty())
        Row(horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp)) {
            variant.download?.let { download ->
                Secondary(system.download, Modifier.weight(1f), enabled = !system.busy) { send(CatalogDownload("start", download)) }
            }
            variant.anyway?.let { anyway ->
                Secondary(system.anyway, Modifier.weight(1f)) { send(CatalogWrite(anyway, anyway = true)) }
            }
        }
    }
}

@Composable
private fun Logo(path: String?, side: Int) {
    val bitmap by produceState<ImageBitmap?>(null, path) {
        value = path?.let { withContext(Dispatchers.IO) { BitmapFactory.decodeFile(it)?.asImageBitmap() } }
    }
    Box(Modifier.size(side.dp)) {
        bitmap?.let { Image(it, contentDescription = null, modifier = Modifier.size(side.dp)) }
    }
}
