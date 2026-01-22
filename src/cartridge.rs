use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;

pub trait MemoryBankController {
    fn read_rom(&self, addr: u16) -> u8;
    fn write_rom(&mut self, addr: u16, value: u8);
    fn read_ram(&self, addr: u16) -> u8;
    fn write_ram(&mut self, addr: u16, value: u8);
    fn ram(&self) -> &[u8];
    fn set_ram(&mut self, data: &[u8]);
}

pub struct NoMbc {
    rom: Vec<u8>,
    ram: Vec<u8>,
}

impl NoMbc {
    pub fn new(rom: Vec<u8>) -> Self {
        NoMbc {
            rom,
            ram: vec![0; 0x2000],
        }
    }
}

impl MemoryBankController for NoMbc {
    fn read_rom(&self, addr: u16) -> u8 {
        self.rom.get(addr as usize).copied().unwrap_or(0xFF)
    }

    fn write_rom(&mut self, _addr: u16, _value: u8) {
        // ROM is read-only for NoMBC
    }

    fn read_ram(&self, addr: u16) -> u8 {
        let offset = (addr - 0xA000) as usize;
        self.ram.get(offset).copied().unwrap_or(0xFF)
    }

    fn write_ram(&mut self, addr: u16, value: u8) {
        let offset = (addr - 0xA000) as usize;
        if offset < self.ram.len() {
            self.ram[offset] = value;
        }
    }

    fn ram(&self) -> &[u8] {
        &self.ram
    }

    fn set_ram(&mut self, data: &[u8]) {
        let len = data.len().min(self.ram.len());
        self.ram[..len].copy_from_slice(&data[..len]);
    }
}

pub struct Mbc1 {
    rom: Vec<u8>,
    ram: Vec<u8>,
    rom_bank: usize,
    ram_bank: usize,
    ram_enabled: bool,
    banking_mode: bool, // false = ROM mode, true = RAM mode
}

impl Mbc1 {
    pub fn new(rom: Vec<u8>, ram_size: usize) -> Self {
        Mbc1 {
            rom,
            ram: vec![0; ram_size],
            rom_bank: 1,
            ram_bank: 0,
            ram_enabled: false,
            banking_mode: false,
        }
    }
}

impl MemoryBankController for Mbc1 {
    fn read_rom(&self, addr: u16) -> u8 {
        let addr = addr as usize;
        match addr {
            0x0000..=0x3FFF => {
                // Bank 0 (or bank 0x20/0x40/0x60 in advanced mode)
                if self.banking_mode {
                    let bank = (self.ram_bank << 5) % (self.rom.len() / 0x4000).max(1);
                    let offset = bank * 0x4000 + addr;
                    self.rom.get(offset).copied().unwrap_or(0xFF)
                } else {
                    self.rom.get(addr).copied().unwrap_or(0xFF)
                }
            }
            0x4000..=0x7FFF => {
                let bank = if self.banking_mode {
                    ((self.ram_bank << 5) | self.rom_bank) % (self.rom.len() / 0x4000).max(1)
                } else {
                    self.rom_bank % (self.rom.len() / 0x4000).max(1)
                };
                let offset = bank * 0x4000 + (addr - 0x4000);
                self.rom.get(offset).copied().unwrap_or(0xFF)
            }
            _ => 0xFF,
        }
    }

    fn write_rom(&mut self, addr: u16, value: u8) {
        match addr {
            0x0000..=0x1FFF => {
                // RAM enable
                self.ram_enabled = (value & 0x0F) == 0x0A;
            }
            0x2000..=0x3FFF => {
                // ROM bank number (lower 5 bits)
                let bank = (value & 0x1F) as usize;
                self.rom_bank = if bank == 0 { 1 } else { bank };
            }
            0x4000..=0x5FFF => {
                // RAM bank / upper ROM bank bits
                self.ram_bank = (value & 0x03) as usize;
            }
            0x6000..=0x7FFF => {
                // Banking mode select
                self.banking_mode = (value & 0x01) != 0;
            }
            _ => {}
        }
    }

    fn read_ram(&self, addr: u16) -> u8 {
        if !self.ram_enabled || self.ram.is_empty() {
            return 0xFF;
        }
        let bank = if self.banking_mode { self.ram_bank } else { 0 };
        let offset = bank * 0x2000 + (addr - 0xA000) as usize;
        self.ram.get(offset).copied().unwrap_or(0xFF)
    }

    fn write_ram(&mut self, addr: u16, value: u8) {
        if !self.ram_enabled || self.ram.is_empty() {
            return;
        }
        let bank = if self.banking_mode { self.ram_bank } else { 0 };
        let offset = bank * 0x2000 + (addr - 0xA000) as usize;
        if offset < self.ram.len() {
            self.ram[offset] = value;
        }
    }

    fn ram(&self) -> &[u8] {
        &self.ram
    }

    fn set_ram(&mut self, data: &[u8]) {
        let len = data.len().min(self.ram.len());
        self.ram[..len].copy_from_slice(&data[..len]);
    }
}

pub struct Mbc3 {
    rom: Vec<u8>,
    ram: Vec<u8>,
    rom_bank: usize,
    ram_bank: usize,
    ram_enabled: bool,
    rtc_mapped: bool,
    rtc_registers: [u8; 5],
}

impl Mbc3 {
    pub fn new(rom: Vec<u8>, ram_size: usize) -> Self {
        Mbc3 {
            rom,
            ram: vec![0; ram_size],
            rom_bank: 1,
            ram_bank: 0,
            ram_enabled: false,
            rtc_mapped: false,
            rtc_registers: [0; 5],
        }
    }
}

impl MemoryBankController for Mbc3 {
    fn read_rom(&self, addr: u16) -> u8 {
        let addr = addr as usize;
        match addr {
            0x0000..=0x3FFF => self.rom.get(addr).copied().unwrap_or(0xFF),
            0x4000..=0x7FFF => {
                let bank = self.rom_bank % (self.rom.len() / 0x4000).max(1);
                let offset = bank * 0x4000 + (addr - 0x4000);
                self.rom.get(offset).copied().unwrap_or(0xFF)
            }
            _ => 0xFF,
        }
    }

    fn write_rom(&mut self, addr: u16, value: u8) {
        match addr {
            0x0000..=0x1FFF => {
                self.ram_enabled = (value & 0x0F) == 0x0A;
            }
            0x2000..=0x3FFF => {
                let bank = (value & 0x7F) as usize;
                self.rom_bank = if bank == 0 { 1 } else { bank };
            }
            0x4000..=0x5FFF => {
                if value <= 0x03 {
                    self.ram_bank = value as usize;
                    self.rtc_mapped = false;
                } else if value >= 0x08 && value <= 0x0C {
                    self.rtc_mapped = true;
                    self.ram_bank = (value - 0x08) as usize;
                }
            }
            0x6000..=0x7FFF => {
                // RTC latch - simplified implementation
            }
            _ => {}
        }
    }

    fn read_ram(&self, addr: u16) -> u8 {
        if !self.ram_enabled {
            return 0xFF;
        }
        if self.rtc_mapped {
            self.rtc_registers.get(self.ram_bank).copied().unwrap_or(0xFF)
        } else {
            let offset = self.ram_bank * 0x2000 + (addr - 0xA000) as usize;
            self.ram.get(offset).copied().unwrap_or(0xFF)
        }
    }

    fn write_ram(&mut self, addr: u16, value: u8) {
        if !self.ram_enabled {
            return;
        }
        if self.rtc_mapped {
            if self.ram_bank < 5 {
                self.rtc_registers[self.ram_bank] = value;
            }
        } else {
            let offset = self.ram_bank * 0x2000 + (addr - 0xA000) as usize;
            if offset < self.ram.len() {
                self.ram[offset] = value;
            }
        }
    }

    fn ram(&self) -> &[u8] {
        &self.ram
    }

    fn set_ram(&mut self, data: &[u8]) {
        let len = data.len().min(self.ram.len());
        self.ram[..len].copy_from_slice(&data[..len]);
    }
}

pub struct Mbc5 {
    rom: Vec<u8>,
    ram: Vec<u8>,
    rom_bank: usize,
    ram_bank: usize,
    ram_enabled: bool,
}

impl Mbc5 {
    pub fn new(rom: Vec<u8>, ram_size: usize) -> Self {
        Mbc5 {
            rom,
            ram: vec![0; ram_size],
            rom_bank: 1,
            ram_bank: 0,
            ram_enabled: false,
        }
    }
}

impl MemoryBankController for Mbc5 {
    fn read_rom(&self, addr: u16) -> u8 {
        let addr = addr as usize;
        match addr {
            0x0000..=0x3FFF => self.rom.get(addr).copied().unwrap_or(0xFF),
            0x4000..=0x7FFF => {
                let bank = self.rom_bank % (self.rom.len() / 0x4000).max(1);
                let offset = bank * 0x4000 + (addr - 0x4000);
                self.rom.get(offset).copied().unwrap_or(0xFF)
            }
            _ => 0xFF,
        }
    }

    fn write_rom(&mut self, addr: u16, value: u8) {
        match addr {
            0x0000..=0x1FFF => {
                self.ram_enabled = (value & 0x0F) == 0x0A;
            }
            0x2000..=0x2FFF => {
                self.rom_bank = (self.rom_bank & 0x100) | (value as usize);
            }
            0x3000..=0x3FFF => {
                self.rom_bank = (self.rom_bank & 0xFF) | (((value & 0x01) as usize) << 8);
            }
            0x4000..=0x5FFF => {
                self.ram_bank = (value & 0x0F) as usize;
            }
            _ => {}
        }
    }

    fn read_ram(&self, addr: u16) -> u8 {
        if !self.ram_enabled || self.ram.is_empty() {
            return 0xFF;
        }
        let offset = self.ram_bank * 0x2000 + (addr - 0xA000) as usize;
        self.ram.get(offset).copied().unwrap_or(0xFF)
    }

    fn write_ram(&mut self, addr: u16, value: u8) {
        if !self.ram_enabled || self.ram.is_empty() {
            return;
        }
        let offset = self.ram_bank * 0x2000 + (addr - 0xA000) as usize;
        if offset < self.ram.len() {
            self.ram[offset] = value;
        }
    }

    fn ram(&self) -> &[u8] {
        &self.ram
    }

    fn set_ram(&mut self, data: &[u8]) {
        let len = data.len().min(self.ram.len());
        self.ram[..len].copy_from_slice(&data[..len]);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GbMode {
    Dmg,      // Original Game Boy
    Cgb,      // Game Boy Color
    CgbOnly,  // CGB only (won't run on DMG)
}

pub struct Cartridge {
    pub mbc: Box<dyn MemoryBankController>,
    #[allow(dead_code)]
    pub title: String,
    pub cgb_flag: GbMode,
    save_path: Option<PathBuf>,
    has_battery: bool,
}

impl Cartridge {
    pub fn load(path: &str) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| format!("Failed to open ROM: {}", e))?;
        let mut rom = Vec::new();
        file.read_to_end(&mut rom)
            .map_err(|e| format!("Failed to read ROM: {}", e))?;

        if rom.len() < 0x150 {
            return Err("ROM too small".to_string());
        }

        // Extract title (0x134-0x143)
        let title_bytes: Vec<u8> = rom[0x134..0x144]
            .iter()
            .take_while(|&&b| b != 0)
            .copied()
            .collect();
        let title = String::from_utf8_lossy(&title_bytes).to_string();

        // Check CGB flag at 0x143
        let cgb_flag = match rom[0x143] {
            0x80 => GbMode::Cgb,      // CGB enhanced, DMG compatible
            0xC0 => GbMode::CgbOnly,  // CGB only
            _ => GbMode::Dmg,         // DMG only
        };

        // Get cartridge type
        let cart_type = rom[0x147];
        let rom_size = rom[0x148];
        let ram_size_code = rom[0x149];

        let ram_size = match ram_size_code {
            0 => 0,
            1 => 0x800,   // 2KB
            2 => 0x2000,  // 8KB
            3 => 0x8000,  // 32KB (4 banks)
            4 => 0x20000, // 128KB (16 banks)
            5 => 0x10000, // 64KB (8 banks)
            _ => 0,
        };

        // Check if cartridge has battery backup
        let has_battery = matches!(
            cart_type,
            0x03 | 0x06 | 0x09 | 0x0D | 0x0F | 0x10 | 0x13 | 0x1B | 0x1E
        );

        println!(
            "Loaded ROM: {} (Type: 0x{:02X}, ROM: 0x{:02X}, RAM: 0x{:02X}, CGB: {:?}, Battery: {})",
            title, cart_type, rom_size, ram_size_code, cgb_flag, has_battery
        );

        let mut mbc: Box<dyn MemoryBankController> = match cart_type {
            0x00 => Box::new(NoMbc::new(rom)),
            0x01..=0x03 => Box::new(Mbc1::new(rom, ram_size)),
            0x0F..=0x13 => Box::new(Mbc3::new(rom, ram_size)),
            0x19..=0x1E => Box::new(Mbc5::new(rom, ram_size)),
            _ => {
                println!(
                    "Warning: Unknown cartridge type 0x{:02X}, using NoMBC",
                    cart_type
                );
                Box::new(NoMbc::new(rom))
            }
        };

        // Derive save path from ROM path
        let save_path = if has_battery && ram_size > 0 {
            let mut p = PathBuf::from(path);
            p.set_extension("sav");
            Some(p)
        } else {
            None
        };

        // Load existing save if present
        if let Some(ref sav_path) = save_path {
            if sav_path.exists() {
                if let Ok(mut f) = File::open(sav_path) {
                    let mut data = Vec::new();
                    if f.read_to_end(&mut data).is_ok() {
                        mbc.set_ram(&data);
                        println!("Loaded save file: {}", sav_path.display());
                    }
                }
            }
        }

        Ok(Cartridge { mbc, title, cgb_flag, save_path, has_battery })
    }

    pub fn read_rom(&self, addr: u16) -> u8 {
        self.mbc.read_rom(addr)
    }

    pub fn write_rom(&mut self, addr: u16, value: u8) {
        self.mbc.write_rom(addr, value);
    }

    pub fn read_ram(&self, addr: u16) -> u8 {
        self.mbc.read_ram(addr)
    }

    pub fn write_ram(&mut self, addr: u16, value: u8) {
        self.mbc.write_ram(addr, value);
    }

    pub fn save(&self) {
        if !self.has_battery {
            return;
        }
        if let Some(ref path) = self.save_path {
            let ram = self.mbc.ram();
            if ram.is_empty() {
                return;
            }
            match File::create(path) {
                Ok(mut f) => {
                    if f.write_all(ram).is_ok() {
                        println!("Saved to: {}", path.display());
                    }
                }
                Err(e) => eprintln!("Failed to save: {}", e),
            }
        }
    }
}
