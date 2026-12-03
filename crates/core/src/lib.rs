pub mod assist;
pub mod attach;
pub mod brushes;
pub mod bundle;
pub mod color;
pub mod contact;
pub mod cut;
pub mod doc;
pub mod drawings;
pub mod fill;
pub mod generators;
pub mod guides;
pub mod here;
pub mod history;
pub mod keys;
pub mod look;
pub mod maps;
pub mod markedit;
pub mod memory;
pub mod merge;
pub mod migrate;
pub mod notes;
pub mod ops;
pub mod palettes;
pub mod patch;
pub mod path;
pub mod pathedit;
pub mod pixel;
pub mod pixelcheck;
pub mod preview;
pub mod region;
pub mod repair;
pub mod retime;
pub mod rig;
pub mod rng;
pub mod roots;
pub mod samples;
pub mod stroke;
pub mod synth;
pub mod timing;
pub mod tween;
mod varint;

pub mod notices {
    pub const LICENSE: &str = include_str!("../../../LICENSE");
    pub const NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES.md");

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_licence_and_the_notices_ship_with_the_code() {
            assert!(LICENSE.contains("PolyForm Internal Use License 1.0.0") && LICENSE.contains("Indicode"));
            assert!(LICENSE.contains("500,000 euros"), "larger companies buy a licence");
            assert!(
                LICENSE.contains("the last period paid for"),
                "a yearly seat ends with its subscription"
            );
            assert!(
                LICENSE.contains("It is not a company seat."),
                "a bought build is a personal licence"
            );
            [
                "skia-safe",
                "eframe",
                "zstd",
                "### Skia",
                "### Phosphor icons",
                "SIL Open Font License",
            ]
            .iter()
            .for_each(|name| assert!(NOTICES.contains(name), "{name}"));
        }
    }
}
