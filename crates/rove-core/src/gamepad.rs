use std::ops::{BitOr, BitOrAssign};

/// Buttons by position, named after the Xbox layout. PlayStation's cross is [`Buttons::A`], and so on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Buttons(pub u32);

impl Buttons {
    pub const A: Self = Self(1 << 0);
    pub const B: Self = Self(1 << 1);
    pub const X: Self = Self(1 << 2);
    pub const Y: Self = Self(1 << 3);
    pub const LEFT_SHOULDER: Self = Self(1 << 4);
    pub const RIGHT_SHOULDER: Self = Self(1 << 5);
    pub const LEFT_STICK: Self = Self(1 << 6);
    pub const RIGHT_STICK: Self = Self(1 << 7);
    pub const DPAD_UP: Self = Self(1 << 8);
    pub const DPAD_DOWN: Self = Self(1 << 9);
    pub const DPAD_LEFT: Self = Self(1 << 10);
    pub const DPAD_RIGHT: Self = Self(1 << 11);
    /// Menu, Options, Start.
    pub const MENU: Self = Self(1 << 12);
    /// View, Create, Share, Back.
    pub const VIEW: Self = Self(1 << 13);
    /// Xbox, PS.
    pub const HOME: Self = Self(1 << 14);
    pub const TOUCHPAD: Self = Self(1 << 15);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for Buttons {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for Buttons {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Sticks run from -1 to 1 with **up and right positive**; triggers from 0 to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GamepadState {
    pub index: u8,
    pub buttons: Buttons,
    pub left_x: f32,
    pub left_y: f32,
    pub right_x: f32,
    pub right_y: f32,
    pub left_trigger: f32,
    pub right_trigger: f32,
}

/// Motor strengths from 0 to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rumble {
    pub gamepad: u8,
    pub low_frequency: f32,
    pub high_frequency: f32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub duration_ms: u16,
    pub delay_ms: u16,
    pub repeat: u8,
}
