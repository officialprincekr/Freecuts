plugins { id("com.android.application") version "8.4.0" apply false; id("org.jetbrains.kotlin.android") version "1.9.0" apply false }

allprojects {
    repositories {
        google()
        mavenCentral()
        maven { url = uri("https://jitpack.io") }
    }
}

subprojects {
    project.evaluationDependsOnChildren()
}

// Work around for Android Studio not recognizing Gradle plugin versions
project.afterEvaluate {
    if (it.hasProperty("android") && it.property("android") != null) {
        (it.property("android") as Any).apply {
            if (this is com.android.build.gradle.LibraryExtension || this is com.android.build.gradle.AppExtension) {
                compileSdkVersion = 34

                defaultConfig {
                    applicationId = "com.freecuts.app"
                    minSdkVersion = 26
                    targetSdkVersion = 34
                    versionCode = 1
                    versionName = "1.0.0"
                    vectorDrawables.useSupportLibrary = true
                }

                compileOptions {
                    sourceCompatibility = JavaVersion.VERSION_1_8
                    targetCompatibility = JavaVersion.VERSION_1_8
                }
                kotlinOptions {
                    jvmTarget = "1.8"
                }
                packagingOptions {
                    resources {
                        excludes += "/META-INF/*"
                    }
                }
            }
        }
    }
}