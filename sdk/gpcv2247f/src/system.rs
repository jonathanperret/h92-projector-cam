//! Watchdog, power inputs, switching off (`soc/clocks-power.md`).
use crate::regs::system::*;

const WATCHDOG_ON: u32 = 1 << 15;

fn unlock() {
    KEY0.write(0xA12B);
    KEY1.write(0x2495);
}

/// Starts the watchdog with the stock firmware's period.
pub fn start_watchdog() {
    unlock();
    R_SYSTEM_WATCHDOG_CTRL.write(WATCHDOG_ON | 5);
    feed_watchdog();
}
/// Stops the watchdog, for a program that does not feed it.
pub fn stop_watchdog() {
    unlock();
    R_SYSTEM_WATCHDOG_CTRL.write(5);
}
#[inline(always)]
pub fn feed_watchdog() {
    R_SYSTEM_WATCHDOG_CLEAR.write(0xA005);
}

/// Restarts the chip with the watchdog: the program in the flash starts.
pub fn restart() -> ! {
    crate::interrupt::disable();
    unlock();
    R_SYSTEM_WATCHDOG_CTRL.write(WATCHDOG_ON);
    loop {
        core::hint::spin_loop();
    }
}

/// Switches the camera off. With a charger or a computer on USB the chip keeps its supply: it then restarts, and the
/// stock firmware decides.
pub fn power_off() -> ! {
    crate::interrupt::disable();
    R_SYSTEM_POWER_CTRL0.clear(1);
    // About 2 s at 144 MHz for the supply to go
    for _ in 0..40_000_000u32 {
        feed_watchdog();
    }
    restart()
}

/// Switches the camera off for good, for the program that the flash holds. With a charger or a computer on USB the chip
/// keeps its supply: it then waits for the power button, and restarts. Put out the lights first.
pub fn stand_by() -> ! {
    crate::interrupt::disable();
    R_SYSTEM_POWER_CTRL0.clear(1);
    // The button must come up first, then stay down for 21 looks, as in the stock firmware
    let (mut was_up, mut looks) = (false, 0);
    while looks < 21 {
        feed_watchdog();
        crate::time::sleep(crate::time::Micros(2700));
        let held = power_button();
        was_up |= !held;
        looks = if held && was_up { looks + 1 } else { 0 };
    }
    restart()
}

/// Whether the power button is held.
pub fn power_button() -> bool {
    R_SYSTEM_POWER_CTRL1.any(1)
}
/// Whether a charger or a computer is on USB.
pub fn external_power() -> bool {
    R_SYSTEM_POWER_CTRL1.any(1 << 2)
}
