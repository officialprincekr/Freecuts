plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android") version "1.9.0"
}

android {
    namespace = "com.freecuts.feature.export"
    compileSdk = 34

    defaultConfig {
        minSdk = 26
        targetSdk = 34
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
}

dependencies {
    implementation(project(":core-model"))
    implementation(project(":engine-native"))

    implementation("androidx.core:core-ktx:1.12.0")
    implementation("androidx.media3:media3-common:1.2.1")
    implementation("androidx.media3:media3-decoder:1.2.1")
    implementation("androidx.media3:media3-datasource:1.2.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.8.0")
}