// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class NoNetworkTest {
    private val forbidden =
        Regex("""java\.net\.|javax\.net\.|okhttp|android\.net\.http|openConnection|HttpURLConnection|Socket\(""")

    @Test
    fun kotlinSourcesOpenNoConnection() {
        val sources = File("src/main").walkTopDown().filter { it.extension in setOf("kt", "java") }.toList()
        assertTrue(sources.isNotEmpty(), "no source found under ${File("src/main").absolutePath}")
        val found =
            sources.flatMap { file ->
                file.readLines().mapIndexedNotNull { index, line ->
                    "${file.path}:${index + 1}: $line".takeIf { forbidden.containsMatchIn(line) }
                }
            }
        assertEquals(emptyList(), found)
    }
}
