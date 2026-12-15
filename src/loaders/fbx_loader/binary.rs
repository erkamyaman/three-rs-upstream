//! Bounded binary FBX records. Version 7500 widened file offsets and counts.
use super::{invalid, Error, Node, Value};
use flate2::{Decompress, FlushDecompress, Status};

const MAGIC: &[u8] = b"Kaydara FBX Binary  \0\x1a\0";
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
    wide: bool,
    remaining_values: usize,
    remaining_nodes: usize,
}

pub(super) fn parse(bytes: &[u8]) -> Result<Node, Error> {
    if !bytes.starts_with(MAGIC) {
        return Err(invalid("expected a binary FBX header"));
    }
    let mut reader = Reader {
        bytes,
        pos: MAGIC.len(),
        wide: false,
        remaining_values: 16_000_000,
        remaining_nodes: 200_000,
    };
    let version = u32::from_le_bytes(reader.fixed()?);
    if !(7000..8000).contains(&version) {
        return Err(invalid("expected binary FBX 7.x"));
    }
    reader.wide = version >= 7500;
    let mut root = Node::default();
    while let Some(record) = reader.record(bytes.len(), 0)? {
        root.children.push(record);
    }
    Ok(root)
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let data = self.bytes[self.pos..]
            .get(..n)
            .ok_or_else(|| invalid("truncated record"))?;
        self.pos += n;
        Ok(data)
    }
    fn fixed<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        Ok(self.take(N)?.try_into().unwrap())
    }
    fn u32_len(&mut self) -> Result<usize, Error> {
        Ok(u32::from_le_bytes(self.fixed()?) as usize)
    }
    fn count(&mut self) -> Result<usize, Error> {
        if self.wide {
            usize::try_from(u64::from_le_bytes(self.fixed()?))
                .map_err(|_| invalid("offset overflow"))
        } else {
            self.u32_len()
        }
    }
    fn string(&mut self, n: usize) -> Result<String, Error> {
        let raw = self.take(n)?.split(|v| *v == 0).next().unwrap_or_default();
        Ok(std::str::from_utf8(raw)
            .map_err(|_| invalid("invalid UTF-8"))?
            .to_owned())
    }
    fn record(&mut self, parent_end: usize, level: usize) -> Result<Option<Node>, Error> {
        let end = self.count()?;
        let count = self.count()?;
        let length = self.count()?;
        let name_len = self.take(1)?[0] as usize;
        if end == 0 && count == 0 && length == 0 && name_len == 0 {
            return Ok(None);
        }
        if end > parent_end
            || end <= self.pos
            || level > 64
            || count > 65536
            || self.remaining_nodes == 0
        {
            return Err(invalid("invalid record bounds or nesting"));
        }
        self.remaining_nodes -= 1;
        let mut node = Node {
            name: self.string(name_len)?,
            ..Default::default()
        };
        let start = self.pos;
        if length > end.saturating_sub(start) || count > length {
            return Err(invalid("invalid property list bounds"));
        }
        for _ in 0..count {
            node.props.push(self.property()?);
        }
        if self.pos - start != length {
            return Err(invalid("wrong property count"));
        }
        while self.pos < end {
            match self.record(end, level + 1)? {
                Some(child) => node.children.push(child),
                None => break,
            }
        }
        if self.pos != end {
            return Err(invalid("incorrect record end"));
        }
        Ok(Some(node))
    }
    fn property(&mut self) -> Result<Value, Error> {
        let tag = self.take(1)?[0];
        let value = match tag {
            b'Y' => Value::Integer(i16::from_le_bytes(self.fixed()?) as i64),
            b'C' => Value::Integer(self.take(1)?[0] as i64),
            b'I' => Value::Integer(i32::from_le_bytes(self.fixed()?) as i64),
            b'L' => Value::Integer(i64::from_le_bytes(self.fixed()?)),
            b'F' => Value::Number(f32::from_le_bytes(self.fixed()?) as f64),
            b'D' => Value::Number(f64::from_le_bytes(self.fixed()?)),
            b'S' => {
                let n = self.u32_len()?;
                Value::Text(self.string(n)?)
            }
            b'R' => {
                let n = self.u32_len()?;
                self.take(n)?;
                Value::Raw
            }
            b'f' | b'i' | b'd' | b'l' | b'b' | b'c' => Value::Array(self.array(tag)?),
            _ => return Err(invalid("unknown property type")),
        };
        Ok(value)
    }
    fn array(&mut self, tag: u8) -> Result<Vec<f64>, Error> {
        let n = self.u32_len()?;
        self.remaining_values = self
            .remaining_values
            .checked_sub(n)
            .ok_or_else(|| invalid("array budget exceeded"))?;
        let encoding = self.u32_len()?;
        let encoded = self.u32_len()?;
        let stride = match tag {
            b'd' | b'l' => 8,
            b'f' | b'i' => 4,
            _ => 1,
        };
        let size = n * stride;
        let src = self.take(encoded)?;
        let mut unpacked = Vec::new();
        let bytes = match encoding {
            0 => src,
            1 => {
                let mut decoder = Decompress::new(true);
                unpacked.resize(size + 1, 0);
                let status = decoder
                    .decompress(src, &mut unpacked, FlushDecompress::Finish)
                    .map_err(|_| invalid("invalid compressed array"))?;
                if status != Status::StreamEnd || decoder.total_in() as usize != encoded {
                    return Err(invalid("invalid compressed size"));
                }
                &unpacked[..decoder.total_out() as usize]
            }
            _ => return Err(invalid("unknown array encoding")),
        };
        if bytes.len() != size {
            return Err(invalid("array size mismatch"));
        }
        let mut values = Vec::with_capacity(n);
        for data in bytes.chunks_exact(stride) {
            let value = match tag {
                b'd' => f64::from_le_bytes(data.try_into().unwrap()),
                b'l' => i64::from_le_bytes(data.try_into().unwrap()) as f64,
                b'i' => i32::from_le_bytes(data.try_into().unwrap()) as f64,
                b'f' => f32::from_le_bytes(data.try_into().unwrap()) as f64,
                _ => data[0] as f64,
            };
            if !value.is_finite() {
                return Err(invalid("non-finite array value"));
            }
            values.push(value);
        }
        Ok(values)
    }
}
