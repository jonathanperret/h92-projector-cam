//! Addresses of the registers, one module for each peripheral. Names and bits: the hardware reference,
//! `docs/hardware/soc`. A register that has no name there has one of ours here, without `R_`.

/// Declares registers as constants: `regs!(0xD000_0000: R_NAME = 0x28, ...)`.
macro_rules! regs {
    ($base:expr; $($(#[$doc:meta])* $name:ident = $offset:expr),* $(,)?) => {
        pub const BASE: u32 = $base;
        $(
            $(#[$doc])*
            // SAFETY: an address of the hardware reference
            pub const $name: $crate::reg::Reg = unsafe { $crate::reg::Reg::at($base + $offset) };
        )*
    };
}

pub mod gpio {
    //! `soc/gpio.md`
    regs!(0xC000_0000;
        /// The first of five ports, `PORT_STRIDE` apart
        R_IOA_I_DATA = 0x0, R_IOA_O_DATA = 0x4, R_IOA_DIR = 0x8, R_IOA_ATT = 0xC, R_IOA_DRV = 0x10,
        R_FUNPOS0 = 0x108, R_FUNPOS1 = 0x10C, R_KEYCH = 0x110, R_GPIOCTRL = 0x114, R_SYSMONI_CTRL = 0x140,
    );
    pub const PORT_STRIDE: u32 = 0x20;
}
pub mod timer {
    //! `soc/timers.md`
    regs!(0xC002_0000;
        /// The first of eight timers, `STRIDE` apart
        R_TIMERA_CTRL = 0x0, R_TIMERA_CCP_CTRL = 0x4, R_TIMERA_PRELOAD = 0x8, R_TIMERA_CCP_REG = 0xC,
        R_TIMERA_UPCOUNT = 0x10,
    );
    pub const STRIDE: u32 = 0x20;
}
pub mod i2c {
    //! `soc/i2c.md`
    regs!(0xC00B_0000;
        R_I2C_ICCR = 0x0, R_I2C_ICSR = 0x4, R_I2C_IDSR = 0xC, R_I2C_IDEBCLK = 0x10, R_I2C_TXCLKLSB = 0x14,
        R_I2C_MISC = 0x18,
    );
}
pub mod csi {
    //! `soc/camera-input.md`
    regs!(0xD050_0000; R_CSI_TG_CTRL1 = 0x244);
}
pub mod rtc {
    //! `soc/clocks-power.md`, Real-time clock
    regs!(0xC004_0000;
        R_RTC_SEC = 0x0, R_RTC_MIN = 0x4, R_RTC_HOUR = 0x8, R_RTC_CTRL = 0x50, R_RTC_INT_STATUS = 0x54,
        R_RTC_INT_CTRL = 0x58, R_RTC_BUSY = 0x5C,
    );
}
pub mod ext_rtc {
    //! `soc/clocks-power.md`, Power unit: the window. The registers behind it: `crate::ext_rtc`
    regs!(0xC005_0000;
        R_EXT_RTC_CTRL = 0x0, R_EXT_RTC_ADDR = 0x4, R_EXT_RTC_WR_DATA = 0x8, R_EXT_RTC_REQ = 0xC,
        R_EXT_RTC_READY = 0x10, R_EXT_RTC_RD_DATA = 0x14,
        /// The stock firmware sets it to 0x20
        EXT_RTC_2C = 0x2C,
    );
}
pub mod uart {
    //! `soc/uart.md`
    regs!(0xC007_0000; DATA = 0x0, RX_STATUS = 0x4, CTRL = 0x8, BAUD_RATE = 0xC, STATUS = 0x10, FIFO = 0x14);
}
pub mod adc {
    //! `soc/adc.md`
    regs!(0xC00D_0000;
        R_ADC_SETUP = 0x0, R_ADC_MADC_CTRL = 0x4, R_ADC_MADC_DATA = 0x8, R_ADC_ASADC_CTRL = 0xC,
        R_ADC_ASADC_DATA = 0x10, R_ADC_TP_CTRL = 0x14, R_ADC_USELINEIN = 0x18, R_ADC_SH_WAIT = 0x1C,
        /// The microphone's analogue part
        R_MIC_SETUP = 0x40,
        /// Its gain, bits 4:0
        MIC_GAIN = 0x44,
    );
}
pub mod spifc {
    //! `soc/spi-flash.md`
    regs!(0xC001_0000;
        R_SPIFC_CTRL = 0x0, R_SPIFC_CMD = 0x4, R_SPIFC_PARA = 0x8, R_SPIFC_ADDRL = 0xC, R_SPIFC_ADDRH = 0x10,
        R_SPIFC_TX_WD = 0x14, R_SPIFC_RX_RD = 0x18, R_SPIFC_TX_BC = 0x1C, R_SPIFC_RX_BC = 0x20, R_SPIFC_EXT_CTRL = 0x2C,
    );
}
pub mod image_conv {
    //! `soc/display.md`, Image converter
    regs!(0xC024_0000;
        SOURCE = 0x0, TARGET = 0x4, WIDTH = 0x8, HEIGHT = 0xC, MODE = 0x10, START = 0x14, DONE = 0x18,
        /// The stock firmware writes 1; role unknown
        CONV_1C = 0x1C,
        /// The source again
        SOURCE2 = 0x20,
    );
}
pub mod sdc {
    //! `soc/sd.md`
    regs!(0xC026_0000;
        R_SDC_DATA_TX = 0x0, R_SDC_DATA_RX = 0x4, R_SDC_CMMAND = 0x8, R_SDC_ARGUMENT = 0xC, R_SDC_RESPONSE = 0x10,
        R_SDC_STATUS = 0x14, R_SDC_CTRL = 0x18, R_SDC_INTEN = 0x1C, SDC_24 = 0x24, SDC_28 = 0x28,
    );
}
pub mod dac {
    //! `soc/audio.md`
    regs!(0xC00E_0000;
        R_DAC_CHA_CTRL = 0x0, R_DAC_CHA_DATA = 0x4, R_DAC_CHA_FIFO = 0x8,
        R_DAC_CHB_CTRL = 0x20, R_DAC_CHB_DATA = 0x24, R_DAC_CHB_FIFO = 0x28, R_DAC_PGA = 0x2C,
    );
}
pub mod mic {
    //! `soc/audio.md`, Microphone
    regs!(0xC020_0000; CTRL = 0x10, DATA = 0x14);
}
pub mod system {
    //! `soc/clocks-power.md`
    regs!(0xD000_0000;
        R_SYSTEM_MIPI_CTRL = 0x8, R_SYSTEM_CTRL = 0xC,
        /// Clocks of the peripherals, a bit each (inferred from the *SDK*'s `R_SYSTEM_CLK_CTRL0` and `1`)
        R_SYSTEM_CLK_CTRL0 = 0x10, R_SYSTEM_CLK_CTRL1 = 0x14,
        SYSTEM_1C = 0x1C, R_SYSTEM_WATCHDOG_CTRL = 0x28, R_SYSTEM_WATCHDOG_CLEAR = 0x2C, R_SYSTEM_POWER_STATE = 0x3C,
        R_SYSTEM_PLLEN = 0x5C, R_SYSTEM_POWER_CTRL0 = 0x64, R_SYSTEM_POWER_CTRL1 = 0x68,
        /// Bits 6 and 7: without them no picture reaches the screen (`soc/clocks-power.md`)
        SYSTEM_74 = 0x74,
        /// Pace of the microphone
        MIC_CLOCK = 0x70,
        /// Two words that unlock the watchdog's registers
        KEY0 = 0x88, KEY1 = 0x8C,
        R_SYSTEM_DDR_LDO = 0xAC,
    );
}
pub mod int {
    //! `soc/interrupts.md`
    regs!(0xD010_0000;
        R_INT_KECON = 0x20, R_INT_IRQNUM = 0x28, R_INT_FIQNUM = 0x2C, R_INT_IRQMASK = 0x30, R_INT_FIQMASK = 0x34,
        R_INT_GMASK = 0x38,
        /// Mask of IRQs 1 to 32
        IRQMASK_LOW = 0x54,
    );
}
pub mod mem {
    //! `soc/clocks-power.md`, SDRAM
    regs!(0xD020_0000; R_MEM_M2_BUS_PRIORITY = 0x80);
}
pub mod dma {
    //! `soc/dma.md`
    regs!(0xD030_0000;
        /// The first of four channels, `STRIDE` apart
        R_DMA0_CTRL = 0x0, R_DMA0_SRC_ADDR = 0x4, R_DMA0_TAR_ADDR = 0x8, R_DMA0_TX_COUNT = 0xC, R_DMA0_MISC = 0x18,
        R_DMA_LINE_LEN = 0x1F0, R_DMA_DEVICE = 0x1F4, R_DMA_CEMODE = 0x1F8, R_DMA_INT = 0x1FC,
    );
    pub const STRIDE: u32 = 0x40;
}
pub mod ppu {
    //! `soc/display.md`
    regs!(0xD050_0000;
        R_PPU_IRQ_EN = 0x188, R_PPU_IRQ_STATUS = 0x18C, R_TV_FBI_ADDR = 0x1E0, R_PPU_ENABLE = 0x1FC,
        R_TFT2_CTRL = 0x2C0, R_TFT2_V_PERIOD = 0x2C4, R_TFT2_VS_WIDTH = 0x2C8, R_TFT2_V_START = 0x2CC,
        R_TFT2_V_END = 0x2D0, R_TFT2_H_PERIOD = 0x2D4, R_TFT2_HS_WIDTH = 0x2D8, R_TFT2_H_START = 0x2DC,
        R_TFT2_H_END = 0x2E0, R_TFT2_LINE_RGB_ORDER = 0x2E4,
        R_RANDOM0 = 0x380, R_RANDOM1 = 0x384,
        /// The stock firmware clears its bit 13 before it sets the screen up; role unknown
        PPU_3C8 = 0x3C8,
    );
}
pub mod scaler {
    //! `soc/scaler.md`. Names from +0x28 on are ours; those with a number alone: role unknown, the stock firmware
    //! writes them
    regs!(0xD130_0000;
        /// `SCALER0`; `SCALER1` is `STRIDE` further
        R_SCALER_CTRL = 0x0, R_SCALER_OUT_BOND_COLOR = 0x4, R_SCALER_OUT_WIDTH = 0x8, R_SCALER_OUT_HEIGHT = 0xC,
        R_SCALER_X_FACTOR = 0x10, R_SCALER_Y_FACTOR = 0x14, R_SCALER_X_START = 0x18, R_SCALER_Y_START = 0x1C,
        R_SCALER_IN_WIDTH = 0x20, R_SCALER_IN_HEIGHT = 0x24, OUT_ADDR_A = 0x28, OUT_ADDR_B = 0x2C, OUT_LINES = 0x30,
        SCALER_34 = 0x34, SCALER_38 = 0x38, FACTOR_CTRL = 0x3C, IN_ADDR = 0x48, OUT2_LINES = 0x4C, SCALER_50 = 0x50,
        SCALER_60 = 0x60, OUT2_ADDR_A = 0x78, OUT2_ADDR_B = 0x7C, INT_CTRL = 0x80, INT_FLAG = 0x84,
        SCALER_B0 = 0xB0, SCALER_B4 = 0xB4, SCALER_C0 = 0xC0, SCALER_C4 = 0xC4,
        /// Where the input comes from
        SOURCE = 0xC8, SCALER_D0 = 0xD0, SCALER_D4 = 0xD4,
    );
    pub const STRIDE: u32 = 0x10_0000;
}
pub mod jpeg {
    //! `soc/jpeg.md`
    regs!(0;
        /// Offsets: the block has two addresses, `CODEC0` and `CODEC1`
        P_JPG_QUANT_LUM = 0x0, P_JPG_QUANT_CHROM = 0x100,
        /// The stock firmware writes 1; role unknown
        JPG_1210 = 0x1210,
        R_JPG_RESTART_MCU_NUM = 0x1220, R_JPG_PROGRESSIVE = 0x1238, R_JPG_HSIZE = 0x12C4, R_JPG_VSIZE = 0x12CC,
        R_JPG_Y_FRAME_ADDR = 0x2380, R_JPG_U_FRAME_ADDR = 0x2384, R_JPG_V_FRAME_ADDR = 0x2388, R_JPG_READ_CTRL = 0x238C,
        /// The stock firmware writes 0 before it decompresses; role unknown
        JPG_23A0 = 0x23A0,
        R_JPG_CTRL = 0x23C0, R_JPG_VLC_TOTAL_LEN = 0x23C4, R_JPG_VLC_ADDR = 0x23CC, ENLARGE = 0x23D0,
        R_JPG_RING_FIFO = 0x23D4, R_JPG_IMAGE_SIZE = 0x23D8, R_JPG_RESET = 0x23DC, R_JPG_INT_CTRL = 0x23E0,
        R_JPG_INT_FLAG = 0x23E4, R_JPG_ENCODE_VLC_CNT = 0x23F4,
        P_JPG_DC_LUM = 0x3000, P_JPG_DC_CHROM = 0x3100, P_JPG_AC_LUM = 0x3200, P_JPG_AC_CHROM = 0x3280,
        /// The values; for DC they come 0x80 after the codes
        P_JPG_AC_LUM_HUFFVAL = 0x4000, P_JPG_AC_CHROM_HUFFVAL = 0x4400,
    );
    pub const CODEC0: u32 = 0xD070_0000;
    pub const CODEC1: u32 = 0xD040_0000;
}
pub mod usb {
    //! `soc/usb.md`
    regs!(0xD110_0000;
        RUDC_EP12DMA = 0x0, RUDC_EP12DA = 0x4, RUDC_EP7DMA = 0x8,
        RUDPHYI2CCR = 0x20, RUDPHYI2CDR = 0x24, RUDCCS_UDC = 0x80, RUDC_IRQ_ENABLE = 0x84, RUDC_IRQ_FLAG = 0x88,
        REP4CS = 0x100, REP5CTL = 0x140, REP5EN = 0x150,
        /// Bit 0: the first DMA channel is endpoint 5's, not endpoint 1's
        USB_160 = 0x160,
        REPIFALTIF = 0x174, REP6CS = 0x180, REP7CTL = 0x1C0, REP7FIFO = 0x1CC, REP7VB = 0x1D0,
        REP12_CTRL = 0x330, RUDC_AS_CTRL = 0x334, REP0_VB = 0x340, REP0_SETUP_FIFO = 0x348, REP0_CTRL = 0x34C,
        REP0_CNTR = 0x350, REP0_FIFO = 0x354,
        /// Bit 2 is set at start, with the emptying of the queues
        USB_358 = 0x358,
        REP12_CNTRL = 0x368, REP12_PIPO = 0x370, REP3CS = 0x374, REP12_VB = 0x398, REP12_POCNTL = 0x39C,
        RUDLC_SET0 = 0x3B0, RUDLC_SET1 = 0x3B4, RUDC_STATUS = 0x3B8, RUDC_STALL_CTRL = 0x3BC, RUDLC_SET2 = 0x3C0,
        RDLCIF_UDLC = 0x400, RDLCIE_UDLC = 0x404, RSTANDARD_REQ_IF = 0x410, RSTANDARD_REQ_IE = 0x414,
        RNEWEP_IF = 0x420, RNEWEP_IE = 0x424,
        /// The pipe that receives sound: bit 0 on
        USB_580 = 0x580,
        /// Bit 0 by DMA, bit 3 empties the queue
        USB_584 = 0x584,
        /// Its length received, bits 8:0
        USB_588 = 0x588,
        /// Its data
        USB_590 = 0x590,
    );
}
pub mod cache {
    //! `soc/clocks-power.md`, Cache
    regs!(0xFF00_0000;
        R_CACHE_CTRL = 0x0, R_CACHE_CFG = 0x4, R_CACHE_INVALID_LINE = 0x8, R_CACHE_LOCKDOWN = 0xC,
        R_CACHE_DRAIN_WRITE_BUFFER = 0x10, R_CACHE_INVALID_BANK = 0x18,
        /// Spelt so in the *SDK*
        R_CACHE_INVALID_RANGE_SEZE = 0x1C, R_CACHE_INVALID_RANGE_ADDR = 0x20,
    );
}
