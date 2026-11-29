# Release builds shrink and rename code. Keep Mise's own Android classes as
# they are: the alarm plugin is looked up by name from Rust, its argument
# classes are filled in by reflection, and the receiver/activity are named in
# the manifest.
-keep class com.mversion.mise.** { *; }
