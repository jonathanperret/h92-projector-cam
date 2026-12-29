//! Names for the log, the same as in docs/hardware/soc/memory-map.md. They are the maker's
//! names for related chips where they fit, ours otherwise; docs/hardware/README.md says how they are chosen.

const BLOCKS: &[(u32, &str)] = &[
    (0xc000, "GPIO"),
    (0xc001, "SPIFC"),
    (0xc002, "TIMER"),
    (0xc003, "TIMEBASE"),
    (0xc004, "RTC"),
    (0xc005, "EXT_RTC"),
    (0xc007, "UART1"),
    (0xc009, "SPI0"),
    (0xc00a, "SPI1"),
    (0xc00b, "I2C"),
    (0xc00d, "ADC"),
    (0xc00e, "DAC"),
    (0xc015, "FUSES"),
    (0xc020, "MIC"),
    (0xc024, "IMAGECONV"),
    (0xc025, "SDC1"),
    (0xc026, "SDC0"),
    (0xd000, "SYSTEM"),
    (0xd010, "INT"),
    (0xd020, "MEM"),
    (0xd030, "DMA"),
    (0xd040, "CODEC1"),
    (0xd050, "PPU"),
    (0xd070, "CODEC0"),
    (0xd080, "CDSP"),
    (0xd0f0, "MIPI"),
    (0xd110, "USB"),
    (0xd130, "SCALER0"),
    (0xd140, "SCALER1"),
    (0xf850, "SCRATCH"),
    (0xff00, "CACHE"),
];

pub fn name(a: u32) -> Option<String> {
    let b = BLOCKS.iter().find(|b| b.0 == a >> 16)?;
    Some(format!("{}+0x{:x}", b.1, a & 0xffff))
}
