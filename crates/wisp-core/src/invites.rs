//! Invite links: `https://…/invite/#K7M2-9QXA-4F2P` adds a friend, `https://…/invite/#WISP-…` joins
//! a server. The page they open hands the code to Wisp (as `wisp://invite/<code>`), or shows it to
//! someone who doesn't have Wisp yet. The code is after the `#`, which browsers keep to themselves:
//! the website never learns who was invited to what.
//!
//! A link only ever opens a window that says who or what it is. Nothing is sent, joined or
//! downloaded until the player presses the button there.

use crate::friend_codes::Typed;

/// The page a link opens, up to the code.
pub const PAGE: &str = "https://wisp-site-ashen.vercel.app/invite/#";
/// What the page hands to Wisp, up to the code.
pub const APP: &str = "wisp://invite/";

/// The link that shares a friend code or a server's join code.
pub fn link(code: &str) -> String {
    format!("{PAGE}{code}")
}

/// The code in an invite link, tidied up (a server's starts with `WISP-`), or None when it isn't one.
pub fn read(link: &str) -> Option<String> {
    let link = link.trim();
    let rest = [PAGE, "https://wisp-site-ashen.vercel.app/invite#", APP].iter().find_map(|start| {
        let head = link.get(..start.len())?;
        head.eq_ignore_ascii_case(start).then(|| &link[start.len()..])
    })?;
    let code = rest.trim_end_matches('/');
    // Codes only: a full key or anything longer isn't something Wisp puts in a link.
    if code.len() > 24 {
        return None;
    }
    match crate::friend_codes::read(code) {
        Typed::Short(code) => Some(code),
        Typed::ServerCode => crate::codes::normalize(code),
        Typed::Key(_) | Typed::Nothing => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_reads_back_as_its_code() {
        for code in ["K7M2-9QXA-4F2P", "WISP-7K2M-9QXA-4F2P"] {
            assert_eq!(read(&link(code)).as_deref(), Some(code));
            assert_eq!(read(&format!("{APP}{code}")).as_deref(), Some(code));
            assert_eq!(read(&format!("{APP}{code}/")).as_deref(), Some(code), "Windows adds a slash");
            assert_eq!(read(&format!("{APP}{}", code.to_lowercase())).as_deref(), Some(code));
        }
    }

    #[test]
    fn anything_else_is_no_invite() {
        for text in [
            "",
            "wisp://invite/",
            "wisp://invite/hello",
            "wisp://link/K7M2-9QXA-4F2P",
            "https://evil.example/invite/#K7M2-9QXA-4F2P",
            "https://wisp-site-ashen.vercel.app.evil.example/invite/#K7M2-9QXA-4F2P",
            "wisp://invite/K7M2-9QXA-4F2P?then=join",
            "wisp://invite/K7M2-9QXA-4F2P-and-a-lot-more-after-it",
            "K7M2-9QXA-4F2P",
            "wisp://invité/K7M2-9QXA-4F2P",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
