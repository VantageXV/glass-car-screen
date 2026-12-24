//! What the car modules use of LarpMoreBetter's `vehicle` (build 1.0.2.1).

pub(crate) const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";
pub(crate) const LOCAL_PLAYER: usize = 0x0ab5_6e38;
pub(crate) const ENTITY_TYPE_VEHICLE: u8 = 2;
pub(crate) const ENTITY_TYPE_PED: u8 = 3;
pub(crate) const INVALID_HANDLE_IDX: u32 = 0x0001_ffff;
pub(crate) const PED_COMP_STRIDE: usize = 0x0abb_eecc;
pub(crate) const PED_COMP_MAP: usize = 0x0abb_eed8;
pub(crate) const PED_COMP_POOLS: usize = 0x0abb_eee8;
pub(crate) const PED_COMP_VEH_ALT: usize = 0x46;
pub(crate) const PED_COMP_VEHICLE: usize = 0x47;
pub(crate) const PED_IN_VEHICLE_BIT: u32 = 0x20;

pub(crate) fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}
