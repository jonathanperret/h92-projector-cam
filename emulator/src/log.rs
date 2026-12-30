//! Log of the accesses to registers, with repeats collapsed.
use std::collections::BTreeMap;

/// How far the value given (or the effect of a write) can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Model {
    /// Behaviour taken from what the code of a dump does with it, and modelled.
    Modelled,
    /// Modelled, but the value or the behaviour is a guess (see the README's list).
    Guess,
    /// Not modelled: a write is kept, a read gives back the last value written, 0 at first.
    Unmodelled,
    /// Nothing is known at this address: not in a register range.
    Unmapped,
}

impl Model {
    pub fn tag(self) -> &'static str {
        match self {
            Model::Modelled => "ok",
            Model::Guess => "GUESS",
            Model::Unmodelled => "UNMODELLED",
            Model::Unmapped => "UNMAPPED",
        }
    }
}

#[derive(Default, Clone, Debug)]
pub struct Entry {
    pub count: u64,
    pub first_step: u64,
    /// The first few distinct values
    pub values: Vec<u32>,
    pub more_values: bool,
}

const MAX_VALUES: usize = 4;

/// One access, as it came.
#[derive(Clone, Copy, Debug)]
pub struct Access {
    pub step: u64,
    pub pc: u32,
    pub addr: u32,
    pub size: u8,
    pub write: bool,
    pub value: u32,
}

#[derive(Default)]
pub struct AccessLog {
    /// If there is a list, every access is added to it, repeats too
    pub record: Option<Vec<Access>>,
    /// (address, write, pc, size, model) -> what was seen
    pub entries: BTreeMap<(u32, bool, u32, u8, Model), Entry>,
    /// Print unmodelled accesses as they come; the modelled ones too if `all`.
    pub live: bool,
    pub all: bool,
    pub last_new: u64,
}

impl AccessLog {
    // One access is six fields plus the step it happened on; grouping them into a
    // struct would only move the list to the call sites.
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        step: u64,
        pc: u32,
        addr: u32,
        size: u8,
        write: bool,
        value: u32,
        model: Model,
    ) {
        if let Some(r) = &mut self.record {
            r.push(Access {
                step,
                pc,
                addr,
                size,
                write,
                value,
            });
        }
        let e = self
            .entries
            .entry((addr, write, pc, size, model))
            .or_default();
        e.count += 1;
        if e.count == 1 {
            e.first_step = step;
        }
        if e.values.contains(&value) {
            return;
        }
        if e.values.len() == MAX_VALUES {
            e.more_values = true;
            return;
        }
        e.values.push(value);
        self.last_new = step;
        if self.live && (self.all || model != Model::Modelled) {
            eprintln!(
                "[{step:>10}] pc=0x{pc:08x} {} 0x{addr:08x}/{} 0x{value:0w$x} {}{}",
                if write { "W" } else { "R" },
                size * 8,
                model.tag(),
                crate::periph::name(addr)
                    .map(|n| format!(" {n}"))
                    .unwrap_or_default(),
                w = size as usize * 2
            );
        }
    }

    /// One line per register, address and program counter.
    pub fn summary(&self, unmodelled_only: bool) -> String {
        let mut s = String::from("address     rw size       count  pc          values                                  model\n");
        for ((addr, write, pc, size, model), e) in &self.entries {
            if unmodelled_only && *model == Model::Modelled {
                continue;
            }
            let v: Vec<String> = e.values.iter().map(|v| format!("0x{v:x}")).collect();
            s += &format!(
                "0x{addr:08x}  {}  {:<3} {:>12}  0x{pc:08x}  {:<38}  {}{}\n",
                if *write { "W" } else { "R" },
                size * 8,
                e.count,
                v.join(" ") + if e.more_values { " ..." } else { "" },
                model.tag(),
                crate::periph::name(*addr)
                    .map(|n| format!(" {n}"))
                    .unwrap_or_default(),
            );
        }
        s
    }
}
