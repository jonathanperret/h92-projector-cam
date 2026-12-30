//! The functions of the program, from the ELF file's table of symbols.

pub struct Symbols {
    /// Address and name, by address
    functions: Vec<(u32, String)>,
    /// Where the engine counts the pictures that the game has made
    pub frame_counter: Option<u32>,
}

impl Symbols {
    /// None if the file is cut short or has no symbols.
    pub fn new(elf: &[u8]) -> Option<Self> {
        let word = |at: usize| Some(u32::from_le_bytes(elf.get(at..at + 4)?.try_into().ok()?));
        let place = |at: usize| Some(word(at)? as usize);
        let half = |at: usize| Some(u16::from_le_bytes(elf.get(at..at + 2)?.try_into().ok()?) as usize);
        let (sections, size, count) = (place(0x20)?, half(0x2E)?, half(0x30)?);
        let (mut functions, mut frame_counter) = (vec![], None);
        for i in 0..count {
            let section = sections + i * size;
            // SHT_SYMTAB; its link is the section with the names
            if word(section + 4)? != 2 {
                continue;
            }
            let names = place(sections + place(section + 24)? * size + 16)?;
            let (start, len) = (place(section + 16)?, place(section + 20)?);
            for symbol in (start..start + len).step_by(16) {
                let name = elf.get(names + place(symbol)?..)?.split(|b| *b == 0).next()?;
                let (name, address, of) = (String::from_utf8_lossy(name), word(symbol + 4)?, half(symbol + 14)?);
                if name == "frame_counter" {
                    frame_counter = Some(address);
                }
                // Neither ARM's marks of code and data, nor symbols that belong to no section
                if !name.is_empty() && !name.starts_with('$') && (1..0xFF00).contains(&of) {
                    functions.push((address & !1, name.into_owned()));
                }
            }
        }
        functions.sort();
        (!functions.is_empty()).then_some(Self {
            functions,
            frame_counter,
        })
    }

    /// The number of the last function that starts at or before an address
    pub fn at(&self, address: u32) -> Option<usize> {
        self.functions.partition_point(|f| f.0 <= address).checked_sub(1)
    }

    pub fn name(&self, function: Option<usize>) -> &str {
        function.map_or("?", |f| &self.functions[f].1)
    }
}
