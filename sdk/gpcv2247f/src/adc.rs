//! Analogue-to-digital converter, conversions asked for one by one (`soc/adc.md`).
use crate::regs::adc::*;
use crate::time::Micros;
use crate::{peripherals, TimedOut};

const ON: u32 = 1 << 15;
const ERRORS: u32 = 3 << 4;
const START: u32 = 1 << 6;
const DONE: u32 = 1 << 15;

pub struct Adc(#[allow(dead_code)] peripherals::Adc);

impl Adc {
    pub fn new(token: peripherals::Adc) -> Adc {
        // The stock firmware's settings; bit 10 of the set-up is one of a field with no known meaning
        R_ADC_ASADC_CTRL.write(0);
        R_ADC_SETUP.write(ON | 1 << 10);
        R_ADC_SH_WAIT.write(0x807);
        R_ADC_MADC_CTRL.write(DONE | ERRORS);
        Adc(token)
    }
    /// One conversion of `input`, 0 to 5: 0 to 4095. Inputs 1 to 5 are the pins IOC0 to IOC4.
    pub fn read(&mut self, input: u8) -> Result<u16, TimedOut> {
        let input = input as u32 & 7;
        R_ADC_USELINEIN.set(1 << input);
        R_ADC_MADC_CTRL.write(DONE | ERRORS | input);
        R_ADC_MADC_CTRL.write(START | input);
        R_ADC_MADC_CTRL.wait_set(DONE, Micros(1000))?;
        let value = R_ADC_MADC_DATA.read() >> 4 & 0xFFF;
        R_ADC_MADC_CTRL.write(DONE | input);
        Ok(value as u16)
    }
}
