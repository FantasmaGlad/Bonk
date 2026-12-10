package app.bonkos.bonk

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.ParcelFileDescriptor
import android.os.StatFs
import android.provider.MediaStore
import androidx.annotation.RequiresApi
import java.io.File
import java.io.IOException

/**
 * A catalog image saved for the user, never written: in Downloads from Android 10, before that in the app's
 * own download folder, which needs no storage permission.
 */
class ImageDownload(private val context: Context, private val send: (ToRust) -> Unit) {
    /** Blocks; the download service runs it. Rust downloads and checks; the app only provides the file. */
    fun run(request: DownloadImage) {
        val target = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) Shared(request.name) else Private(request.name)
        val answer =
            runCatching {
                val free = target.free()
                val size = request.sizeBytes ?: Native.NO_SIGNED_SIZE
                Protocol.saved(Native.downloadImage(target.descriptor().detachFd(), request.url, request.sha256, size, free))
            }.getOrElse { Saved(error = it.message ?: it.toString(), code = "E3009") }
        if (answer.error != null) {
            target.discard()
            send(Failed(answer.error, answer.code))
        } else {
            send(Downloaded(target.publish(), answer.bytes))
        }
    }

    private interface Target {
        fun free(): Long

        /** Opened for reading and writing: Rust resumes from its length and hashes it once complete. */
        fun descriptor(): ParcelFileDescriptor

        fun discard()

        fun publish(): String
    }

    /** Hidden from other apps until complete, so a half image is never offered. */
    @RequiresApi(Build.VERSION_CODES.Q)
    private inner class Shared(private val name: String) : Target {
        private val resolver = context.contentResolver
        private var uri: Uri? = null

        override fun free(): Long = StatFs((context.getExternalFilesDir(null) ?: context.filesDir).path).availableBytes

        override fun descriptor(): ParcelFileDescriptor {
            val values =
                ContentValues().apply {
                    put(MediaStore.Downloads.DISPLAY_NAME, name)
                    put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
                    put(MediaStore.Downloads.IS_PENDING, 1)
                }
            val created =
                resolver.insert(MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY), values)
                    ?: throw IOException("Downloads refused the file")
            uri = created
            return resolver.openFileDescriptor(created, "rw") ?: throw IOException("Downloads gave no file")
        }

        override fun discard() {
            uri?.let { resolver.delete(it, null, null) }
        }

        override fun publish(): String {
            val created = uri ?: return name
            resolver.update(created, ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }, null, null)
            // The system renames a second copy: the name it kept is the one to show.
            val shown =
                resolver.query(created, arrayOf(MediaStore.Downloads.DISPLAY_NAME), null, null, null)?.use { row ->
                    if (row.moveToFirst()) row.getString(0) else null
                }
            return "${Environment.DIRECTORY_DOWNLOADS}/${shown ?: name}"
        }
    }

    private inner class Private(private val name: String) : Target {
        private val file = File(context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir, name)

        override fun free(): Long = StatFs(file.parentFile?.path ?: context.filesDir.path).availableBytes

        override fun descriptor(): ParcelFileDescriptor =
            ParcelFileDescriptor.open(
                file,
                ParcelFileDescriptor.MODE_READ_WRITE or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE,
            )

        override fun discard() {
            file.delete()
        }

        override fun publish(): String = file.path
    }
}
