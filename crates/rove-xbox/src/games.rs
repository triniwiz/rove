//! What is installed on a console, and starting it there.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::http::{Http, Response};
use crate::util::uuid;
use crate::{Error, Result};

const REMOTE: &str = "Xbox remote management";
const STORE: &str = "Microsoft Store";
/// The store refuses longer lists.
const STORE_BATCH: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Game,
    App,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// An ISO 8601 time, when it's known.
    pub last_played: Option<String>,
    /// The address of a square picture.
    pub image: Option<String>,
}

/// Where the services live. Tests point these at a local server.
#[derive(Debug, Clone)]
pub struct Endpoints {
    remote: String,
    store: String,
    pub(crate) people: String,
}

impl Endpoints {
    pub fn at(base: &str) -> Self {
        Self { remote: base.into(), store: base.into(), people: base.into() }
    }
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            remote: "https://xccs.xboxlive.com".into(),
            store: "https://displaycatalog.mp.microsoft.com".into(),
            people: "https://peoplehub.xboxlive.com".into(),
        }
    }
}

/// Xbox Live: the account's consoles, whether or not they're streaming, and its friends.
#[derive(Clone)]
pub struct Remote {
    pub(crate) http: Http,
    pub(crate) endpoints: Endpoints,
    pub(crate) authorization: String,
}

impl Remote {
    /// `authorization` comes from [`crate::auth::Auth::live_authorization`].
    pub fn new(endpoints: Endpoints, authorization: String) -> Self {
        Self { http: Http::new(), endpoints, authorization }
    }

    /// Games first, the last played ones before the others.
    pub fn games(&self, console_id: &str) -> Result<Vec<Game>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Installed {
            one_store_product_id: Option<String>,
            name: Option<String>,
            content_type: Option<String>,
            last_active_time: Option<String>,
        }
        let url = format!("{}/lists/installedApps?deviceId={console_id}", self.endpoints.remote);
        let result = result_of(self.http.get(REMOTE, &url, &self.headers())?)?;
        let installed: Vec<Installed> = serde_json::from_value(result).map_err(|_| unexpected("games"))?;
        let mut games: Vec<Game> = installed
            .into_iter()
            .filter_map(|item| {
                let kind = match item.content_type.as_deref() {
                    Some("Game") => Kind::Game,
                    Some("App") => Kind::App,
                    _ => return None,
                };
                Some(Game {
                    id: item.one_store_product_id.filter(|id| !id.is_empty())?,
                    name: item.name?,
                    kind,
                    last_played: item.last_active_time,
                    image: None,
                })
            })
            .collect();
        games.sort_by(|a, b| {
            (a.kind.cmp(&b.kind))
                .then_with(|| b.last_played.cmp(&a.last_played))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let mut images = self.images(&games);
        for game in &mut games {
            game.image = images.remove(&game.id);
        }
        Ok(games)
    }

    /// Starts a game or app. The console has to be on.
    pub fn launch(&self, console_id: &str, game_id: &str) -> Result<()> {
        let game = json!({ "oneStoreProductId": game_id });
        self.command(console_id, "Shell", "ActivateApplicationWithOneStoreProductId", game)
    }

    /// Fills in the text box that is open on the console.
    pub fn type_text(&self, console_id: &str, text: &str) -> Result<()> {
        self.command(console_id, "Shell", "InjectString", json!({ "replacementString": text }))
    }

    /// Turns the console off, or puts it in standby if that's how it is set up.
    pub fn turn_off(&self, console_id: &str) -> Result<()> {
        self.command(console_id, "Power", "TurnOff", json!({}))
    }

    fn command(&self, console_id: &str, kind: &str, command: &str, parameters: Value) -> Result<()> {
        let body = json!({
            "destination": "Xbox",
            "type": kind,
            "command": command,
            "sessionId": uuid(),
            "sourceId": "com.microsoft.smartglass",
            "parameters": [parameters],
            "linkedXboxId": console_id,
        });
        let url = format!("{}/commands", self.endpoints.remote);
        result_of(self.http.post(REMOTE, &url, &self.headers(), &body)?).map(drop)
    }

    /// Pictures by product. Games are still useful without them, so problems are only logged.
    fn images(&self, games: &[Game]) -> HashMap<String, String> {
        let mut images = HashMap::new();
        for batch in games.chunks(STORE_BATCH) {
            let ids: Vec<&str> = batch.iter().map(|g| g.id.as_str()).collect();
            let url = format!(
                "{}/v7.0/products?bigIds={}&market=US&languages=en-us&fieldsTemplate=Browse",
                self.endpoints.store,
                ids.join(",")
            );
            match self.http.get(STORE, &url, &[]).and_then(Response::ok).and_then(|r| r.json::<Value>()) {
                Ok(answer) => images.extend(
                    list(&answer["Products"])
                        .iter()
                        .filter_map(|p| Some((p["ProductId"].as_str()?.to_owned(), image_of(p)?))),
                ),
                Err(e) => log::warn!("game pictures: {e}"),
            }
        }
        images
    }

    fn headers(&self) -> [(&str, &str); 3] {
        [
            ("Authorization", &self.authorization),
            ("x-xbl-contract-version", "4"),
            ("skillplatform", "RemoteManagement"),
        ]
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn image_of(product: &Value) -> Option<String> {
    let images = list(&product["LocalizedProperties"][0]["Images"]);
    let uri = ["BoxArt", "FeaturePromotionalSquareArt", "Tile", "Logo"]
        .iter()
        .find_map(|purpose| images.iter().find(|i| i["ImagePurpose"] == *purpose))?["Uri"]
        .as_str()?;
    let address = if uri.starts_with("//") { format!("https:{uri}") } else { uri.to_owned() };
    Some(format!("{address}?w=400&h=400&q=85"))
}

/// Failures can come with status 200 too.
fn result_of(response: Response) -> Result<Value> {
    let mut answer: Value = response.ok()?.json()?;
    let status = &answer["status"];
    match status["errorCode"].as_str() {
        None | Some("OK") => Ok(answer["result"].take()),
        Some(code) => {
            let message = status["errorMessage"].as_str().filter(|m| !m.is_empty());
            Err(Error::Refused(message.map_or_else(|| code.to_owned(), |m| format!("{code}: {m}"))))
        }
    }
}

fn unexpected(what: &str) -> Error {
    Error::Protocol { service: REMOTE, message: format!("no {what}") }
}
