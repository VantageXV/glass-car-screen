//! The car screen's side of the game. The modules named after the car are
//! also used in a LarpMoreBetter with the car screen built in; `carmap`,
//! `carhouses`, `carplaces`, `carbent`, `cartv`, `cartvguide` and `ondemand` are
//! this add-on's own;
//! `vehicle` and `modules::gameinput` have only what those need.

#![cfg(windows)]
#![allow(dead_code)]

pub mod car;
mod carart;
mod carbent;
pub mod carcam;
pub mod cardata;
pub mod carfn;
mod carhouses;
pub mod carmap;
pub mod carplaces;
pub mod carradio;
mod carscreen;
mod carsound;
pub mod cartv;
mod cartvguide;
pub mod hands;
pub mod modules;
pub mod ondemand;
mod vehicle;

/// Whether build 1.0.2.1's image is mapped at `base`, by two pieces of its code.
pub fn title_at(base: usize) -> bool {
    const CODE: [(usize, &[u8]); 2] = [
        // The call of the camera's copy, and the start of the view's accessor.
        (0x00f5_202a, &[0xe8, 0x81, 0xd8, 0x45, 0x04]),
        (0x0507_3c20, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0xa7, 0, 0, 0]),
    ];
    CODE.iter().all(|(rva, code)| {
        let mut there = [0u8; 16];
        base.checked_add(*rva).is_some_and(|at| car::read_into(at, &mut there[..code.len()])) && there[..code.len()] == **code
    })
}

pub use car::read_into;
