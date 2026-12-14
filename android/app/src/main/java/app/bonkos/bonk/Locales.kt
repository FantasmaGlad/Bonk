package app.bonkos.bonk

import android.content.Context
import android.content.res.Configuration
import java.util.Locale

fun Context.inLanguage(tag: String): Context =
    createConfigurationContext(Configuration(resources.configuration).apply { setLocale(Locale.forLanguageTag(tag)) })
