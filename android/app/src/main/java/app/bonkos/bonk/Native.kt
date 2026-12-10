package app.bonkos.bonk

object Native {
    init {
        System.loadLibrary("bonk_android")
    }

    external fun dispatch(message: String): String

    /**
     * Choices kept in the preferences (`auto`, `en`, `fr`; `auto`, `light`, `dark`), the system language, and the
     * app's private folder, where Rust keeps the proxy setting.
     */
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

    /** Blocks: reaches the catalog server through the proxy the screen asked to test. */
    external fun testProxy(): String

    /** The running write or download as its notification says it, `{title, body, percent, last}`, or `null`. */
    external fun notice(): String

    /** Blocks: fetches and checks the signed catalog, or falls back to the last verified copy. */
    external fun syncCatalog(directory: String): String

    /** The signed hashes of the logos of the loaded catalog still missing from `directory`. */
    external fun missingIcons(directory: String): String

    /** Blocks: kept only if the bytes match the signed hash. */
    external fun fetchIcon(directory: String, sha256: String): String

    /** `sizeBytes` of an address the signed catalog does not serve: the download has no cap. */
    const val NO_SIGNED_SIZE = -1L

    /**
     * Blocks: downloads into `fd`, detached and owned by Rust from then on, stops past `sizeBytes` and checks the
     * signed hash.
     */
    external fun downloadImage(fd: Int, url: String, sha256: String, sizeBytes: Long, free: Long): String

    /**
     * Blocks: downloads into `fd`, detached and owned by Rust from then on, stops past `sizeBytes`; the write checks
     * the hash.
     */
    external fun downloadSource(fd: Int, url: String, sizeBytes: Long, free: Long): String

    /** Blocks: Rust refuses if `device` and `serial` are not the chosen disk's. */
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

    /** Blocks: `iso` and `name` for `add`; Rust fetches GRUB for `init` and `update`. */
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
