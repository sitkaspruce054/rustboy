use crate::mmu::Mmu;

pub struct Cpu {
    // Registers
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub pc: u16,

    // Interrupt Master Enable
    pub ime: bool,
    pub ime_scheduled: bool,

    // Halt state
    pub halted: bool,
}

// Flag bit positions
const FLAG_Z: u8 = 7;
const FLAG_N: u8 = 6;
const FLAG_H: u8 = 5;
const FLAG_C: u8 = 4;

impl Cpu {
    pub fn new(cgb_mode: bool) -> Self {
        // Initial register values after boot ROM
        if cgb_mode {
            // CGB initial state
            Cpu {
                a: 0x11,
                f: 0x80,
                b: 0x00,
                c: 0x00,
                d: 0xFF,
                e: 0x56,
                h: 0x00,
                l: 0x0D,
                sp: 0xFFFE,
                pc: 0x0100,
                ime: false,
                ime_scheduled: false,
                halted: false,
            }
        } else {
            // DMG initial state
            Cpu {
                a: 0x01,
                f: 0xB0,
                b: 0x00,
                c: 0x13,
                d: 0x00,
                e: 0xD8,
                h: 0x01,
                l: 0x4D,
                sp: 0xFFFE,
                pc: 0x0100,
                ime: false,
                ime_scheduled: false,
                halted: false,
            }
        }
    }

    // Register pair accessors
    fn af(&self) -> u16 {
        ((self.a as u16) << 8) | (self.f as u16)
    }

    fn set_af(&mut self, value: u16) {
        self.a = (value >> 8) as u8;
        self.f = (value & 0xF0) as u8; // Lower 4 bits of F are always 0
    }

    fn bc(&self) -> u16 {
        ((self.b as u16) << 8) | (self.c as u16)
    }

    fn set_bc(&mut self, value: u16) {
        self.b = (value >> 8) as u8;
        self.c = value as u8;
    }

    fn de(&self) -> u16 {
        ((self.d as u16) << 8) | (self.e as u16)
    }

    fn set_de(&mut self, value: u16) {
        self.d = (value >> 8) as u8;
        self.e = value as u8;
    }

    fn hl(&self) -> u16 {
        ((self.h as u16) << 8) | (self.l as u16)
    }

    fn set_hl(&mut self, value: u16) {
        self.h = (value >> 8) as u8;
        self.l = value as u8;
    }

    // Flag accessors
    fn flag(&self, bit: u8) -> bool {
        (self.f >> bit) & 1 == 1
    }

    fn set_flag(&mut self, bit: u8, value: bool) {
        if value {
            self.f |= 1 << bit;
        } else {
            self.f &= !(1 << bit);
        }
    }

    fn z(&self) -> bool {
        self.flag(FLAG_Z)
    }
    fn n(&self) -> bool {
        self.flag(FLAG_N)
    }
    fn h(&self) -> bool {
        self.flag(FLAG_H)
    }
    fn c(&self) -> bool {
        self.flag(FLAG_C)
    }

    fn set_z(&mut self, value: bool) {
        self.set_flag(FLAG_Z, value);
    }
    fn set_n(&mut self, value: bool) {
        self.set_flag(FLAG_N, value);
    }
    fn set_h(&mut self, value: bool) {
        self.set_flag(FLAG_H, value);
    }
    fn set_c(&mut self, value: bool) {
        self.set_flag(FLAG_C, value);
    }

    // Fetch operations
    fn fetch_byte(&mut self, mmu: &Mmu) -> u8 {
        let byte = mmu.read_byte(self.pc);
        self.pc = self.pc.wrapping_add(1);
        byte
    }

    fn fetch_word(&mut self, mmu: &Mmu) -> u16 {
        let low = self.fetch_byte(mmu) as u16;
        let high = self.fetch_byte(mmu) as u16;
        (high << 8) | low
    }

    // Stack operations
    fn push_word(&mut self, mmu: &mut Mmu, value: u16) {
        self.sp = self.sp.wrapping_sub(1);
        mmu.write_byte(self.sp, (value >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        mmu.write_byte(self.sp, value as u8);
    }

    fn pop_word(&mut self, mmu: &Mmu) -> u16 {
        let low = mmu.read_byte(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        let high = mmu.read_byte(self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        (high << 8) | low
    }

    // ALU operations
    fn add_a(&mut self, value: u8) {
        let a = self.a;
        let result = a.wrapping_add(value);
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h((a & 0x0F) + (value & 0x0F) > 0x0F);
        self.set_c((a as u16) + (value as u16) > 0xFF);
        self.a = result;
    }

    fn adc_a(&mut self, value: u8) {
        let a = self.a;
        let carry = if self.c() { 1 } else { 0 };
        let result = a.wrapping_add(value).wrapping_add(carry);
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h((a & 0x0F) + (value & 0x0F) + carry > 0x0F);
        self.set_c((a as u16) + (value as u16) + (carry as u16) > 0xFF);
        self.a = result;
    }

    fn sub_a(&mut self, value: u8) {
        let a = self.a;
        let result = a.wrapping_sub(value);
        self.set_z(result == 0);
        self.set_n(true);
        self.set_h((a & 0x0F) < (value & 0x0F));
        self.set_c(a < value);
        self.a = result;
    }

    fn sbc_a(&mut self, value: u8) {
        let a = self.a;
        let carry = if self.c() { 1 } else { 0 };
        let result = a.wrapping_sub(value).wrapping_sub(carry);
        self.set_z(result == 0);
        self.set_n(true);
        self.set_h((a & 0x0F) < (value & 0x0F) + carry);
        self.set_c((a as u16) < (value as u16) + (carry as u16));
        self.a = result;
    }

    fn and_a(&mut self, value: u8) {
        self.a &= value;
        self.set_z(self.a == 0);
        self.set_n(false);
        self.set_h(true);
        self.set_c(false);
    }

    fn xor_a(&mut self, value: u8) {
        self.a ^= value;
        self.set_z(self.a == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(false);
    }

    fn or_a(&mut self, value: u8) {
        self.a |= value;
        self.set_z(self.a == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(false);
    }

    fn cp_a(&mut self, value: u8) {
        let a = self.a;
        self.set_z(a == value);
        self.set_n(true);
        self.set_h((a & 0x0F) < (value & 0x0F));
        self.set_c(a < value);
    }

    fn inc(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h((value & 0x0F) == 0x0F);
        result
    }

    fn dec(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        self.set_z(result == 0);
        self.set_n(true);
        self.set_h((value & 0x0F) == 0x00);
        result
    }

    fn add_hl(&mut self, value: u16) {
        let hl = self.hl();
        let result = hl.wrapping_add(value);
        self.set_n(false);
        self.set_h((hl & 0x0FFF) + (value & 0x0FFF) > 0x0FFF);
        self.set_c(hl > 0xFFFF - value);
        self.set_hl(result);
    }

    fn add_sp(&mut self, value: i8) -> u16 {
        let sp = self.sp;
        let value = value as i16 as u16;
        self.set_z(false);
        self.set_n(false);
        self.set_h((sp & 0x0F) + (value & 0x0F) > 0x0F);
        self.set_c((sp & 0xFF) + (value & 0xFF) > 0xFF);
        sp.wrapping_add(value)
    }

    // Rotate and shift operations
    fn rlc(&mut self, value: u8) -> u8 {
        let carry = value >> 7;
        let result = (value << 1) | carry;
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(carry == 1);
        result
    }

    fn rrc(&mut self, value: u8) -> u8 {
        let carry = value & 1;
        let result = (value >> 1) | (carry << 7);
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(carry == 1);
        result
    }

    fn rl(&mut self, value: u8) -> u8 {
        let old_carry = if self.c() { 1 } else { 0 };
        let new_carry = value >> 7;
        let result = (value << 1) | old_carry;
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(new_carry == 1);
        result
    }

    fn rr(&mut self, value: u8) -> u8 {
        let old_carry = if self.c() { 1 } else { 0 };
        let new_carry = value & 1;
        let result = (value >> 1) | (old_carry << 7);
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(new_carry == 1);
        result
    }

    fn sla(&mut self, value: u8) -> u8 {
        let carry = value >> 7;
        let result = value << 1;
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(carry == 1);
        result
    }

    fn sra(&mut self, value: u8) -> u8 {
        let carry = value & 1;
        let result = (value >> 1) | (value & 0x80);
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(carry == 1);
        result
    }

    fn swap(&mut self, value: u8) -> u8 {
        let result = ((value & 0x0F) << 4) | ((value & 0xF0) >> 4);
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(false);
        result
    }

    fn srl(&mut self, value: u8) -> u8 {
        let carry = value & 1;
        let result = value >> 1;
        self.set_z(result == 0);
        self.set_n(false);
        self.set_h(false);
        self.set_c(carry == 1);
        result
    }

    fn bit(&mut self, bit: u8, value: u8) {
        self.set_z((value >> bit) & 1 == 0);
        self.set_n(false);
        self.set_h(true);
    }

    fn res(value: u8, bit: u8) -> u8 {
        value & !(1 << bit)
    }

    fn set(value: u8, bit: u8) -> u8 {
        value | (1 << bit)
    }

    // Handle interrupts
    pub fn handle_interrupts(&mut self, mmu: &mut Mmu) -> u32 {
        if !self.ime && !self.halted {
            return 0;
        }

        let ie = mmu.read_byte(0xFFFF);
        let if_reg = mmu.read_byte(0xFF0F);
        let pending = ie & if_reg & 0x1F;

        if pending == 0 {
            return 0;
        }

        self.halted = false;

        if !self.ime {
            return 0;
        }

        self.ime = false;

        // Find highest priority interrupt
        let interrupt = pending.trailing_zeros() as u8;
        let vector = 0x0040 + (interrupt as u16) * 8;

        // Clear interrupt flag
        mmu.write_byte(0xFF0F, if_reg & !(1 << interrupt));

        // Push PC and jump to handler
        self.push_word(mmu, self.pc);
        self.pc = vector;

        20 // Interrupt handling takes 20 cycles
    }

    // Execute one instruction, returns cycles used
    pub fn step(&mut self, mmu: &mut Mmu) -> u32 {
        // Handle scheduled IME enable
        if self.ime_scheduled {
            self.ime = true;
            self.ime_scheduled = false;
        }

        if self.halted {
            return 4;
        }

        let opcode = self.fetch_byte(mmu);
        self.execute(opcode, mmu)
    }

    fn execute(&mut self, opcode: u8, mmu: &mut Mmu) -> u32 {
        match opcode {
            // NOP
            0x00 => 4,

            // LD BC,d16
            0x01 => {
                let value = self.fetch_word(mmu);
                self.set_bc(value);
                12
            }

            // LD (BC),A
            0x02 => {
                mmu.write_byte(self.bc(), self.a);
                8
            }

            // INC BC
            0x03 => {
                self.set_bc(self.bc().wrapping_add(1));
                8
            }

            // INC B
            0x04 => {
                self.b = self.inc(self.b);
                4
            }

            // DEC B
            0x05 => {
                self.b = self.dec(self.b);
                4
            }

            // LD B,d8
            0x06 => {
                self.b = self.fetch_byte(mmu);
                8
            }

            // RLCA
            0x07 => {
                let carry = self.a >> 7;
                self.a = (self.a << 1) | carry;
                self.set_z(false);
                self.set_n(false);
                self.set_h(false);
                self.set_c(carry == 1);
                4
            }

            // LD (a16),SP
            0x08 => {
                let addr = self.fetch_word(mmu);
                mmu.write_byte(addr, self.sp as u8);
                mmu.write_byte(addr.wrapping_add(1), (self.sp >> 8) as u8);
                20
            }

            // ADD HL,BC
            0x09 => {
                self.add_hl(self.bc());
                8
            }

            // LD A,(BC)
            0x0A => {
                self.a = mmu.read_byte(self.bc());
                8
            }

            // DEC BC
            0x0B => {
                self.set_bc(self.bc().wrapping_sub(1));
                8
            }

            // INC C
            0x0C => {
                self.c = self.inc(self.c);
                4
            }

            // DEC C
            0x0D => {
                self.c = self.dec(self.c);
                4
            }

            // LD C,d8
            0x0E => {
                self.c = self.fetch_byte(mmu);
                8
            }

            // RRCA
            0x0F => {
                let carry = self.a & 1;
                self.a = (self.a >> 1) | (carry << 7);
                self.set_z(false);
                self.set_n(false);
                self.set_h(false);
                self.set_c(carry == 1);
                4
            }

            // STOP (also handles CGB speed switch)
            0x10 => {
                self.fetch_byte(mmu); // Skip next byte
                mmu.do_speed_switch(); // Handle CGB speed switch if armed
                4
            }

            // LD DE,d16
            0x11 => {
                let value = self.fetch_word(mmu);
                self.set_de(value);
                12
            }

            // LD (DE),A
            0x12 => {
                mmu.write_byte(self.de(), self.a);
                8
            }

            // INC DE
            0x13 => {
                self.set_de(self.de().wrapping_add(1));
                8
            }

            // INC D
            0x14 => {
                self.d = self.inc(self.d);
                4
            }

            // DEC D
            0x15 => {
                self.d = self.dec(self.d);
                4
            }

            // LD D,d8
            0x16 => {
                self.d = self.fetch_byte(mmu);
                8
            }

            // RLA
            0x17 => {
                let old_carry = if self.c() { 1 } else { 0 };
                let new_carry = self.a >> 7;
                self.a = (self.a << 1) | old_carry;
                self.set_z(false);
                self.set_n(false);
                self.set_h(false);
                self.set_c(new_carry == 1);
                4
            }

            // JR r8
            0x18 => {
                let offset = self.fetch_byte(mmu) as i8;
                self.pc = self.pc.wrapping_add(offset as u16);
                12
            }

            // ADD HL,DE
            0x19 => {
                self.add_hl(self.de());
                8
            }

            // LD A,(DE)
            0x1A => {
                self.a = mmu.read_byte(self.de());
                8
            }

            // DEC DE
            0x1B => {
                self.set_de(self.de().wrapping_sub(1));
                8
            }

            // INC E
            0x1C => {
                self.e = self.inc(self.e);
                4
            }

            // DEC E
            0x1D => {
                self.e = self.dec(self.e);
                4
            }

            // LD E,d8
            0x1E => {
                self.e = self.fetch_byte(mmu);
                8
            }

            // RRA
            0x1F => {
                let old_carry = if self.c() { 1 } else { 0 };
                let new_carry = self.a & 1;
                self.a = (self.a >> 1) | (old_carry << 7);
                self.set_z(false);
                self.set_n(false);
                self.set_h(false);
                self.set_c(new_carry == 1);
                4
            }

            // JR NZ,r8
            0x20 => {
                let offset = self.fetch_byte(mmu) as i8;
                if !self.z() {
                    self.pc = self.pc.wrapping_add(offset as u16);
                    12
                } else {
                    8
                }
            }

            // LD HL,d16
            0x21 => {
                let value = self.fetch_word(mmu);
                self.set_hl(value);
                12
            }

            // LD (HL+),A
            0x22 => {
                mmu.write_byte(self.hl(), self.a);
                self.set_hl(self.hl().wrapping_add(1));
                8
            }

            // INC HL
            0x23 => {
                self.set_hl(self.hl().wrapping_add(1));
                8
            }

            // INC H
            0x24 => {
                self.h = self.inc(self.h);
                4
            }

            // DEC H
            0x25 => {
                self.h = self.dec(self.h);
                4
            }

            // LD H,d8
            0x26 => {
                self.h = self.fetch_byte(mmu);
                8
            }

            // DAA
            0x27 => {
                let mut adjust = 0u8;
                let mut carry = false;

                if self.h() || (!self.n() && (self.a & 0x0F) > 9) {
                    adjust |= 0x06;
                }

                if self.c() || (!self.n() && self.a > 0x99) {
                    adjust |= 0x60;
                    carry = true;
                }

                if self.n() {
                    self.a = self.a.wrapping_sub(adjust);
                } else {
                    self.a = self.a.wrapping_add(adjust);
                }

                self.set_z(self.a == 0);
                self.set_h(false);
                self.set_c(carry);
                4
            }

            // JR Z,r8
            0x28 => {
                let offset = self.fetch_byte(mmu) as i8;
                if self.z() {
                    self.pc = self.pc.wrapping_add(offset as u16);
                    12
                } else {
                    8
                }
            }

            // ADD HL,HL
            0x29 => {
                let hl = self.hl();
                self.add_hl(hl);
                8
            }

            // LD A,(HL+)
            0x2A => {
                self.a = mmu.read_byte(self.hl());
                self.set_hl(self.hl().wrapping_add(1));
                8
            }

            // DEC HL
            0x2B => {
                self.set_hl(self.hl().wrapping_sub(1));
                8
            }

            // INC L
            0x2C => {
                self.l = self.inc(self.l);
                4
            }

            // DEC L
            0x2D => {
                self.l = self.dec(self.l);
                4
            }

            // LD L,d8
            0x2E => {
                self.l = self.fetch_byte(mmu);
                8
            }

            // CPL
            0x2F => {
                self.a = !self.a;
                self.set_n(true);
                self.set_h(true);
                4
            }

            // JR NC,r8
            0x30 => {
                let offset = self.fetch_byte(mmu) as i8;
                if !self.c() {
                    self.pc = self.pc.wrapping_add(offset as u16);
                    12
                } else {
                    8
                }
            }

            // LD SP,d16
            0x31 => {
                self.sp = self.fetch_word(mmu);
                12
            }

            // LD (HL-),A
            0x32 => {
                mmu.write_byte(self.hl(), self.a);
                self.set_hl(self.hl().wrapping_sub(1));
                8
            }

            // INC SP
            0x33 => {
                self.sp = self.sp.wrapping_add(1);
                8
            }

            // INC (HL)
            0x34 => {
                let addr = self.hl();
                let value = mmu.read_byte(addr);
                let result = self.inc(value);
                mmu.write_byte(addr, result);
                12
            }

            // DEC (HL)
            0x35 => {
                let addr = self.hl();
                let value = mmu.read_byte(addr);
                let result = self.dec(value);
                mmu.write_byte(addr, result);
                12
            }

            // LD (HL),d8
            0x36 => {
                let value = self.fetch_byte(mmu);
                mmu.write_byte(self.hl(), value);
                12
            }

            // SCF
            0x37 => {
                self.set_n(false);
                self.set_h(false);
                self.set_c(true);
                4
            }

            // JR C,r8
            0x38 => {
                let offset = self.fetch_byte(mmu) as i8;
                if self.c() {
                    self.pc = self.pc.wrapping_add(offset as u16);
                    12
                } else {
                    8
                }
            }

            // ADD HL,SP
            0x39 => {
                self.add_hl(self.sp);
                8
            }

            // LD A,(HL-)
            0x3A => {
                self.a = mmu.read_byte(self.hl());
                self.set_hl(self.hl().wrapping_sub(1));
                8
            }

            // DEC SP
            0x3B => {
                self.sp = self.sp.wrapping_sub(1);
                8
            }

            // INC A
            0x3C => {
                self.a = self.inc(self.a);
                4
            }

            // DEC A
            0x3D => {
                self.a = self.dec(self.a);
                4
            }

            // LD A,d8
            0x3E => {
                self.a = self.fetch_byte(mmu);
                8
            }

            // CCF
            0x3F => {
                self.set_n(false);
                self.set_h(false);
                self.set_c(!self.c());
                4
            }

            // LD B,B
            0x40 => 4,

            // LD B,C
            0x41 => {
                self.b = self.c;
                4
            }

            // LD B,D
            0x42 => {
                self.b = self.d;
                4
            }

            // LD B,E
            0x43 => {
                self.b = self.e;
                4
            }

            // LD B,H
            0x44 => {
                self.b = self.h;
                4
            }

            // LD B,L
            0x45 => {
                self.b = self.l;
                4
            }

            // LD B,(HL)
            0x46 => {
                self.b = mmu.read_byte(self.hl());
                8
            }

            // LD B,A
            0x47 => {
                self.b = self.a;
                4
            }

            // LD C,B
            0x48 => {
                self.c = self.b;
                4
            }

            // LD C,C
            0x49 => 4,

            // LD C,D
            0x4A => {
                self.c = self.d;
                4
            }

            // LD C,E
            0x4B => {
                self.c = self.e;
                4
            }

            // LD C,H
            0x4C => {
                self.c = self.h;
                4
            }

            // LD C,L
            0x4D => {
                self.c = self.l;
                4
            }

            // LD C,(HL)
            0x4E => {
                self.c = mmu.read_byte(self.hl());
                8
            }

            // LD C,A
            0x4F => {
                self.c = self.a;
                4
            }

            // LD D,B
            0x50 => {
                self.d = self.b;
                4
            }

            // LD D,C
            0x51 => {
                self.d = self.c;
                4
            }

            // LD D,D
            0x52 => 4,

            // LD D,E
            0x53 => {
                self.d = self.e;
                4
            }

            // LD D,H
            0x54 => {
                self.d = self.h;
                4
            }

            // LD D,L
            0x55 => {
                self.d = self.l;
                4
            }

            // LD D,(HL)
            0x56 => {
                self.d = mmu.read_byte(self.hl());
                8
            }

            // LD D,A
            0x57 => {
                self.d = self.a;
                4
            }

            // LD E,B
            0x58 => {
                self.e = self.b;
                4
            }

            // LD E,C
            0x59 => {
                self.e = self.c;
                4
            }

            // LD E,D
            0x5A => {
                self.e = self.d;
                4
            }

            // LD E,E
            0x5B => 4,

            // LD E,H
            0x5C => {
                self.e = self.h;
                4
            }

            // LD E,L
            0x5D => {
                self.e = self.l;
                4
            }

            // LD E,(HL)
            0x5E => {
                self.e = mmu.read_byte(self.hl());
                8
            }

            // LD E,A
            0x5F => {
                self.e = self.a;
                4
            }

            // LD H,B
            0x60 => {
                self.h = self.b;
                4
            }

            // LD H,C
            0x61 => {
                self.h = self.c;
                4
            }

            // LD H,D
            0x62 => {
                self.h = self.d;
                4
            }

            // LD H,E
            0x63 => {
                self.h = self.e;
                4
            }

            // LD H,H
            0x64 => 4,

            // LD H,L
            0x65 => {
                self.h = self.l;
                4
            }

            // LD H,(HL)
            0x66 => {
                self.h = mmu.read_byte(self.hl());
                8
            }

            // LD H,A
            0x67 => {
                self.h = self.a;
                4
            }

            // LD L,B
            0x68 => {
                self.l = self.b;
                4
            }

            // LD L,C
            0x69 => {
                self.l = self.c;
                4
            }

            // LD L,D
            0x6A => {
                self.l = self.d;
                4
            }

            // LD L,E
            0x6B => {
                self.l = self.e;
                4
            }

            // LD L,H
            0x6C => {
                self.l = self.h;
                4
            }

            // LD L,L
            0x6D => 4,

            // LD L,(HL)
            0x6E => {
                self.l = mmu.read_byte(self.hl());
                8
            }

            // LD L,A
            0x6F => {
                self.l = self.a;
                4
            }

            // LD (HL),B
            0x70 => {
                mmu.write_byte(self.hl(), self.b);
                8
            }

            // LD (HL),C
            0x71 => {
                mmu.write_byte(self.hl(), self.c);
                8
            }

            // LD (HL),D
            0x72 => {
                mmu.write_byte(self.hl(), self.d);
                8
            }

            // LD (HL),E
            0x73 => {
                mmu.write_byte(self.hl(), self.e);
                8
            }

            // LD (HL),H
            0x74 => {
                mmu.write_byte(self.hl(), self.h);
                8
            }

            // LD (HL),L
            0x75 => {
                mmu.write_byte(self.hl(), self.l);
                8
            }

            // HALT
            0x76 => {
                self.halted = true;
                4
            }

            // LD (HL),A
            0x77 => {
                mmu.write_byte(self.hl(), self.a);
                8
            }

            // LD A,B
            0x78 => {
                self.a = self.b;
                4
            }

            // LD A,C
            0x79 => {
                self.a = self.c;
                4
            }

            // LD A,D
            0x7A => {
                self.a = self.d;
                4
            }

            // LD A,E
            0x7B => {
                self.a = self.e;
                4
            }

            // LD A,H
            0x7C => {
                self.a = self.h;
                4
            }

            // LD A,L
            0x7D => {
                self.a = self.l;
                4
            }

            // LD A,(HL)
            0x7E => {
                self.a = mmu.read_byte(self.hl());
                8
            }

            // LD A,A
            0x7F => 4,

            // ADD A,B
            0x80 => {
                self.add_a(self.b);
                4
            }

            // ADD A,C
            0x81 => {
                self.add_a(self.c);
                4
            }

            // ADD A,D
            0x82 => {
                self.add_a(self.d);
                4
            }

            // ADD A,E
            0x83 => {
                self.add_a(self.e);
                4
            }

            // ADD A,H
            0x84 => {
                self.add_a(self.h);
                4
            }

            // ADD A,L
            0x85 => {
                self.add_a(self.l);
                4
            }

            // ADD A,(HL)
            0x86 => {
                let value = mmu.read_byte(self.hl());
                self.add_a(value);
                8
            }

            // ADD A,A
            0x87 => {
                self.add_a(self.a);
                4
            }

            // ADC A,B
            0x88 => {
                self.adc_a(self.b);
                4
            }

            // ADC A,C
            0x89 => {
                self.adc_a(self.c);
                4
            }

            // ADC A,D
            0x8A => {
                self.adc_a(self.d);
                4
            }

            // ADC A,E
            0x8B => {
                self.adc_a(self.e);
                4
            }

            // ADC A,H
            0x8C => {
                self.adc_a(self.h);
                4
            }

            // ADC A,L
            0x8D => {
                self.adc_a(self.l);
                4
            }

            // ADC A,(HL)
            0x8E => {
                let value = mmu.read_byte(self.hl());
                self.adc_a(value);
                8
            }

            // ADC A,A
            0x8F => {
                self.adc_a(self.a);
                4
            }

            // SUB B
            0x90 => {
                self.sub_a(self.b);
                4
            }

            // SUB C
            0x91 => {
                self.sub_a(self.c);
                4
            }

            // SUB D
            0x92 => {
                self.sub_a(self.d);
                4
            }

            // SUB E
            0x93 => {
                self.sub_a(self.e);
                4
            }

            // SUB H
            0x94 => {
                self.sub_a(self.h);
                4
            }

            // SUB L
            0x95 => {
                self.sub_a(self.l);
                4
            }

            // SUB (HL)
            0x96 => {
                let value = mmu.read_byte(self.hl());
                self.sub_a(value);
                8
            }

            // SUB A
            0x97 => {
                self.sub_a(self.a);
                4
            }

            // SBC A,B
            0x98 => {
                self.sbc_a(self.b);
                4
            }

            // SBC A,C
            0x99 => {
                self.sbc_a(self.c);
                4
            }

            // SBC A,D
            0x9A => {
                self.sbc_a(self.d);
                4
            }

            // SBC A,E
            0x9B => {
                self.sbc_a(self.e);
                4
            }

            // SBC A,H
            0x9C => {
                self.sbc_a(self.h);
                4
            }

            // SBC A,L
            0x9D => {
                self.sbc_a(self.l);
                4
            }

            // SBC A,(HL)
            0x9E => {
                let value = mmu.read_byte(self.hl());
                self.sbc_a(value);
                8
            }

            // SBC A,A
            0x9F => {
                self.sbc_a(self.a);
                4
            }

            // AND B
            0xA0 => {
                self.and_a(self.b);
                4
            }

            // AND C
            0xA1 => {
                self.and_a(self.c);
                4
            }

            // AND D
            0xA2 => {
                self.and_a(self.d);
                4
            }

            // AND E
            0xA3 => {
                self.and_a(self.e);
                4
            }

            // AND H
            0xA4 => {
                self.and_a(self.h);
                4
            }

            // AND L
            0xA5 => {
                self.and_a(self.l);
                4
            }

            // AND (HL)
            0xA6 => {
                let value = mmu.read_byte(self.hl());
                self.and_a(value);
                8
            }

            // AND A
            0xA7 => {
                self.and_a(self.a);
                4
            }

            // XOR B
            0xA8 => {
                self.xor_a(self.b);
                4
            }

            // XOR C
            0xA9 => {
                self.xor_a(self.c);
                4
            }

            // XOR D
            0xAA => {
                self.xor_a(self.d);
                4
            }

            // XOR E
            0xAB => {
                self.xor_a(self.e);
                4
            }

            // XOR H
            0xAC => {
                self.xor_a(self.h);
                4
            }

            // XOR L
            0xAD => {
                self.xor_a(self.l);
                4
            }

            // XOR (HL)
            0xAE => {
                let value = mmu.read_byte(self.hl());
                self.xor_a(value);
                8
            }

            // XOR A
            0xAF => {
                self.xor_a(self.a);
                4
            }

            // OR B
            0xB0 => {
                self.or_a(self.b);
                4
            }

            // OR C
            0xB1 => {
                self.or_a(self.c);
                4
            }

            // OR D
            0xB2 => {
                self.or_a(self.d);
                4
            }

            // OR E
            0xB3 => {
                self.or_a(self.e);
                4
            }

            // OR H
            0xB4 => {
                self.or_a(self.h);
                4
            }

            // OR L
            0xB5 => {
                self.or_a(self.l);
                4
            }

            // OR (HL)
            0xB6 => {
                let value = mmu.read_byte(self.hl());
                self.or_a(value);
                8
            }

            // OR A
            0xB7 => {
                self.or_a(self.a);
                4
            }

            // CP B
            0xB8 => {
                self.cp_a(self.b);
                4
            }

            // CP C
            0xB9 => {
                self.cp_a(self.c);
                4
            }

            // CP D
            0xBA => {
                self.cp_a(self.d);
                4
            }

            // CP E
            0xBB => {
                self.cp_a(self.e);
                4
            }

            // CP H
            0xBC => {
                self.cp_a(self.h);
                4
            }

            // CP L
            0xBD => {
                self.cp_a(self.l);
                4
            }

            // CP (HL)
            0xBE => {
                let value = mmu.read_byte(self.hl());
                self.cp_a(value);
                8
            }

            // CP A
            0xBF => {
                self.cp_a(self.a);
                4
            }

            // RET NZ
            0xC0 => {
                if !self.z() {
                    self.pc = self.pop_word(mmu);
                    20
                } else {
                    8
                }
            }

            // POP BC
            0xC1 => {
                let value = self.pop_word(mmu);
                self.set_bc(value);
                12
            }

            // JP NZ,a16
            0xC2 => {
                let addr = self.fetch_word(mmu);
                if !self.z() {
                    self.pc = addr;
                    16
                } else {
                    12
                }
            }

            // JP a16
            0xC3 => {
                self.pc = self.fetch_word(mmu);
                16
            }

            // CALL NZ,a16
            0xC4 => {
                let addr = self.fetch_word(mmu);
                if !self.z() {
                    self.push_word(mmu, self.pc);
                    self.pc = addr;
                    24
                } else {
                    12
                }
            }

            // PUSH BC
            0xC5 => {
                self.push_word(mmu, self.bc());
                16
            }

            // ADD A,d8
            0xC6 => {
                let value = self.fetch_byte(mmu);
                self.add_a(value);
                8
            }

            // RST 00H
            0xC7 => {
                self.push_word(mmu, self.pc);
                self.pc = 0x0000;
                16
            }

            // RET Z
            0xC8 => {
                if self.z() {
                    self.pc = self.pop_word(mmu);
                    20
                } else {
                    8
                }
            }

            // RET
            0xC9 => {
                self.pc = self.pop_word(mmu);
                16
            }

            // JP Z,a16
            0xCA => {
                let addr = self.fetch_word(mmu);
                if self.z() {
                    self.pc = addr;
                    16
                } else {
                    12
                }
            }

            // CB prefix
            0xCB => {
                let cb_opcode = self.fetch_byte(mmu);
                self.execute_cb(cb_opcode, mmu)
            }

            // CALL Z,a16
            0xCC => {
                let addr = self.fetch_word(mmu);
                if self.z() {
                    self.push_word(mmu, self.pc);
                    self.pc = addr;
                    24
                } else {
                    12
                }
            }

            // CALL a16
            0xCD => {
                let addr = self.fetch_word(mmu);
                self.push_word(mmu, self.pc);
                self.pc = addr;
                24
            }

            // ADC A,d8
            0xCE => {
                let value = self.fetch_byte(mmu);
                self.adc_a(value);
                8
            }

            // RST 08H
            0xCF => {
                self.push_word(mmu, self.pc);
                self.pc = 0x0008;
                16
            }

            // RET NC
            0xD0 => {
                if !self.c() {
                    self.pc = self.pop_word(mmu);
                    20
                } else {
                    8
                }
            }

            // POP DE
            0xD1 => {
                let value = self.pop_word(mmu);
                self.set_de(value);
                12
            }

            // JP NC,a16
            0xD2 => {
                let addr = self.fetch_word(mmu);
                if !self.c() {
                    self.pc = addr;
                    16
                } else {
                    12
                }
            }

            // CALL NC,a16
            0xD4 => {
                let addr = self.fetch_word(mmu);
                if !self.c() {
                    self.push_word(mmu, self.pc);
                    self.pc = addr;
                    24
                } else {
                    12
                }
            }

            // PUSH DE
            0xD5 => {
                self.push_word(mmu, self.de());
                16
            }

            // SUB d8
            0xD6 => {
                let value = self.fetch_byte(mmu);
                self.sub_a(value);
                8
            }

            // RST 10H
            0xD7 => {
                self.push_word(mmu, self.pc);
                self.pc = 0x0010;
                16
            }

            // RET C
            0xD8 => {
                if self.c() {
                    self.pc = self.pop_word(mmu);
                    20
                } else {
                    8
                }
            }

            // RETI
            0xD9 => {
                self.pc = self.pop_word(mmu);
                self.ime = true;
                16
            }

            // JP C,a16
            0xDA => {
                let addr = self.fetch_word(mmu);
                if self.c() {
                    self.pc = addr;
                    16
                } else {
                    12
                }
            }

            // CALL C,a16
            0xDC => {
                let addr = self.fetch_word(mmu);
                if self.c() {
                    self.push_word(mmu, self.pc);
                    self.pc = addr;
                    24
                } else {
                    12
                }
            }

            // SBC A,d8
            0xDE => {
                let value = self.fetch_byte(mmu);
                self.sbc_a(value);
                8
            }

            // RST 18H
            0xDF => {
                self.push_word(mmu, self.pc);
                self.pc = 0x0018;
                16
            }

            // LDH (a8),A
            0xE0 => {
                let offset = self.fetch_byte(mmu) as u16;
                mmu.write_byte(0xFF00 + offset, self.a);
                12
            }

            // POP HL
            0xE1 => {
                let value = self.pop_word(mmu);
                self.set_hl(value);
                12
            }

            // LD (C),A
            0xE2 => {
                mmu.write_byte(0xFF00 + self.c as u16, self.a);
                8
            }

            // PUSH HL
            0xE5 => {
                self.push_word(mmu, self.hl());
                16
            }

            // AND d8
            0xE6 => {
                let value = self.fetch_byte(mmu);
                self.and_a(value);
                8
            }

            // RST 20H
            0xE7 => {
                self.push_word(mmu, self.pc);
                self.pc = 0x0020;
                16
            }

            // ADD SP,r8
            0xE8 => {
                let offset = self.fetch_byte(mmu) as i8;
                self.sp = self.add_sp(offset);
                16
            }

            // JP (HL)
            0xE9 => {
                self.pc = self.hl();
                4
            }

            // LD (a16),A
            0xEA => {
                let addr = self.fetch_word(mmu);
                mmu.write_byte(addr, self.a);
                16
            }

            // XOR d8
            0xEE => {
                let value = self.fetch_byte(mmu);
                self.xor_a(value);
                8
            }

            // RST 28H
            0xEF => {
                self.push_word(mmu, self.pc);
                self.pc = 0x0028;
                16
            }

            // LDH A,(a8)
            0xF0 => {
                let offset = self.fetch_byte(mmu) as u16;
                self.a = mmu.read_byte(0xFF00 + offset);
                12
            }

            // POP AF
            0xF1 => {
                let value = self.pop_word(mmu);
                self.set_af(value);
                12
            }

            // LD A,(C)
            0xF2 => {
                self.a = mmu.read_byte(0xFF00 + self.c as u16);
                8
            }

            // DI
            0xF3 => {
                self.ime = false;
                4
            }

            // PUSH AF
            0xF5 => {
                self.push_word(mmu, self.af());
                16
            }

            // OR d8
            0xF6 => {
                let value = self.fetch_byte(mmu);
                self.or_a(value);
                8
            }

            // RST 30H
            0xF7 => {
                self.push_word(mmu, self.pc);
                self.pc = 0x0030;
                16
            }

            // LD HL,SP+r8
            0xF8 => {
                let offset = self.fetch_byte(mmu) as i8;
                let result = self.add_sp(offset);
                self.set_hl(result);
                12
            }

            // LD SP,HL
            0xF9 => {
                self.sp = self.hl();
                8
            }

            // LD A,(a16)
            0xFA => {
                let addr = self.fetch_word(mmu);
                self.a = mmu.read_byte(addr);
                16
            }

            // EI
            0xFB => {
                self.ime_scheduled = true;
                4
            }

            // CP d8
            0xFE => {
                let value = self.fetch_byte(mmu);
                self.cp_a(value);
                8
            }

            // RST 38H
            0xFF => {
                self.push_word(mmu, self.pc);
                self.pc = 0x0038;
                16
            }

            // Undefined opcodes (should not happen on real hardware)
            _ => {
                // Undefined opcodes: D3, DB, DD, E3, E4, EB, EC, ED, F4, FC, FD
                4
            }
        }
    }

    fn execute_cb(&mut self, opcode: u8, mmu: &mut Mmu) -> u32 {
        let reg_idx = opcode & 0x07;
        let operation = opcode >> 3;

        // Get the value from the register
        let value = match reg_idx {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => self.h,
            5 => self.l,
            6 => mmu.read_byte(self.hl()),
            7 => self.a,
            _ => unreachable!(),
        };

        // Calculate cycles - (HL) takes longer
        let base_cycles = if reg_idx == 6 { 16 } else { 8 };

        let result = match operation {
            0 => self.rlc(value),        // RLC
            1 => self.rrc(value),        // RRC
            2 => self.rl(value),         // RL
            3 => self.rr(value),         // RR
            4 => self.sla(value),        // SLA
            5 => self.sra(value),        // SRA
            6 => self.swap(value),       // SWAP
            7 => self.srl(value),        // SRL
            8..=15 => {
                // BIT operations
                let bit = operation - 8;
                self.bit(bit, value);
                return if reg_idx == 6 { 12 } else { 8 };
            }
            16..=23 => {
                // RES operations
                let bit = operation - 16;
                Self::res(value, bit)
            }
            24..=31 => {
                // SET operations
                let bit = operation - 24;
                Self::set(value, bit)
            }
            _ => unreachable!(),
        };

        // Write result back to register
        match reg_idx {
            0 => self.b = result,
            1 => self.c = result,
            2 => self.d = result,
            3 => self.e = result,
            4 => self.h = result,
            5 => self.l = result,
            6 => mmu.write_byte(self.hl(), result),
            7 => self.a = result,
            _ => unreachable!(),
        }

        base_cycles
    }
}
