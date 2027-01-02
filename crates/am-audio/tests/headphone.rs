//! The correction of two real headphones, next to the one AutoEq made from the
//! same measurement. The files are in `assets/headphone`.
//!
//! `cargo test -p am-audio --test headphone -- --nocapture` shows the numbers.

use std::sync::atomic::AtomicBool;

use am_audio::headphone::{correct, Correction, Response, LIMIT};
use am_audio::tone::Curve;
use am_core::equalizer::{Point, Profile};

macro_rules! asset {
    ($name:literal) => {
        include_bytes!(concat!("assets/headphone/", $name))
    };
}

fn corrected(measured: &[u8], target: &[u8]) -> Correction {
    let measured = Response::read(measured).expect("measurement");
    let target = Response::read(target).expect("target");
    correct(&measured, &target, &AtomicBool::new(false), LIMIT).expect("correction")
}

fn od200() -> Correction {
    corrected(asset!("od200.csv"), asset!("harman-in-ear-2019.csv"))
}

fn hd600() -> Correction {
    corrected(asset!("hd600.csv"), asset!("harman-over-ear-2018.csv"))
}

fn biggest(points: &[Point]) -> f32 {
    points.iter().map(|p| p.gain.abs()).fold(0.0, f32::max)
}

/// The error in a part of the range, the volume left as it is.
fn error_between(of: &Correction, response: &[f32], from: f32, to: f32) -> f32 {
    let all = of.frequencies.iter().zip(&of.ideal).zip(response);
    let squares: Vec<f32> = all
        .filter(|((hertz, _), _)| (from..to).contains(*hertz))
        .filter_map(|((_, ideal), response)| Some(((*ideal)? - response).powi(2)))
        .collect();
    (squares.iter().sum::<f32>() / squares.len() as f32).sqrt()
}

/// Shows both, and gives the error and the biggest filter of AutoEq.
fn compared(name: &str, ours: &Correction, autoeq: &[u8]) -> (f32, f32) {
    let theirs = Profile::read(&String::from_utf8_lossy(autoeq)).expect("profile");
    assert_eq!((theirs.points.len(), theirs.skipped), (10, 0));
    let curve = Curve::Points(theirs.points.clone().into());
    let response = curve.response(48_000, &ours.frequencies);
    let error = ours.error_of(&response);
    println!("\n{name}: {:.2} dB before", ours.error_now());
    for (who, points, response, error) in [
        (
            "ours",
            &ours.filters,
            &ours.response,
            ours.error_predicted(),
        ),
        ("AutoEq", &theirs.points, &response, error),
    ] {
        let part = |from, to| error_between(ours, response, from, to);
        println!(
            "  {who:6} {error:.2} dB, {} filters, the biggest {:.1} dB; \
             20-60 Hz {:.2}, 60 Hz-5 kHz {:.2}, 5-10 kHz {:.2}",
            points.len(),
            biggest(points),
            part(20.0, 60.0),
            part(60.0, 5_000.0),
            part(5_000.0, 10_000.0),
        );
    }
    for p in &ours.filters {
        println!(
            "    {:?} {} Hz {:+.1} dB Q {:.2}",
            p.kind, p.frequency, p.gain, p.q
        );
    }
    (error, biggest(&theirs.points))
}

fn close(value: f32, wanted: f32) -> bool {
    (value - wanted).abs() < 0.1
}

#[test]
fn oriveti_od200() {
    let ours = od200();
    let (theirs, their_biggest) = compared("OD200, Harman", &ours, asset!("od200-autoeq.txt"));
    assert!(close(ours.error_now(), 3.3), "{}", ours.error_now());
    assert!(close(ours.error_predicted(), 1.0));
    assert!(biggest(&ours.filters) < 8.0);
    assert!(ours.error_predicted() < theirs && biggest(&ours.filters) < their_biggest);

    // AutoEq aimed at another target: with that one the two are as good.
    let same = corrected(asset!("od200.csv"), asset!("od200-autoeq-target.csv"));
    let (theirs, _) = compared("OD200, target of AutoEq", &same, asset!("od200-autoeq.txt"));
    assert!(close(same.error_predicted(), theirs));
    assert!(biggest(&same.filters) < 8.0);
}

#[test]
fn sennheiser_hd_600() {
    let ours = hd600();
    let (theirs, _) = compared("HD 600, Harman", &ours, asset!("hd600-autoeq.txt"));
    assert!(close(ours.error_now(), 3.8), "{}", ours.error_now());
    assert!(close(ours.error_predicted(), 1.5));
    assert!(biggest(&ours.filters) < 8.0);
    assert!((ours.error_predicted() - theirs).abs() < 0.2);
}

#[test]
fn the_filters_stay_within_what_is_allowed() {
    for correction in [od200(), hd600()] {
        assert!((1..=10).contains(&correction.filters.len()));
        // The filters pass over what is asked only by a little.
        assert!(correction.curve().highest(48_000) < 6.5);
        assert_eq!(correction.preamp(true), 0.0);
        assert_eq!(
            correction.preamp(false),
            -correction.curve().highest(48_000)
        );
        // What is drawn is what the filters do.
        let real = correction.curve().response(48_000, &correction.frequencies);
        assert_eq!(correction.response, real);
        for (at, predicted) in correction.predicted.iter().enumerate() {
            let sum = correction.measured[at].map(|now| now + real[at]);
            assert_eq!(*predicted, sum);
        }
    }
}

#[test]
fn the_same_files_give_the_same_filters() {
    assert_eq!(od200(), od200());
    assert_eq!(hd600(), hd600());
}

#[test]
fn it_sounds_the_same_at_every_rate() {
    for correction in [od200(), hd600()] {
        for rate in [44_100, 96_000, 192_000] {
            let heard = correction.curve().response(rate, &correction.frequencies);
            let mut most = (0.0f32, 0.0f32);
            for ((hertz, heard), wanted) in correction
                .frequencies
                .iter()
                .zip(&heard)
                .zip(&correction.response)
            {
                let off = (heard - wanted).abs();
                let most = if *hertz <= 10_000.0 {
                    &mut most.0
                } else {
                    &mut most.1
                };
                *most = most.max(off);
            }
            let error = correction.error_of(&heard);
            println!(
                "{rate}: {error:.2} dB, off by {:.2} and {:.2}",
                most.0, most.1
            );
            assert!((error - correction.error_predicted()).abs() < 0.05);
            assert!(most.0 < 0.3 && most.1 < 1.0, "{rate}: {most:?}");
        }
    }
}
