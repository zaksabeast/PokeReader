use crate::utils::game_fn;

game_fn!(usum_has_item(ptr: u32, item: u32, count: u32) -> bool = 0x4c6984);
game_fn!(sm_has_item(ptr: u32, item: u32, count: u32) -> bool = 0x4a9cf4);
game_fn!(usum_wait_vblank(screens: u32) -> () = 0x54a544);
game_fn!(sm_wait_vblank(screens: u32) -> () = 0x526bfc);
