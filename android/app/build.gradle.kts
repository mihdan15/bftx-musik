import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// Kunci rilis dibaca dari berkas di luar git. Tanpa berkas itu, APK rilis
// ditandatangani dengan kunci debug supaya tetap bisa dipasang untuk uji.
val kunci = Properties().apply {
    val f = rootProject.file(providers.gradleProperty("musik.keystore").orNull ?: "keystore.properties")
    if (f.exists()) f.inputStream().use { load(it) }
}

// Versi diambil dari Cargo.toml ruang kerja, supaya sama dengan versi desktop.
val versi: String = run {
    val cargo = rootProject.file("../Cargo.toml").readText()
    Regex("""\[workspace\.package\][^\[]*?version\s*=\s*"([^"]+)"""").find(cargo)?.groupValues?.get(1)
        ?: error("versi tidak ditemukan di Cargo.toml")
}
val kodeVersi: Int = versi.split(".").map { it.toInt() }.let { it[0] * 10_000 + it[1] * 100 + it[2] }

// Jenis prosesor yang dibangun. -Pabi=x86_64 untuk uji cepat di emulator.
val abiDipilih: List<String> =
    (providers.gradleProperty("abi").orNull ?: "arm64-v8a,armeabi-v7a,x86_64").split(",").map { it.trim() }

// Potret halaman aplikasi di JVM, tanpa emulator: -Ppotret=<folder tujuan>. Dipisah dari uji biasa
// karena Robolectric besar.
val potret: String? = providers.gradleProperty("potret").orNull

android {
    namespace = "site.bftx.musik"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "site.bftx.musik"
        minSdk = 26
        targetSdk = 36
        versionCode = kodeVersi
        versionName = versi
    }

    // Satu APK per jenis prosesor, supaya tiap orang mengunduh yang kecil saja.
    splits {
        abi {
            isEnable = true
            reset()
            include(*abiDipilih.toTypedArray())
            isUniversalApk = false
        }
    }

    signingConfigs {
        if (kunci.containsKey("storeFile")) {
            create("rilis") {
                storeFile = rootProject.file(kunci.getProperty("storeFile"))
                storePassword = kunci.getProperty("storePassword")
                keyAlias = kunci.getProperty("keyAlias")
                keyPassword = kunci.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("rilis") ?: signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    // Tulisan bawaan pustaka, seperti yang dibaca pembaca layar, hanya dalam bahasa Indonesia dan
    // Inggris.
    androidResources {
        localeFilters += listOf("in", "en")
    }

    // Daftar pustaka terenkripsi yang hanya bisa dibaca Google Play.
    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }

    packaging {
        resources {
            excludes += setOf("META-INF/AL2.0", "META-INF/LGPL2.1", "META-INF/*.version", "DebugProbesKt.bin")
            // Hanya dibaca kotlin-reflect, dan daftar domain untuk kuki OkHttp. Keduanya tidak dipakai.
            excludes += setOf("kotlin/**", "okhttp3/internal/publicsuffix/**")
        }
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
        unitTests.isIncludeAndroidResources = potret != null
    }

    if (potret != null) sourceSets.getByName("test").java.srcDir("src/potret/java")
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

// Mesin Rust (crates/android) dibangun dengan cargo-ndk ke src/main/jniLibs
// sebelum Gradle mengemas pustaka native. cargo harus ada di PATH.
val jniLibs = layout.projectDirectory.dir("src/main/jniLibs")
val rust = tasks.register<Exec>("rustAndroid") {
    description = "Membangun mesin Rust untuk Android"
    workingDir = rootProject.file("..")
    val ndk = android.sdkDirectory.resolve("ndk").resolve(android.ndkVersion)
    environment("ANDROID_NDK_HOME", ndk.absolutePath)
    val target = abiDipilih.flatMap { listOf("-t", it) }
    commandLine(
        listOf("cargo", "ndk") + target +
            listOf("-P", "26", "-o", jniLibs.asFile.absolutePath, "build", "--profile", "apk", "-p", "bftx-musik-android"),
    )
}
tasks.named("preBuild") { dependsOn(rust) }

if (potret != null) {
    // Mesin yang sama, dibangun untuk komputer ini.
    val rustJvm = tasks.register<Exec>("rustJvm") {
        workingDir = rootProject.file("..")
        commandLine("cargo", "build", "--release", "-p", "bftx-musik-android")
    }
    tasks.withType<Test>().configureEach {
        dependsOn(rustJvm)
        maxHeapSize = "900m"
        // Satu proses per kelas uji, karena mesinnya hanya bisa dimuat sekali di satu proses.
        forkEvery = 1
        systemProperty("potret", potret)
        providers.gradleProperty("potretHanya").orNull?.let { systemProperty("potretHanya", it) }
        systemProperty("java.library.path", rootProject.file("../target/release").absolutePath)
        systemProperty("maven.repo.local", gradle.gradleUserHomeDir.resolve("robolectric").absolutePath)
        // Isinya buatan semua, jadi mesin tidak boleh sampai ke internet. Sambungan ke porta 0
        // gagal saat itu juga, sedangkan Windows mencoba porta lain yang tertutup selama dua detik.
        environment("ALL_PROXY", "http://127.0.0.1:0")
        outputs.upToDateWhen { false }
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.01.01"))
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.12.4")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.10.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")

    implementation("androidx.media3:media3-exoplayer:1.11.2")
    implementation("androidx.media3:media3-exoplayer-hls:1.11.2")
    implementation("androidx.media3:media3-session:1.11.2")
    implementation("androidx.media3:media3-datasource-okhttp:1.11.2")
    implementation("io.coil-kt:coil-compose:2.7.0")

    testImplementation("junit:junit:4.13.2")
    // org.json dari android.jar hanya kerangka di uji JVM.
    testImplementation("org.json:json:20250517")
    if (potret != null) testImplementation("org.robolectric:robolectric:4.18.1")
}
