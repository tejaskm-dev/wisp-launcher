//! Roles: what the players a host trusts may do on their server. A role is a set of powers
//! (kick, ban, change game mode, ...); a member is a player given a role. How a server enforces
//! them depends on what it runs:
//!
//! - Plugin servers (Paper, Purpur, Folia, Spigot) check a permission for every vanilla command,
//!   so each role becomes a LuckPerms group with exactly those permissions.
//! - Fabric and Quilt do the same with LuckPerms and Vanilla Permissions (which makes vanilla
//!   commands ask for permissions).
//! - Vanilla, Forge and NeoForge can only tell operators by level, so a role becomes the lowest
//!   operator level that covers its powers.
//!
//! A role with the Operator power makes its members operators everywhere. LuckPerms is told
//! through the server's console, so commands for a stopped server wait in a queue until it's up.

use serde::{Deserialize, Serialize};

use crate::instances::Loader;

use super::software::Software;

/// Something a role lets its members do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Power {
    /// Everything, the way an operator can: make it the Admin role's.
    Operator,
    Kick,
    Ban,
    Whitelist,
    GameMode,
    Teleport,
    Give,
    TimeWeather,
    /// From their own Wisp: the server's console (any command).
    WispConsole,
    /// From their own Wisp: start, stop and restart the server.
    WispPower,
}

impl Power {
    pub const ALL: [Power; 10] = [Power::Operator, Power::Kick, Power::Ban, Power::Whitelist, Power::GameMode, Power::Teleport, Power::Give, Power::TimeWeather, Power::WispConsole, Power::WispPower];

    /// The permissions LuckPerms grants for it (the vanilla commands' own nodes, which plugin
    /// servers and Vanilla Permissions check).
    pub fn nodes(self) -> &'static [&'static str] {
        match self {
            Self::Kick => &["minecraft.command.kick"],
            Self::Ban => &["minecraft.command.ban", "minecraft.command.ban-ip", "minecraft.command.banlist", "minecraft.command.pardon", "minecraft.command.pardon-ip"],
            Self::Whitelist => &["minecraft.command.whitelist"],
            Self::GameMode => &["minecraft.command.gamemode"],
            Self::Teleport => &["minecraft.command.teleport", "minecraft.command.tp"],
            Self::Give => &["minecraft.command.give", "minecraft.command.clear"],
            Self::TimeWeather => &["minecraft.command.time", "minecraft.command.weather"],
            Self::Operator | Self::WispConsole | Self::WispPower => &[],
        }
    }

    /// The operator level a server that only knows levels needs for it.
    fn level(self) -> u8 {
        match self {
            Self::Operator => 4,
            Self::Kick | Self::Ban | Self::Whitelist => 3,
            Self::GameMode | Self::Teleport | Self::Give | Self::TimeWeather => 2,
            Self::WispConsole | Self::WispPower => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Role {
    /// Stays the same when it's renamed: LuckPerms' group is named after it.
    pub id: String,
    pub name: String,
    pub powers: Vec<Power>,
}

impl Role {
    pub fn has(&self, power: Power) -> bool {
        self.powers.contains(&power)
    }

    /// The LuckPerms group for it.
    pub fn group(&self) -> String {
        format!("wisp-{}", self.id)
    }

    /// The operator level it needs where servers only know levels (None: not an operator).
    pub fn level(&self) -> Option<u8> {
        self.powers.iter().map(|power| power.level()).max().filter(|level| *level > 0)
    }

    fn nodes(&self) -> Vec<&'static str> {
        self.powers.iter().flat_map(|power| power.nodes().iter().copied()).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    /// As the player writes it.
    pub name: String,
    pub role: String,
    /// Their friend code, when they're a friend with Wisp: then they can use their role from
    /// their own Wisp too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend: Option<String>,
}

/// A server's roles, who has them, and what Wisp still has to tell the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Roles {
    pub roles: Vec<Role>,
    #[serde(default)]
    pub members: Vec<Member>,
    /// Players Wisp made operators for their role (so it knows whose operator status to take
    /// back, and leaves operators the host made by hand alone).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opped: Vec<String>,
    /// LuckPerms commands for when the server is next up.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queued: Vec<String>,
    /// LuckPerms isn't out for this server's Minecraft version yet: roles go by operator levels
    /// until it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub levels_only: bool,
}

impl Default for Roles {
    fn default() -> Self {
        Self { roles: defaults(), members: Vec::new(), opped: Vec::new(), queued: Vec::new(), levels_only: false }
    }
}

/// The roles every server starts with.
pub fn defaults() -> Vec<Role> {
    vec![
        Role { id: "admin".into(), name: "Admin".into(), powers: vec![Power::Operator, Power::WispConsole, Power::WispPower] },
        Role { id: "moderator".into(), name: "Moderator".into(), powers: vec![Power::Kick, Power::Ban, Power::Whitelist, Power::Teleport] },
        Role { id: "builder".into(), name: "Builder".into(), powers: vec![Power::GameMode, Power::Teleport, Power::TimeWeather] },
    ]
}

/// How a server enforces roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Enforcement {
    /// LuckPerms groups, with Vanilla Permissions on Fabric and Quilt.
    LuckPerms { vanilla_permissions: bool },
    /// Operator levels only.
    Levels,
}

pub fn enforcement(loader: Loader, software: Option<Software>) -> Enforcement {
    match (software, loader) {
        (Some(_), _) => Enforcement::LuckPerms { vanilla_permissions: false },
        (None, Loader::Fabric | Loader::Quilt) => Enforcement::LuckPerms { vanilla_permissions: true },
        _ => Enforcement::Levels,
    }
}

/// Modrinth projects that enforce roles there.
pub const LUCKPERMS: &str = "luckperms";
pub const VANILLA_PERMISSIONS: &str = "vanilla-permissions";

impl Roles {
    pub fn role(&self, id: &str) -> Option<&Role> {
        self.roles.iter().find(|role| role.id == id)
    }

    pub fn member(&self, name: &str) -> Option<&Member> {
        self.members.iter().find(|member| member.name.eq_ignore_ascii_case(name))
    }

    /// A member's role.
    pub fn role_of(&self, name: &str) -> Option<&Role> {
        self.member(name).and_then(|member| self.role(&member.role))
    }

    /// Whether a member may do something (from their own Wisp).
    pub fn may(&self, name: &str, power: Power) -> bool {
        self.role_of(name).is_some_and(|role| role.has(power) || role.has(Power::Operator))
    }

    /// How this server's roles are enforced now: `best`, or operator levels while what that
    /// needs isn't out for its version.
    pub fn enforced_by(&self, best: Enforcement) -> Enforcement {
        if self.levels_only { Enforcement::Levels } else { best }
    }

    /// The operator level each member should have: their role's where servers only know
    /// levels, else only for Operator roles.
    pub fn levels(&self, enforcement: Enforcement) -> Vec<(String, u8)> {
        self.members
            .iter()
            .filter_map(|member| {
                let role = self.role(&member.role)?;
                let level = match enforcement {
                    Enforcement::Levels => role.level()?,
                    Enforcement::LuckPerms { .. } => role.has(Power::Operator).then_some(4)?,
                };
                Some((member.name.clone(), level))
            })
            .collect()
    }

    /// Whether any role needs LuckPerms here (a non-operator power with nodes).
    pub fn needs_luckperms(&self, enforcement: Enforcement) -> bool {
        matches!(enforcement, Enforcement::LuckPerms { .. })
            && self.members.iter().any(|member| self.role(&member.role).is_some_and(|role| !role.has(Power::Operator) && !role.nodes().is_empty()))
    }
}

/// The LuckPerms commands that make a role's group what it should be, from what it was (None:
/// it's new).
pub fn group_commands(before: Option<&Role>, after: &Role) -> Vec<String> {
    let group = after.group();
    let mut commands = Vec::new();
    if before.is_none() {
        commands.push(format!("lp creategroup {group}"));
    }
    let had: Vec<&str> = before.map(Role::nodes).unwrap_or_default();
    let has = after.nodes();
    for node in &has {
        if !had.contains(node) || before.is_none() {
            commands.push(format!("lp group {group} permission set {node} true"));
        }
    }
    for node in had {
        if !has.contains(&node) {
            commands.push(format!("lp group {group} permission unset {node}"));
        }
    }
    commands
}

/// Every command that sets up all the roles' groups from nothing.
pub fn all_group_commands(roles: &Roles) -> Vec<String> {
    roles.roles.iter().filter(|role| !role.has(Power::Operator)).flat_map(|role| group_commands(None, role)).collect()
}

/// Puts a player in a role's group (None: in none of Wisp's), taking them out of the one they
/// were in.
pub fn member_commands(name: &str, before: Option<&Role>, after: Option<&Role>) -> Vec<String> {
    let mut commands = Vec::new();
    if let Some(before) = before.filter(|before| after.is_none_or(|after| after.id != before.id)) {
        commands.push(format!("lp user {name} parent remove {}", before.group()));
    }
    if let Some(after) = after.filter(|after| !after.has(Power::Operator)) {
        commands.push(format!("lp user {name} parent add {}", after.group()));
    }
    commands
}

/// A role id from its name: lower-case letters, digits and dashes, unique among `taken`.
pub fn new_id(name: &str, taken: &[Role]) -> String {
    let mut base: String = name.trim().to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    while base.contains("--") {
        base = base.replace("--", "-");
    }
    let base = base.trim_matches('-').chars().take(24).collect::<String>();
    let base = if base.is_empty() { "role".to_string() } else { base };
    let mut id = base.clone();
    let mut number = 2;
    while taken.iter().any(|role| role.id == id) {
        id = format!("{base}-{number}");
        number += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_the_strongest_power() {
        let roles = defaults();
        assert_eq!(roles[0].level(), Some(4), "Admin is a full operator");
        assert_eq!(roles[1].level(), Some(3), "kicking and banning needs level 3");
        assert_eq!(roles[2].level(), Some(2), "game mode and teleport need level 2");
        let wisp_only = Role { id: "helper".into(), name: "Helper".into(), powers: vec![Power::WispPower] };
        assert_eq!(wisp_only.level(), None, "a role that only works from Wisp isn't an operator");
    }

    #[test]
    fn plugin_servers_use_luckperms_and_vanilla_ones_use_levels() {
        assert_eq!(enforcement(Loader::Vanilla, Some(Software::Paper)), Enforcement::LuckPerms { vanilla_permissions: false });
        assert_eq!(enforcement(Loader::Fabric, None), Enforcement::LuckPerms { vanilla_permissions: true });
        assert_eq!(enforcement(Loader::NeoForge, None), Enforcement::Levels);
        assert_eq!(enforcement(Loader::Vanilla, None), Enforcement::Levels);

        let mut roles = Roles::default();
        roles.members.push(Member { name: "Alex".into(), role: "moderator".into(), friend: None });
        roles.members.push(Member { name: "Steve".into(), role: "admin".into(), friend: None });
        assert_eq!(roles.levels(Enforcement::Levels), vec![("Alex".into(), 3), ("Steve".into(), 4)]);
        assert_eq!(roles.levels(Enforcement::LuckPerms { vanilla_permissions: false }), vec![("Steve".into(), 4)], "only Admins are operators where LuckPerms decides");
        assert!(roles.needs_luckperms(Enforcement::LuckPerms { vanilla_permissions: false }));
        assert!(!roles.needs_luckperms(Enforcement::Levels));
        // Without a LuckPerms for the version, a moderator still gets the level that covers it.
        let best = Enforcement::LuckPerms { vanilla_permissions: true };
        assert_eq!(roles.enforced_by(best), best);
        roles.levels_only = true;
        assert_eq!(roles.levels(roles.enforced_by(best)), vec![("Alex".into(), 3), ("Steve".into(), 4)]);
    }

    #[test]
    fn luckperms_hears_only_what_changed() {
        let before = defaults()[1].clone();
        let mut after = before.clone();
        after.powers.retain(|power| *power != Power::Teleport);
        after.powers.push(Power::GameMode);
        let commands = group_commands(Some(&before), &after);
        assert_eq!(
            commands,
            vec![
                "lp group wisp-moderator permission set minecraft.command.gamemode true",
                "lp group wisp-moderator permission unset minecraft.command.teleport",
                "lp group wisp-moderator permission unset minecraft.command.tp",
            ]
        );
        let fresh = group_commands(None, &after);
        assert_eq!(fresh[0], "lp creategroup wisp-moderator");

        let roles = defaults();
        assert_eq!(member_commands("Alex", Some(&roles[1]), Some(&roles[2])), vec!["lp user Alex parent remove wisp-moderator", "lp user Alex parent add wisp-builder"]);
        assert_eq!(member_commands("Alex", Some(&roles[1]), None), vec!["lp user Alex parent remove wisp-moderator"]);
        assert!(member_commands("Alex", None, Some(&roles[0])).is_empty(), "Admins are operators, not a group");
    }

    #[test]
    fn members_use_wisp_powers_by_role() {
        let mut roles = Roles::default();
        roles.members.push(Member { name: "Alex".into(), role: "moderator".into(), friend: Some("WISP-FRIEND".into()) });
        roles.members.push(Member { name: "Steve".into(), role: "admin".into(), friend: None });
        assert!(roles.may("alex", Power::Kick), "names match in any case");
        assert!(!roles.may("Alex", Power::WispConsole));
        assert!(roles.may("Steve", Power::WispConsole));
        assert!(roles.may("Steve", Power::Give), "an Operator role may do everything");
        assert!(!roles.may("Notch", Power::Kick));
    }

    #[test]
    fn role_ids_are_tidy_and_unique() {
        let roles = defaults();
        assert_eq!(new_id("Event Helpers!", &roles), "event-helpers");
        assert_eq!(new_id("Moderator", &roles), "moderator-2");
        assert_eq!(new_id("  ", &roles), "role");
    }
}
