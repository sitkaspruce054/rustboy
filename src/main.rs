mod cpu;
mod mmu;
mod ppu;
mod timer;
mod joypad;
mod cartridge;
mod emulator;

use emulator::Emulator;
use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        eprintln!("Usage: {} <rom_file>", args[0]);
        std::process::exit(1);
    }

    let rom_path = &args[1];

    let mut emulator = match Emulator::new(rom_path) {
        Ok(emu) => emu,
        Err(e) => {
            eprintln!("Failed to create emulator: {}", e);
            std::process::exit(1);
        }
    };

    emulator.run();
}
