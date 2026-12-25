plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android") version "1.9.0"
}

android {
    namespace = "com.freecuts.engine.native_lib"
    compileSdk = 34

    defaultConfig {
        minSdk = 26
        targetSdk = 34
        externalNativeBuild {
            cmake {
                cppFlags += "-std=c++17 -fexceptions -frtti"
                arguments.add("ANDROID_STL=c++_shared")
            }
        }
        ndkVersion = "27.0.12077973"
    }

    sourceSets {
        getByName("main") {
            java.srcDirs("src/main/java")
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    externalNativeBuild {
        cmake {
            path = file("src/main/cpp/CMakeLists.txt")
            version = "3.22.1"
        }
    }
}

dependencies {
    implementation("androidx.core:core:1.12.0")
    implementation("androidx.core:core-ktx:1.12.0")
}