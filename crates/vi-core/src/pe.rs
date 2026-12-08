//! Minimal PE32+ reader: headers, sections, and RVA-addressed views.

use std::fmt;

pub const DIR_EXPORT: usize = 0;
pub const DIR_EXCEPTION: usize = 3;
pub const DIR_DEBUG: usize = 6;

const MACHINE_AMD64: u16 = 0x8664;
const PE32_PLUS_MAGIC: u16 = 0x20B;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeError {
    Truncated,
    NotMz,
    NotPe,
    NotAmd64Pe32Plus,
}

impl fmt::Display for PeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PeError::Truncated => "headers are truncated",
            PeError::NotMz => "no MZ signature",
            PeError::NotPe => "no PE signature",
            PeError::NotAmd64Pe32Plus => "not an x64 PE32+ image",
        })
    }
}

impl std::error::Error for PeError {}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DataDirectory {
    pub rva: u32,
    pub size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub rva: u32,
    pub virtual_size: u32,
    pub raw_offset: u32,
    pub raw_size: u32,
    pub characteristics: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeHeaders {
    pub time_date_stamp: u32,
    pub image_base: u64,
    pub entry_point: u32,
    pub size_of_image: u32,
    pub size_of_headers: u32,
    pub directories: Vec<DataDirectory>,
    pub sections: Vec<Section>,
}

fn bytes_at(data: &[u8], offset: usize, len: usize) -> Result<&[u8], PeError> {
    data.get(offset..offset.checked_add(len).ok_or(PeError::Truncated)?)
        .ok_or(PeError::Truncated)
}

fn u16_at(data: &[u8], offset: usize) -> Result<u16, PeError> {
    Ok(u16::from_le_bytes(
        bytes_at(data, offset, 2)?.try_into().unwrap(),
    ))
}

fn u32_at(data: &[u8], offset: usize) -> Result<u32, PeError> {
    Ok(u32::from_le_bytes(
        bytes_at(data, offset, 4)?.try_into().unwrap(),
    ))
}

fn u64_at(data: &[u8], offset: usize) -> Result<u64, PeError> {
    Ok(u64::from_le_bytes(
        bytes_at(data, offset, 8)?.try_into().unwrap(),
    ))
}

impl PeHeaders {
    /// Parses the headers at the start of `data`: a file, or the first page
    /// of a mapped image. One page is enough for any image seen so far.
    pub fn parse(data: &[u8]) -> Result<Self, PeError> {
        if bytes_at(data, 0, 2)? != b"MZ" {
            return Err(PeError::NotMz);
        }
        let pe = u32_at(data, 0x3C)? as usize;
        if bytes_at(data, pe, 4)? != b"PE\0\0" {
            return Err(PeError::NotPe);
        }
        let coff = pe + 4;
        let optional = coff + 20;
        if u16_at(data, coff)? != MACHINE_AMD64 || u16_at(data, optional)? != PE32_PLUS_MAGIC {
            return Err(PeError::NotAmd64Pe32Plus);
        }
        let section_count = u16_at(data, coff + 2)? as usize;
        let optional_size = u16_at(data, coff + 16)? as usize;

        let directory_count = (u32_at(data, optional + 108)? as usize).min(16);
        let mut directories = Vec::with_capacity(directory_count);
        for index in 0..directory_count {
            let entry = optional + 112 + index * 8;
            directories.push(DataDirectory {
                rva: u32_at(data, entry)?,
                size: u32_at(data, entry + 4)?,
            });
        }

        let section_table = optional + optional_size;
        let mut sections = Vec::with_capacity(section_count);
        for index in 0..section_count {
            let entry = section_table + index * 40;
            let name = bytes_at(data, entry, 8)?;
            let name_len = name.iter().position(|&byte| byte == 0).unwrap_or(8);
            sections.push(Section {
                name: String::from_utf8_lossy(&name[..name_len]).into_owned(),
                virtual_size: u32_at(data, entry + 8)?,
                rva: u32_at(data, entry + 12)?,
                raw_size: u32_at(data, entry + 16)?,
                raw_offset: u32_at(data, entry + 20)?,
                characteristics: u32_at(data, entry + 36)?,
            });
        }

        Ok(PeHeaders {
            time_date_stamp: u32_at(data, coff + 4)?,
            image_base: u64_at(data, optional + 24)?,
            entry_point: u32_at(data, optional + 16)?,
            size_of_image: u32_at(data, optional + 56)?,
            size_of_headers: u32_at(data, optional + 60)?,
            directories,
            sections,
        })
    }

    pub fn directory(&self, index: usize) -> Option<DataDirectory> {
        self.directories
            .get(index)
            .copied()
            .filter(|dir| dir.rva != 0 && dir.size != 0)
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|section| section.name == name)
    }
}

/// An image addressed by RVA, backed by whichever byte ranges are available:
/// a file's raw section data, or the readable parts of a mapped image.
#[derive(Debug, Clone)]
pub struct ImageView<'a> {
    headers: PeHeaders,
    /// Sorted by RVA, non-overlapping.
    ranges: Vec<(u32, &'a [u8])>,
}

impl<'a> ImageView<'a> {
    /// A view over an executable file. Bytes a section has only in memory
    /// (virtual size past its raw size) are absent from the view.
    pub fn from_file(data: &'a [u8]) -> Result<Self, PeError> {
        let headers = PeHeaders::parse(data)?;
        let mut ranges = Vec::with_capacity(headers.sections.len() + 1);
        ranges.push((0, bytes_at(data, 0, headers.size_of_headers as usize)?));
        for section in &headers.sections {
            let len = section.raw_size.min(section.virtual_size) as usize;
            if len != 0 {
                ranges.push((
                    section.rva,
                    bytes_at(data, section.raw_offset as usize, len)?,
                ));
            }
        }
        Ok(Self::from_ranges(headers, ranges))
    }

    /// A view over arbitrary `(rva, bytes)` ranges, as collected from a
    /// mapped image.
    pub fn from_ranges(headers: PeHeaders, mut ranges: Vec<(u32, &'a [u8])>) -> Self {
        ranges.sort_by_key(|&(rva, _)| rva);
        Self { headers, ranges }
    }

    pub fn headers(&self) -> &PeHeaders {
        &self.headers
    }

    /// The bytes from `rva` to the end of the range that holds it.
    pub fn slice_from(&self, rva: u32) -> Option<&'a [u8]> {
        let index = self
            .ranges
            .partition_point(|&(start, _)| start <= rva)
            .checked_sub(1)?;
        let (start, bytes) = self.ranges[index];
        bytes
            .get((rva - start) as usize..)
            .filter(|rest| !rest.is_empty())
    }

    pub fn slice(&self, rva: u32, len: usize) -> Option<&'a [u8]> {
        self.slice_from(rva)?.get(..len)
    }

    fn u32_at(&self, rva: u32) -> Option<u32> {
        Some(u32::from_le_bytes(self.slice(rva, 4)?.try_into().unwrap()))
    }

    fn c_str_at(&self, rva: u32) -> Option<&'a str> {
        let bytes = self.slice_from(rva)?;
        let len = bytes.iter().position(|&byte| byte == 0)?;
        std::str::from_utf8(&bytes[..len]).ok()
    }

    /// Everything the image exports, by ordinal.
    pub fn exports(&self) -> Vec<Export<'a>> {
        self.read_exports().unwrap_or_default()
    }

    fn read_exports(&self) -> Option<Vec<Export<'a>>> {
        let dir = self.headers.directory(DIR_EXPORT)?;
        let ordinal_base = self.u32_at(dir.rva + 16)?;
        let function_count = self.u32_at(dir.rva + 20)?;
        let name_count = self.u32_at(dir.rva + 24)?;
        let functions = self.u32_at(dir.rva + 28)?;
        let names = self.u32_at(dir.rva + 32)?;
        let name_ordinals = self.u32_at(dir.rva + 36)?;

        let mut exports = Vec::new();
        for index in 0..function_count {
            if self.u32_at(functions + index * 4)? != 0 {
                exports.push(Export {
                    ordinal: ordinal_base + index,
                    name: None,
                });
            }
        }
        for index in 0..name_count {
            let function = u16::from_le_bytes(
                self.slice(name_ordinals + index * 2, 2)?
                    .try_into()
                    .unwrap(),
            );
            let ordinal = ordinal_base + u32::from(function);
            let name = self.c_str_at(self.u32_at(names + index * 4)?)?;
            if let Some(export) = exports.iter_mut().find(|export| export.ordinal == ordinal) {
                export.name = Some(name);
            }
        }
        Some(exports)
    }

    /// The CodeView record the linker left: the identity of the build's PDB.
    pub fn pdb_info(&self) -> Option<PdbInfo<'a>> {
        let dir = self.headers.directory(DIR_DEBUG)?;
        (0..dir.size / 28).find_map(|index| {
            let entry = dir.rva + index * 28;
            const CODEVIEW: u32 = 2;
            if self.u32_at(entry + 12)? != CODEVIEW {
                return None;
            }
            let record = self.u32_at(entry + 20)?;
            if self.slice(record, 4)? != b"RSDS" {
                return None;
            }
            Some(PdbInfo {
                guid: self.slice(record + 4, 16)?.try_into().unwrap(),
                age: self.u32_at(record + 20)?,
                path: self.c_str_at(record + 24)?,
            })
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Export<'a> {
    pub ordinal: u32,
    /// `None` for an export reachable by ordinal only.
    pub name: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdbInfo<'a> {
    pub guid: [u8; 16],
    pub age: u32,
    pub path: &'a str,
}

impl PdbInfo<'_> {
    /// The GUID and age as symbol servers write them.
    pub fn signature(&self) -> String {
        let g = &self.guid;
        let mut text = format!(
            "{:08X}{:04X}{:04X}",
            u32::from_le_bytes([g[0], g[1], g[2], g[3]]),
            u16::from_le_bytes([g[4], g[5]]),
            u16::from_le_bytes([g[6], g[7]]),
        );
        for byte in &g[8..] {
            text.push_str(&format!("{byte:02X}"));
        }
        text.push_str(&format!("{:X}", self.age));
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_pe_data() {
        assert_eq!(PeHeaders::parse(b""), Err(PeError::Truncated));
        assert_eq!(PeHeaders::parse(&[0u8; 64]), Err(PeError::NotMz));
        let mut mz = vec![0u8; 0x80];
        mz[..2].copy_from_slice(b"MZ");
        mz[0x3C] = 0x40;
        assert_eq!(PeHeaders::parse(&mz), Err(PeError::NotPe));
    }

    #[test]
    fn slices_resolve_within_their_range_only() {
        let headers = PeHeaders {
            time_date_stamp: 0,
            image_base: 0,
            entry_point: 0,
            size_of_image: 0x3000,
            size_of_headers: 0,
            directories: Vec::new(),
            sections: Vec::new(),
        };
        let low = [1u8, 2, 3, 4];
        let high = [9u8, 8];
        let view = ImageView::from_ranges(headers, vec![(0x2000, &high[..]), (0x1000, &low[..])]);
        assert_eq!(view.slice_from(0x1001), Some(&low[1..]));
        assert_eq!(view.slice(0x1000, 4), Some(&low[..]));
        assert_eq!(view.slice(0x1002, 3), None);
        assert_eq!(view.slice_from(0x1004), None);
        assert_eq!(view.slice_from(0xFFF), None);
        assert_eq!(view.slice_from(0x2001), Some(&high[1..]));
    }
}
