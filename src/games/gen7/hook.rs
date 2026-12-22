use super::frame::is_overlay_shown;
use super::game_lib;
use super::reader::{SM_SOS_SFMT_ADDR, USUM_SOS_SFMT_ADDR};
use crate::{time, utils};
use chrono::NaiveDateTime;

const BOTH_SCREENS: u32 = 0x402;

static mut MAIN_RNG_SEED_TICKS: u32 = 0;
static mut MAIN_RNG_TIME_OFFSET_MS: u64 = 0;
static mut GAME_START_DATE_TIME: NaiveDateTime = NaiveDateTime::MIN;
static mut SOS_SEED: u32 = 0;

pub fn sos_seed() -> u32 {
    unsafe { SOS_SEED }
}

fn init_sm_sfmt_hook(regs: &[u32], _stack_pointer: *mut u32) {
    if regs[0] == SM_SOS_SFMT_ADDR {
        unsafe { SOS_SEED = regs[1] };
    }
}

fn init_usum_sfmt_hook(regs: &[u32], _stack_pointer: *mut u32) {
    if regs[0] == USUM_SOS_SFMT_ADDR {
        unsafe { SOS_SEED = regs[1] };
    }
}

pub struct RngSeedContext {
    pub game_start: NaiveDateTime,
    pub time_offset_ms: u64,
    pub ticks: u32,
}

pub fn main_rng_seed_context() -> RngSeedContext {
    unsafe {
        RngSeedContext {
            game_start: GAME_START_DATE_TIME,
            time_offset_ms: MAIN_RNG_TIME_OFFSET_MS,
            ticks: MAIN_RNG_SEED_TICKS,
        }
    }
}

fn init_main_rng_hook(_regs: &[u32], stack_pointer: *mut u32) {
    let ticks = unsafe { stack_pointer.add(4).read() };
    let console_ms_epoch_low = unsafe { stack_pointer.add(12).read() };
    let console_ms_epoch_high = unsafe { stack_pointer.add(13).read() };
    let console_ms_epoch = ((console_ms_epoch_high as u64) << 32) | (console_ms_epoch_low as u64);
    // Assume we didn't start with any milliseconds and any extra milliseconds was spent loading
    let start_ms = (time::game_start_ms() / 1000) * 1000;
    // Citra has a one second delay when loading 3gx plugins: https://github.com/citra-emu/citra/blob/0ff3440232d6bc9226e37c41c05c5aead03f37fd/src/core/file_sys/plugin_3gx_bootloader.h#L59-L64
    // It looks configurable, but it's not obvious how
    // This is a (hopefully) temporary hack to work around 3gx flash time
    let start_ms = start_ms.saturating_sub(1000);
    let time_offset_ms = console_ms_epoch.saturating_sub(start_ms);

    unsafe {
        MAIN_RNG_SEED_TICKS = ticks;
        GAME_START_DATE_TIME = time::datetime_from_console_ms(start_ms);
        MAIN_RNG_TIME_OFFSET_MS = time_offset_ms;
    }
}

// The game skips waiting for VBlank while loading, so it would render into the displayed framebuffer.
fn should_wait_vblank(regs: &[u32]) -> bool {
    let is_vsync_skipped = regs[9] != 0;
    is_vsync_skipped && is_overlay_shown()
}

fn usum_present_frame_hook(regs: &[u32], _stack_pointer: *mut u32) {
    if should_wait_vblank(regs) {
        game_lib::usum_wait_vblank(BOTH_SCREENS);
    }
}

fn sm_present_frame_hook(regs: &[u32], _stack_pointer: *mut u32) {
    if should_wait_vblank(regs) {
        game_lib::sm_wait_vblank(BOTH_SCREENS);
    }
}

pub fn init_um() {
    utils::hook_game_branch! {
        game_name = um,
        init_usum_sfmt_hook = 0x361e60,
        init_main_rng_hook = 0x3fcbc0,
        usum_present_frame_hook = 0x402ea0,
    }
}

pub fn init_us() {
    utils::hook_game_branch! {
        game_name = us,
        init_usum_sfmt_hook = 0x361e60,
        init_main_rng_hook = 0x3fcbbc,
        usum_present_frame_hook = 0x402e9c,
    }
}

pub fn init_sm() {
    utils::hook_game_branch! {
        game_name = sm,
        init_sm_sfmt_hook = 0x359784,
        init_main_rng_hook = 0x3eab60,
        sm_present_frame_hook = 0x3f0b28,
    }
}
