//! A bounds-checked little-endian reader.

pub struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data, at: 0 }
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn seek(&mut self, at: usize) -> Result<(), String> {
        if at > self.data.len() {
            return Err(format!("offset {at} is past the end"));
        }
        self.at = at;
        Ok(())
    }

    pub fn skip(&mut self, n: usize) -> Result<(), String> {
        self.bytes(n).map(|_| ())
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.data.len()).ok_or_else(|| format!("{n} bytes at {} run past the end", self.at))?;
        let out = self.data.get(self.at..end).ok_or("past the end")?;
        self.at = end;
        Ok(out)
    }

    pub fn peek(&self, n: usize) -> Option<&'a [u8]> {
        self.peek_at(0, n)
    }

    pub fn peek_at(&self, offset: usize, n: usize) -> Option<&'a [u8]> {
        let start = self.at.checked_add(offset)?;
        self.data.get(start..start.checked_add(n)?)
    }

    pub fn u32(&mut self) -> Result<u32, String> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// A count of items at least `each` bytes long, refused when they cannot fit in what is left.
    pub fn count(&mut self, each: usize) -> Result<usize, String> {
        let n = self.u32()? as usize;
        let left = self.data.len() - self.at;
        if n.saturating_mul(each.max(1)) > left && each > 0 {
            return Err(format!("a count of {n} at byte {} does not fit the file", self.at - 4));
        }
        Ok(n)
    }
}
