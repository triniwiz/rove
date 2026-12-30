/// Media IDs as browsers write them: `0`, `1`, `2`. str0m makes up random ones, and the console has
/// only ever been talked to by browsers, so rename them on the wire and back in the answer.
pub struct MidMap(Vec<String>);

impl MidMap {
    /// Renames the media IDs of our offer.
    pub fn rename_offer(offer: &str) -> (Self, String) {
        let mids = offer.lines().filter_map(|l| l.strip_prefix("a=mid:")).map(|m| m.trim().to_owned());
        let map = Self(mids.collect());
        let sdp = rewrite(offer, |mid| map.0.iter().position(|m| m == mid).map(|i| i.to_string()));
        (map, sdp)
    }

    /// Restores our own media IDs in the console's answer.
    pub fn restore_answer(&self, answer: &str) -> String {
        rewrite(answer, |mid| mid.parse::<usize>().ok().and_then(|i| self.0.get(i).cloned()))
    }
}

fn rewrite(sdp: &str, rename: impl Fn(&str) -> Option<String>) -> String {
    let rename = |mid: &str| rename(mid).unwrap_or_else(|| mid.to_owned());
    let mut out = String::with_capacity(sdp.len() + 16);
    for line in sdp.lines() {
        if let Some(mid) = line.strip_prefix("a=mid:") {
            out.push_str("a=mid:");
            out.push_str(&rename(mid.trim()));
        } else if let Some(mids) = line.strip_prefix("a=group:BUNDLE") {
            out.push_str("a=group:BUNDLE");
            for mid in mids.split_whitespace() {
                out.push(' ');
                out.push_str(&rename(mid));
            }
        } else {
            out.push_str(line);
        }
        out.push_str("\r\n");
    }
    out
}

/// Asks for at most `kbps` of video.
pub fn limit_video(sdp: &str, kbps: u32) -> String {
    let mut out = String::with_capacity(sdp.len() + 16);
    let mut video = false;
    for line in sdp.lines() {
        if line.starts_with("m=") {
            video = line.starts_with("m=video");
        }
        out.push_str(line);
        out.push_str("\r\n");
        if video && line.starts_with("c=") {
            out.push_str(&format!("b=AS:{kbps}\r\n"));
        }
    }
    out
}

pub fn ice_ufrag(sdp: &str) -> Option<&str> {
    sdp.lines().find_map(|l| l.strip_prefix("a=ice-ufrag:")).map(str::trim)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_only_the_video() {
        let offer = "v=0\r\nm=audio 9\r\nc=IN IP4 0.0.0.0\r\nm=video 9\r\nc=IN IP4 0.0.0.0\r\na=mid:1\r\n";
        assert_eq!(
            limit_video(offer, 6000),
            "v=0\r\nm=audio 9\r\nc=IN IP4 0.0.0.0\r\nm=video 9\r\nc=IN IP4 0.0.0.0\r\nb=AS:6000\r\na=mid:1\r\n"
        );
    }

    #[test]
    fn renames_and_restores_media_ids() {
        let offer = "v=0\r\na=group:BUNDLE xY1 qq2\r\nm=audio 9\r\na=mid:xY1\r\na=ice-ufrag:abcd\r\nm=video 9\r\na=mid:qq2\r\n";
        let (map, wire) = MidMap::rename_offer(offer);
        assert!(wire.contains("a=group:BUNDLE 0 1\r\n") && wire.contains("a=mid:1\r\n"));
        assert_eq!(map.restore_answer(&wire), offer);
        assert_eq!(ice_ufrag(&wire), Some("abcd"));
    }
}
