//! Whose gamertag it is, before someone goes by it. It's looked up, not signed in with: that it's
//! theirs isn't shown by this, so friends still go by the friend code.

use base64::Engine as _;
use serde_json::{Value, json};
use wisp_core::friend_names;
use wisp_core::hosting::gamertags;

/// The gamertag as Xbox writes it, with the face of the skin worn on it. `known` is null when Xbox
/// couldn't be asked, and it stays as it was typed.
pub async fn look_up(typed: &str) -> Result<Value, String> {
    let typed = typed.trim().trim_start_matches('.');
    if friend_names::tidy(typed).is_none() {
        return Err("Gamertags are letters, numbers and spaces.".into());
    }
    let client = wisp_core::http_client().map_err(|error| error.to_string())?;
    let found = match gamertags::look_up(&client, &typed.replace('#', "")).await {
        Ok(Some(found)) => found,
        Ok(None) => return Err(format!("Nobody goes by {typed} on Xbox. Check how it's written in Minecraft, under your profile.")),
        Err(_) => return Ok(json!({ "name": typed, "face": null, "known": null })),
    };
    let skin = gamertags::skin(&client, found.xuid).await;
    let face = skin.and_then(|png| wisp_core::skins::face_png(&png)).map(|face| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(face)));
    Ok(json!({ "name": found.tag, "face": face, "known": true }))
}
