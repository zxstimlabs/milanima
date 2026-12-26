//! Reads bytes that came from anywhere: every step says so when the file is too short or makes no sense.

pub type Result<T> = std::result::Result<T, &'static str>;

pub struct Bytes<'a> {
    left: &'a [u8],
}

impl<'a> Bytes<'a> {
    pub fn new(left: &'a [u8]) -> Bytes<'a> {
        Bytes { left }
    }
    pub fn left(&self) -> usize {
        self.left.len()
    }
    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        if count > self.left.len() {
            return Err("the file ends too soon");
        }
        let (taken, left) = self.left.split_at(count);
        self.left = left;
        Ok(taken)
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    pub fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn f32(&mut self) -> Result<f32> {
        let value = f32::from_bits(self.u32()?);
        if value.is_finite() {
            Ok(value)
        } else {
            Err("a number in the file is not finite")
        }
    }
    pub fn floats<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut out = [0.0; N];
        for value in &mut out {
            *value = self.f32()?;
        }
        Ok(out)
    }
    pub fn text(&mut self) -> Result<String> {
        let length = self.u8()? as usize;
        match std::str::from_utf8(self.take(length)?) {
            Ok(text) => Ok(text.to_owned()),
            Err(_) => Err("a name in the file is not text"),
        }
    }
    /// A whole number, 7 bits to a byte, the lowest first.
    pub fn varint(&mut self) -> Result<u32> {
        let mut value = 0u64;
        for shift in (0..35).step_by(7) {
            let byte = self.u8()?;
            value |= u64::from(byte & 127) << shift;
            if byte < 128 {
                return u32::try_from(value).map_err(|_| "a number in the file is too large");
            }
        }
        Err("a number in the file is too large")
    }
    /// How many of something follow, when each takes at least this many bytes. A made-up count is refused
    /// here, before any memory is set aside for it.
    pub fn count(&mut self, bytes_each: usize) -> Result<usize> {
        let count = self.varint()? as usize;
        if count.saturating_mul(bytes_each) > self.left() {
            return Err("the file ends too soon");
        }
        Ok(count)
    }
    /// A column of 16-bit numbers, written as steps: the low bytes, then the high ones.
    pub fn plane16(&mut self, count: usize) -> Result<Vec<u16>> {
        let low = self.take(count)?;
        let high = self.take(count)?;
        let mut value = 0u16;
        Ok(low
            .iter()
            .zip(high)
            .map(|(&low, &high)| {
                let step = u16::from_le_bytes([low, high]);
                value = value.wrapping_add((step >> 1) ^ (step & 1).wrapping_neg());
                value
            })
            .collect())
    }
    /// A column of bytes, written as steps.
    pub fn plane8(&mut self, count: usize) -> Result<Vec<u8>> {
        let mut value = 0u8;
        Ok(self
            .take(count)?
            .iter()
            .map(|&step| {
                value = value.wrapping_add(step);
                value
            })
            .collect())
    }
}
