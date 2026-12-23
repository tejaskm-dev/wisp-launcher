# The engine calls these by name.
-keep class app.wisp.phone.Engine {
    native <methods>;
    void told(java.lang.String);
    void answered(long, boolean, java.lang.String);
}
# The page that draws a server's world calls these by name.
-keepclassmembers class app.wisp.phone.Watch {
    @android.webkit.JavascriptInterface <methods>;
}
