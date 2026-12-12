//! Built-in emotes: 16 x 16 pixel art in the colours of the pixel editor ([`PALETTE`]).

use crate::proto::{Image, Rgb};

/// The colours of the pixel editor and the emotes. Index 0 is the default background.
pub const PALETTE: [Rgb; 16] = [
    [0x00, 0x00, 0x00],
    [0xFF, 0xFF, 0xFF],
    [0x7F, 0x7F, 0x7F],
    [0x2A, 0x2A, 0x23],
    [0xFF, 0x3B, 0x30],
    [0xFF, 0x95, 0x00],
    [0xFF, 0xD6, 0x0A],
    [0x34, 0xC7, 0x59],
    [0x30, 0xB0, 0xC7],
    [0x0A, 0x84, 0xFF],
    [0x5E, 0x5C, 0xE6],
    [0xBF, 0x5A, 0xF2],
    [0xFF, 0x6F, 0xAE],
    [0xA2, 0x84, 0x5E],
    [0xF7, 0xED, 0xDC],
    [0xB3, 0x4C, 0x2A],
];

pub const SIZE: usize = 16;

fn index(c: u8) -> u8 {
    match c {
        b'W' => 1,
        b'S' => 2,
        b'K' => 3,
        b'R' => 4,
        b'O' => 5,
        b'Y' => 6,
        b'G' => 7,
        b'B' => 9,
        b'P' => 12,
        b'N' => 13,
        b'C' => 14,
        _ => 0,
    }
}

pub struct Emote {
    pub name: &'static str,
    rows: [&'static str; SIZE],
}

impl Emote {
    /// Palette indices, row by row.
    pub fn pixels(&self) -> Vec<u8> {
        self.rows.iter().flat_map(|r| r.bytes().map(index)).collect()
    }

    pub fn image(&self) -> Image {
        Image {
            width: SIZE as u16,
            height: SIZE as u16,
            palette: PALETTE.to_vec(),
            frames: vec![(0, self.pixels())],
            background: PALETTE[0],
        }
    }
}

pub const EMOTES: &[Emote] = &[
    Emote {
        name: "Smile",
        rows: [
            ".....KKKKKK.....",
            "...KKYYYYYYKK...",
            "..KYYYYYYYYYYK..",
            ".KYYYYYYYYYYYYK.",
            ".KYYYKYYYYKYYYK.",
            "KYYYYKYYYYKYYYYK",
            "KYYYYKYYYYKYYYYK",
            "KYYYYYYYYYYYYYYK",
            "KYPPYYYYYYYYPPYK",
            "KYYKYYYYYYYYKYYK",
            "KYYYKYYYYYYKYYYK",
            ".KYYYKKKKKKYYYK.",
            ".KYYYYYYYYYYYYK.",
            "..KYYYYYYYYYYK..",
            "...KKYYYYYYKK...",
            ".....KKKKKK.....",
        ],
    },
    Emote {
        name: "Wink",
        rows: [
            ".....KKKKKK.....",
            "...KKYYYYYYKK...",
            "..KYYYYYYYYYYK..",
            ".KYYYYYYYYYYYYK.",
            ".KYYYKYYYYYYYYK.",
            "KYYYYKYYYYKKKYYK",
            "KYYYYKYYYYYYYYYK",
            "KYYYYYYYYYYYYYYK",
            "KYPPYYYYYYYYPPYK",
            "KYYYYYYYYYYYKYYK",
            "KYYYKYYYYYYKYYYK",
            ".KYYYKKKKKKYYYK.",
            ".KYYYYYYRRYYYYK.",
            "..KYYYYYRRYYYK..",
            "...KKYYYYYYKK...",
            ".....KKKKKK.....",
        ],
    },
    Emote {
        name: "Sad",
        rows: [
            ".....KKKKKK.....",
            "...KKYYYYYYKK...",
            "..KYYYYYYYYYYK..",
            ".KYYYYYYYYYYYYK.",
            ".KYYKYYYYYYKYYK.",
            "KYYYYKYYYYKYYYYK",
            "KYYYYKYYYYKYYYYK",
            "KYYYYBYYYYYYYYYK",
            "KYYYYBYYYYYYYYYK",
            "KYYYYYYYYYYYYYYK",
            "KYYYYYKKKKYYYYYK",
            ".KYYYKYYYYKYYYK.",
            ".KYYKYYYYYYKYYK.",
            "..KYYYYYYYYYYK..",
            "...KKYYYYYYKK...",
            ".....KKKKKK.....",
        ],
    },
    Emote {
        name: "Heart",
        rows: [
            "................",
            "..KKKK....KKKK..",
            ".KRRRRK..KRRRRK.",
            "KRRWWRRKKRRRRRRK",
            "KRWWRRRRRRRRRRRK",
            "KRWRRRRRRRRRRRRK",
            "KRRRRRRRRRRRRRRK",
            "KRRRRRRRRRRRRRRK",
            ".KRRRRRRRRRRRRK.",
            "..KRRRRRRRRRRK..",
            "...KRRRRRRRRK...",
            "....KRRRRRRK....",
            ".....KRRRRK.....",
            "......KRRK......",
            ".......KK.......",
            "................",
        ],
    },
    Emote {
        name: "Busy",
        rows: [
            ".....KKKKKK.....",
            "...KKRRRRRRKK...",
            "..KRRRRRRRRRRK..",
            ".KRRRRRRRRRRRRK.",
            ".KRRRRRRRRRRRRK.",
            "KRRRRRRRRRRRRRRK",
            "KRRRRRRRRRRRRRRK",
            "KRWWWWWWWWWWWWRK",
            "KRWWWWWWWWWWWWRK",
            "KRRRRRRRRRRRRRRK",
            "KRRRRRRRRRRRRRRK",
            ".KRRRRRRRRRRRRK.",
            ".KRRRRRRRRRRRRK.",
            "..KRRRRRRRRRRK..",
            "...KKRRRRRRKK...",
            ".....KKKKKK.....",
        ],
    },
    Emote {
        name: "Come in",
        rows: [
            ".....KKKKKK.....",
            "...KKGGGGGGKK...",
            "..KGGGGGGGGGGK..",
            ".KGGGGGGGGGGWGK.",
            ".KGGGGGGGGGWWGK.",
            "KGGGGGGGGGWWWGGK",
            "KGGGGGGGGWWWGGGK",
            "KGGWGGGGWWWGGGGK",
            "KGGWWGGWWWGGGGGK",
            "KGGGWWWWWGGGGGGK",
            "KGGGGWWWGGGGGGGK",
            ".KGGGGWGGGGGGGK.",
            ".KGGGGGGGGGGGGK.",
            "..KGGGGGGGGGGK..",
            "...KKGGGGGGKK...",
            ".....KKKKKK.....",
        ],
    },
    Emote {
        name: "Coffee",
        rows: [
            "................",
            ".....S..S..S....",
            "....S..S..S.....",
            ".....S..S..S....",
            "....S..S..S.....",
            "................",
            "..KKKKKKKKKK....",
            "..KCCCCCCCCKKK..",
            "..KNNNNNNNNK.K..",
            "..KCCCCCCCCK.K..",
            "..KCCCCCCCCK.K..",
            "..KCCCCCCCCKKK..",
            "...KCCCCCCK.....",
            "....KKKKKK......",
            ".KKKKKKKKKKKKK..",
            "................",
        ],
    },
    Emote {
        name: "Sleep",
        rows: [
            "................",
            ".........BBBBBB.",
            "............BB..",
            "...........BB...",
            "..........BB....",
            ".........BBBBBB.",
            "................",
            "....BBBBB.......",
            ".......BB.......",
            "......BB........",
            ".....BB.........",
            "....BBBBB.......",
            "................",
            ".BBB............",
            "..B.............",
            ".BBB............",
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emotes_are_square() {
        for e in EMOTES {
            for r in e.rows {
                assert_eq!(r.len(), SIZE, "{}: {r}", e.name);
            }
            assert!(crate::proto::image(&e.image()).is_ok());
        }
    }
}
