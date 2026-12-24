//! `Checksum.cpp`: byte sum for PBG profiles and aligned dword sum.

/// `CalculateByteChecksum` (0x41BA30): wrapping sum of bytes.
pub fn calculate_byte_checksum(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |acc, &b| acc.wrapping_add(b))
}

/// `CalculateAlignedChecksum` (0x435280): sum of aligned little-endian dwords
/// with a wrapping 32-bit result; the size is rounded down to a multiple of 4.
pub fn calculate_aligned_checksum(data: &[u8]) -> i32 {
    let mut checksum = 0i32;
    let chunks = data.as_chunks::<4>().0;
    for word in chunks {
        checksum = checksum.wrapping_add(i32::from_le_bytes(*word));
    }
    checksum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_and_aligned_sums_wrap() {
        assert_eq!(calculate_byte_checksum(&[255, 2, 3]), 4);
        let bytes = [1u8, 0, 0, 0, 2, 0, 0, 0, 9, 9];
        assert_eq!(calculate_aligned_checksum(&bytes), 3);
        let bytes = [255u8, 255, 255, 255, 2, 0, 0, 0];
        assert_eq!(calculate_aligned_checksum(&bytes), 1);
    }
}
