plugins {
    id("com.android.application")
}

val claves = System.getenv("BUTACA_KEYSTORE")

android {
    namespace = "app.butaca"
    compileSdk = 36

    defaultConfig {
        applicationId = "app.butaca"
        minSdk = 26
        targetSdk = 35
        versionCode = System.getenv("BUTACA_VERSION")?.toInt() ?: 1
        versionName = System.getenv("BUTACA_NOMBRE")?.removePrefix("v")?.ifEmpty { null } ?: "0.1.${versionCode}"
        ndk { abiFilters += providers.gradleProperty("abi").getOrElse("arm64-v8a") }
    }

    signingConfigs {
        create("propia") {
            storeFile = file(claves ?: "no-hay-claves.jks")
            storePassword = System.getenv("BUTACA_KEYSTORE_PASSWORD") ?: "android"
            keyAlias = System.getenv("BUTACA_KEY_ALIAS") ?: "butaca"
            keyPassword = storePassword
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName(if (claves != null) "propia" else "debug")
        }
    }

    compileOptions {
        isCoreLibraryDesugaringEnabled = true
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    lint { checkReleaseBuilds = false }
    packaging { resources.excludes += "META-INF/{README.md,CHANGES,LICENSE*,NOTICE*,DEPENDENCIES,INDEX.LIST}" }
}

dependencies {
    val media3 = "1.11.2"
    implementation("androidx.media3:media3-exoplayer:$media3")
    implementation("androidx.media3:media3-exoplayer-dash:$media3")
    implementation("androidx.media3:media3-exoplayer-hls:$media3")
    implementation("androidx.media3:media3-session:$media3")
    implementation("androidx.media3:media3-ui:$media3")
    implementation("androidx.recyclerview:recyclerview:1.4.0")
    implementation("com.github.TeamNewPipe:NewPipeExtractor:${providers.gradleProperty("extractorVersion").get()}")
    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs_nio:2.1.5")
}
