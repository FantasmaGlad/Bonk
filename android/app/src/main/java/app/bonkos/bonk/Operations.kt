// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

import android.content.Context
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.os.ParcelFileDescriptor
import android.os.StatFs
import java.io.File

internal class Operations(private val context: Context, private val send: (ToRust) -> Unit) {
    private val usb = context.getSystemService(UsbManager::class.java)

    private fun download(address: String, sizeBytes: Long?): File {
        val target = File(context.cacheDir, "image.download")
        val free = StatFs(context.cacheDir.path).availableBytes
        val descriptor =
            ParcelFileDescriptor.open(
                target,
                ParcelFileDescriptor.MODE_READ_WRITE or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE,
            )
        val size = sizeBytes ?: Native.NO_SIGNED_SIZE
        val answer = Protocol.saved(Native.downloadSource(descriptor.detachFd(), address, size, free))
        answer.error?.let { throw BonkFailure(answer.code ?: "E3008", it) }
        return target
    }

    fun runVault(request: VaultRun) {
        try {
            val device =
                usb.drives().firstOrNull { it.deviceName == request.device }
                    ?: throw BonkFailure("E1003", "the drive is no longer connected")
            val iso = request.iso.orEmpty()
            usb.withDrive(device) { fd, raw ->
                Native.vault(
                    fd,
                    raw,
                    request.action,
                    request.diskId,
                    device.deviceName,
                    device.serialNumber.orEmpty(),
                    iso,
                    Bridge.nameOf(iso),
                )
            }
            send(Refresh)
        } catch (error: BonkFailure) {
            send(Failed(error.message.orEmpty(), error.code))
        } catch (error: Exception) {
            send(Failed(error.message ?: error.toString()))
        }
    }

    private fun onDrive(
        deviceName: String?,
        image: String,
        hash: String,
        sizeBytes: Long?,
        act: (device: UsbDevice, fd: Int, raw: ByteArray, source: String) -> Unit,
    ) {
        var downloaded: File? = null
        try {
            val device =
                usb.drives().firstOrNull { it.deviceName == deviceName }
                    ?: throw BonkFailure("E1003", "the drive is no longer connected")
            if (image.startsWith("http") && hash.isEmpty()) throw BonkFailure("E0001", "an address needs a SHA-256 hash")
            val source =
                if (image.startsWith("http")) {
                    download(image, sizeBytes).also { downloaded = it }.path
                } else {
                    image
                }
            usb.withDrive(device) { fd, raw -> act(device, fd, raw, source) }
            send(Refresh)
        } catch (error: BonkFailure) {
            send(Failed(error.message.orEmpty(), error.code))
        } catch (error: Exception) {
            send(Failed(error.message ?: error.toString()))
        } finally {
            downloaded?.delete()
        }
    }

    fun runWrite(request: Write) =
        onDrive(request.device, request.image, request.hash, request.sizeBytes) { device, fd, raw, source ->
            Native.write(
                fd,
                raw,
                request.diskId,
                device.deviceName,
                device.serialNumber.orEmpty(),
                source,
                request.hash,
                request.raw,
                request.mbr,
                request.hybrid,
            )
        }

    fun runBurn(request: Burn) =
        onDrive(request.device, request.image, request.hash, request.sizeBytes) { device, fd, raw, source ->
            Native.burn(
                fd,
                raw,
                request.driveId,
                device.deviceName,
                device.serialNumber.orEmpty(),
                source,
                request.hash,
                Protocol.encodeOptions(request.options),
            )
        }
}
