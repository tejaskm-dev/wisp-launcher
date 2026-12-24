package app.wisp.skins;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;
import java.util.UUID;

import org.geysermc.geyser.entity.type.player.PlayerEntity;
import org.geysermc.geyser.registry.Registries;
import org.geysermc.geyser.session.GeyserSession;
import org.geysermc.geyser.translator.protocol.PacketTranslator;
import org.geysermc.geyser.util.WebUtils;
import org.geysermc.mcprotocollib.auth.texture.Texture;
import org.geysermc.mcprotocollib.auth.texture.TextureType;
import org.geysermc.mcprotocollib.protocol.data.game.PlayerListEntry;
import org.geysermc.mcprotocollib.protocol.data.game.PlayerListEntryAction;
import org.geysermc.mcprotocollib.protocol.packet.ingame.clientbound.ClientboundPlayerInfoUpdatePacket;

/**
 * Geyser drops the skin of every player whose profile Mojang didn't sign. This looks at players
 * after Geyser did, and gives back a dropped skin if its picture is in Geyser's folder already,
 * which is where Wisp puts them. So Geyser still never fetches one from an address it doesn't trust.
 */
final class Listener extends PacketTranslator<ClientboundPlayerInfoUpdatePacket> {
    private final PacketTranslator<ClientboundPlayerInfoUpdatePacket> geysers;
    private final Path pictures;

    private Listener(PacketTranslator<ClientboundPlayerInfoUpdatePacket> geysers, Path pictures) {
        this.geysers = geysers;
        this.pictures = pictures;
    }

    @SuppressWarnings("unchecked")
    static void start(Path pictures) {
        var geysers = (PacketTranslator<ClientboundPlayerInfoUpdatePacket>) Registries.JAVA_PACKET_TRANSLATORS.get(ClientboundPlayerInfoUpdatePacket.class);
        if (geysers == null) throw new IllegalStateException("nothing listens for players");
        Registries.JAVA_PACKET_TRANSLATORS.register(ClientboundPlayerInfoUpdatePacket.class, new Listener(geysers, pictures));
    }

    @Override
    public void translate(GeyserSession session, ClientboundPlayerInfoUpdatePacket packet) {
        geysers.translate(session, packet);
        if (!packet.getActions().contains(PlayerListEntryAction.ADD_PLAYER)) return;
        for (PlayerListEntry entry : packet.getEntries()) {
            try {
                wear(session, entry);
            } catch (Exception | LinkageError plain) {
                session.getGeyser().getLogger().debug("Wisp couldn't give a player their skin: " + plain);
            }
        }
    }

    private void wear(GeyserSession session, PlayerListEntry entry) {
        PlayerEntity player = session.getEntityCache().getPlayerEntity(entry.getProfileId());
        if (player == null || entry.getProfile() == null || player.getTextures() != null && !player.getTextures().isEmpty()) return;
        Texture skin = entry.getProfile().getTextures(false).get(TextureType.SKIN);
        if (skin == null) return;
        // The name Geyser looks a picture up by.
        String name = UUID.nameUUIDFromBytes(WebUtils.toHttps(skin.getURL()).getBytes()) + ".png";
        if (Files.isRegularFile(pictures.resolve(name))) player.setTextures(Map.of(TextureType.SKIN, skin));
    }

    @Override
    public boolean shouldExecuteInEventLoop() {
        return geysers.shouldExecuteInEventLoop();
    }
}
