// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertTrue
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject

class ProtocolTest {
    private val samples: JsonObject =
        Json.parseToJsonElement(
            checkNotNull(javaClass.classLoader?.getResource("protocol.json")) { "protocol.json absent" }.readText(),
        ).jsonObject

    private val plain = BurnOptions(erase = false, test = false, speed = null, copies = 1, verify = true)
    private val chosen = BurnOptions(erase = true, test = false, speed = 8, copies = 3, verify = false)

    @Test
    fun everyRustEffectParsesIntoAType() {
        val effects = samples.getValue("effects")
        val answer = Protocol.answer(JsonObject(mapOf("effects" to effects)).toString())
        assertEquals(
            listOf(
                Enumerate(),
                LoadCatalog,
                PickImage,
                SaveSetting("view.show_all", "true"),
                Relaunch("theme", "dark"),
                Write("usb-S1-001-002", "/dev/bus/usb/001/002", "/x.iso", "", raw = false, mbr = true),
                PickVaultIso,
                ProxyTest,
                OpenLink("https://orbot.app/"),
                VaultRun("add", "usb-S1-001-002", "/dev/bus/usb/001/002", "/proc/self/fd/43"),
                VaultRun("update", "usb-S1-001-002", "/dev/bus/usb/001/002"),
                Enumerate("/dev/bus/usb/001/004"),
                Burn("usb-001-004", "/dev/bus/usb/001/004", "/x.iso", "", plain),
                Enumerate("/dev/bus/usb/001/004"),
                Burn("usb-001-004", "/dev/bus/usb/001/004", "/x.iso", "", chosen),
            ),
            answer.effects,
        )
    }

    @Test
    fun aProxyTestOutcomeWrittenByRustGoesBackAsAMessage() {
        assertEquals(ProxyTested(ms = 120), Protocol.message("""{"type":"proxy_tested","ms":120}"""))
        assertEquals(ProxyTested(error = "closed"), Protocol.message("""{"error":"closed","type":"proxy_tested"}"""))
    }

    @Test
    fun everyMessageIsWrittenAsRustExpects() {
        val sent =
            listOf(
                Disks(
                    listOf(
                        Drive(
                            "/dev/bus/usb/001/002",
                            "Generic UDisk",
                            "S1",
                            32_000_000_000,
                            listOf(PartitionInfo("ESP", 1_048_576), PartitionInfo(null, 2_097_152)),
                        ),
                    ),
                ),
                Burners(
                    listOf(
                        Burner(
                            "/dev/bus/usb/001/004",
                            "",
                            "HL-DT-ST DVDRAM GP65NB60",
                            listOf(9, 10, 17),
                            BurnerDisc(9, "blank"),
                        ),
                    ),
                ),
                Erase(true),
                TestBurn(true),
                Speed("8"),
                Copies("3"),
                Verify(false),
                Tick,
                Clock,
                Select("usb-S1-001-002"),
                ToggleDetails,
                ShowAll(true),
                SettingsAction("open"),
                SettingsAction("close"),
                SettingsAction("language", "fr"),
                SettingsAction("theme", "dark"),
                SettingsAction("offline", "true"),
                ProxyAction("address", "socks5h://192.0.2.1:1080"),
                ProxyAction("user", "user"),
                ProxyAction("password", "pass"),
                ProxyAction("test"),
                ProxyAction("save"),
                ProxyAction("pause"),
                ProxyAction("remove"),
                ProxyAction("confirm_remove"),
                ProxyAction("cancel_remove"),
                ProxyTested(ms = 120),
                ProxyTested(error = "network closed: offline"),
                ToggleMenu,
                CategoryFilter("Servers"),
                CategoryFilter(),
                BaseFilter("Debian"),
                SystemFilter("debian"),
                MenuSearch("kubuntu"),
                ArchFilter("aarch64 (ARM, 64 bits)"),
                ArchFilter(),
                SettingsAction("incognito_at_start", "true"),
                Choose(0),
                ToggleAdvanced,
                ImageInput("/x.iso"),
                HashInput("abc"),
                Raw(true),
                Mbr(false),
                Browse,
                Picked("/proc/self/fd/42", "debian.iso"),
                Picked("/proc/self/fd/42"),
                Start,
                Cancel,
                Dismiss,
                Failed("the drive is no longer connected", "E1003"),
                Failed("unexpected"),
                CatalogFailed("404"),
                Open("bonk://install/debian-13-netinst-x86_64"),
                VaultButton("open"),
                VaultButton("back"),
                VaultButton("close"),
                VaultButton("prepare"),
                VaultButton("confirm"),
                VaultButton("browse"),
                VaultButton("update"),
                VaultButton("cancel"),
                VaultPicked("/proc/self/fd/43"),
                ToggleIncognito,
                OpenTorProject,
                CatalogAction("open"),
                CatalogAction("close"),
                CatalogAction("close_system"),
                CatalogSearch("deb"),
                CatalogSystem("Debian"),
                CatalogWrite("debian-13-netinst-x86_64"),
                CatalogWrite("debian-13-netinst-x86_64", anyway = true),
                CatalogFilter("media", "Clé USB"),
                CatalogFilter("media"),
            )
        val expected = samples.getValue("messages").jsonArray
        assertEquals(expected.size, sent.size, "a Rust message has no Kotlin type, or the reverse")
        sent.zip(expected).forEach { (message, sample) ->
            assertEquals(sample, Json.parseToJsonElement(Protocol.encode(message)), "$message")
        }
    }

    @Test
    fun everyScreenStateShapeParsesIntoAType() {
        val states =
            samples.getValue("states").jsonArray.map {
                Protocol.answer(JsonObject(mapOf("state" to it)).toString()).state
            }
        assertEquals(12, states.size)
        val (idle, draft, running, finished) = states
        val (vaultReady, vaultBusy, catalogGrid, catalogSystem) = states.drop(4)
        assertEquals(null, idle.browse)
        assertEquals("Catalogue", idle.catalogButton)
        val grid = checkNotNull(checkNotNull(catalogGrid.browse).grid)
        assertEquals(listOf("Debian"), grid.cards.map { it.name })
        assertEquals(listOf("uses", "base", "desktop", "media", "support"), grid.filters.map { it.kind })
        val page = checkNotNull(checkNotNull(catalogSystem.browse).system)
        assertEquals(listOf("debian-13-netinst-x86_64", null), page.variants.map { it.id })
        assertEquals(null, idle.panel)
        assertTrue("debian-13-netinst-x86_64" in checkNotNull(idle.notice))
        assertEquals(null, draft.notice)
        assertTrue(states.all { it.lang in setOf("fr", "en") })
        assertEquals(emptyList(), idle.disks)
        assertEquals(IncognitoView(false, false, "Incognito : aucun Tor en marche. Lancez Orbot.", "orbot.app"), idle.incognito)
        assertTrue(checkNotNull(draft.incognito).on)

        val panel = assertIs<DraftPanel>(draft.panel)
        assertTrue(draft.disks.single().selected)
        assertTrue(panel.enabled)
        assertTrue(panel.menu.ready && panel.menu.open)
        assertEquals(listOf(0, null), panel.menu.rows.map { it.index })
        assertEquals(null, panel.menu.category)

        assertTrue(running.running)
        assertEquals(null, checkNotNull(draft.incognito).note)
        val locked = checkNotNull(running.incognito)
        assertTrue(!locked.available && !locked.note.isNullOrEmpty())
        val writing = assertIs<RunningPanel>(running.panel)
        assertEquals(0.25f, writing.fraction)
        assertTrue(writing.cancelEnabled)
        assertEquals(listOf("Image : x.iso", "Disque : UDisk, 32,0 Go"), listOf(writing.image, writing.target))

        val report = assertIs<FinishedPanel>(finished.panel).report
        assertEquals("Le disque est incomplet et ne démarrera pas. Réécrivez-le en entier avant de l'utiliser.", report.state)
        assertTrue("E2002" in report.details.single())
        assertTrue(panel.vaultButton.isNotEmpty())

        val ready = checkNotNull(vaultReady.vault)
        assertEquals(listOf("debian-live.iso"), ready.images.map { it.name })
        assertEquals(listOf("browse", "update", "close"), ready.buttons.map { it.action })
        assertTrue(!ready.busy && !vaultReady.running)
        assertEquals(vaultReady.disks.single().id, ready.diskId)
        assertEquals(null, vaultReady.panel)
        assertTrue(!ready.stands && ready.buttons.all { it.enabled })
        val busy = checkNotNull(vaultBusy.vault)
        assertTrue(busy.busy && busy.stands && vaultBusy.running)
        assertEquals(0.25f, busy.fraction)
        assertEquals(listOf("cancel"), busy.buttons.map { it.action })

        val settings = checkNotNull(states[8].settings)
        val (languages, themes) = settings.sections
        assertTrue(languages.menu && !themes.menu)
        assertEquals(listOf("auto", "en", "fr"), languages.options.map { it.value })
        assertEquals("Langue du système (Français)", languages.options.single { it.chosen }.label)
        val proxy = checkNotNull(settings.proxy)
        assertEquals("socks5h://192.0.2.1:1080", proxy.address)
        assertEquals(listOf("test", "save"), proxy.buttons.map { it.action })
        assertTrue(proxy.editable && proxy.buttons.all { it.enabled })
        assertTrue(checkNotNull(proxy.notice).startsWith("socks5://"))

        val burning = states[9]
        val burners = checkNotNull(burning.burners)
        assertEquals("usb-001-004", burners.cards.single().id)
        assertTrue(burners.cards.single().selected)
        val burn = assertIs<BurnDraftPanel>(burning.panel)
        assertTrue(burn.enabled && !burn.erase)
        assertEquals(null, idle.burners)
        assertEquals(1, burn.warnings.size)
        assertEquals(null, burn.options)
    }

    @Test
    fun whatIsHeldSaysWhyAndItsButtonIsInactive() {
        val (draft, vault, burn) =
            samples.getValue("held").jsonArray.map {
                Protocol.answer(JsonObject(mapOf("state" to it)).toString()).state
            }
        val reason = "Une image se télécharge : l'écriture attend sa fin."
        val panel = assertIs<DraftPanel>(draft.panel)
        assertEquals(reason, panel.refusal)
        assertTrue(!panel.enabled && !panel.vaultEnabled)
        val asked = checkNotNull(vault.vault)
        assertTrue(checkNotNull(asked.warning).startsWith("Toutes les données de ce disque"))
        assertEquals(reason, asked.note)
        assertEquals(listOf(false, true), asked.buttons.map { it.enabled })
        assertEquals("Effacer et préparer (dans 3 s)", asked.buttons.first().label)
        val burning = assertIs<BurnDraftPanel>(burn.panel)
        assertEquals("La vitesse est un nombre entier, 4 pour 4x.", burning.refusal)
        assertTrue(!burning.enabled)
    }

    @Test
    fun theOptionsOfABurnAndTheDiscAwaitedParseIntoTypes() {
        val (options, awaiting) =
            samples.getValue("states").jsonArray.takeLast(2).map {
                checkNotNull(Protocol.answer(JsonObject(mapOf("state" to it)).toString()).state.panel)
            }
        val draft = assertIs<BurnDraftPanel>(options)
        assertTrue(draft.advanced && draft.erase && draft.enabled)
        assertEquals(4, draft.warnings.size)
        val shown = checkNotNull(draft.options)
        assertEquals(listOf("8", "3"), listOf(shown.speed, shown.copies))
        assertTrue(!shown.test && !shown.verify)
        assertTrue(shown.verifyLabel.startsWith("Relire le disque"))
        val waiting = assertIs<RunningPanel>(awaiting)
        assertEquals("Disque 2 sur 3", waiting.disc)
        assertEquals("Insérez le disque vierge suivant...", waiting.line)
        assertTrue(waiting.awaitsDisc)
    }

    @Test
    fun theOptionsReachTheNativeLibraryAsRustWroteThem() {
        val written =
            samples.getValue("effects").jsonArray.map { it.jsonObject }.mapNotNull { it["options"] }
        val sent = listOf(plain, chosen).map { Json.parseToJsonElement(Protocol.encodeOptions(it)) }
        assertEquals(written, sent)
    }

    @Test
    fun aCatalogDownloadCarriesItsSignedSize() {
        val effect = """{"do":"download_image","url":"https://d/x.iso","sha256":"ab","size_bytes":3000000000,"name":"x.iso"}"""
        val answer = Protocol.answer("""{"effects":[$effect]}""")
        assertEquals(listOf(DownloadImage("https://d/x.iso", "ab", "x.iso", sizeBytes = 3_000_000_000)), answer.effects)
    }

    @Test
    fun aTaskReachesTheServiceWithoutLoss() {
        val write =
            Write(
                "usb-S1-001-002",
                "/dev/bus/usb/001/002",
                "https://x/y.iso",
                "ab",
                raw = true,
                mbr = false,
                sizeBytes = 3_000_000_000,
            )
        assertEquals(write, Protocol.decodeTask(Protocol.encodeTask(write)))
        val vault = VaultRun("add", "usb-S1-001-002", "/dev/bus/usb/001/002", iso = "/proc/self/fd/43")
        assertEquals(vault, Protocol.decodeTask(Protocol.encodeTask(vault)))
        val download = DownloadImage("https://d/x.iso", "ab", "x.iso", sizeBytes = 3_000_000_000)
        assertEquals(download, Protocol.decodeTask(Protocol.encodeTask(download)))
        val burn = Burn("usb-001-004", "/dev/bus/usb/001/004", "https://x/y.iso", "ab", chosen, sizeBytes = 700_000_000)
        assertEquals(burn, Protocol.decodeTask(Protocol.encodeTask(burn)))
    }

    @Test
    fun aFailedProbeResponseParses() {
        assertEquals("claimInterface refused", Protocol.probe("""{"error":"claimInterface refused"}""").error)
        assertEquals(emptyList(), Protocol.probe("{}").partitions)
    }

    @Test
    fun aBurnerProbeResponseParses() {
        val probe =
            Protocol.probe(
                """{"optical":true,"model":"HL-DT-ST DVDRAM GP65NB60","records":[9,10,17],""" +
                    """"disc":{"profile":9,"state":"blank","size_bytes":null}}""",
            )
        assertTrue(probe.optical)
        assertEquals(listOf(9, 10, 17), probe.records)
        assertEquals(BurnerDisc(9, "blank"), probe.disc)
        assertTrue(!Protocol.probe("{}").optical)
    }
}
