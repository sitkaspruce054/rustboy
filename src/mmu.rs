use crate::cartridge::{Cartridge, GbMode};
use crate::joypad::Joypad;
use crate::ppu::Ppu;
use crate::timer::Timer;

pub struct Mmu {
    pub cartridge: Cartridge,
    pub ppu: Ppu,
    pub timer: Timer,
    pub joypad: Joypad,

    // Work RAM (8KB DMG, 32KB CGB - 8 banks)
    wram: [u8; 0x8000],
    wram_bank: u8, // CGB WRAM bank (1-7), 0xFF70

    // High RAM (127 bytes)
    hram: [u8; 0x7F],

    // Interrupt registers
    pub ie: u8,  // 0xFFFF - Interrupt Enable
    pub if_: u8, // 0xFF0F - Interrupt Flag

    // Serial transfer (simplified)
    sb: u8, // 0xFF01
    sc: u8, // 0xFF02

    // Serial output buffer for test ROMs
    serial_output: Vec<u8>,

    // CGB mode
    pub cgb_mode: bool,

    // CGB Speed Switch
    pub double_speed: bool,
    speed_switch_armed: bool, // KEY1 bit 0

    // CGB HDMA
    hdma_source: u16,
    hdma_dest: u16,
    hdma_length: u8,
    hdma_active: bool,
    hdma_hblank_mode: bool,
}

impl Mmu {
    pub fn new(cartridge: Cartridge) -> Self {
        let cgb_mode = matches!(cartridge.cgb_flag, GbMode::Cgb | GbMode::CgbOnly);

        let mut mmu = Mmu {
            ppu: Ppu::new(cgb_mode),
            cartridge,
            timer: Timer::new(),
            joypad: Joypad::new(),
            wram: [0; 0x8000],
            wram_bank: 1,
            hram: [0; 0x7F],
            ie: 0,
            if_: 0xE1,
            sb: 0,
            sc: 0,
            serial_output: Vec::new(),
            cgb_mode,
            double_speed: false,
            speed_switch_armed: false,
            hdma_source: 0,
            hdma_dest: 0,
            hdma_length: 0xFF,
            hdma_active: false,
            hdma_hblank_mode: false,
        };

        // Initialize some IO registers
        mmu.write_byte(0xFF05, 0x00); // TIMA
        mmu.write_byte(0xFF06, 0x00); // TMA
        mmu.write_byte(0xFF07, 0x00); // TAC
        mmu.write_byte(0xFF40, 0x91); // LCDC
        mmu.write_byte(0xFF42, 0x00); // SCY
        mmu.write_byte(0xFF43, 0x00); // SCX
        mmu.write_byte(0xFF45, 0x00); // LYC
        mmu.write_byte(0xFF47, 0xFC); // BGP
        mmu.write_byte(0xFF48, 0xFF); // OBP0
        mmu.write_byte(0xFF49, 0xFF); // OBP1
        mmu.write_byte(0xFF4A, 0x00); // WY
        mmu.write_byte(0xFF4B, 0x00); // WX

        mmu
    }

    pub fn read_byte(&self, addr: u16) -> u8 {
        match addr {
            // ROM Bank 0 and switchable ROM Bank
            0x0000..=0x7FFF => self.cartridge.read_rom(addr),

            // VRAM
            0x8000..=0x9FFF => self.ppu.read_vram(addr),

            // External RAM (cartridge)
            0xA000..=0xBFFF => self.cartridge.read_ram(addr),

            // Work RAM Bank 0
            0xC000..=0xCFFF => self.wram[(addr - 0xC000) as usize],

            // Work RAM Bank 1-7 (CGB) or mirror of bank 0 (DMG)
            0xD000..=0xDFFF => {
                if self.cgb_mode {
                    let bank = self.wram_bank.max(1) as usize;
                    self.wram[bank * 0x1000 + (addr - 0xD000) as usize]
                } else {
                    self.wram[(addr - 0xC000) as usize]
                }
            }

            // Echo RAM
            0xE000..=0xFDFF => self.read_byte(addr - 0x2000),

            // OAM
            0xFE00..=0xFE9F => self.ppu.read_oam(addr),

            // Not usable
            0xFEA0..=0xFEFF => 0xFF,

            // IO Registers
            0xFF00..=0xFF7F => self.read_io(addr),

            // High RAM
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize],

            // Interrupt Enable register
            0xFFFF => self.ie,
        }
    }

    pub fn write_byte(&mut self, addr: u16, value: u8) {
        match addr {
            // ROM (writes go to MBC)
            0x0000..=0x7FFF => self.cartridge.write_rom(addr, value),

            // VRAM
            0x8000..=0x9FFF => self.ppu.write_vram(addr, value),

            // External RAM
            0xA000..=0xBFFF => self.cartridge.write_ram(addr, value),

            // Work RAM Bank 0
            0xC000..=0xCFFF => self.wram[(addr - 0xC000) as usize] = value,

            // Work RAM Bank 1-7 (CGB) or mirror of bank 0 (DMG)
            0xD000..=0xDFFF => {
                if self.cgb_mode {
                    let bank = self.wram_bank.max(1) as usize;
                    self.wram[bank * 0x1000 + (addr - 0xD000) as usize] = value;
                } else {
                    self.wram[(addr - 0xC000) as usize] = value;
                }
            }

            // Echo RAM
            0xE000..=0xFDFF => self.write_byte(addr - 0x2000, value),

            // OAM
            0xFE00..=0xFE9F => self.ppu.write_oam(addr, value),

            // Not usable
            0xFEA0..=0xFEFF => {}

            // IO Registers
            0xFF00..=0xFF7F => self.write_io(addr, value),

            // High RAM
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize] = value,

            // Interrupt Enable register
            0xFFFF => self.ie = value,
        }
    }

    fn read_io(&self, addr: u16) -> u8 {
        match addr {
            // Joypad
            0xFF00 => self.joypad.read(),

            // Serial
            0xFF01 => self.sb,
            0xFF02 => self.sc,

            // Timer
            0xFF04 => self.timer.div,
            0xFF05 => self.timer.tima,
            0xFF06 => self.timer.tma,
            0xFF07 => self.timer.tac,

            // Interrupt Flag
            0xFF0F => self.if_ | 0xE0,

            // Sound (stub - return 0xFF for unused)
            0xFF10..=0xFF3F => 0xFF,

            // LCD
            0xFF40 => self.ppu.lcdc,
            0xFF41 => self.ppu.stat | 0x80,
            0xFF42 => self.ppu.scy,
            0xFF43 => self.ppu.scx,
            0xFF44 => self.ppu.ly,
            0xFF45 => self.ppu.lyc,
            0xFF46 => 0xFF, // DMA - write only
            0xFF47 => self.ppu.bgp,
            0xFF48 => self.ppu.obp0,
            0xFF49 => self.ppu.obp1,
            0xFF4A => self.ppu.wy,
            0xFF4B => self.ppu.wx,

            // CGB: KEY1 - Speed switch
            0xFF4D => {
                if self.cgb_mode {
                    let speed_bit = if self.double_speed { 0x80 } else { 0 };
                    let armed_bit = if self.speed_switch_armed { 0x01 } else { 0 };
                    speed_bit | armed_bit | 0x7E
                } else {
                    0xFF
                }
            }

            // CGB: VBK - VRAM Bank
            0xFF4F => self.ppu.read_vbk(),

            // CGB: HDMA registers
            0xFF51 => (self.hdma_source >> 8) as u8,
            0xFF52 => self.hdma_source as u8,
            0xFF53 => (self.hdma_dest >> 8) as u8,
            0xFF54 => self.hdma_dest as u8,
            0xFF55 => {
                if self.cgb_mode {
                    if self.hdma_active {
                        self.hdma_length
                    } else {
                        0xFF
                    }
                } else {
                    0xFF
                }
            }

            // CGB: Color palette registers
            0xFF68 => self.ppu.read_bcps(),
            0xFF69 => self.ppu.read_bcpd(),
            0xFF6A => self.ppu.read_ocps(),
            0xFF6B => self.ppu.read_ocpd(),

            // CGB: WRAM Bank
            0xFF70 => {
                if self.cgb_mode {
                    self.wram_bank | 0xF8
                } else {
                    0xFF
                }
            }

            _ => 0xFF,
        }
    }

    fn write_io(&mut self, addr: u16, value: u8) {
        match addr {
            // Joypad
            0xFF00 => self.joypad.write(value),

            // Serial
            0xFF01 => self.sb = value,
            0xFF02 => {
                self.sc = value;
                // If transfer is initiated, capture output (for test ROMs)
                if value & 0x81 == 0x81 {
                    self.serial_output.push(self.sb);
                    if self.sb.is_ascii() && !self.sb.is_ascii_control() {
                        print!("{}", self.sb as char);
                    }
                }
            }

            // Timer
            0xFF04 => self.timer.div = 0,
            0xFF05 => self.timer.tima = value,
            0xFF06 => self.timer.tma = value,
            0xFF07 => self.timer.tac = value,

            // Interrupt Flag
            0xFF0F => self.if_ = value & 0x1F,

            // Sound (stub - ignore writes)
            0xFF10..=0xFF3F => {}

            // LCD
            0xFF40 => self.ppu.lcdc = value,
            0xFF41 => self.ppu.stat = (self.ppu.stat & 0x07) | (value & 0x78),
            0xFF42 => self.ppu.scy = value,
            0xFF43 => self.ppu.scx = value,
            0xFF44 => {} // LY is read-only
            0xFF45 => self.ppu.lyc = value,
            0xFF46 => self.dma_transfer(value),
            0xFF47 => self.ppu.bgp = value,
            0xFF48 => self.ppu.obp0 = value,
            0xFF49 => self.ppu.obp1 = value,
            0xFF4A => self.ppu.wy = value,
            0xFF4B => self.ppu.wx = value,

            // CGB: KEY1 - Speed switch
            0xFF4D => {
                if self.cgb_mode {
                    self.speed_switch_armed = value & 0x01 != 0;
                }
            }

            // CGB: VBK - VRAM Bank
            0xFF4F => self.ppu.write_vbk(value),

            // CGB: HDMA registers
            0xFF51 => {
                if self.cgb_mode {
                    self.hdma_source = (self.hdma_source & 0x00FF) | ((value as u16) << 8);
                }
            }
            0xFF52 => {
                if self.cgb_mode {
                    self.hdma_source = (self.hdma_source & 0xFF00) | ((value & 0xF0) as u16);
                }
            }
            0xFF53 => {
                if self.cgb_mode {
                    self.hdma_dest = (self.hdma_dest & 0x00FF) | (((value & 0x1F) as u16) << 8);
                }
            }
            0xFF54 => {
                if self.cgb_mode {
                    self.hdma_dest = (self.hdma_dest & 0xFF00) | ((value & 0xF0) as u16);
                }
            }
            0xFF55 => {
                if self.cgb_mode {
                    self.start_hdma(value);
                }
            }

            // CGB: Color palette registers
            0xFF68 => self.ppu.write_bcps(value),
            0xFF69 => self.ppu.write_bcpd(value),
            0xFF6A => self.ppu.write_ocps(value),
            0xFF6B => self.ppu.write_ocpd(value),

            // CGB: WRAM Bank
            0xFF70 => {
                if self.cgb_mode {
                    self.wram_bank = value & 0x07;
                    if self.wram_bank == 0 {
                        self.wram_bank = 1;
                    }
                }
            }

            _ => {}
        }
    }

    fn dma_transfer(&mut self, value: u8) {
        let source = (value as u16) << 8;
        for i in 0..0xA0 {
            let byte = self.read_byte(source + i);
            self.ppu.write_oam(0xFE00 + i, byte);
        }
    }

    fn start_hdma(&mut self, value: u8) {
        let length = ((value & 0x7F) as u16 + 1) * 16;
        let hblank_mode = value & 0x80 != 0;

        if self.hdma_active && !hblank_mode {
            // Cancel active HDMA
            self.hdma_active = false;
            self.hdma_length = value | 0x80;
            return;
        }

        self.hdma_length = value & 0x7F;
        self.hdma_hblank_mode = hblank_mode;

        if hblank_mode {
            // HBlank DMA - transfers 16 bytes per HBlank
            self.hdma_active = true;
        } else {
            // General Purpose DMA - transfer all at once
            self.hdma_active = false;
            let source = self.hdma_source;
            let dest = 0x8000 | self.hdma_dest;

            for i in 0..length {
                let byte = self.read_byte(source.wrapping_add(i));
                self.ppu.write_vram(dest.wrapping_add(i), byte);
            }

            self.hdma_source = source.wrapping_add(length);
            self.hdma_dest = (self.hdma_dest.wrapping_add(length)) & 0x1FFF;
            self.hdma_length = 0xFF;
        }
    }

    // Called during HBlank when HDMA is active
    fn do_hdma_hblank_transfer(&mut self) {
        if !self.hdma_active || !self.hdma_hblank_mode {
            return;
        }

        let source = self.hdma_source;
        let dest = 0x8000 | self.hdma_dest;

        // Transfer 16 bytes
        for i in 0..16 {
            let byte = self.read_byte(source.wrapping_add(i));
            self.ppu.write_vram(dest.wrapping_add(i), byte);
        }

        self.hdma_source = source.wrapping_add(16);
        self.hdma_dest = (self.hdma_dest.wrapping_add(16)) & 0x1FFF;

        if self.hdma_length == 0 {
            self.hdma_active = false;
            self.hdma_length = 0xFF;
        } else {
            self.hdma_length -= 1;
        }
    }

    // Called when speed switch is executed (STOP instruction with KEY1 armed)
    pub fn do_speed_switch(&mut self) {
        if self.cgb_mode && self.speed_switch_armed {
            self.double_speed = !self.double_speed;
            self.speed_switch_armed = false;
        }
    }

    #[allow(dead_code)]
    pub fn get_serial_output(&self) -> String {
        String::from_utf8_lossy(&self.serial_output).to_string()
    }

    pub fn update(&mut self, cycles: u32) -> u8 {
        // Adjust cycles for double speed mode
        let effective_cycles = if self.double_speed {
            cycles / 2
        } else {
            cycles
        };

        // Update timer
        let timer_interrupt = self.timer.update(cycles);
        if timer_interrupt {
            self.if_ |= 0x04;
        }

        // Track PPU mode before update for HBlank HDMA
        let old_mode = self.ppu.stat & 0x03;

        // Update PPU (always runs at normal speed)
        let ppu_interrupts = self.ppu.update(effective_cycles);
        self.if_ |= ppu_interrupts;

        // Check if we just entered HBlank (mode 0) - trigger HDMA if active
        let new_mode = self.ppu.stat & 0x03;
        if self.cgb_mode && old_mode != 0 && new_mode == 0 && self.hdma_active && self.hdma_hblank_mode {
            self.do_hdma_hblank_transfer();
        }

        // Return pending interrupts
        self.ie & self.if_ & 0x1F
    }
}
