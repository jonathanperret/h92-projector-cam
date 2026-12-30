//! One token for each peripheral, so that two drivers cannot use the same one.
use core::cell::Cell;
use critical_section::Mutex;

macro_rules! peripherals {
    ($($(#[$doc:meta])* $field:ident: $token:ident),* $(,)?) => {
        /// All the peripherals. [`Peripherals::take`] gives them once.
        #[non_exhaustive]
        pub struct Peripherals { $($(#[$doc])* pub $field: $token,)* }
        $(
            $(#[$doc])*
            #[non_exhaustive]
            pub struct $token;
        )*
        impl Peripherals {
            /// # Safety
            /// Whoever has the other set must no longer use it.
            pub unsafe fn steal() -> Peripherals { Peripherals { $($field: $token,)* } }
        }
    };
}

peripherals! {
    adc: Adc,
    /// Channel 0: the camera's board keeps it for the memory card
    dma0: Dma0,
    /// Channel 1: sound output
    dma1: Dma1,
    /// Channel 2: microphone
    dma2: Dma2,
    /// Channel 3: free, copies in memory
    dma3: Dma3,
    pins: Pins,
    display: Display,
    uart1: Uart1,
    i2c: I2c,
    /// Timer 4: pace of the sound output
    timer4: Timer4,
    timer5: Timer5,
    timer6: Timer6,
    timer7: Timer7,
    rtc: Rtc,
    ext_rtc: ExtRtc,
    dac: Dac,
    mic: Mic,
    sdc0: Sdc0,
    spifc: Spifc,
    codec0: Codec0,
    codec1: Codec1,
    scaler0: Scaler0,
    scaler1: Scaler1,
    image_conv: ImageConv,
    cdsp: Cdsp,
    mipi: Mipi,
    usb: Usb,
}

static TAKEN: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));

impl Peripherals {
    /// The peripherals, the first time; `None` after.
    pub fn take() -> Option<Peripherals> {
        let taken = critical_section::with(|cs| TAKEN.borrow(cs).replace(true));
        // SAFETY: given once
        (!taken).then(|| unsafe { Peripherals::steal() })
    }
}
