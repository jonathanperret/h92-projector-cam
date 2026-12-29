//! Names for the log, the same as in docs/hardware/soc/memory-map.md. They are ours, from what the code does with the
//! registers; that reference says where to find the maker's names for related chips.

const BLOCKS: &[(u32, &str)] = &[
    (0xc000, "PINS"),
    (0xc001, "FLASHCTL"),
    (0xc002, "TIMER"),
    (0xc003, "TIMEBASE"),
    (0xc004, "RTC"),
    (0xc005, "PMU"),
    (0xc007, "UART"),
    (0xc009, "SPI0"),
    (0xc00a, "SPI1"),
    (0xc00b, "I2C0"),
    (0xc00d, "ADC"),
    (0xc00e, "DAC"),
    (0xc015, "FUSES"),
    (0xc024, "IMAGECONV"),
    (0xc025, "SDC1"),
    (0xc026, "SDC0"),
    (0xd000, "CLOCK"),
    (0xd010, "INTC"),
    (0xd020, "SDRAM"),
    (0xd030, "DMA"),
    (0xd040, "CODEC1"),
    (0xd050, "DISPLAY"),
    (0xd070, "CODEC0"),
    (0xd110, "USB"),
    (0xd130, "SCALER0"),
    (0xd140, "SCALER1"),
    (0xf850, "SCRATCH"),
    (0xff00, "CACHE"),
];

pub fn name(a: u32) -> Option<String> {
    let b = BLOCKS.iter().find(|b| b.0 == a >> 16)?;
    Some(format!("{}+{:x}", b.1, a & 0xffff))
}
