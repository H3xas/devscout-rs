pub mod amber {
    pub fn glow() -> u32 {
        1
    }
}

pub mod blue {
    pub fn glow() -> u32 {
        2
    }
}

use amber::*;
use blue::*;

pub fn shine() -> u32 {
    glow()
}
