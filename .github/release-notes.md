An early preview of Wisp, a fast Minecraft: Java Edition launcher.

> **This build can't start Minecraft yet.** Playing needs Microsoft sign-in, which is waiting on Mojang approving Wisp's Azure app. Until it's in, you can set up instances, install mods and modpacks, keep your server list and make skins, but Play won't open the game. Offline accounts are only in developer and tester builds.

### Download

| System | File |
|---|---|
| macOS, Apple Silicon (M1 and later) | `Wisp_0.3.1_aarch64.dmg` |
| macOS, Intel | `Wisp_0.3.1_x64.dmg` |
| Windows, x64 | `Wisp_0.3.1_x64-setup.exe`, or the `.msi` |
| Windows, ARM64 | `Wisp_0.3.1_arm64-setup.exe` |
| Linux, x64 | the `amd64.AppImage`, `.deb` (Debian, Ubuntu) or `x86_64.rpm` (Fedora, openSUSE) |
| Linux, ARM64 | the `aarch64.AppImage`, `arm64.deb` or `aarch64.rpm` |

These builds aren't code-signed yet, so your system checks with you the first time:

- **macOS**: open the disk image and drag Wisp into Applications. If macOS says it can't check Wisp, open System Settings > Privacy & Security and choose Open Anyway.
- **Windows**: if SmartScreen stops the installer, choose More info, then Run anyway.
- **Linux**: install the .deb or .rpm, or make the AppImage executable (`chmod +x Wisp_*.AppImage`) and run it.

### What's new

If you have an earlier version, Wisp offers this update in its own window: Update now installs it and restarts where you were.

- **Friends get in more reliably**: some computers couldn't look up which port a server's public address uses, so joining failed although the server was up. The host's Wisp now sends the port along, and when a join still fails, the report says what was tried and what answered.
- **Roles show up for the people who have them**: a friend with a role sees your server on their Servers page, with how it's doing, a way in, and what their role lets them manage.
- **Updates don't get stuck at 0 B**: Wisp passes over download addresses that never answer, and a slow or stalled download carries on over another connection. You'll notice it from the next update on, since this one still arrives the old way.

### New in 0.3.0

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
