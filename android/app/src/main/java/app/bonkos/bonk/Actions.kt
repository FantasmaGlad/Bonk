// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import android.content.Context
import android.hardware.usb.UsbManager
import kotlin.concurrent.thread

class Actions(
    private val context: Context,
    send: (ToRust) -> Unit,
    driveError: (String, String?) -> Unit,
) {
    private val drives = DriveProbe(context.getSystemService(UsbManager::class.java), send, driveError)
    private val catalogs = CatalogSync(context, send)
    private val operations = Operations(context, send)

    fun enumerate(burner: String? = null) = drives.enumerate(burner)

    fun catalog() = catalogs.catalog()

    fun write(request: Write) {
        WriteService.start(context, request)
    }

    fun burn(request: Burn) {
        WriteService.start(context, request)
    }

    fun vault(request: VaultRun) {
        if (request.action == "list") {
            thread { operations.runVault(request) }
        } else {
            WriteService.start(context, request)
        }
    }
}
