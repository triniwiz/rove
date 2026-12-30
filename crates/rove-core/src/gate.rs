use std::time::{Duration, Instant};

/// How long to hold frames back before showing whatever arrives.
const MAX_HOLD: Duration = Duration::from_millis(1000);
const REQUEST_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateDecision {
    pub deliver: bool,
    pub request_keyframe: bool,
}

/// Holds back frames that refer to lost ones, so a loss shows as a short freeze and not as a
/// smeared picture.
///
/// The hold is limited: a host may repair the picture gradually and never send a full keyframe, and
/// then a strict gate would freeze the stream for good.
#[derive(Debug, Default)]
pub struct KeyframeGate {
    started: bool,
    holding_since: Option<Instant>,
    last_request: Option<Instant>,
}

impl KeyframeGate {
    pub fn on_frame(&mut self, now: Instant, keyframe: bool, contiguous: bool) -> GateDecision {
        if keyframe {
            *self = Self { started: true, ..Self::default() };
            return GateDecision { deliver: true, request_keyframe: false };
        }
        if !self.started || !contiguous {
            self.holding_since.get_or_insert(now);
        }
        let Some(since) = self.holding_since else {
            return GateDecision { deliver: true, request_keyframe: false };
        };
        // Before the first keyframe there's nothing to decode against, however long it takes.
        if self.started && now.duration_since(since) >= MAX_HOLD {
            self.holding_since = None;
            self.last_request = None;
            return GateDecision { deliver: true, request_keyframe: false };
        }
        let request = self.last_request.is_none_or(|t| now.duration_since(t) >= REQUEST_INTERVAL);
        if request {
            self.last_request = Some(now);
        }
        GateDecision { deliver: false, request_keyframe: request }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOLD_AND_ASK: GateDecision = GateDecision { deliver: false, request_keyframe: true };
    const HOLD: GateDecision = GateDecision { deliver: false, request_keyframe: false };
    const SHOW: GateDecision = GateDecision { deliver: true, request_keyframe: false };

    #[test]
    fn waits_for_the_first_keyframe_without_a_limit() {
        let (mut gate, t) = (KeyframeGate::default(), Instant::now());
        assert_eq!(gate.on_frame(t, false, true), HOLD_AND_ASK);
        assert_eq!(gate.on_frame(t + Duration::from_secs(5), false, true), HOLD_AND_ASK);
        assert_eq!(gate.on_frame(t + Duration::from_secs(5), true, true), SHOW);
        assert_eq!(gate.on_frame(t + Duration::from_secs(5), false, true), SHOW);
    }

    #[test]
    fn holds_after_a_loss_and_spaces_out_requests() {
        let (mut gate, t) = (KeyframeGate::default(), Instant::now());
        gate.on_frame(t, true, true);
        assert_eq!(gate.on_frame(t, false, false), HOLD_AND_ASK);
        assert_eq!(gate.on_frame(t + Duration::from_millis(16), false, true), HOLD);
        assert_eq!(gate.on_frame(t + Duration::from_millis(300), false, true), HOLD_AND_ASK);
        assert_eq!(gate.on_frame(t + Duration::from_millis(316), true, false), SHOW);
    }

    #[test]
    fn gives_up_holding_when_no_keyframe_comes() {
        let (mut gate, t) = (KeyframeGate::default(), Instant::now());
        gate.on_frame(t, true, true);
        gate.on_frame(t, false, false);
        assert_eq!(gate.on_frame(t + MAX_HOLD, false, true), SHOW);
        assert_eq!(gate.on_frame(t + MAX_HOLD, false, true), SHOW);
    }
}
