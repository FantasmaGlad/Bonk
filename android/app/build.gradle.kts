// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

import groovy.json.JsonSlurper
import java.awt.Color
import java.awt.RenderingHints
import java.awt.image.BufferedImage
import java.util.zip.ZipFile
import javax.imageio.ImageIO

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
}

val jniOutput = layout.buildDirectory.dir("native/jniLibs")
val tokensOutput = layout.buildDirectory.dir("generated/tokens")
val iconsOutput = layout.buildDirectory.dir("generated/icons")
val noticesOutput = layout.buildDirectory.dir("generated/notices")
val benchSerial = providers.gradleProperty("benchSerial").getOrElse("")

val workspaceVersion =
    Regex("""(?m)^version = "(\d+)\.(\d+)\.(\d+)"""")
        .find(rootProject.file("../Cargo.toml").readText())!!
        .groupValues
        .drop(1)
        .map(String::toInt)
val singlePackage = providers.gradleProperty("singlePackage").isPresent
val keystore = providers.environmentVariable("BONK_KEYSTORE_FILE").orNull
val keystorePassword = providers.environmentVariable("BONK_KEYSTORE_PASSWORD").orNull

android {
    lint {
        warningsAsErrors = true
        abortOnError = true
        // Shown, never failing: an AndroidX library's own lint rules, targetSdk held until an Android 17
        // device exists, and newer Gradle or library versions, which Dependabot proposes.
        informational +=
            setOf(
                "ObsoleteLintCustomCheck",
                "OldTargetApi",
                "AndroidGradlePluginVersion",
                "NewerVersionAvailable",
                "GradleDependency",
            )
    }
    namespace = "app.bonkos.bonk"
    ndkVersion = rootProject.file("ndk-version").readText().trim()
    compileSdk {
        version =
            release(37) {
                minorApiLevel = 2
            }
    }

    defaultConfig {
        applicationId = "app.bonkos.bonk"
        minSdk = 26
        targetSdk = 36
        versionCode = workspaceVersion[0] * 10000 + workspaceVersion[1] * 100 + workspaceVersion[2]
        versionName = workspaceVersion.joinToString(".")
        buildConfigField("String", "BENCH_SERIAL", "\"$benchSerial\"")
        if (singlePackage) ndk { abiFilters += setOf("arm64-v8a", "x86_64") }
    }

    signingConfigs {
        if (keystore != null) {
            create("official") {
                storeFile = file(keystore)
                storePassword = keystorePassword
                keyAlias = "bonk"
                keyPassword = keystorePassword
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs[if (keystore != null) "official" else "debug"]
        }
    }

    splits {
        abi {
            isEnable = !singlePackage
            reset()
            include("arm64-v8a", "x86_64")
            isUniversalApk = false
        }
    }

    dependenciesInfo {
        includeInApk = false
    }

    bundle {
        language {
            enableSplit = false
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    sourceSets["main"].jniLibs.directories.add(jniOutput.get().asFile.path)
    sourceSets["main"].kotlin.directories.add(tokensOutput.get().asFile.path)
    sourceSets["main"].res.directories.add(iconsOutput.get().asFile.path)
    sourceSets["main"].assets.directories.add(noticesOutput.get().asFile.path)
}

val generateTokens by tasks.registering {
    val input = rootProject.file("../crates/bonk/assets/design/tokens.json")
    val output = tokensOutput.get().file("app/bonkos/bonk/Tokens.kt").asFile
    inputs.file(input)
    outputs.file(output)
    doLast {
        @Suppress("UNCHECKED_CAST")
        val tokens = JsonSlurper().parse(input) as Map<String, Any>
        val light = tokens["light"] as Map<String, String>
        val dark = tokens["dark"] as Map<String, String>
        val incognitoLight = tokens["incognito_light"] as Map<String, String>
        val incognitoDark = tokens["incognito_dark"] as Map<String, String>
        val text = tokens["text"] as Map<String, Int>
        val spacing = tokens["spacing"] as Map<String, Int>
        fun property(name: String) = name.split("_").let { parts ->
            parts.first() + parts.drop(1).joinToString("") { it.replaceFirstChar(Char::uppercase) }
        }
        fun palette(colors: Map<String, String>) =
            colors.entries.joinToString(", ") { (name, hex) -> "${property(name)} = 0xFF${hex.removePrefix("#")}" }
        output.parentFile.mkdirs()
        output.writeText(
            buildString {
                appendLine("package app.bonkos.bonk")
                appendLine("data class Palette(val dark: Boolean, ${light.keys.joinToString(", ") { "val ${property(it)}: Long" }})")
                appendLine("object Tokens {")
                appendLine("    fun palette(dark: Boolean, incognito: Boolean): Palette =")
                appendLine("        when {")
                appendLine("            dark && incognito -> Palette(true, ${palette(incognitoDark)})")
                appendLine("            dark -> Palette(true, ${palette(dark)})")
                appendLine("            incognito -> Palette(false, ${palette(incognitoLight)})")
                appendLine("            else -> Palette(false, ${palette(light)})")
                appendLine("        }")
                appendLine("    const val RADIUS = ${tokens["radius"]}")
                text.forEach { (name, size) -> appendLine("    const val TEXT_${name.uppercase()} = $size") }
                spacing.forEach { (name, size) -> appendLine("    const val SPACE_${name.uppercase()} = $size") }
                appendLine("}")
            },
        )
    }
}

val generateIcons by tasks.registering {
    val input = rootProject.file("../crates/bonk/assets/icons/512x512/bonk.png")
    val tokens = rootProject.file("../crates/bonk/assets/design/tokens.json")
    val densities = mapOf("mdpi" to 108, "hdpi" to 162, "xhdpi" to 216, "xxhdpi" to 324, "xxxhdpi" to 432)
    val output = iconsOutput.get().asFile
    inputs.files(input, tokens)
    outputs.dir(output)
    doLast {
        output.deleteRecursively()
        val source = ImageIO.read(input)
        densities.forEach { (density, size) ->
            val logo = reduced(source, size * LOGO_DP / ICON_DP)
            val folder = File(output, "drawable-$density")
            folder.mkdirs()
            ImageIO.write(centered(logo, size), "png", File(folder, "launcher_logo.png"))
            ImageIO.write(centered(shaded(logo), size), "png", File(folder, "launcher_shape.png"))
        }
        val accent = ((JsonSlurper().parse(tokens) as Map<*, *>)["light"] as Map<*, *>)["accent"]
        val values = File(output, "values/launcher.xml")
        values.parentFile.mkdirs()
        values.writeText("<resources><color name=\"launcher_background\">$accent</color></resources>\n")
    }
}

val ICON_DP = 108
val LOGO_DP = 57

fun reduced(source: BufferedImage, size: Int): BufferedImage {
    var image = source
    while (image.width / 2 >= size) image = scaled(image, image.width / 2)
    return scaled(image, size)
}

fun centered(logo: BufferedImage, size: Int): BufferedImage {
    val result = BufferedImage(size, size, BufferedImage.TYPE_INT_ARGB)
    val graphics = result.createGraphics()
    graphics.drawImage(logo, (size - logo.width) / 2, (size - logo.height) / 2, null)
    graphics.dispose()
    return result
}

fun shaded(logo: BufferedImage): BufferedImage {
    val result = BufferedImage(logo.width, logo.height, BufferedImage.TYPE_INT_ARGB)
    for (y in 0 until logo.height) {
        for (x in 0 until logo.width) {
            val color = Color(logo.getRGB(x, y), true)
            val light = minOf(color.red, color.green, color.blue)
            val opacity = ((light - 90) * 255 / 165).coerceIn(60, 255)
            result.setRGB(x, y, (color.alpha * opacity / 255) shl 24)
        }
    }
    return result
}

fun scaled(image: BufferedImage, size: Int): BufferedImage {
    val result = BufferedImage(size, size, BufferedImage.TYPE_INT_ARGB)
    val graphics = result.createGraphics()
    graphics.setRenderingHint(RenderingHints.KEY_INTERPOLATION, RenderingHints.VALUE_INTERPOLATION_BICUBIC)
    graphics.setRenderingHint(RenderingHints.KEY_RENDERING, RenderingHints.VALUE_RENDER_QUALITY)
    graphics.drawImage(image, 0, 0, size, size, null)
    graphics.dispose()
    return result
}

val buildNative by tasks.registering(Exec::class) {
    commandLine(rootProject.file("build-native.sh").path, jniOutput.get().asFile.path)
    environment("BONK_BENCH_SERIAL", benchSerial)
}

fun licenseAddresses(component: String): List<String> {
    val pom = configurations.detachedConfiguration(dependencies.create("$component@pom")).singleFile.readText()
    val licenses = Regex("<license>(.*?)</license>", RegexOption.DOT_MATCHES_ALL).findAll(pom).map { it.groupValues[1] }.toList()
    if (licenses.isNotEmpty()) return licenses.map { Regex("<url>(.*?)</url>").find(it)?.groupValues?.get(1)?.trim().orEmpty() }
    val parent = Regex("<parent>(.*?)</parent>", RegexOption.DOT_MATCHES_ALL).find(pom)?.groupValues?.get(1) ?: return emptyList()
    val (group, name, version) =
        listOf("groupId", "artifactId", "version").map { Regex("<$it>(.*?)</$it>").find(parent)!!.groupValues[1].trim() }
    return licenseAddresses("$group:$name:$version")
}

val ndkFolder = File(System.getenv("ANDROID_HOME") ?: "${System.getProperty("user.home")}/Android/Sdk", "ndk/${android.ndkVersion}")

val generateNotices by tasks.registering(Exec::class) {
    val apache = Regex("""https?://www\.apache\.org/licenses/LICENSE-2\.0(\.txt)?""")
    val notice = Regex("""notice(\.(txt|md))?""", RegexOption.IGNORE_CASE)
    val text = rootProject.file("../.github/notices/Apache-2.0.txt")
    val listing = File(temporaryDir, "maven.txt")
    doFirst {
        val artifacts = configurations["releaseRuntimeClasspath"].incoming.artifacts.artifacts
        val components =
            artifacts
                .mapNotNull { it.id.componentIdentifier as? ModuleComponentIdentifier }
                .map { "${it.group}:${it.module}:${it.version}" }
                .toSortedSet()
        val others = components.filterNot { component -> licenseAddresses(component).let { it.isNotEmpty() && it.all(apache::matches) } }
        if (others.isNotEmpty()) throw GradleException("license other than Apache-2.0, or unknown: $others")
        val noticed =
            artifacts.map { it.file }.filter { file ->
                ZipFile(file).use { zip -> zip.entries().asSequence().any { notice.matches(it.name.substringAfterLast('/')) } }
            }
        if (noticed.isNotEmpty()) throw GradleException("NOTICE to add to the licenses: ${noticed.map { it.name }}")
        listing.writeText(components.joinToString("") { "$it ${text.path}\n" })
    }
    commandLine(
        rootProject.file("../.github/scripts/notices.py").path,
        "bonk-android",
        noticesOutput.get().file("THIRD-PARTY-NOTICES.txt").asFile.path,
        "--target", "aarch64-linux-android",
        "--target", "x86_64-linux-android",
        "--also", "Android NDK", ndkFolder.resolve("toolchains/llvm/prebuilt/linux-x86_64/sysroot/NOTICE").path,
        "--maven", listing.path,
    )
}

tasks.named("preBuild") {
    dependsOn(generateTokens, generateIcons, generateNotices, buildNative)
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.compose.material3:material3")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")
    testImplementation("org.jetbrains.kotlin:kotlin-test-junit:2.4.21")
}
