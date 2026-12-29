plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The kinds of phone the engine is built for. `-Pkinds="arm64-v8a armeabi-v7a"` for everyone.
val kinds = (findProperty("kinds") as String? ?: "arm64-v8a").split(" ")
val engineDir = rootDir.resolve("build/engine")

// The release workflow numbers its builds (`-Pnumber=43`), so an installed one knows a newer one.
val number = (findProperty("number") as String?)?.toInt()
val wisp = Regex("\"version\": \"([^\"]+)\"").find(rootDir.resolve("../../package.json").readText())!!.groupValues[1]

val engine by tasks.registering(Exec::class) {
    description = "Builds Wisp's engine. Cargo itself knows when there's nothing to do."
    commandLine("./build-engine.sh", kinds.joinToString(" "))
    workingDir = rootDir
}

android {
    namespace = "app.wisp.phone"
    compileSdk = 37
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "app.wisp.phone"
        minSdk = 26
        targetSdk = 36
        versionCode = number ?: 1
        // Testers' builds go by their number too; the public ones are simply 0.4.0.
        versionName = if (number == null || System.getenv("WISP_TESTER") != "1") wisp else "$wisp+$number"
        if (kinds.size == 1) ndk { abiFilters += kinds }
    }

    // An app for each kind of phone, so an update doesn't bring the other kind's engine along, and
    // one with everything for a first install.
    if (kinds.size > 1) splits.abi {
        isEnable = true
        reset()
        include(*kinds.toTypedArray())
        isUniversalApk = true
    }

    // An update has to be signed with the key the app came with: the workflow's (scripts/tester-updates.mjs).
    val ours = System.getenv("WISP_ANDROID_KEYS")?.let { keys ->
        signingConfigs.create("ours") {
            storeFile = file(keys)
            storeType = "pkcs12"
            storePassword = System.getenv("WISP_ANDROID_PASSWORD")
            keyAlias = "wisp"
            keyPassword = storePassword
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "keep.pro")
            // One made by hand gets this computer's own key. The store will have another.
            signingConfig = ours ?: signingConfigs.getByName("debug")
        }
    }

    sourceSets["main"].apply {
        // The pictures and letters are the iPhone app's own.
        assets.directories += listOf("../../ios/Art", "../../ios/WidgetArt", "../../ios/Fonts", "../../spectate")
        jniLibs.directories += engineDir.path
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
    packaging {
        // Laid out as files: the one that starts Java for servers has to be run from its own.
        jniLibs.useLegacyPackaging = true
        jniLibs.keepDebugSymbols += "**/libwispjava.so"
        resources.excludes += setOf("META-INF/*.version", "META-INF/**/LICENSE*", "kotlin/**", "DebugProbesKt.bin")
    }
    lint { checkReleaseBuilds = false }
}

tasks.named("preBuild") { dependsOn(engine) }

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.09.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.animation:animation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.core:core-ktx:1.20.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.profileinstaller:profileinstaller:1.4.1")
    // Reading the code: the camera, and what finds a code in its picture.
    implementation("androidx.camera:camera-camera2:1.7.0")
    implementation("androidx.camera:camera-lifecycle:1.7.0")
    implementation("androidx.camera:camera-view:1.7.0")
    implementation("com.google.zxing:core:3.6.0")
}
