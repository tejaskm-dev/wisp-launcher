# The engine calls these by name.
-keep class app.wisp.phone.Engine {
    native <methods>;
    void told(java.lang.String);
    void answered(long, boolean, java.lang.String);
}
