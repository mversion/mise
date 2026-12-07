# Release builds shrink and rename code. Keep Mise's own Android classes as
# they are: the alarm plugin is looked up by name from Rust, its argument
# classes are filled in by reflection, and the receiver/activity are named in
# the manifest.
-keep class com.mversion.mise.** { *; }

# QR scanner (tauri-plugin-barcode-scanner on ML Kit). ML Kit creates its
# component registrars by reflection; without these rules the shrinker drops
# their constructors and the scanner can't start.
-keep class app.tauri.barcodescanner.** { *; }
-keep class com.google.mlkit.** { *; }
-keep class com.google.android.gms.internal.mlkit_vision_barcode** { *; }
-keep class com.google.android.gms.internal.mlkit_vision_common** { *; }
