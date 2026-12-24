//! An account of the phone's own, for someone who only plays on it. No computer has its key, so
//! everything a computer's Wisp does for the others is done here: asking and answering friends,
//! the party, saying it's on, and being found by code and by gamertag. It lives on this phone only.

use super::*;
use wisp_core::friend_codes::{FriendCard, Typed};
use wisp_core::friend_names;
use wisp_core::social::{Party, Profile};

/// How long goodbyes may take when the app leaves the screen: iOS gives it little time.
const GOODBYE: Duration = Duration::from_secs(3);
const NO_WAY_OUT: &str = "That didn't go through. Check your internet and try again.";

#[derive(Default)]
pub struct Own {
    pub(super) servers: servers::Servers,
    /// When the cards others find us by were last put up.
    filed: SyncMutex<Option<i64>>,
}

fn key_shown(key: &str) -> String {
    social::parse_code(key).map(|key| friend_codes::code_of(&key)).unwrap_or_default()
}

fn text<'a>(params: &'a Value, name: &str) -> &'a str {
    params[name].as_str().unwrap_or_default()
}

impl Friends {
    pub fn is_own(&self) -> bool {
        self.0.own.is_some()
    }

    /// Who this account is: its gamertag, and the face friends see.
    pub fn be(&self, name: &str, face: Option<String>) {
        self.change(|data| {
            data.enabled = true;
            data.keys();
            data.profile = Profile { name: name.to_string(), face };
        });
        self.introduce();
        self.changed();
    }

    /// Friends hear what changed about us, and the cards others find us by follow.
    fn introduce(&self) {
        if let Some(own) = &self.0.own {
            *lock(&own.filed) = None;
        }
        let friends = self.clone();
        tokio::spawn(async move {
            friends.greet(false).await;
            friends.file_cards().await;
        });
    }

    /// Every few minutes while the app is open: friends see that we're on, and the cards stay up.
    pub(super) async fn beat(&self, hello: bool) {
        self.greet(hello).await;
        self.file_cards().await;
        self.changed();
    }

    async fn net(&self) -> Option<Arc<Net>> {
        self.connect().await;
        self.net_now().await
    }

    pub(super) async fn net_now(&self) -> Option<Arc<Net>> {
        self.0.net.lock().await.as_ref().map(|(net, _)| net.clone())
    }

    /// Puts up what our friend code and our gamertag lead to.
    async fn file_cards(&self) {
        let (Some(own), Some(net)) = (&self.0.own, self.net_now().await) else {
            return;
        };
        if lock(&own.filed).is_some_and(|at| now_ms() - at < friend_codes::REFILE_EVERY.as_millis() as i64) {
            return;
        }
        let (profile, findable, listed) = {
            let data = lock(&self.0.data);
            (data.profile.clone(), data.findable_by_name, data.listed_name.clone())
        };
        let Ok(card) = friend_codes::card_event(net.keys(), &profile, now_ms()) else {
            return;
        };
        if net.publish(&card).await.is_err() {
            return;
        }
        *lock(&own.filed) = Some(now_ms());
        let name = findable.then(|| friend_names::tidy(&profile.name)).flatten();
        if let Some(old) = listed.filter(|old| Some(old) != name.as_ref()) {
            self.take_back(&net, &old).await;
        }
        if let Some(name) = name {
            if let Ok(card) = friend_names::card_event(net.keys(), &name, &profile, now_ms()) {
                if net.publish(&card).await.is_ok() {
                    self.change(|data| data.listed_name = Some(name));
                }
            }
        }
    }

    /// Nobody finds us by this name any more.
    async fn take_back(&self, net: &Net, name: &str) {
        if let Ok(event) = friend_names::withdraw_event(net.keys(), name) {
            if net.publish(&event).await.is_ok() {
                self.change(|data| data.listed_name = None);
            }
        }
    }

    /// Sends the same to several at once.
    async fn send_all(&self, codes: Vec<String>, message: &Message) {
        let sends: Vec<_> = codes
            .into_iter()
            .map(|code| {
                let (friends, message) = (self.clone(), message.clone());
                tokio::spawn(async move { friends.send(&code, &message).await })
            })
            .collect();
        for sending in sends {
            let _ = sending.await;
        }
    }

    fn codes(&self) -> Vec<String> {
        lock(&self.0.data).friends.iter().map(|friend| friend.code.clone()).collect()
    }

    /// The app leaves the screen: friends see us go, rather than a few minutes later.
    pub(super) async fn goodbye(&self) {
        let seen = !matches!(lock(&self.0.data).availability, Availability::Invisible);
        if self.is_own() && seen && self.0.net.lock().await.is_some() {
            let profile = lock(&self.0.data).profile.clone();
            let message = Message::Presence { profile, status: Status::Offline, hosting: Vec::new(), hello: false, availability: Availability::Online, note: None, sent: Some(now_ms()), groups: true };
            let _ = tokio::time::timeout(GOODBYE, self.send_all(self.codes(), &message)).await;
        }
    }

    /// The account goes for good: friends are told, and nobody finds it any more.
    pub async fn leave_for_good(&self) {
        let work = async {
            let Some(net) = self.net().await else {
                return;
            };
            let groups: Vec<String> = lock(&self.0.data).parties.iter().map(|party| party.id.clone()).collect();
            for id in groups {
                self.leave_party(Some(&id)).await;
            }
            self.send_all(self.codes(), &Message::Remove).await;
            let listed = lock(&self.0.data).listed_name.clone();
            if let Some(listed) = listed {
                self.take_back(&net, &listed).await;
            }
        };
        let _ = tokio::time::timeout(Duration::from_secs(10), work).await;
    }

    /// A line from Wisp in a conversation ("You're friends now"), or a card (an invite).
    fn note(&self, conversation: &str, from: &str, text: &str, kind: ChatKind) {
        let now = now_ms();
        let message = ChatMessage { kind, ..ChatMessage::new(wisp_core::journal::new_id(now), from, text, now) };
        self.change_chat(|log| log.add(conversation, message));
        self.chat_changed(conversation);
    }

    /// What a friend's message changed, as far as only our computer would have seen to it.
    pub(super) async fn see_to(&self, applied: &Applied) {
        if !self.is_own() {
            return;
        }
        match applied {
            Applied::BecameFriends { code, name, .. } => {
                self.note(&format!("friend:{code}"), code, &format!("You and {name} are friends now. Say hi!"), ChatKind::Notice);
                self.send(code, &self.presence(true)).await;
            }
            Applied::Accepted { code, name } => {
                self.note(&format!("friend:{code}"), code, &format!("{name} accepted your request. Say hi!"), ChatKind::Notice);
                self.send(code, &self.presence(true)).await;
            }
            Applied::Removed { code } => {
                lock(&self.0.seen).remove(code);
                self.forget_servers_of(code, false);
            }
            Applied::Presence { .. } => self.look_over().await,
            Applied::Invited { from, party_id, party } => {
                self.note(&format!("friend:{from}"), from, &format!("Invited you to {party}"), ChatKind::PartyInvite { party_id: party_id.clone(), party_name: party.clone() });
            }
            Applied::PartyChanged { id } => self.share_party(id).await,
            Applied::PartyEnded { id, .. } => self.change_chat(|log| log.forget(&format!("party:{id}"))),
            Applied::ServerInvited { from, server } => {
                let card = lock(&self.0.data).server_invites.iter().rev().find(|invite| invite.from == *from && invite.server.name == *server).map(|invite| invite.server.clone());
                if let Some(server) = card {
                    self.note(&format!("friend:{from}"), from, &format!("Invited you to {}", server.name), ChatKind::ServerInvite { server });
                }
            }
            _ => {}
        }
    }

    /// Everyone in a group we lead hears how it is now.
    pub(super) async fn share_party(&self, id: &str) {
        let Some(me) = self.me() else {
            return;
        };
        let party = {
            let data = lock(&self.0.data);
            data.roster(id, &me, &data.profile.name)
        };
        if let Some(party) = party {
            self.send_all(party.others(&me), &Message::PartyUpdate { party }).await;
        }
    }

    /// What changed in our groups, said in their chats.
    pub(super) fn note_news(&self, before: &[Party], me: &str) {
        let news = lock(&self.0.data).party_news(before, me);
        for (conversation, about, words) in news {
            self.note(&conversation, &about, &words, ChatKind::Notice);
        }
    }

    async fn leave_party(&self, id: Option<&str>) {
        let Some(me) = self.me() else {
            return;
        };
        let Some(leaving) = self.change(|data| {
            let name = data.profile.name.clone();
            data.leave_party(id, &me, &name)
        }) else {
            return;
        };
        self.change_chat(|log| log.forget(&format!("party:{}", leaving.party.id)));
        self.send_all(leaving.to, &leaving.message).await;
    }

    /// Who a friend code (or a whole key) belongs to.
    async fn find_code(&self, typed: &str, me: &str) -> Result<(FriendCard, Option<&'static str>), String> {
        let card = match friend_codes::read(typed) {
            Typed::Nothing => return Err("That isn't a friend code. They look like K7M2-9QXA-4F2P.".into()),
            Typed::ServerCode => return Err("That's a server's join code, for Wisp on a computer.".into()),
            Typed::Key(key) => {
                let known = lock(&self.0.data).friend(&key).map(|friend| friend.profile.clone()).unwrap_or_default();
                FriendCard { key, name: known.name, face: known.face, at: 0 }
            }
            Typed::Short(code) => {
                let net = self.net().await.ok_or(NO_WAY_OUT)?;
                let found = friend_codes::resolve(net.client(), &code).await.map_err(|error| format!("Couldn't look it up: {error}"))?;
                found.ok_or_else(|| format!("Nobody has {code} yet. Check it with them: their Wisp puts it up when Friends is on."))?
            }
        };
        let already = lock(&self.0.data).already(me, &card.key);
        Ok((card, already))
    }

    async fn find_name(&self, typed: &str, me: &str) -> Result<Value, String> {
        let wanted = friend_names::tidy(typed).ok_or("Minecraft names are letters, numbers, spaces and underscores, up to 20.")?;
        let net = self.net().await.ok_or(NO_WAY_OUT)?;
        let cards = friend_names::resolve(net.client(), &wanted).await.map_err(|error| format!("Couldn't look it up: {error}"))?;
        let data = lock(&self.0.data);
        let found = cards.into_iter().map(|card| {
            let name = if card.name.is_empty() { &card.minecraft } else { &card.name };
            json!({ "key": card.key, "friendCode": key_shown(&card.key), "name": name, "face": card.face, "already": data.already(me, &card.key), "minecraft": card.minecraft, "seen": card.at })
        });
        Ok(found.collect::<Vec<_>>().into())
    }

    async fn add(&self, params: &Value, me: &str) -> Result<(), String> {
        let (found, already) = self.find_code(text(params, "code"), me).await?;
        match already {
            Some("me") => return Err("That's your own code.".into()),
            Some("friend") => return Err("You're already friends.".into()),
            Some("blocked") => return Err("You blocked them. Unblock them first.".into()),
            Some("asking") => return self.accept(&found.key).await,
            _ => {}
        }
        let code = found.key;
        self.change(|data| data.request(&code, me, now_ms())).map_err(|error| error.to_string())?;
        if !found.name.is_empty() {
            self.change(|data| {
                if let Some(request) = data.outgoing.iter_mut().find(|request| request.code == code) {
                    request.profile = Profile { name: found.name, face: found.face };
                }
            });
        }
        let profile = lock(&self.0.data).profile.clone();
        let note = Some(text(params, "note").trim().chars().take(200).collect::<String>()).filter(|note| !note.is_empty());
        if !self.send(&code, &Message::Request { profile, note }).await {
            self.change(|data| data.outgoing.retain(|request| request.code != code));
            return Err(NO_WAY_OUT.into());
        }
        Ok(())
    }

    async fn accept(&self, code: &str) -> Result<(), String> {
        let friend = self.change(|data| data.accept(code, now_ms())).ok_or("That request is gone.")?;
        let profile = lock(&self.0.data).profile.clone();
        self.send(code, &Message::Accept { profile }).await;
        self.note(&format!("friend:{code}"), code, &format!("You and {} are friends now. Say hi!", friend.profile.name), ChatKind::Notice);
        self.send(code, &self.presence(true)).await;
        Ok(())
    }

    /// Nothing more to do with someone, and nothing of theirs stays.
    fn let_go(&self, code: &str) {
        lock(&self.0.seen).remove(code);
        self.change_chat(|log| log.forget(&format!("friend:{code}")));
        self.forget_servers_of(code, true);
    }

    /// Something on the Friends page.
    pub(super) async fn do_own(&self, method: &str, params: &Value) -> Result<Value, String> {
        let me = self.me().ok_or("Friends is off.")?;
        let (code, party_id, conversation) = (text(params, "code"), text(params, "partyId"), text(params, "conversation"));
        let on = |name: &str| params[name].as_bool().unwrap_or(false);
        // What's sent needs a way out first.
        self.connect().await;
        match method {
            "look_up_friend" => {
                let (card, already) = self.find_code(code, &me).await?;
                return Ok(json!({ "key": card.key, "friendCode": key_shown(&card.key), "name": Some(card.name).filter(|name| !name.is_empty()), "face": card.face, "already": already, "minecraft": null, "seen": null }));
            }
            "find_friends_by_name" => return self.find_name(text(params, "name"), &me).await,
            "add_friend" => self.add(params, &me).await?,
            "accept_friend" => self.accept(code).await?,
            "decline_friend" => self.change(|data| data.decline(code)),
            "remove_friend" => {
                self.change(|data| data.remove(code));
                self.let_go(code);
                self.send(code, &Message::Remove).await;
            }
            "block_friend" => {
                let was_friend = self.change(|data| data.block(code, now_ms()));
                self.let_go(code);
                if was_friend {
                    self.send(code, &Message::Remove).await;
                }
            }
            "unblock_friend" => self.change(|data| data.unblock(code)),
            "set_friend_nickname" => self.change(|data| data.set_nickname(code, text(params, "nickname"))).then_some(()).ok_or("They aren't your friend anymore.")?,
            "set_friend_favorite" => drop(self.change(|data| data.set_favorite(code, on("favorite")))),
            "set_friend_muted" => drop(self.change(|data| data.set_muted(code, on("muted")))),
            "create_party" => drop(self.change(|data| data.create_party(text(params, "name"), &me, now_ms()))),
            "invite_to_party" => {
                let party = self.change(|data| {
                    let name = data.profile.name.clone();
                    data.ask_in(Some(party_id), code, &me, &name)
                })?;
                if !self.send(code, &Message::PartyInvite { party: party.clone() }).await {
                    return Err(NO_WAY_OUT.into());
                }
                self.send_all(party.others(&me), &Message::PartyAsked { party_id: party.id.clone(), code: code.to_string() }).await;
                self.note(&format!("friend:{code}"), &me, &format!("Invited them to {}", party.name), ChatKind::PartyInvite { party_id: party.id, party_name: party.name });
            }
            "join_party" => {
                let party = self.change(|data| data.join(party_id, &me)).ok_or("That invite is gone.")?;
                let name = lock(&self.0.data).profile.name.clone();
                self.send_all(party.others(&me), &Message::PartyJoin { party_id: party.id.clone(), name: Some(name), able: true }).await;
            }
            "decline_party" => self.change(|data| data.invites.retain(|invite| invite.party.id != party_id)),
            "leave_party" => self.leave_party(Some(party_id)).await,
            "edit_party" => {
                let picture = params["picture"].as_str().map(str::to_string);
                let before = lock(&self.0.data).parties.clone();
                self.change(|data| data.edit_party(party_id, &me, text(params, "name"), picture, on("open")))?;
                self.note_news(&before, &me);
                self.share_party(party_id).await;
            }
            "put_out_of_party" => {
                let before = lock(&self.0.data).parties.clone();
                self.change(|data| data.put_out(party_id, code, &me))?;
                self.note_news(&before, &me);
                self.share_party(party_id).await;
                let party = lock(&self.0.data).party(party_id).cloned();
                if let Some(party) = party {
                    self.send(code, &Message::PartyUpdate { party }).await;
                }
            }
            "decline_server_invite" => {
                let (from, server) = (text(params, "from"), text(params, "serverId"));
                self.change(|data| data.server_invites.retain(|invite| !(invite.from == from && invite.server.id == server)));
            }
            "set_availability" => {
                let availability = serde_json::from_value(params["availability"].clone()).map_err(|_| "Wisp doesn't know that one.")?;
                self.change(|data| data.availability = availability);
                self.introduce();
            }
            "set_status_text" => {
                self.change(|data| data.set_status_text(text(params, "text")));
                self.introduce();
            }
            "set_read_receipts" => self.change(|data| data.read_receipts = on("on")),
            "set_findable_by_name" => {
                self.change(|data| data.findable_by_name = on("on"));
                self.introduce();
            }
            "set_server_chat_muted" | "forget_server_chat" | "retry_chat" | "delete_chat_message" => self.do_there(method, conversation, params)?,
            _ => return Err("That needs Wisp on a computer.".into()),
        }
        self.changed();
        Ok(Value::Null)
    }
}
