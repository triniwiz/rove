//! The account's friends, and what they are doing.

use serde::{Deserialize, Serialize};

use crate::games::Remote;
use crate::Result;

const SERVICE: &str = "Xbox friends";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub id: String,
    pub gamertag: String,
    pub online: bool,
    pub favorite: bool,
    /// Such as the game they play, or when they were last seen.
    pub activity: String,
    /// The address of a square picture.
    pub image: Option<String>,
}

impl Remote {
    /// Those who are online first, and favorites before the others.
    pub fn friends(&self) -> Result<Vec<Friend>> {
        #[derive(Deserialize)]
        struct Answer {
            people: Vec<Person>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Person {
            xuid: String,
            gamertag: String,
            unique_modern_gamertag: Option<String>,
            presence_state: Option<String>,
            presence_text: Option<String>,
            display_pic_raw: Option<String>,
            #[serde(default)]
            is_favorite: bool,
        }
        let url = format!("{}/users/me/people/social/decoration/presenceDetail", self.endpoints.people);
        let headers = [
            ("Authorization", self.authorization.as_str()),
            ("x-xbl-contract-version", "5"),
            ("Accept-Language", "en-US"),
        ];
        let answer: Answer = self.http.get(SERVICE, &url, &headers)?.ok()?.json()?;
        let mut friends: Vec<Friend> = answer
            .people
            .into_iter()
            .map(|p| Friend {
                id: p.xuid,
                gamertag: p.unique_modern_gamertag.filter(|t| !t.is_empty()).unwrap_or(p.gamertag),
                online: p.presence_state.as_deref() == Some("Online"),
                favorite: p.is_favorite,
                activity: p.presence_text.unwrap_or_default(),
                image: p.display_pic_raw.filter(|i| !i.is_empty()).map(|i| format!("{i}&w=208&h=208")),
            })
            .collect();
        friends.sort_by_key(|f| (!f.online, !f.favorite, f.gamertag.to_lowercase()));
        Ok(friends)
    }
}
