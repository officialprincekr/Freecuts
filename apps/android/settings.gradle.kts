pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "freecuts-android"
include(":app")
include(":core-model")
include(":engine-native")
include(":feature-editor")
include(":feature-export")