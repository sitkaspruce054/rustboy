pub struct Timer {
    pub div: u8,      // 0xFF04 - Divider register
    pub tima: u8,     // 0xFF05 - Timer counter
    pub tma: u8,      // 0xFF06 - Timer modulo
    pub tac: u8,      // 0xFF07 - Timer control

    div_counter: u32, // Internal counter for DIV
    tima_counter: u32, // Internal counter for TIMA
}

impl Timer {
    pub fn new() -> Self {
        Timer {
            div: 0xAB, // Initial value after boot
            tima: 0,
            tma: 0,
            tac: 0,
            div_counter: 0,
            tima_counter: 0,
        }
    }

    pub fn update(&mut self, cycles: u32) -> bool {
        let mut interrupt = false;

        // Update DIV register (increments at 16384 Hz = every 256 cycles at 4MHz)
        self.div_counter += cycles;
        while self.div_counter >= 256 {
            self.div_counter -= 256;
            self.div = self.div.wrapping_add(1);
        }

        // Update TIMA if timer is enabled
        if self.tac & 0x04 != 0 {
            self.tima_counter += cycles;

            let threshold = match self.tac & 0x03 {
                0 => 1024, // 4096 Hz
                1 => 16,   // 262144 Hz
                2 => 64,   // 65536 Hz
                3 => 256,  // 16384 Hz
                _ => unreachable!(),
            };

            while self.tima_counter >= threshold {
                self.tima_counter -= threshold;
                let (new_tima, overflow) = self.tima.overflowing_add(1);
                if overflow {
                    self.tima = self.tma;
                    interrupt = true;
                } else {
                    self.tima = new_tima;
                }
            }
        }

        interrupt
    }
}
