//! What headphones should sound like.

use am_audio::headphone::{HeadphoneError, Response};

use crate::Kind;

#[derive(Debug, PartialEq)]
pub struct Target {
    pub name: &'static str,
    pub kind: Kind,
    /// Without the bass Harman adds: the one to offer is the other.
    pub less_bass: bool,
    file: &'static [u8],
}

macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name))
    };
}

static TARGETS: [Target; 4] = [
    Target {
        name: "Harman in-ear 2019",
        kind: Kind::InEar,
        less_bass: false,
        file: file!("harman-in-ear-2019.csv"),
    },
    Target {
        name: "Harman in-ear 2019, less bass",
        kind: Kind::InEar,
        less_bass: true,
        file: file!("harman-in-ear-2019-less-bass.csv"),
    },
    Target {
        name: "Harman over-ear 2018",
        kind: Kind::OverEar,
        less_bass: false,
        file: file!("harman-over-ear-2018.csv"),
    },
    Target {
        name: "Harman over-ear 2018, less bass",
        kind: Kind::OverEar,
        less_bass: true,
        file: file!("harman-over-ear-2018-less-bass.csv"),
    },
];

/// The targets for headphones of this type, the recommended one first.
pub fn targets(kind: Kind) -> impl Iterator<Item = &'static Target> {
    TARGETS.iter().filter(move |target| target.kind == kind)
}

impl Target {
    pub fn recommended(&self) -> bool {
        !self.less_bass
    }

    pub fn response(&self) -> Result<Response, HeadphoneError> {
        Response::read(&crate::unpacked(self.file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_targets_of_the_type_are_offered() {
        for (kind, normal) in [
            (Kind::InEar, "Harman in-ear 2019"),
            (Kind::OverEar, "Harman over-ear 2018"),
        ] {
            let offered: Vec<_> = targets(kind).collect();
            assert!(offered.iter().all(|target| target.kind == kind));
            let names: Vec<_> = offered.iter().map(|target| target.name).collect();
            assert_eq!(names, [normal, &format!("{normal}, less bass")]);
            let recommended: Vec<_> = offered.iter().map(|target| target.recommended()).collect();
            assert_eq!(recommended, [true, false]);
        }
    }

    #[test]
    fn every_target_is_there_and_less_bass_is_less_bass() {
        for kind in [Kind::InEar, Kind::OverEar] {
            let levels: Vec<f32> = targets(kind)
                .map(|target| {
                    let response = target.response().expect(target.name);
                    // Against itself: it gives the levels on a grid.
                    let stop = std::sync::atomic::AtomicBool::new(false);
                    let limit = am_audio::headphone::LIMIT;
                    let same = am_audio::headphone::correct(&response, &response, &stop, limit);
                    let same = same.expect(target.name);
                    let at = same.frequencies.iter().position(|hertz| *hertz > 40.0);
                    same.target[at.expect("40 Hz")].expect("level")
                })
                .collect();
            assert!(levels[0] > levels[1] + 3.0, "{levels:?}");
        }
    }
}
