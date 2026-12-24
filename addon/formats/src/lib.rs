//! Stands in for LarpMoreBetter's `larp-formats`: a texture's levels as they
//! were read back from the card, one behind the other, rows of blocks from the
//! top and nothing between them. Square textures of 8-byte blocks only.

pub mod texture {
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Dimension {
        Tex2d,
    }

    pub struct Desc {
        pub dimension: Dimension,
        pub element_bytes: u32,
        pub block: u32,
        pub samples: u32,
        pub width: u32,
        pub height: u32,
    }

    pub struct Layout {
        pub desc: Desc,
        pub slices: u32,
        /// Where each level begins.
        pub mips: Vec<u64>,
    }

    /// Outside of the levels there are.
    #[derive(Debug)]
    pub struct Outside;

    impl Layout {
        /// The first `levels` of a BC1 texture `side` texels wide.
        pub fn levels(side: u32, levels: u32) -> Self {
            let mut at = 0;
            let mips = (0..levels)
                .map(|m| {
                    let from = at;
                    at += blocks(side, m).pow(2) * 8;
                    from
                })
                .collect();
            let desc = Desc { dimension: Dimension::Tex2d, element_bytes: 8, block: 4, samples: 1, width: side, height: side };
            Self { desc, slices: 1, mips }
        }

        pub fn bytes(&self) -> u64 {
            self.mips.last().map_or(0, |l| l + blocks(self.desc.width, self.mips.len() as u32 - 1).pow(2) * 8)
        }

        /// Where a block is.
        pub fn offset(&self, mip: u32, x: u32, y: u32, slice: u32) -> Result<u64, Outside> {
            let wide = blocks(self.desc.width, mip);
            let from = self.mips.get(mip as usize).filter(|_| slice == 0 && u64::from(x.max(y)) < wide).ok_or(Outside)?;
            Ok(from + (u64::from(y) * wide + u64::from(x)) * 8)
        }

        /// A level's blocks, its rows `row` bytes apart.
        pub fn detile(&self, from: &[u8], mip: u32, slice: u32, into: &mut [u8], row: usize, _: usize) -> Result<(), Outside> {
            let first = self.offset(mip, 0, 0, slice)? as usize;
            let wide = blocks(self.desc.width, mip) as usize * 8;
            for (y, to) in into.chunks_mut(row).enumerate().take(wide / 8) {
                let line = from.get(first + y * wide..first + (y + 1) * wide).ok_or(Outside)?;
                to.get_mut(..wide).ok_or(Outside)?.copy_from_slice(line);
            }
            Ok(())
        }
    }

    fn blocks(side: u32, mip: u32) -> u64 {
        u64::from((side >> mip).div_ceil(4).max(1))
    }
}
