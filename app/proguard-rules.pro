# gomobile JNI looks up the generated interfaces, proxy classes and callbacks by name.
-keep class go.** { *; }
-keep class libv2ray.** { *; }
-keep class * implements libv2ray.CoreCallbackHandler { *; }
# YAML constructors use reflection for collection and scalar types.
-keep class org.yaml.snakeyaml.** { *; }
-dontwarn java.beans.**
