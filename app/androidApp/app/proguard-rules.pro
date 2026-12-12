# ML Kit finds its components by reflection; shrinking them crashes the
# subject finder with a null pointer.
-keep class * implements com.google.firebase.components.ComponentRegistrar { *; }
-keep class com.google.mlkit.** { *; }
-keep class com.google.android.gms.internal.mlkit_** { *; }
