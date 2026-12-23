# FreeCuts ProGuard rules
# Add project specific ProGuard rules here

# Keep AndroidX
-keep class androidx.** { *; }

# Keep Picasso
-keep class com.squareup.picasso.** { *; }

# Keep our models
-keep class com.freecuts.app.model.** { *; }

# Keep VideoEditor
-keep class com.freecuts.app.editor.VideoEditor { *; }

# Keep native methods
-keepclasseswithmembernames class * {
    native <methods>;
}