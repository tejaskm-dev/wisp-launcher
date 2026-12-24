package app.wisp.skins;

import org.geysermc.event.subscribe.Subscribe;
import org.geysermc.geyser.api.event.lifecycle.GeyserPostInitializeEvent;
import org.geysermc.geyser.api.extension.Extension;

/** Lets phones see the skins Wisp hands out. See build.sh. */
public final class WispSkins implements Extension {
    @Subscribe
    public void ready(GeyserPostInitializeEvent event) {
        try {
            Listener.start(geyserApi().configDirectory().resolve("cache").resolve("images"));
        } catch (Throwable changed) {
            // It reaches into Geyser, which may change. Phones see plain skins then, and all else works.
            logger().warning("Phones will see plain skins: this Geyser is too different (" + changed + ")");
        }
    }
}
