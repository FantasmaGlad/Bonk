// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

package app.bonkos.bonk

object Native {
    init {
        System.loadLibrary("bonk_android")
    }

    external fun dispatch(message: String): String

    external fun start(
        lang: String,
        theme: String,
        systemFrench: Boolean,
        showAll: Boolean,
        offline: Boolean,
        incognito: Boolean,
        notify: Boolean,
        files: String,
    )

    external fun testProxy(): String

    external fun notice(job: String): String

    external fun syncCatalog(directory: String): String

    external fun missingIcons(directory: String): String

    external fun fetchIcon(directory: String, sha256: String): String

    const val NO_SIGNED_SIZE = -1L

    external fun downloadImage(fd: Int, url: String, sha256: String, sizeBytes: Long, free: Long): String

    external fun downloadSource(fd: Int, url: String, sizeBytes: Long, free: Long): String

    external fun write(
        fd: Int,
        descriptors: ByteArray,
        diskId: String,
        device: String,
        serial: String,
        source: String,
        sha256: String,
        raw: Boolean,
        mbr: Boolean,
        hybrid: Boolean,
    )

    external fun burn(
        fd: Int,
        descriptors: ByteArray,
        driveId: String,
        device: String,
        serial: String,
        source: String,
        sha256: String,
        options: String,
    )

    external fun vault(
        fd: Int,
        descriptors: ByteArray,
        action: String,
        diskId: String,
        device: String,
        serial: String,
        iso: String,
        name: String,
    )

    external fun probe(fd: Int, descriptors: ByteArray): String

    external fun readHash(fd: Int, descriptors: ByteArray, offset: Long, length: Int): String

    external fun writeBench(fd: Int, descriptors: ByteArray): String
}
