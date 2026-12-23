//! Where players are and what time it is, asked in the server's own console while somebody
//! watches. The answers are Wisp's: they don't show in the console it shows the owner.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

// Each is answered with a line for everyone who's on. The game writes those in its own log too,
// so nothing is asked more often than it's needed.
const WHERE: &str = "execute as @a run data get entity @s Pos";
const TURNED: &str = "execute as @a run data get entity @s Rotation";
const PLACE: &str = "execute as @a run data get entity @s Dimension";
/// After this long without anybody moving, they're looked at less often.
const STILL: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    pub name: String,
    pub at: [f64; 3],
    /// Which way they look: around (0 south, 90 west) and down, in degrees.
    pub turn: [f32; 2],
    pub dimension: String,
}

#[derive(Debug, Default)]
pub struct Live {
    players: HashMap<String, Player>,
    pub time: Option<i64>,
    /// This version keeps the time by a clock for each world.
    clocks: bool,
    moved: Option<Instant>,
}

impl Live {
    /// What to ask this time. It's this function's turn twice a second.
    pub fn ask(&self, turn: u32, anyone: bool) -> Vec<&'static str> {
        let mut ask = Vec::new();
        if anyone && (turn.is_multiple_of(4) || self.moved.is_none_or(|moved| moved.elapsed() < STILL)) {
            ask.push(WHERE);
            if turn.is_multiple_of(2) {
                ask.push(TURNED);
            }
        }
        if turn.is_multiple_of(8) {
            if anyone {
                ask.push(PLACE);
            }
            ask.push(if self.clocks { "time query time" } else { "time query daytime" });
        }
        ask
    }

    /// Takes in a console line. Whether it was an answer to what Wisp asked.
    pub fn hear(&mut self, line: &str) -> bool {
        let message = line.split_once("]: ").map_or(line, |(_, message)| message).trim();
        let message = message.strip_prefix("System chat: ").unwrap_or(message);
        if message == "No entity was found" {
            return true;
        }
        if message.starts_with("Can't find element 'minecraft:daytime'") {
            self.clocks = true;
            return true;
        }
        if message.ends_with("daytime<--[HERE]") {
            return true;
        }
        if let Some((clock, ticks)) = message.strip_prefix("Clock ").and_then(|rest| rest.split_once(" is at ")) {
            if clock == "minecraft:overworld" {
                self.time = ticks.split_whitespace().next().and_then(|ticks| ticks.parse::<i64>().ok()).map(|ticks| ticks.rem_euclid(24000)).or(self.time);
            }
            return true;
        }
        if let Some(time) = message.strip_prefix("The time is ").and_then(|time| time.split_whitespace().next()?.trim_end_matches('t').parse::<i64>().ok()) {
            self.time = Some(time.rem_euclid(24000));
            return true;
        }
        let Some((who, data)) = message.split_once(" has the following entity data: ") else { return false };
        // A role shows before the name.
        let Some(name) = who.split_whitespace().next_back() else { return false };
        let numbers: Option<Vec<f64>> = data.strip_prefix('[').and_then(|list| list.strip_suffix(']')).map(|list| list.split(',').filter_map(|number| number.trim().trim_end_matches(['d', 'f']).parse().ok()).collect());
        let player = self.players.entry(name.to_string()).or_insert_with(|| Player { name: name.to_string(), dimension: "minecraft:overworld".into(), ..Player::default() });
        let before = (player.at, player.turn);
        match numbers.as_deref() {
            Some(&[x, y, z]) => player.at = [x, y, z],
            Some(&[around, down]) => player.turn = [around as f32, down as f32],
            None if data.starts_with('"') => player.dimension = data.trim_matches('"').to_string(),
            _ => return false,
        }
        if before != (player.at, player.turn) {
            self.moved = Some(Instant::now());
        }
        true
    }

    /// The ones who are on and whose place is known.
    pub fn players(&mut self, on: &[String]) -> Vec<Player> {
        self.players.retain(|name, _| on.contains(name));
        let mut players: Vec<Player> = self.players.values().filter(|player| player.at != [0.0; 3]).cloned().collect();
        players.sort_by(|one, other| one.name.cmp(&other.name));
        players
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_with_clocks_are_asked_their_way() {
        let mut live = Live::default();
        assert_eq!(live.ask(0, false), ["time query daytime"]);
        assert!(live.hear("[01:11:31] [Server thread/INFO]: System chat: Can't find element 'minecraft:daytime' of type 'minecraft:timeline'"));
        assert!(live.hear("[01:11:31] [Server thread/INFO]: System chat: ...ry daytime<--[HERE]"));
        assert_eq!(live.ask(8, false), ["time query time"]);
        assert!(live.hear("[01:11:34] [Server thread/INFO]: System chat: Clock minecraft:overworld is at 30434 tick(s)"));
        assert!(live.hear("[01:11:34] [Server thread/INFO]: System chat: Clock minecraft:the_end is at 12 tick(s)"));
        assert_eq!(live.time, Some(6434));
    }

    #[test]
    fn nobody_moving_is_asked_about_less() {
        let mut live = Live::default();
        assert_eq!(live.ask(1, true), [WHERE]);
        assert_eq!(live.ask(2, true), [WHERE, TURNED]);
        live.moved = Instant::now().checked_sub(STILL);
        assert_eq!(live.ask(1, true), [""; 0]);
        assert_eq!(live.ask(4, true), [WHERE, TURNED]);
        live.hear("[12:00:00] [Server thread/INFO]: Alex has the following entity data: [12.5d, 64.0d, -3.25d]");
        assert_eq!(live.ask(1, true), [WHERE]);
    }

    #[test]
    fn answers_say_where_everyone_is() {
        let mut live = Live::default();
        assert!(live.hear("[12:00:00] [Server thread/INFO]: Alex has the following entity data: [12.5d, 64.0d, -3.25d]"));
        assert!(live.hear("[12:00:00 INFO]: [Owner] Alex has the following entity data: [90.0f, 12.5f]"));
        assert!(live.hear("[12:00:00] [Server thread/INFO]: Alex has the following entity data: \"minecraft:the_nether\""));
        assert!(live.hear("[12:00:00] [Server thread/INFO]: The time is 30000"));
        assert!(live.hear("[12:00:00] [Server thread/INFO]: No entity was found"));
        assert!(!live.hear("[12:00:00] [Server thread/INFO]: <Alex> The time is now"));
        assert!(!live.hear("[12:00:00] [Server thread/INFO]: Alex joined the game"));
        assert_eq!(live.time, Some(6000));
        let players = live.players(&["Alex".into()]);
        assert_eq!(players, vec![Player { name: "Alex".into(), at: [12.5, 64.0, -3.25], turn: [90.0, 12.5], dimension: "minecraft:the_nether".into() }]);
        assert!(live.players(&[]).is_empty());
    }
}
