pub struct Joypad {
    // Button states (active low: 0 = pressed, 1 = not pressed)
    pub a: bool,
    pub b: bool,
    pub select: bool,
    pub start: bool,
    pub right: bool,
    pub left: bool,
    pub up: bool,
    pub down: bool,

    // Selection register
    select_buttons: bool,
    select_directions: bool,
}

impl Joypad {
    pub fn new() -> Self {
        Joypad {
            a: false,
            b: false,
            select: false,
            start: false,
            right: false,
            left: false,
            up: false,
            down: false,
            select_buttons: false,
            select_directions: false,
        }
    }

    pub fn read(&self) -> u8 {
        let mut result = 0xCF; // Upper bits always set

        if !self.select_buttons {
            result &= 0xDF; // Bit 5 low = buttons selected
            if self.a {
                result &= !0x01;
            }
            if self.b {
                result &= !0x02;
            }
            if self.select {
                result &= !0x04;
            }
            if self.start {
                result &= !0x08;
            }
        }

        if !self.select_directions {
            result &= 0xEF; // Bit 4 low = directions selected
            if self.right {
                result &= !0x01;
            }
            if self.left {
                result &= !0x02;
            }
            if self.up {
                result &= !0x04;
            }
            if self.down {
                result &= !0x08;
            }
        }

        result
    }

    pub fn write(&mut self, value: u8) {
        self.select_buttons = (value & 0x20) != 0;
        self.select_directions = (value & 0x10) != 0;
    }

    pub fn key_down(&mut self, key: JoypadKey) -> bool {
        let was_pressed = match key {
            JoypadKey::A => self.a,
            JoypadKey::B => self.b,
            JoypadKey::Select => self.select,
            JoypadKey::Start => self.start,
            JoypadKey::Right => self.right,
            JoypadKey::Left => self.left,
            JoypadKey::Up => self.up,
            JoypadKey::Down => self.down,
        };

        match key {
            JoypadKey::A => self.a = true,
            JoypadKey::B => self.b = true,
            JoypadKey::Select => self.select = true,
            JoypadKey::Start => self.start = true,
            JoypadKey::Right => self.right = true,
            JoypadKey::Left => self.left = true,
            JoypadKey::Up => self.up = true,
            JoypadKey::Down => self.down = true,
        }

        // Return true if state changed (for interrupt)
        !was_pressed
    }

    pub fn key_up(&mut self, key: JoypadKey) {
        match key {
            JoypadKey::A => self.a = false,
            JoypadKey::B => self.b = false,
            JoypadKey::Select => self.select = false,
            JoypadKey::Start => self.start = false,
            JoypadKey::Right => self.right = false,
            JoypadKey::Left => self.left = false,
            JoypadKey::Up => self.up = false,
            JoypadKey::Down => self.down = false,
        }
    }
}

#[derive(Clone, Copy)]
pub enum JoypadKey {
    A,
    B,
    Select,
    Start,
    Right,
    Left,
    Up,
    Down,
}
