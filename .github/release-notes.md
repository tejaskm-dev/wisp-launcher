An early preview of Wisp, a fast Minecraft: Java Edition launcher.

> **This build can't start Minecraft yet.** Playing needs Microsoft sign-in, which is waiting on Mojang approving Wisp's Azure app. Until it's in, you can set up instances, install mods and modpacks, keep your server list and make skins, but Play won't open the game. Offline accounts are only in developer and tester builds.

### Download

| System | File |
|---|---|
| macOS, Apple Silicon (M1 and later) | `Wisp_0.3.4_aarch64.dmg` |
| macOS, Intel | `Wisp_0.3.4_x64.dmg` |
| Windows, x64 | `Wisp_0.3.4_x64-setup.exe`, or the `.msi` |
| Windows, ARM64 | `Wisp_0.3.4_arm64-setup.exe` |
| Linux, x64 | the `amd64.AppImage`, `.deb` (Debian, Ubuntu) or `x86_64.rpm` (Fedora, openSUSE) |
| Linux, ARM64 | the `aarch64.AppImage`, `arm64.deb` or `aarch64.rpm` |

These builds aren't code-signed yet, so your system checks with you the first time:

- **macOS**: open the disk image and drag Wisp into Applications. If macOS says it can't check Wisp, open System Settings > Privacy & Security and choose Open Anyway.
- **Windows**: if SmartScreen stops the installer, choose More info, then Run anyway.
- **Linux**: install the .deb or .rpm, or make the AppImage executable (`chmod +x Wisp_*.AppImage`) and run it.

### What's new

If you have an earlier version, Wisp offers this update in its own window: Update now installs it and restarts where you were.

- **The straw-hat ghost is Wisp's icon**: the app itself now wears it, not only while it's open. Each look still changes the icon while Wisp runs, and Classic keeps the plain ghost there. If a pinned shortcut on Windows still shows the old one, unpin it and pin it again.

### New in 0.3.0 to 0.3.3

- **Your own server lets you in**: a new server only takes players on its whitelist, and whoever made it was never on it. Wisp now puts you on it when you create, start or play your server. Servers you already have are put right the next time they start.
- **Servers you join stay in your lists**: join a server with Wisp and it's in the game's Multiplayer list and on Wisp's Servers page from then on. A friend's server with no public address can only be reached through Wisp, so the game's list calls it "(play from Wisp)", and Play on the Servers page lets you back in.
- **Wisp starts in the Wisp look**: the lantern-lit shrine is what you see first on a new install, and after this update if you never changed a setting. A look you already have saved stays, and all four are in Settings under Appearance.
- **Friends can join through playit**: joining a server that is reached through playit failed for everyone, on every try, because playit hung up on the way Wisp introduced itself. It now starts the way Minecraft does, so friends get in with the right mods and skins. Only the friend who joins needs 0.3.2 or later. The notes for 0.3.1 blamed this on looking up the server's port, which was wrong.
- **A log of what Wisp and Minecraft did**: in Settings under Logs, day by day, with search and filters. Choose how much to show, from only what went wrong to every line the game prints. It stays on your computer, and sign-in tokens, keys and what players say in chat are left out before anything is saved.
- **Cloud sync doesn't get stuck**: a sync that had finished could keep the next one waiting when another program started at the same moment.
- **Roles show up for the people who have them**: a friend with a role sees your server on their Servers page, with how it's doing, a way in, and what their role lets them manage.
- **Updates don't get stuck at 0 B**: Wisp passes over download addresses that never answer, and a slow or stalled download carries on over another connection. Coming from 0.3.0 or earlier, you'll notice it from the next update on.
- **Host a server on your computer**: vanilla, plugins or mods, set up for you, with a library of plugins and mods that fetches what they need. Friends who use Wisp join with a link or a code, with no router settings to change on most connections.
- **Roles for your server**: give moderators only the permissions you choose. They can use them in the game or from Wisp.
- **Friends, parties and chat**: add friends with a code, see who's playing, and read and answer your servers' chat in the Friends section. It's off until you turn it on.
- **When a join fails, Wisp says why**, and keeps a connection log you can copy.
- **Cloud sync, rebuilt**: a crash, a full disk or a file that arrives late can't leave a world half updated, and when two computers played the same world, both copies are kept. It works through a cloud app you already have, such as iCloud Drive or OneDrive. It's new and has only been tested on a Mac without a real cloud app in between, so back up your worlds before you turn it on.
- **Mojang's fixes reach versions you already have**: Wisp now picks up updated files for installed Minecraft versions and newer Java builds by itself, never while you play. Mojang has recently replaced a library in 26.1 to 26.3, and this is how you get it.
- **Skin studio**: paint, recolour and add cosmetics, or start from a picture.
- **Four looks**: Wisp, Azure, Native and Classic, in Settings under Appearance.

---

NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT. Wisp is made by its own developers, who answer for it. Contact: wisplaunchercontact@gmail.com
