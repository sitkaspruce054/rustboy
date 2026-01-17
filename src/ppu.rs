// PPU modes
const MODE_HBLANK: u8 = 0;
const MODE_VBLANK: u8 = 1;
const MODE_OAM_SCAN: u8 = 2;
const MODE_DRAWING: u8 = 3;

// Screen dimensions
pub const SCREEN_WIDTH: usize = 160;
pub const SCREEN_HEIGHT: usize = 144;

// Cycle timings
const OAM_SCAN_CYCLES: u32 = 80;
const DRAWING_CYCLES: u32 = 172;
const HBLANK_CYCLES: u32 = 204;
const SCANLINE_CYCLES: u32 = 456;
const VBLANK_LINES: u8 = 10;

pub struct Ppu {
    // VRAM (8KB DMG, 16KB CGB - 2 banks)
    vram: [u8; 0x4000],
    vram_bank: u8, // CGB VRAM bank (0xFF4F)

    // OAM (160 bytes)
    oam: [u8; 0xA0],

    // LCD Control registers
    pub lcdc: u8, // 0xFF40
    pub stat: u8, // 0xFF41
    pub scy: u8,  // 0xFF42
    pub scx: u8,  // 0xFF43
    pub ly: u8,   // 0xFF44
    pub lyc: u8,  // 0xFF45
    pub bgp: u8,  // 0xFF47 (DMG palette)
    pub obp0: u8, // 0xFF48 (DMG sprite palette 0)
    pub obp1: u8, // 0xFF49 (DMG sprite palette 1)
    pub wy: u8,   // 0xFF4A
    pub wx: u8,   // 0xFF4B

    // CGB Color Palettes
    bcps: u8,             // 0xFF68 - BG Palette Index
    bcpd: [u8; 64],       // BG Palette Data (8 palettes * 4 colors * 2 bytes)
    ocps: u8,             // 0xFF6A - OBJ Palette Index
    ocpd: [u8; 64],       // OBJ Palette Data

    // CGB mode
    pub cgb_mode: bool,

    // Internal state
    mode: u8,
    cycles: u32,
    window_line_counter: u8,

    // Scanline priority buffer (for CGB sprite priority)
    bg_priority: [bool; SCREEN_WIDTH],
    bg_color_zero: [bool; SCREEN_WIDTH],

    // Framebuffer (RGB24 format - 3 bytes per pixel)
    pub framebuffer: [u8; SCREEN_WIDTH * SCREEN_HEIGHT * 3],
    pub frame_ready: bool,
}

impl Ppu {
    pub fn new(cgb_mode: bool) -> Self {
        // Initialize CGB palettes with default grayscale values
        // This simulates what the CGB boot ROM does for DMG games
        let mut bcpd = [0u8; 64];
        let mut ocpd = [0u8; 64];

        // Default grayscale palette (white, light gray, dark gray, black)
        // Each color is 2 bytes in little-endian 15-bit RGB format
        let default_colors: [(u8, u8); 4] = [
            (0xFF, 0x7F), // White:      0x7FFF
            (0x4A, 0x52), // Light gray: 0x524A
            (0x29, 0x29), // Dark gray:  0x2929
            (0x00, 0x00), // Black:      0x0000
        ];

        // Initialize all 8 BG palettes and 8 OBJ palettes with default grayscale
        for palette in 0..8 {
            for color in 0..4 {
                let idx = palette * 8 + color * 2;
                bcpd[idx] = default_colors[color].0;
                bcpd[idx + 1] = default_colors[color].1;
                ocpd[idx] = default_colors[color].0;
                ocpd[idx + 1] = default_colors[color].1;
            }
        }

        Ppu {
            vram: [0; 0x4000],
            vram_bank: 0,
            oam: [0; 0xA0],
            lcdc: 0x91,
            stat: 0x82, // Mode 2 (OAM_SCAN)
            scy: 0,
            scx: 0,
            ly: 0,
            lyc: 0,
            bgp: 0xFC,
            obp0: 0xFF,
            obp1: 0xFF,
            wy: 0,
            wx: 0,
            bcps: 0,
            bcpd,
            ocps: 0,
            ocpd,
            cgb_mode,
            mode: MODE_OAM_SCAN,
            cycles: 0,
            window_line_counter: 0,
            bg_priority: [false; SCREEN_WIDTH],
            bg_color_zero: [true; SCREEN_WIDTH],
            framebuffer: [0xFF; SCREEN_WIDTH * SCREEN_HEIGHT * 3],
            frame_ready: false,
        }
    }

    pub fn read_vram(&self, addr: u16) -> u8 {
        if self.mode == MODE_DRAWING && self.lcd_enabled() {
            return 0xFF;
        }
        let offset = (addr - 0x8000) as usize;
        let bank_offset = if self.cgb_mode && self.vram_bank == 1 {
            0x2000
        } else {
            0
        };
        self.vram[bank_offset + offset]
    }

    pub fn write_vram(&mut self, addr: u16, value: u8) {
        if self.mode == MODE_DRAWING && self.lcd_enabled() {
            return;
        }
        let offset = (addr - 0x8000) as usize;
        let bank_offset = if self.cgb_mode && self.vram_bank == 1 {
            0x2000
        } else {
            0
        };
        self.vram[bank_offset + offset] = value;
    }

    pub fn read_oam(&self, addr: u16) -> u8 {
        if (self.mode == MODE_OAM_SCAN || self.mode == MODE_DRAWING) && self.lcd_enabled() {
            return 0xFF;
        }
        self.oam[(addr - 0xFE00) as usize]
    }

    pub fn write_oam(&mut self, addr: u16, value: u8) {
        if (self.mode == MODE_OAM_SCAN || self.mode == MODE_DRAWING) && self.lcd_enabled() {
            return;
        }
        self.oam[(addr - 0xFE00) as usize] = value;
    }

    // CGB VRAM Bank register (0xFF4F)
    pub fn read_vbk(&self) -> u8 {
        if self.cgb_mode {
            0xFE | self.vram_bank
        } else {
            0xFF
        }
    }

    pub fn write_vbk(&mut self, value: u8) {
        if self.cgb_mode {
            self.vram_bank = value & 0x01;
        }
    }

    // CGB Background Palette Index (0xFF68)
    pub fn read_bcps(&self) -> u8 {
        if self.cgb_mode {
            self.bcps | 0x40
        } else {
            0xFF
        }
    }

    pub fn write_bcps(&mut self, value: u8) {
        if self.cgb_mode {
            self.bcps = value;
        }
    }

    // CGB Background Palette Data (0xFF69)
    pub fn read_bcpd(&self) -> u8 {
        if self.cgb_mode {
            let index = (self.bcps & 0x3F) as usize;
            self.bcpd[index]
        } else {
            0xFF
        }
    }

    pub fn write_bcpd(&mut self, value: u8) {
        if self.cgb_mode {
            let index = (self.bcps & 0x3F) as usize;
            self.bcpd[index] = value;
            // Auto-increment if bit 7 is set
            if self.bcps & 0x80 != 0 {
                self.bcps = (self.bcps & 0x80) | ((self.bcps + 1) & 0x3F);
            }
        }
    }

    // CGB Object Palette Index (0xFF6A)
    pub fn read_ocps(&self) -> u8 {
        if self.cgb_mode {
            self.ocps | 0x40
        } else {
            0xFF
        }
    }

    pub fn write_ocps(&mut self, value: u8) {
        if self.cgb_mode {
            self.ocps = value;
        }
    }

    // CGB Object Palette Data (0xFF6B)
    pub fn read_ocpd(&self) -> u8 {
        if self.cgb_mode {
            let index = (self.ocps & 0x3F) as usize;
            self.ocpd[index]
        } else {
            0xFF
        }
    }

    pub fn write_ocpd(&mut self, value: u8) {
        if self.cgb_mode {
            let index = (self.ocps & 0x3F) as usize;
            self.ocpd[index] = value;
            // Auto-increment if bit 7 is set
            if self.ocps & 0x80 != 0 {
                self.ocps = (self.ocps & 0x80) | ((self.ocps + 1) & 0x3F);
            }
        }
    }

    fn lcd_enabled(&self) -> bool {
        self.lcdc & 0x80 != 0
    }

    fn bg_enabled(&self) -> bool {
        // In CGB mode, bit 0 controls master priority, BG is always rendered
        if self.cgb_mode {
            true
        } else {
            self.lcdc & 0x01 != 0
        }
    }

    fn bg_priority_enabled(&self) -> bool {
        self.lcdc & 0x01 != 0
    }

    fn sprites_enabled(&self) -> bool {
        self.lcdc & 0x02 != 0
    }

    fn sprite_size(&self) -> u8 {
        if self.lcdc & 0x04 != 0 { 16 } else { 8 }
    }

    fn bg_tile_map(&self) -> u16 {
        if self.lcdc & 0x08 != 0 { 0x9C00 } else { 0x9800 }
    }

    fn tile_data_base(&self) -> u16 {
        if self.lcdc & 0x10 != 0 { 0x8000 } else { 0x8800 }
    }

    fn tile_data_signed(&self) -> bool {
        self.lcdc & 0x10 == 0
    }

    fn window_enabled(&self) -> bool {
        self.lcdc & 0x20 != 0
    }

    fn window_tile_map(&self) -> u16 {
        if self.lcdc & 0x40 != 0 { 0x9C00 } else { 0x9800 }
    }

    fn set_mode(&mut self, mode: u8) {
        self.mode = mode;
        self.stat = (self.stat & 0xFC) | mode;
    }

    pub fn update(&mut self, cycles: u32) -> u8 {
        let mut interrupts = 0u8;

        if !self.lcd_enabled() {
            return 0;
        }

        self.cycles += cycles;

        match self.mode {
            MODE_OAM_SCAN => {
                if self.cycles >= OAM_SCAN_CYCLES {
                    self.cycles -= OAM_SCAN_CYCLES;
                    self.set_mode(MODE_DRAWING);
                }
            }

            MODE_DRAWING => {
                if self.cycles >= DRAWING_CYCLES {
                    self.cycles -= DRAWING_CYCLES;
                    self.render_scanline();
                    self.set_mode(MODE_HBLANK);

                    if self.stat & 0x08 != 0 {
                        interrupts |= 0x02;
                    }
                }
            }

            MODE_HBLANK => {
                if self.cycles >= HBLANK_CYCLES {
                    self.cycles -= HBLANK_CYCLES;
                    self.ly += 1;

                    if self.ly == self.lyc {
                        self.stat |= 0x04;
                        if self.stat & 0x40 != 0 {
                            interrupts |= 0x02;
                        }
                    } else {
                        self.stat &= !0x04;
                    }

                    if self.ly >= SCREEN_HEIGHT as u8 {
                        self.set_mode(MODE_VBLANK);
                        self.frame_ready = true;
                        interrupts |= 0x01;

                        if self.stat & 0x10 != 0 {
                            interrupts |= 0x02;
                        }
                    } else {
                        self.set_mode(MODE_OAM_SCAN);

                        if self.stat & 0x20 != 0 {
                            interrupts |= 0x02;
                        }
                    }
                }
            }

            MODE_VBLANK => {
                if self.cycles >= SCANLINE_CYCLES {
                    self.cycles -= SCANLINE_CYCLES;
                    self.ly += 1;

                    if self.ly == self.lyc {
                        self.stat |= 0x04;
                        if self.stat & 0x40 != 0 {
                            interrupts |= 0x02;
                        }
                    } else {
                        self.stat &= !0x04;
                    }

                    if self.ly >= SCREEN_HEIGHT as u8 + VBLANK_LINES {
                        self.ly = 0;
                        self.window_line_counter = 0;
                        self.set_mode(MODE_OAM_SCAN);

                        if self.ly == self.lyc {
                            self.stat |= 0x04;
                            if self.stat & 0x40 != 0 {
                                interrupts |= 0x02;
                            }
                        } else {
                            self.stat &= !0x04;
                        }

                        if self.stat & 0x20 != 0 {
                            interrupts |= 0x02;
                        }
                    }
                }
            }

            _ => {}
        }

        interrupts
    }

    fn render_scanline(&mut self) {
        if !self.lcd_enabled() {
            return;
        }

        let ly = self.ly as usize;
        if ly >= SCREEN_HEIGHT {
            return;
        }

        // Reset priority buffers
        self.bg_priority = [false; SCREEN_WIDTH];
        self.bg_color_zero = [true; SCREEN_WIDTH];

        // Clear scanline to white
        let line_offset = ly * SCREEN_WIDTH * 3;
        for x in 0..SCREEN_WIDTH {
            let offset = line_offset + x * 3;
            self.framebuffer[offset] = 0xFF;
            self.framebuffer[offset + 1] = 0xFF;
            self.framebuffer[offset + 2] = 0xFF;
        }

        if self.bg_enabled() {
            self.render_bg_line(ly);
        }

        if self.sprites_enabled() {
            self.render_sprites_line(ly);
        }
    }

    fn render_bg_line(&mut self, ly: usize) {
        let tile_data_base = self.tile_data_base();
        let signed = self.tile_data_signed();
        let bg_map = self.bg_tile_map();
        let win_map = self.window_tile_map();

        let window_visible = self.window_enabled() && self.wy <= ly as u8;
        let mut used_window = false;

        for x in 0..SCREEN_WIDTH {
            let map_addr;
            let tile_y;
            let tile_x;

            if window_visible && x as u8 + 7 >= self.wx {
                used_window = true;
                map_addr = win_map;
                tile_y = self.window_line_counter as usize;
                tile_x = (x as u8).wrapping_sub(self.wx.wrapping_sub(7)) as usize;
            } else {
                map_addr = bg_map;
                tile_y = self.scy.wrapping_add(ly as u8) as usize;
                tile_x = self.scx.wrapping_add(x as u8) as usize;
            }

            let map_x = tile_x / 8;
            let map_y = tile_y / 8;
            let map_offset = (map_y * 32 + map_x) as u16;

            // Get tile index from VRAM bank 0
            let tile_index = self.vram[(map_addr - 0x8000 + map_offset) as usize];

            // CGB: Get tile attributes from VRAM bank 1
            let (palette_num, vram_bank, flip_x, flip_y, bg_priority) = if self.cgb_mode {
                let attr = self.vram[0x2000 + (map_addr - 0x8000 + map_offset) as usize];
                (
                    attr & 0x07,                    // Palette number (0-7)
                    (attr >> 3) & 0x01,             // VRAM bank
                    attr & 0x20 != 0,               // Horizontal flip
                    attr & 0x40 != 0,               // Vertical flip
                    attr & 0x80 != 0,               // BG-to-OAM priority
                )
            } else {
                (0, 0, false, false, false)
            };

            // Calculate tile row with vertical flip
            let tile_row = if flip_y {
                (7 - (tile_y % 8)) * 2
            } else {
                (tile_y % 8) * 2
            };

            // Get tile data address
            let tile_addr = if signed {
                let signed_index = tile_index as i8 as i16;
                (tile_data_base as i16 + (signed_index + 128) * 16) as u16
            } else {
                tile_data_base + (tile_index as u16) * 16
            };

            // Read from correct VRAM bank
            let vram_offset = if self.cgb_mode && vram_bank == 1 {
                0x2000
            } else {
                0
            };

            let tile_data_low = self.vram[vram_offset + (tile_addr - 0x8000 + tile_row as u16) as usize];
            let tile_data_high = self.vram[vram_offset + (tile_addr - 0x8000 + tile_row as u16 + 1) as usize];

            // Get pixel with horizontal flip
            let pixel_bit = if flip_x {
                tile_x % 8
            } else {
                7 - (tile_x % 8)
            };
            let color_low = (tile_data_low >> pixel_bit) & 1;
            let color_high = (tile_data_high >> pixel_bit) & 1;
            let color_index = (color_high << 1) | color_low;

            // Store priority info
            self.bg_color_zero[x] = color_index == 0;
            self.bg_priority[x] = bg_priority;

            let (r, g, b) = if self.cgb_mode {
                self.get_cgb_bg_color(palette_num, color_index)
            } else {
                let color = (self.bgp >> (color_index * 2)) & 0x03;
                let gray = self.get_dmg_color(color);
                (gray, gray, gray)
            };

            let offset = (ly * SCREEN_WIDTH + x) * 3;
            self.framebuffer[offset] = r;
            self.framebuffer[offset + 1] = g;
            self.framebuffer[offset + 2] = b;
        }

        if used_window {
            self.window_line_counter += 1;
        }
    }

    fn render_sprites_line(&mut self, ly: usize) {
        let sprite_height = self.sprite_size() as usize;
        let mut sprites_on_line = Vec::new();

        for i in 0..40 {
            let sprite_y = self.oam[i * 4] as i16 - 16;
            let sprite_x = self.oam[i * 4 + 1] as i16 - 8;

            if ly as i16 >= sprite_y && (ly as i16) < sprite_y + sprite_height as i16 {
                sprites_on_line.push((sprite_x, i));
                if sprites_on_line.len() >= 10 {
                    break;
                }
            }
        }

        // CGB: Sort by OAM position only (not X)
        // DMG: Sort by X position, then OAM position
        if !self.cgb_mode {
            sprites_on_line.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        }

        // Render sprites in reverse order
        for (sprite_x, sprite_idx) in sprites_on_line.iter().rev() {
            let sprite_y = self.oam[sprite_idx * 4] as i16 - 16;
            let tile_index = self.oam[sprite_idx * 4 + 2];
            let attributes = self.oam[sprite_idx * 4 + 3];

            let flip_x = attributes & 0x20 != 0;
            let flip_y = attributes & 0x40 != 0;
            let bg_over_obj = attributes & 0x80 != 0;

            // CGB specific attributes
            let (palette_num, vram_bank) = if self.cgb_mode {
                (
                    attributes & 0x07,       // CGB palette number
                    (attributes >> 3) & 0x01 // VRAM bank
                )
            } else {
                let dmg_palette = if attributes & 0x10 != 0 { 1 } else { 0 };
                (dmg_palette, 0)
            };

            let mut row = ly as i16 - sprite_y;
            if flip_y {
                row = sprite_height as i16 - 1 - row;
            }

            let tile = if sprite_height == 16 {
                if row >= 8 {
                    (tile_index & 0xFE) + 1
                } else {
                    tile_index & 0xFE
                }
            } else {
                tile_index
            };

            let tile_row = (row % 8) as u16 * 2;
            let tile_addr = 0x8000 + (tile as u16) * 16 + tile_row;

            let vram_offset = if self.cgb_mode && vram_bank == 1 {
                0x2000
            } else {
                0
            };

            let tile_data_low = self.vram[vram_offset + (tile_addr - 0x8000) as usize];
            let tile_data_high = self.vram[vram_offset + (tile_addr - 0x8000 + 1) as usize];

            for pixel in 0..8i16 {
                let x = *sprite_x + pixel;
                if x < 0 || x >= SCREEN_WIDTH as i16 {
                    continue;
                }
                let x = x as usize;

                let bit = if flip_x { pixel } else { 7 - pixel };
                let color_low = (tile_data_low >> bit) & 1;
                let color_high = (tile_data_high >> bit) & 1;
                let color_index = (color_high << 1) | color_low;

                // Color 0 is transparent
                if color_index == 0 {
                    continue;
                }

                // Check sprite priority
                if self.cgb_mode {
                    // CGB priority:
                    // 1. If LCDC bit 0 = 0, sprites always on top
                    // 2. If BG tile has priority bit set, BG wins (unless color 0)
                    // 3. If sprite has BG priority bit set, BG wins (unless color 0)
                    if self.bg_priority_enabled() {
                        if self.bg_priority[x] && !self.bg_color_zero[x] {
                            continue;
                        }
                        if bg_over_obj && !self.bg_color_zero[x] {
                            continue;
                        }
                    }
                } else {
                    // DMG priority
                    if bg_over_obj && !self.bg_color_zero[x] {
                        continue;
                    }
                }

                let (r, g, b) = if self.cgb_mode {
                    self.get_cgb_obj_color(palette_num, color_index)
                } else {
                    let palette = if palette_num == 1 { self.obp1 } else { self.obp0 };
                    let color = (palette >> (color_index * 2)) & 0x03;
                    let gray = self.get_dmg_color(color);
                    (gray, gray, gray)
                };

                let offset = (ly * SCREEN_WIDTH + x) * 3;
                self.framebuffer[offset] = r;
                self.framebuffer[offset + 1] = g;
                self.framebuffer[offset + 2] = b;
            }
        }
    }

    fn get_dmg_color(&self, color: u8) -> u8 {
        match color {
            0 => 0xFF, // White
            1 => 0xAA, // Light gray
            2 => 0x55, // Dark gray
            3 => 0x00, // Black
            _ => 0xFF,
        }
    }

    fn get_cgb_bg_color(&self, palette: u8, color_index: u8) -> (u8, u8, u8) {
        let index = (palette as usize * 8) + (color_index as usize * 2);
        let low = self.bcpd[index];
        let high = self.bcpd[index + 1];
        self.rgb15_to_rgb24(low, high)
    }

    fn get_cgb_obj_color(&self, palette: u8, color_index: u8) -> (u8, u8, u8) {
        let index = (palette as usize * 8) + (color_index as usize * 2);
        let low = self.ocpd[index];
        let high = self.ocpd[index + 1];
        self.rgb15_to_rgb24(low, high)
    }

    fn rgb15_to_rgb24(&self, low: u8, high: u8) -> (u8, u8, u8) {
        let color = (high as u16) << 8 | low as u16;
        let r = (color & 0x1F) as u8;
        let g = ((color >> 5) & 0x1F) as u8;
        let b = ((color >> 10) & 0x1F) as u8;
        // Convert 5-bit to 8-bit with gamma correction for authentic look
        (
            (r << 3) | (r >> 2),
            (g << 3) | (g >> 2),
            (b << 3) | (b >> 2),
        )
    }
}
