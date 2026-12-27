import java.util.zip.ZipFile

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The core library carries domain lists for every service. The app only uses the ad list.
val siteOutput = layout.buildDirectory.dir("generated/geosite")
val trimGeosite by tasks.registering {
    val library = file("libs/libv2ray.aar")
    val target = siteOutput.map { it.file("geosite.dat") }
    inputs.file(library)
    outputs.dir(siteOutput)
    doLast {
        val data = ZipFile(library).use { zip ->
            zip.getInputStream(zip.getEntry("assets/geosite.dat")).use { it.readBytes() }
        }
        var at = 0
        fun varint(): Int {
            var value = 0
            var shift = 0
            do {
                val byte = data[at++].toInt()
                value = value or (byte and 127 shl shift)
                shift += 7
            } while (byte < 0)
            return value
        }
        // GeoSiteList is a run of GeoSite messages, and each starts with its name.
        var found: ByteArray? = null
        while (at < data.size && found == null) {
            val start = at
            check(varint() == 10) { "Unexpected geosite.dat layout" }
            val end = varint() + at
            check(varint() == 10) { "Unexpected geosite.dat layout" }
            val length = varint()
            if (String(data, at, length) == "CATEGORY-ADS-ALL") found = data.copyOfRange(start, end)
            at = end
        }
        target.get().asFile.writeBytes(checkNotNull(found) { "The ad list is missing from geosite.dat" })
    }
}

val packageAbis = providers.gradleProperty("abiApks").orNull == "true"
val supportedAbis = listOf("arm64-v8a", "armeabi-v7a", "x86_64")
val bundleFlags by tasks.registering(Sync::class) {
    from("src/main/assets")
    from(rootProject.file("windows/web/atlas.json"))
    from(rootProject.file("windows/web/flags")) { into("flags") }
    // The desktop and Android share one set of translations and help texts.
    from(rootProject.file("windows/web/i18n")) { into("i18n") }
    from(rootProject.file("licenses")) { into("licenses") }
    from(rootProject.file("LICENSE"))
    into(layout.buildDirectory.dir("generated/flagAssets"))
}
tasks.named("preBuild").configure { dependsOn(bundleFlags, trimGeosite) }

android {
    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("generated/transport"))
    sourceSets["main"].assets.setSrcDirs(listOf(layout.buildDirectory.dir("generated/flagAssets"), siteOutput))
    androidResources { noCompress += "bin" }
    namespace = "ir.kasra.kasrang"
    compileSdk = 35
    buildToolsVersion = "35.0.0"

    defaultConfig {
        applicationId = "com.kadooberry.app"
        minSdk = 26
        targetSdk = 35
        // The 3.0 betas used 100 to 104. Every later release needs a higher code, whatever its name.
        versionCode = 109
        versionName = "2.6.0-beta.1"
        val sealKey = (System.getenv("KADOOBERRY_SEAL_KEY") ?: "")
            .replace("\\", "\\\\")
            .replace("\"", "\\\"")
        buildConfigField("String", "SEAL_KEY", "\"$sealKey\"")
        ndk {
            if (!packageAbis) abiFilters += supportedAbis
        }
    }

    splits {
        abi {
            isEnable = packageAbis
            reset()
            include(*supportedAbis.toTypedArray())
            isUniversalApk = true
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
        create("watch") {
            initWith(getByName("release"))
            matchingFallbacks += listOf("release")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    testOptions.unitTests {
        isIncludeAndroidResources = true
        all {
            it.systemProperty("robolectric.dependency.repo.url", "https://repo.maven.apache.org/maven2")
            it.maxHeapSize = "2g"
        }
    }
    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
        jniLibs {
            useLegacyPackaging = true
        }
    }
}

androidComponents {
    // No watch has an x86 processor, so its APK leaves the emulator build out.
    onVariants(selector().withBuildType("watch")) { it.packaging.jniLibs.excludes.add("lib/x86_64/**") }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.12.01")
    implementation(composeBom)
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    implementation("com.google.zxing:core:3.5.3")
    val camera = "1.4.1"
    implementation("androidx.camera:camera-camera2:$camera")
    implementation("androidx.camera:camera-lifecycle:$camera")
    implementation("androidx.camera:camera-view:$camera")
    implementation("org.yaml:snakeyaml:2.2")
    // Xray-core via AndroidLibXrayLite (downloaded by scripts/download-core.sh, not committed)
    implementation(files("libs/libv2ray.aar"))
    implementation("com.google.android.gms:play-services-wearable:18.2.0")
    implementation("androidx.fragment:fragment:1.8.5")
    implementation("androidx.concurrent:concurrent-futures:1.1.0")
    implementation("androidx.wear.tiles:tiles:1.4.1")
    implementation("androidx.wear.protolayout:protolayout:1.2.1")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.14.1")
    testImplementation("androidx.compose.ui:ui-test-junit4")
    testImplementation("androidx.compose.ui:ui-test-manifest")
}
