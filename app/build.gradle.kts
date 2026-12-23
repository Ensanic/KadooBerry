plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

val atlasOutput = layout.buildDirectory.dir("generated/androidAtlas")
val atlasFiles = listOf("cities.idx", "cities.bin", "places.bin")
val packAtlas by tasks.registering(Exec::class) {
    val source = rootProject.file("scripts/PackAndroidAtlas.java")
    val assets = file("src/main/assets")
    inputs.file(source)
    inputs.files(atlasFiles.map { assets.resolve(it) })
    outputs.dir(atlasOutput)
    commandLine(File(System.getProperty("java.home"), "bin/java"), source, assets, atlasOutput.get().asFile)
}

val packageAbis = providers.gradleProperty("abiApks").orNull == "true"
val supportedAbis = listOf("arm64-v8a", "armeabi-v7a", "x86_64")
val bundleFlags by tasks.registering(Sync::class) {
    from("src/main/assets") { exclude(atlasFiles) }
    from(rootProject.file("windows/web/atlas.json"))
    from(rootProject.file("windows/web/flags")) { into("flags") }
    // The desktop and Android share one set of translations and help texts.
    from(rootProject.file("windows/web/i18n")) { into("i18n") }
    from(rootProject.file("licenses")) { into("licenses") }
    from(rootProject.file("LICENSE"))
    into(layout.buildDirectory.dir("generated/flagAssets"))
}
tasks.named("preBuild").configure { dependsOn(bundleFlags, packAtlas) }

android {
    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("generated/transport"))
    sourceSets["main"].assets.setSrcDirs(listOf(layout.buildDirectory.dir("generated/flagAssets"), atlasOutput))
    androidResources { noCompress += "bin" }
    namespace = "ir.kasra.kasrang"
    compileSdk = 35
    buildToolsVersion = "35.0.0"

    defaultConfig {
        applicationId = "com.kadooberry.app"
        minSdk = 26
        targetSdk = 35
        // Keep 19..99 for 2.x hotfixes. Increment on every beta and again for stable.
        versionCode = 102
        versionName = "3.0.0-beta.3"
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
