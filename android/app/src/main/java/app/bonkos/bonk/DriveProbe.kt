// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.os.SystemClock
import android.util.Log
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

private const val RETRY_MS = 10_000L
private const val DISC_MS = 5_000L

private fun UsbDevice.shownName() = "${manufacturerName.orEmpty()} ${productName.orEmpty()}".trim()
private const val TAG = "Bonk"

internal class DriveProbe(
    private val usb: UsbManager,
    private val send: (ToRust) -> Unit,
    private val driveError: (String, String?) -> Unit,
) {
    private val probes = HashMap<String, Probe>()
    private val failedAt = HashMap<String, Long>()
    private var discReadAt = 0L
    private val enumerating = AtomicBoolean(false)

    private fun read(device: UsbDevice): Probe {
        val answer = Protocol.probe(usb.withDrive(device) { fd, raw -> Native.probe(fd, raw) })
        check(answer.error == null) { answer.error.orEmpty() }
        return answer
    }

    private fun withItsDisc(device: UsbDevice, known: Probe): Probe {
        if (SystemClock.elapsedRealtime() - discReadAt < DISC_MS) return known
        return runCatching { read(device) }
            .also { discReadAt = SystemClock.elapsedRealtime() }
            .onSuccess { probes[device.deviceName] = it }
            .onFailure { Log.w(TAG, "${device.deviceName}: $it") }
            .getOrDefault(known)
    }

    private fun probe(device: UsbDevice): Probe? {
        if (Bridge.written.remove(device.deviceName)) probes.remove(device.deviceName)
        probes[device.deviceName]?.let { return it }
        val failed = failedAt[device.deviceName]
        if (failed != null && System.currentTimeMillis() - failed < RETRY_MS) return null
        return runCatching { read(device) }.onSuccess {
            probes[device.deviceName] = it
            failedAt.remove(device.deviceName)
            driveError(device.deviceName, null)
        }.onFailure {
            Log.w(TAG, "${device.deviceName}: $it")
            failedAt[device.deviceName] = System.currentTimeMillis()
            driveError(device.deviceName, it.message ?: it.toString())
        }.getOrNull()
    }

    fun enumerate(burner: String?) {
        if (!enumerating.compareAndSet(false, true)) return
        thread {
            try {
                val drives = usb.drives()
                val probed =
                    drives.filter(usb::hasPermission).mapNotNull { device ->
                        val found = probe(device) ?: return@mapNotNull null
                        device to if (device.deviceName == burner) withItsDisc(device, found) else found
                    }
                val disks =
                    probed.filterNot { (_, found) -> found.optical }.map { (device, found) ->
                        Drive(
                            device = device.deviceName,
                            model = device.shownName(),
                            serial = device.serialNumber.orEmpty(),
                            sizeBytes = found.sizeBytes,
                            partitions = found.partitions,
                        )
                    }
                val burners =
                    probed.filter { (_, found) -> found.optical }.map { (device, found) ->
                        Burner(
                            device = device.deviceName,
                            serial = device.serialNumber.orEmpty(),
                            model = found.model ?: device.shownName(),
                            records = found.records,
                            disc = found.disc,
                        )
                    }
                val present = drives.map { it.deviceName }.toSet()
                probes.keys.retainAll(present)
                failedAt.keys.retainAll(present)
                send(Disks(disks))
                send(Burners(burners))
            } finally {
                enumerating.set(false)
            }
        }
    }
}
