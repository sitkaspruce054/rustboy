use crate::cartridge::Cartridge;
use crate::cpu::Cpu;
use crate::joypad::JoypadKey;
use crate::mmu::Mmu;
use crate::ppu::{SCREEN_HEIGHT, SCREEN_WIDTH};

#[cfg(feature = "sdl")]
use sdl2::event::Event;
#[cfg(feature = "sdl")]
use sdl2::keyboard::Keycode;
#[cfg(feature = "sdl")]
use sdl2::pixels::PixelFormatEnum;
#[cfg(feature = "sdl")]
use sdl2::render::TextureAccess;


const CYCLES_PER_FRAME: u32 = 70224; // ~59.7 Hz

pub struct Emulator {
    cpu: Cpu,
    mmu: Mmu,
}

impl Emulator {
    pub fn new(rom_path: &str) -> Result<Self, String> {
        let cartridge = Cartridge::load(rom_path)?;
        let mmu = Mmu::new(cartridge);
        let cpu = Cpu::new(mmu.cgb_mode);

        Ok(Emulator { cpu, mmu })
    }

    #[cfg(feature = "sdl")]
    pub fn run(&mut self) {
        let sdl_context = sdl2::init().expect("Failed to initialize SDL2");
        let video_subsystem = sdl_context.video().expect("Failed to get video subsystem");

        let scale = 3;
        let window = video_subsystem
            .window(
                "RustBoy - Game Boy Emulator",
                (SCREEN_WIDTH * scale) as u32,
                (SCREEN_HEIGHT * scale) as u32,
            )
            .position_centered()
            .build()
            .expect("Failed to create window");

        let mut canvas = window
            .into_canvas()
            .accelerated()
            .present_vsync()
            .build()
            .expect("Failed to create canvas");

        let texture_creator = canvas.texture_creator();
        let mut texture = texture_creator
            .create_texture(
                PixelFormatEnum::RGB24,
                TextureAccess::Streaming,
                SCREEN_WIDTH as u32,
                SCREEN_HEIGHT as u32,
            )
            .expect("Failed to create texture");

        let mut event_pump = sdl_context.event_pump().expect("Failed to get event pump");

        // Initial draw to show window immediately
        canvas.set_draw_color(sdl2::pixels::Color::RGB(255, 255, 255));
        canvas.clear();
        canvas.present();

        'running: loop {
            // Handle events
            for event in event_pump.poll_iter() {
                match event {
                    Event::Quit { .. }
                    | Event::KeyDown {
                        keycode: Some(Keycode::Escape),
                        ..
                    } => {
                        self.mmu.cartridge.save();
                        break 'running;
                    }

                    Event::KeyDown {
                        keycode: Some(keycode),
                        ..
                    } => {
                        if let Some(key) = Self::keycode_to_joypad(keycode) {
                            if self.mmu.joypad.key_down(key) {
                                self.mmu.if_ |= 0x10; // Joypad interrupt
                            }
                        }
                    }

                    Event::KeyUp {
                        keycode: Some(keycode),
                        ..
                    } => {
                        if let Some(key) = Self::keycode_to_joypad(keycode) {
                            self.mmu.joypad.key_up(key);
                        }
                    }

                    _ => {}
                }
            }

            // Run one frame
            self.run_frame();

            // Update display
            if self.mmu.ppu.frame_ready {
                self.mmu.ppu.frame_ready = false;
                texture
                    .update(None, &self.mmu.ppu.framebuffer, SCREEN_WIDTH * 3)
                    .expect("Failed to update texture");
                canvas.clear();
                canvas
                    .copy(&texture, None, None)
                    .expect("Failed to copy texture");
                canvas.present();
            }
        }
    }

    #[cfg(not(feature = "sdl"))]
    pub fn run(&mut self) {
        // Headless mode - run until completion
        self.run_headless(500_000_000);
    }

    fn run_frame(&mut self) {
        let mut cycles_this_frame = 0u32;

        while cycles_this_frame < CYCLES_PER_FRAME {
            // Handle interrupts
            let int_cycles = self.cpu.handle_interrupts(&mut self.mmu);
            if int_cycles > 0 {
                cycles_this_frame += int_cycles;
                self.mmu.update(int_cycles);
                continue;
            }

            // Execute one instruction
            let cycles = self.cpu.step(&mut self.mmu);
            cycles_this_frame += cycles;

            // Update MMU (timer, PPU)
            self.mmu.update(cycles);
        }
    }

    #[cfg(feature = "sdl")]
    fn keycode_to_joypad(keycode: Keycode) -> Option<JoypadKey> {
        match keycode {
            Keycode::Z => Some(JoypadKey::A),
            Keycode::X => Some(JoypadKey::B),
            Keycode::Return => Some(JoypadKey::Start),
            Keycode::RShift => Some(JoypadKey::Select),
            Keycode::Up => Some(JoypadKey::Up),
            Keycode::Down => Some(JoypadKey::Down),
            Keycode::Left => Some(JoypadKey::Left),
            Keycode::Right => Some(JoypadKey::Right),
            _ => None,
        }
    }

    // Headless mode for running tests without display
    #[allow(dead_code)]
    pub fn run_headless(&mut self, max_cycles: u64) -> String {
        let mut total_cycles = 0u64;

        while total_cycles < max_cycles {
            // Handle interrupts
            let int_cycles = self.cpu.handle_interrupts(&mut self.mmu);
            if int_cycles > 0 {
                total_cycles += int_cycles as u64;
                self.mmu.update(int_cycles);
                continue;
            }

            // Execute one instruction
            let cycles = self.cpu.step(&mut self.mmu);
            total_cycles += cycles as u64;

            // Update MMU (timer, PPU)
            self.mmu.update(cycles);

            // Check for test completion (Blargg tests write to serial)
            let output = self.mmu.get_serial_output();
            if output.contains("Passed") || output.contains("Failed") {
                break;
            }
        }

        self.mmu.get_serial_output()
    }
}
