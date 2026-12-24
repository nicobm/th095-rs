//! TH095 ECL container (`PhotoEclFile`, `EclInstruction.hpp`,
//! `PhotoEnemyTimelineFormat.hpp`).
//!
//! The container starts with version `0x800`, a signed subroutine count, a
//! signed timeline count, sixteen timeline offsets at +0x08 and then
//! `subroutine_count` u32 subroutine offsets at +0x48. All offsets are
//! file-relative. Instructions carry a 12-byte header
//! (`time`, `opcode`, `nextOffset`, reserved, difficulty mask, operand flags).

use crate::formats::reader::{f32_at, i16_at, i32_at, u16_at, u32_at};

pub const PHOTO_ECL_FILE_VERSION: u32 = 0x800;
pub const HEADER_SIZE: usize = 0x48;
pub const INSTRUCTION_HEADER_SIZE: usize = 0x0c;
pub const TIMELINE_HEADER_SIZE: usize = 8;

#[derive(Debug, thiserror::Error)]
pub enum EclError {
    #[error("ecl file truncated")]
    Truncated,
    #[error("unsupported ecl version {0:#x}")]
    BadVersion(u32),
    #[error("bad subroutine/timeline table")]
    BadTable,
}

pub type Result<T> = std::result::Result<T, EclError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EclInstructionHeader {
    pub offset: usize,
    pub time: i32,
    pub opcode: i16,
    pub next_offset: i16,
    pub reserved_08: u8,
    pub difficulty_mask: u8,
    pub operand_flags: u16,
}

impl EclInstructionHeader {
    pub fn parse(data: &[u8], offset: usize) -> Option<Self> {
        if offset + INSTRUCTION_HEADER_SIZE > data.len() {
            return None;
        }
        Some(Self {
            offset,
            time: i32_at(data, offset)?,
            opcode: i16_at(data, offset + 4)?,
            next_offset: i16_at(data, offset + 6)?,
            reserved_08: *data.get(offset + 8)?,
            difficulty_mask: *data.get(offset + 9)?,
            operand_flags: u16_at(data, offset + 10)?,
        })
    }

    pub fn next(&self) -> Option<usize> {
        if self.next_offset <= 0 {
            return None;
        }
        self.offset.checked_add(self.next_offset as usize)
    }

    pub fn operand_count(&self) -> usize {
        let size = self.next_offset.max(INSTRUCTION_HEADER_SIZE as i16) as usize;
        (size - INSTRUCTION_HEADER_SIZE) / 4
    }

    pub fn raw_operand(&self, data: &[u8], index: usize) -> Option<u32> {
        if index >= self.operand_count() {
            return None;
        }
        u32_at(data, self.offset + INSTRUCTION_HEADER_SIZE + index * 4)
    }

    pub fn operand_i32(&self, data: &[u8], index: usize) -> Option<i32> {
        self.raw_operand(data, index).map(|v| v as i32)
    }

    pub fn operand_f32(&self, data: &[u8], index: usize) -> Option<f32> {
        self.raw_operand(data, index).map(f32::from_bits)
    }

    pub fn is_indirect(&self, index: usize) -> bool {
        index < 16 && self.operand_flags & (1 << index) != 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhotoEclFile {
    pub version: u32,
    pub subroutine_count: i16,
    pub timeline_count: i16,
    pub timeline_locations: [u32; 16],
    pub subroutine_locations: Vec<u32>,
    pub raw: Vec<u8>,
}

impl PhotoEclFile {
    pub fn parse(raw: Vec<u8>) -> Result<Self> {
        if raw.len() < HEADER_SIZE {
            return Err(EclError::Truncated);
        }
        let version = u32_at(&raw, 0).ok_or(EclError::Truncated)?;
        if version != PHOTO_ECL_FILE_VERSION {
            return Err(EclError::BadVersion(version));
        }
        let subroutine_count = i16_at(&raw, 4).ok_or(EclError::Truncated)?;
        let timeline_count = i16_at(&raw, 6).ok_or(EclError::Truncated)?;
        let mut timeline_locations = [0u32; 16];
        for (i, slot) in timeline_locations.iter_mut().enumerate() {
            *slot = u32_at(&raw, 8 + i * 4).ok_or(EclError::Truncated)?;
        }
        let sub_count = subroutine_count.max(0) as usize;
        let end = HEADER_SIZE + sub_count * 4;
        if end > raw.len() {
            return Err(EclError::BadTable);
        }
        let mut subroutine_locations = Vec::with_capacity(sub_count);
        for i in 0..sub_count {
            let off = u32_at(&raw, HEADER_SIZE + i * 4).ok_or(EclError::Truncated)?;
            if off as usize >= raw.len() {
                return Err(EclError::BadTable);
            }
            subroutine_locations.push(off);
        }
        Ok(Self {
            version,
            subroutine_count,
            timeline_count,
            timeline_locations,
            subroutine_locations,
            raw,
        })
    }

    pub fn subroutine_offset(&self, id: i16) -> Option<usize> {
        if id < 0 {
            return None;
        }
        self.subroutine_locations.get(id as usize).map(|&v| v as usize)
    }

    pub fn instruction_at(&self, offset: usize) -> Option<EclInstructionHeader> {
        EclInstructionHeader::parse(&self.raw, offset)
    }

    pub fn timeline_offset(&self, index: usize) -> Option<usize> {
        if index >= self.timeline_count.max(0) as usize {
            return None;
        }
        self.timeline_locations.get(index).map(|&v| v as usize)
    }
}

/// Timeline instruction header (`PhotoEnemyTimelineInstruction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineInstruction {
    pub offset: usize,
    pub scheduled_frame: i32,
    pub opcode: i16,
    pub record_size: u8,
    pub unknown_07: u8,
}

impl TimelineInstruction {
    pub fn parse(data: &[u8], offset: usize) -> Option<Self> {
        if offset + TIMELINE_HEADER_SIZE > data.len() {
            return None;
        }
        Some(Self {
            offset,
            scheduled_frame: i32_at(data, offset)?,
            opcode: i16_at(data, offset + 4)?,
            record_size: *data.get(offset + 6)?,
            unknown_07: *data.get(offset + 7)?,
        })
    }

    pub fn next(&self) -> Option<usize> {
        if self.record_size == 0 {
            return None;
        }
        self.offset.checked_add(self.record_size as usize)
    }

    pub fn payload<'a>(&self, data: &'a [u8]) -> &'a [u8] {
        let start = self.offset + TIMELINE_HEADER_SIZE;
        let end = self.offset.saturating_add(self.record_size as usize).min(data.len());
        if start <= end {
            &data[start..end]
        } else {
            &[]
        }
    }
}

pub fn f32_operand(data: &[u8], offset: usize) -> Option<f32> {
    f32_at(data, offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ecl_table_and_instruction_operands() {
        let mut d = vec![0u8; 0x80];
        d[0..4].copy_from_slice(&PHOTO_ECL_FILE_VERSION.to_le_bytes());
        d[4..6].copy_from_slice(&1i16.to_le_bytes());
        d[6..8].copy_from_slice(&1i16.to_le_bytes());
        d[0x08..0x0c].copy_from_slice(&0x60u32.to_le_bytes());
        d[0x48..0x4c].copy_from_slice(&0x50u32.to_le_bytes());
        // instruction at 0x50: time=3, opcode=0x6d, next=0x10, flags=0x1
        d[0x50..0x54].copy_from_slice(&3i32.to_le_bytes());
        d[0x54..0x56].copy_from_slice(&0x6di16.to_le_bytes());
        d[0x56..0x58].copy_from_slice(&0x10i16.to_le_bytes());
        d[0x5a..0x5c].copy_from_slice(&1u16.to_le_bytes());
        d[0x5c..0x60].copy_from_slice(&7u32.to_le_bytes());
        let ecl = PhotoEclFile::parse(d).expect("parse");
        assert_eq!(ecl.subroutine_count, 1);
        assert_eq!(ecl.timeline_count, 1);
        assert_eq!(ecl.subroutine_offset(0), Some(0x50));
        let ins = ecl.instruction_at(0x50).expect("instr");
        assert_eq!(ins.time, 3);
        assert_eq!(ins.opcode, 0x6d);
        assert_eq!(ins.next_offset, 0x10);
        assert!(ins.is_indirect(0));
        assert_eq!(ins.operand_i32(&ecl.raw, 0), Some(7));
    }
}
