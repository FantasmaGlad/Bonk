// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import android.content.res.AssetManager
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private const val NOTICES = "THIRD-PARTY-NOTICES.txt"

private fun paragraphs(assets: AssetManager): List<String> =
    assets.open(NOTICES).bufferedReader().use { it.readText() }.trim().split(Regex("\\n\\s*\\n"))

@Composable
internal fun LicensesPage(title: String, back: String, close: () -> Unit) {
    val assets = LocalContext.current.assets
    val paragraphs by produceState(emptyList<String>()) { value = withContext(Dispatchers.IO) { paragraphs(assets) } }
    BackHandler(onBack = close)
    Column(
        Modifier.safeDrawingPadding().padding(Tokens.SPACE_PAGE.dp),
        verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_LARGE.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp),
        ) {
            Text(title, fontSize = Tokens.TEXT_TITLE.sp, modifier = Modifier.weight(1f))
            Secondary(back, onClick = close)
        }
        LazyColumn(verticalArrangement = Arrangement.spacedBy(Tokens.SPACE_MEDIUM.dp)) {
            items(paragraphs) { Small(it, LocalPalette.current.ink) }
        }
    }
}
