//! Filters that bring headphones to a target curve, worked out from a
//! measurement of them.
//!
//! Each step is kept apart from the others: what was measured, the target, the
//! ideal correction, the part of it that is safe to ask for, what the filters
//! really do, and what will be heard.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use am_core::equalizer::{Point, PointKind};

use crate::tone::Curve;

/// The rate the filters are chosen for.
const RATE: u32 = 48_000;
/// Steps in an octave of the grid both curves are put on.
const STEPS: usize = 24;
/// The ends of the grid, in Hz.
const GRID: (f64, f64) = (20.0, 20_000.0);
/// Both curves are brought to the same average here, in Hz.
const LEVEL: (f64, f64) = (300.0, 3_000.0);
/// What a file has to cover, in Hz.
const NEEDED: (f64, f64) = (100.0, 8_000.0);
/// Fewest different frequencies between the ends of the grid.
const FEWEST: usize = 20;
/// Widest hole inside [`NEEDED`], in octaves.
const WIDEST_HOLE: f64 = 1.0;
/// Where the errors are counted, in Hz.
const JUDGED: (f32, f32) = (20.0, 10_000.0);

/// How much an error counts at each frequency (Hz, weight), in a straight line
/// over the octaves between them. It multiplies the square of the error.
///
/// These are starting values, based on how much reviewers disagree with each
/// other when they measure the same headphones: little up to 5 kHz, then more
/// and more. They are not final.
const WEIGHTS: [(f64, f64); 5] = [
    (20.0, 1.0),
    (5_000.0, 1.0),
    (8_000.0, 0.5),
    (10_000.0, 0.3),
    (20_000.0, 0.1),
];
/// Outside what the files cover nothing is to be changed, and that is certain.
const OUTSIDE_WEIGHT: f64 = 1.0;

/// How wide the smoothing is (Hz, octaves), between those frequencies as above.
const SMOOTHING: [(f64, f64); 2] = [(6_000.0, 1.0 / 6.0), (8_000.0, 1.0)];
/// Most the correction asks for, in dB.
const BOOST: f64 = 6.0;
const CUT: f64 = 12.0;
/// A dip narrower than this, in octaves, is not filled...
const DIP_WIDTH: f64 = 1.0 / 3.0;
/// ...when it is deeper than the first, in dB: wholly from the second.
const DIP_DEPTH: (f64, f64) = (3.0, 5.0);

const LOW_SHELF: f64 = 105.0;
const HIGH_SHELF: f64 = 10_000.0;
const SHELF_Q: f64 = 0.7;
const BELLS: usize = 8;
const BELL_HERTZ: (f64, f64) = (20.0, 10_000.0);
const BELL_Q: (f64, f64) = (0.3, 5.0);
const MOST_GAIN: f64 = 12.0;
/// What each dB of gain costs, next to the mean square error. Without it two
/// neighbours go up and down by a lot to do almost nothing together. It is not
/// the square of the gain: two equal filters would cost less than one.
const GAIN_COST: f64 = 0.01;
/// Below this, in dB, the cost bends towards zero, so that it has a slope.
const GAIN_BEND: f64 = 0.5;
/// A filter that makes the error smaller by less than this, in dB, is left out.
const WORTH: f64 = 0.02;
/// Two bells closer than this, in octaves, and about as wide are one.
const SAME_PLACE: f64 = 0.15;
const SAME_WIDTH: f64 = 0.25;
const MOST_ROUNDS: usize = 150;

/// Time enough for [`correct`] on a slow computer.
pub const LIMIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum HeadphoneError {
    #[error("only {0} usable points, at least {FEWEST} are needed")]
    TooFew(usize),
    #[error("covers {0:.0} Hz to {1:.0} Hz, 100 Hz to 8 kHz is needed")]
    TooShort(f64, f64),
    #[error("nothing between {0:.0} Hz and {1:.0} Hz")]
    Hole(f64, f64),
    #[error("cancelled")]
    Cancelled,
    #[error("took too long")]
    TooSlow,
}

/// A frequency response: a measurement, or a target.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    /// Hz and dB, from the lowest frequency, each only once.
    points: Vec<(f64, f64)>,
}

impl Response {
    /// Sorts the points, drops the ones that mean nothing and brings together
    /// the ones at the same frequency, as their average.
    pub fn new(points: impl IntoIterator<Item = (f64, f64)>) -> Result<Self, HeadphoneError> {
        let real = |(hertz, level): &(f64, f64)| {
            hertz.is_finite() && *hertz > 0.0 && level.is_finite() && level.abs() < 1_000.0
        };
        let mut all: Vec<(f64, f64)> = points.into_iter().filter(real).collect();
        // By level too, so that the order in the file changes nothing at all.
        all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let points: Vec<(f64, f64)> = all
            .chunk_by(|a, b| a.0 == b.0)
            .map(|same| {
                let sum: f64 = same.iter().map(|point| point.1).sum();
                (same[0].0, sum / same.len() as f64)
            })
            .collect();

        let heard = |point: &&(f64, f64)| (GRID.0..=GRID.1).contains(&point.0);
        let count = points.iter().filter(heard).count();
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return Err(HeadphoneError::TooFew(0));
        };
        if count < FEWEST {
            return Err(HeadphoneError::TooFew(count));
        }
        if first.0 > NEEDED.0 || last.0 < NEEDED.1 {
            return Err(HeadphoneError::TooShort(first.0, last.0));
        }
        for pair in points.windows(2) {
            let (from, to) = (pair[0].0, pair[1].0);
            if to > NEEDED.0 && from < NEEDED.1 && (to / from).log2() > WIDEST_HOLE {
                return Err(HeadphoneError::Hole(from, to));
            }
        }
        Ok(Self { points })
    }

    /// Reads a text file with a column of frequencies and one of levels.
    pub fn read(file: &[u8]) -> Result<Self, HeadphoneError> {
        let text = decoded(file);
        let mut names: Vec<String> = Vec::new();
        let mut columns = None;
        let mut points = Vec::new();
        for line in text.split(['\n', '\r']) {
            let line = line.trim();
            let plain = line.trim_start_matches(['#', '*', '/', '%', ' ', '\t']);
            let comment = plain.len() < line.len();
            // What follows the numbers is a comment too.
            let words = fields(plain.split('#').next().unwrap_or(plain));
            let point = |(hertz, level): (usize, usize)| {
                Some((number(words.get(hertz)?)?, number(words.get(level)?)?))
            };
            if !comment {
                let here = columns.unwrap_or_else(|| {
                    let known = names.len() == words.len();
                    known.then(|| named(&names)).flatten().unwrap_or((0, 1))
                });
                if let Some(point) = point(here) {
                    columns = Some(here);
                    points.push(point);
                    continue;
                }
            }
            // The names of the columns are the last words before the numbers.
            if columns.is_none() && words.len() > 1 {
                names = words;
                // A unit that stands apart from its name.
                names.retain(|name| !name.starts_with(['(', '[']));
            }
        }
        Self::new(points)
    }

    /// Its level on a grid: the average around each frequency, as far as the
    /// next ones, so that a file with many points loses nothing by chance.
    /// `None` outside what it covers.
    fn on(&self, grid: &[f64]) -> Vec<Option<f64>> {
        let octaves: Vec<(f64, f64)> = self.points.iter().map(|p| (p.0.log2(), p.1)).collect();
        // The area below the line, up to each point.
        let mut areas = vec![0.0];
        for pair in octaves.windows(2) {
            let area = (pair[1].0 - pair[0].0) * (pair[0].1 + pair[1].1) / 2.0;
            areas.push(areas[areas.len() - 1] + area);
        }
        let (first, last) = (octaves[0].0, octaves[octaves.len() - 1].0);
        let area_to = |x: f64| {
            let next = octaves.partition_point(|point| point.0 <= x);
            let next = next.clamp(1, octaves.len() - 1);
            let (from, to) = (octaves[next - 1], octaves[next]);
            let level = from.1 + (to.1 - from.1) * (x - from.0) / (to.0 - from.0);
            areas[next - 1] + (x - from.0) * (from.1 + level) / 2.0
        };
        let half = 0.5 / STEPS as f64;
        let at = |hertz: &f64| {
            let x = hertz.log2();
            // A file that says 20 Hz means the first step of the grid.
            if x < first - 1e-6 || x > last + 1e-6 {
                return None;
            }
            // As much on both sides, or the ends would lean.
            let half = half.min(x - first).min(last - x).max(1e-4);
            let (from, to) = ((x - half).max(first), (x + half).min(last));
            Some((area_to(to) - area_to(from)) / (to - from))
        };
        grid.iter().map(at).collect()
    }
}

/// Programs also write UTF-16, and letters that are neither.
fn decoded(file: &[u8]) -> String {
    let wide = |body: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = body.chunks_exact(2).map(|b| unit([b[0], b[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match file {
        [0xff, 0xfe, body @ ..] => wide(body, u16::from_le_bytes),
        [0xfe, 0xff, body @ ..] => wide(body, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, body @ ..] => String::from_utf8_lossy(body).into_owned(),
        _ => String::from_utf8_lossy(file).into_owned(),
    }
}

/// The columns of a line, between semicolons, tabs, commas or spaces. A comma
/// separates only where it can't be the one of a decimal number.
fn fields(line: &str) -> Vec<String> {
    let line = line.trim();
    let inside = |word: &str| {
        let digit = |part: &str, last: bool| {
            let mut letters = part.chars();
            let letter = if last {
                letters.next_back()
            } else {
                letters.next()
            };
            letter.is_some_and(|letter| letter.is_ascii_digit())
        };
        let mut parts = word.split(',');
        let (whole, decimals) = (parts.next().unwrap_or(""), parts.next());
        parts.next().is_none()
            && decimals.is_none_or(|d| digit(whole, true) && digit(d, false) && !word.contains('.'))
    };
    let separator: fn(char) -> bool = if line.contains(';') {
        |c| c == ';'
    } else if line.contains('\t') {
        |c| c == '\t'
    } else if !line.contains('"')
        && line.split_whitespace().count() > 1
        && line.split_whitespace().all(inside)
    {
        char::is_whitespace
    } else if line.contains(',') {
        |c| c == ','
    } else {
        char::is_whitespace
    };
    let mut words = vec![String::new()];
    let mut quoted = false;
    for letter in line.chars() {
        if letter == '"' {
            quoted = !quoted;
        } else if separator(letter) && !quoted {
            words.push(String::new());
        } else if let Some(word) = words.last_mut() {
            word.push(letter);
        }
    }
    let words = words.iter().map(|word| word.trim().to_owned());
    if separator(' ') {
        // Columns are often lined up with more than one space.
        words.filter(|word| !word.is_empty()).collect()
    } else {
        words.collect()
    }
}

fn number(word: &str) -> Option<f64> {
    word.trim_end_matches(',').replace(',', ".").parse().ok()
}

/// The columns of the frequency and of the level, from their names.
fn named(names: &[String]) -> Option<(usize, usize)> {
    let names: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    let frequency = names
        .iter()
        .position(|name| name.contains("freq") || name.contains("hz") || name == "f")?;
    let like = |part: &str| {
        let fits = |(at, name): &(usize, &String)| *at != frequency && name.contains(part);
        names.iter().enumerate().find(fits).map(|found| found.0)
    };
    let level = ["raw", "spl", "db", "magnitude", "level", "gain"]
        .into_iter()
        .find_map(like)
        .or_else(|| (0..names.len()).find(|at| *at != frequency))?;
    Some((frequency, level))
}

/// The filters, and every step that led to them. All the lines have a value
/// for each of `frequencies`; `None` is where a file says nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Correction {
    pub filters: Vec<Point>,
    /// From 20 Hz to 20 kHz, evenly over the octaves.
    pub frequencies: Vec<f32>,
    /// How the headphones sound now.
    pub measured: Vec<Option<f32>>,
    pub target: Vec<Option<f32>>,
    /// Everything that is missing to the target.
    pub ideal: Vec<Option<f32>>,
    /// What the filters were asked to do.
    pub safe: Vec<f32>,
    /// What the filters really do. This is the one to draw.
    pub response: Vec<f32>,
    /// How the headphones will sound: `measured` with `response`.
    pub predicted: Vec<Option<f32>>,
}

impl Correction {
    pub fn curve(&self) -> Curve {
        Curve::Points(self.filters.clone().into())
    }

    /// The preamp that goes with the filters, in dB. With `fit` (the setting
    /// `preamp_fit`) the engine already makes the room by itself, and adds it
    /// to this.
    pub fn preamp(&self, fit: bool) -> f32 {
        if fit {
            0.0
        } else {
            0.0 - self.curve().highest(RATE)
        }
    }

    /// How far from the target the headphones are now, in dB: the root mean
    /// square from 20 Hz to 10 kHz, whatever the volume.
    pub fn error_now(&self) -> f32 {
        self.error_of(&vec![0.0; self.frequencies.len()])
    }

    /// The same with the filters.
    pub fn error_predicted(&self) -> f32 {
        self.error_of(&self.response)
    }

    /// The same with another correction, at each of `frequencies`.
    pub fn error_of(&self, response: &[f32]) -> f32 {
        let errors: Vec<(f32, f32)> = self
            .frequencies
            .iter()
            .zip(&self.ideal)
            .zip(response)
            .filter_map(|((hertz, ideal), response)| Some((*hertz, (*ideal)? - response)))
            .collect();
        let inside = |(from, to): (f32, f32)| {
            let errors = errors.iter();
            errors.filter(move |error| (from..=to).contains(&error.0))
        };
        let level = mean(inside((LEVEL.0 as f32, LEVEL.1 as f32)).map(|e| f64::from(e.1)));
        let squares = inside(JUDGED).map(|error| (f64::from(error.1) - level).powi(2));
        mean(squares).sqrt() as f32
    }
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, count) = values.fold((0.0, 0u32), |(sum, count), v| (sum + v, count + 1));
    sum / f64::from(count.max(1))
}

/// Works out the filters that bring `measured` to `target`.
///
/// It takes a moment: not for the thread that draws. Setting `cancel` ends it
/// at once. After `limit` it gives up: a result cut short would depend on the
/// speed of the computer, and the same files must always give the same filters.
pub fn correct(
    measured: &Response,
    target: &Response,
    cancel: &AtomicBool,
    limit: Duration,
) -> Result<Correction, HeadphoneError> {
    let watch = Watch {
        cancel,
        begun: Instant::now(),
        limit,
    };
    watch.check()?;
    let grid = grid();
    let measured = levelled(measured.on(&grid), &grid);
    let target = levelled(target.on(&grid), &grid);
    let ideal: Vec<Option<f64>> = target
        .iter()
        .zip(&measured)
        .map(|(target, measured)| Some((*target)? - (*measured)?))
        .collect();
    let safe = safe(&ideal, &grid);
    let filters = Fit::new(&grid, &ideal, &safe, watch).run()?;

    let frequencies: Vec<f32> = grid.iter().map(|hertz| *hertz as f32).collect();
    let response = Curve::Points(filters.clone().into()).response(RATE, &frequencies);
    let narrow = |line: &[Option<f64>]| -> Vec<Option<f32>> {
        line.iter().map(|value| value.map(|v| v as f32)).collect()
    };
    let predicted = measured
        .iter()
        .zip(&response)
        .map(|(now, change)| now.map(|now| now as f32 + change))
        .collect();
    Ok(Correction {
        filters,
        measured: narrow(&measured),
        target: narrow(&target),
        ideal: narrow(&ideal),
        safe: safe.iter().map(|value| *value as f32).collect(),
        response,
        predicted,
        frequencies,
    })
}

struct Watch<'a> {
    cancel: &'a AtomicBool,
    begun: Instant,
    limit: Duration,
}

impl Watch<'_> {
    fn check(&self) -> Result<(), HeadphoneError> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(HeadphoneError::Cancelled)
        } else if self.begun.elapsed() >= self.limit {
            Err(HeadphoneError::TooSlow)
        } else {
            Ok(())
        }
    }
}

fn grid() -> Vec<f64> {
    let octaves = (GRID.1 / GRID.0).log2();
    let steps = (octaves * STEPS as f64).round();
    (0..=steps as usize)
        .map(|step| GRID.0 * (GRID.1 / GRID.0).powf(step as f64 / steps))
        .collect()
}

/// With its average between 300 and 3000 Hz at 0 dB.
fn levelled(line: Vec<Option<f64>>, grid: &[f64]) -> Vec<Option<f64>> {
    let middle = line.iter().zip(grid);
    let middle = middle.filter(|(_, hertz)| (LEVEL.0..=LEVEL.1).contains(hertz));
    let level = mean(middle.filter_map(|(value, _)| *value));
    let levelled = line.iter().map(|value| value.map(|value| value - level));
    levelled.collect()
}

/// The value at `hertz` of a table like [`WEIGHTS`].
fn looked_up(table: &[(f64, f64)], hertz: f64) -> f64 {
    let next = table.partition_point(|row| row.0 <= hertz);
    match (
        next.checked_sub(1).and_then(|at| table.get(at)),
        table.get(next),
    ) {
        (Some(from), Some(to)) => {
            from.1 + (to.1 - from.1) * (hertz / from.0).ln() / (to.0 / from.0).ln()
        }
        (Some(end), None) | (None, Some(end)) => end.1,
        (None, None) => 0.0,
    }
}

/// The part of the ideal correction that is good to ask for. Nothing where a
/// file says nothing.
fn safe(ideal: &[Option<f64>], grid: &[f64]) -> Vec<f64> {
    let known: Vec<(f64, f64)> = grid
        .iter()
        .zip(ideal)
        .filter_map(|(hertz, value)| Some((hertz.log2(), (*value)?)))
        .collect();
    let filled: Vec<(f64, f64)> = {
        // A raise narrower than the window doesn't survive the lowest of its
        // neighbours; the highest of what is left gives the rest back.
        let reach = (DIP_WIDTH * STEPS as f64 / 2.0).round() as usize;
        let around = |line: &[f64], at: usize, pick: fn(f64, f64) -> f64| {
            let to = (at + reach).min(line.len() - 1);
            line[at.saturating_sub(reach)..=to]
                .iter()
                .copied()
                .fold(line[at], pick)
        };
        let values: Vec<f64> = known.iter().map(|point| point.1).collect();
        let all = 0..values.len();
        let low: Vec<f64> = all
            .clone()
            .map(|at| around(&values, at, f64::min))
            .collect();
        let without = all.map(|at| around(&low, at, f64::max));
        known
            .iter()
            .zip(without)
            .map(|((x, value), without)| {
                let depth = value - without;
                let part = (depth - DIP_DEPTH.0) / (DIP_DEPTH.1 - DIP_DEPTH.0);
                (*x, value - depth * part.clamp(0.0, 1.0))
            })
            .collect()
    };
    let smooth = |hertz: f64| {
        // A bell as wide, at half its height, as the table says.
        let spread = looked_up(&SMOOTHING, hertz) / 2.355;
        let (sum, parts) = filled.iter().fold((0.0, 0.0), |(sum, parts), (x, value)| {
            let part = (-0.5 * ((x - hertz.log2()) / spread).powi(2)).exp();
            (sum + part * value, parts + part)
        });
        sum / parts
    };
    let asked = grid.iter().zip(ideal).map(|(hertz, ideal)| match ideal {
        Some(_) => smooth(*hertz).clamp(-CUT, BOOST),
        None => 0.0,
    });
    asked.collect()
}

/// One filter while it is being chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Try {
    kind: PointKind,
    /// Octaves above 1 Hz.
    place: f64,
    gain: f64,
    /// The logarithm of its Q.
    narrow: f64,
}

impl Try {
    fn shelf(kind: PointKind, hertz: f64) -> Self {
        Self {
            kind,
            place: hertz.log2(),
            gain: 0.0,
            narrow: SHELF_Q.ln(),
        }
    }

    fn point(&self) -> Point {
        Point {
            on: true,
            kind: self.kind,
            frequency: self.place.exp2() as f32,
            gain: self.gain as f32,
            q: self.narrow.exp() as f32,
        }
    }

    /// What its gain adds to the cost.
    fn cost(&self) -> f64 {
        GAIN_COST * self.gain.hypot(GAIN_BEND)
    }

    /// How many of its numbers can change: only the gain of a shelf.
    fn free(&self) -> usize {
        if self.kind == PointKind::Peak {
            3
        } else {
            1
        }
    }

    fn number(&mut self, which: usize) -> &mut f64 {
        match which {
            0 => &mut self.gain,
            1 => &mut self.place,
            _ => &mut self.narrow,
        }
    }
}

/// The filters, what each does on the grid and what they cost together.
#[derive(Clone)]
struct State {
    tries: Vec<Try>,
    lines: Vec<Vec<f64>>,
    cost: f64,
}

/// The search of the filters: all of them move together, each time by the step
/// that makes the error smallest (Levenberg-Marquardt).
struct Fit<'a> {
    frequencies: Vec<f32>,
    asked: &'a [f64],
    /// They add up to one.
    weights: Vec<f64>,
    /// Where a bell can be, in octaves above 1 Hz.
    places: (f64, f64),
    watch: Watch<'a>,
}

impl<'a> Fit<'a> {
    fn new(grid: &[f64], ideal: &[Option<f64>], asked: &'a [f64], watch: Watch<'a>) -> Self {
        let weights = grid.iter().zip(ideal).map(|(hertz, ideal)| match ideal {
            Some(_) => looked_up(&WEIGHTS, *hertz),
            None => OUTSIDE_WEIGHT,
        });
        let weights: Vec<f64> = weights.collect();
        let sum: f64 = weights.iter().sum();
        let known = || grid.iter().zip(ideal).filter(|(_, ideal)| ideal.is_some());
        let first = known().next().map_or(BELL_HERTZ.0, |known| *known.0);
        let last = known().next_back().map_or(BELL_HERTZ.1, |known| *known.0);
        Self {
            frequencies: grid.iter().map(|hertz| *hertz as f32).collect(),
            asked,
            weights: weights.iter().map(|weight| weight / sum).collect(),
            places: (
                first.max(BELL_HERTZ.0).log2(),
                last.min(BELL_HERTZ.1).log2(),
            ),
            watch,
        }
    }

    fn run(&self) -> Result<Vec<Point>, HeadphoneError> {
        let shelves = [
            Try::shelf(PointKind::LowShelf, LOW_SHELF),
            Try::shelf(PointKind::HighShelf, HIGH_SHELF),
        ];
        // Where the search ends depends on where it begins: once with the
        // bells spread evenly, once with each where most is missing.
        let mut even = shelves.to_vec();
        for bell in 0..BELLS {
            let part = (bell as f64 + 0.5) / BELLS as f64;
            even.push(self.bell(self.places.0 + part * (self.places.1 - self.places.0), 0.5));
        }
        let even = self.merged(self.settled(self.state(even))?)?;
        let mut grown = self.settled(self.state(shelves.to_vec()))?;
        // A few more times than there are bells: two can become one.
        for _ in 0..BELLS + BELLS / 2 {
            if grown.tries.len() == shelves.len() + BELLS {
                break;
            }
            let mut tries = grown.tries.clone();
            tries.push(self.missing(&grown));
            grown = self.merged(self.settled(self.state(tries))?)?;
        }
        let best = if grown.cost < even.cost { grown } else { even };
        self.rounded(self.pruned(best)?)
    }

    /// A bell that does a part of what is asked at its place.
    fn bell(&self, place: f64, part: f64) -> Try {
        let hertz = place.exp2() as f32;
        let at = self.frequencies.partition_point(|f| *f < hertz);
        let gain = self.asked.get(at).copied().unwrap_or(0.0) * part;
        Try {
            kind: PointKind::Peak,
            place,
            // At 0 dB it would make no difference where it is.
            gain: if gain.abs() < 0.1 { 0.1 } else { gain },
            narrow: 0.0,
        }
    }

    /// A new bell where the error, seen as wide as a bell, is the largest.
    fn missing(&self, state: &State) -> Try {
        let errors: Vec<f64> = (0..self.asked.len())
            .map(|at| self.asked[at] - sum(&state.lines, at))
            .collect();
        let reach = STEPS / 6;
        let mut best = (0.0, self.bell(self.places.0, 0.0));
        for (at, hertz) in self.frequencies.iter().enumerate() {
            let place = f64::from(*hertz).log2();
            if place < self.places.0 || place > self.places.1 {
                continue;
            }
            let to = (at + reach).min(errors.len() - 1);
            let gain = mean(errors[at.saturating_sub(reach)..=to].iter().copied());
            let size = gain.abs() * self.weights[at].sqrt();
            if size > best.0 {
                let bell = Try {
                    place,
                    gain: gain.clamp(-MOST_GAIN, MOST_GAIN),
                    narrow: std::f64::consts::LN_2,
                    ..self.bell(place, 0.0)
                };
                best = (size, bell);
            }
        }
        best.1
    }

    fn line(&self, one: &Try) -> Vec<f64> {
        let line = Curve::Points([one.point()].into()).response(RATE, &self.frequencies);
        line.into_iter().map(f64::from).collect()
    }

    fn state(&self, tries: Vec<Try>) -> State {
        let lines: Vec<Vec<f64>> = tries.iter().map(|one| self.line(one)).collect();
        let squares = (0..self.asked.len())
            .map(|at| self.weights[at] * (self.asked[at] - sum(&lines, at)).powi(2));
        let error: f64 = squares.sum();
        State {
            cost: error + tries.iter().map(Try::cost).sum::<f64>(),
            tries,
            lines,
        }
    }

    /// Between which values each number of a filter has to stay.
    fn bounds(&self, which: usize) -> (f64, f64) {
        match which {
            0 => (-MOST_GAIN, MOST_GAIN),
            1 => self.places,
            _ => (BELL_Q.0.ln(), BELL_Q.1.ln()),
        }
    }

    /// Moves every filter until nothing gets better.
    fn settled(&self, mut state: State) -> Result<State, HeadphoneError> {
        let mut caution = 1e-2;
        for _ in 0..MOST_ROUNDS {
            self.watch.check()?;
            let (mut matrix, mut pull, free) = self.slopes(&state);
            // At an end and pushed further out, a number stays where it is.
            for (row, (filter, which)) in free.iter().enumerate() {
                let value = *state.tries[*filter].clone().number(*which);
                let (least, most) = self.bounds(*which);
                if (value <= least && pull[row] < 0.0) || (value >= most && pull[row] > 0.0) {
                    for other in 0..free.len() {
                        matrix[row][other] = 0.0;
                        matrix[other][row] = 0.0;
                    }
                    matrix[row][row] = 1.0;
                    pull[row] = 0.0;
                }
            }
            let mut better = None;
            while caution < 1e8 {
                let mut eased = matrix.clone();
                for (at, row) in eased.iter_mut().enumerate() {
                    row[at] += caution * (row[at] + 1e-6);
                }
                let mut tries = state.tries.clone();
                if let Some(steps) = solved(eased, pull.clone()) {
                    for ((filter, which), step) in free.iter().zip(steps) {
                        let (least, most) = self.bounds(*which);
                        let value = tries[*filter].number(*which);
                        // Far from here the slopes mean nothing.
                        *value = (*value + step.clamp(-3.0, 3.0)).clamp(least, most);
                    }
                    let next = self.state(tries);
                    if next.cost < state.cost {
                        caution = (caution * 0.2).max(1e-9);
                        better = Some(next);
                        break;
                    }
                }
                caution *= 5.0;
            }
            let Some(next) = better else { break };
            let gained = state.cost - next.cost;
            state = next;
            if gained < 1e-6 * (state.cost + 1e-6) {
                break;
            }
        }
        Ok(state)
    }

    /// How the cost changes with each number that can move: the matrix and the
    /// right side of the step, and the filter and number of each row.
    #[allow(clippy::type_complexity)]
    fn slopes(&self, state: &State) -> (Vec<Vec<f64>>, Vec<f64>, Vec<(usize, usize)>) {
        let mut free = Vec::new();
        let mut lines = Vec::new();
        for (filter, one) in state.tries.iter().enumerate() {
            for which in 0..one.free() {
                let step = 1e-2;
                let (mut less, mut more) = (*one, *one);
                *less.number(which) -= step;
                *more.number(which) += step;
                let (less, more) = (self.line(&less), self.line(&more));
                let slope = less.iter().zip(&more).map(|(a, b)| (b - a) / (2.0 * step));
                lines.push(slope.collect::<Vec<f64>>());
                free.push((filter, which));
            }
        }
        let errors: Vec<f64> = (0..self.asked.len())
            .map(|at| self.weights[at] * (self.asked[at] - sum(&state.lines, at)))
            .collect();
        let count = free.len();
        let mut matrix = vec![vec![0.0; count]; count];
        let mut pull = vec![0.0; count];
        for row in 0..count {
            pull[row] = lines[row].iter().zip(&errors).map(|(a, b)| a * b).sum();
            for column in 0..=row {
                let both = lines[row].iter().zip(&lines[column]);
                let value = both.zip(&self.weights).map(|((a, b), w)| a * b * w).sum();
                matrix[row][column] = value;
                matrix[column][row] = value;
            }
            let (filter, which) = free[row];
            if which == 0 {
                let gain = state.tries[filter].gain;
                // Half of the slope, like that of the squares.
                let slope = GAIN_COST / 2.0 / gain.hypot(GAIN_BEND);
                matrix[row][row] += slope;
                pull[row] -= slope * gain;
            }
        }
        (matrix, pull, free)
    }

    /// The error alone, in dB.
    fn error(&self, state: &State) -> f64 {
        let gains: f64 = state.tries.iter().map(Try::cost).sum();
        (state.cost - gains).max(0.0).sqrt()
    }

    /// Brings together the bells that ended up in the same place.
    fn merged(&self, mut state: State) -> Result<State, HeadphoneError> {
        while let Some((one, other)) = twins(&state.tries) {
            let mut tries = state.tries.clone();
            let gone = tries.remove(other);
            tries[one].gain = (tries[one].gain + gone.gain).clamp(-MOST_GAIN, MOST_GAIN);
            state = self.settled(self.state(tries))?;
        }
        Ok(state)
    }

    /// Takes away the filters that do almost nothing, one by one, while the
    /// others take their place.
    fn pruned(&self, mut state: State) -> Result<State, HeadphoneError> {
        let full = self.error(&state);
        'again: loop {
            let effect = |line: &Vec<f64>| -> f64 {
                let parts = line.iter().zip(&self.weights);
                parts.map(|(value, weight)| weight * value * value).sum()
            };
            let effects: Vec<f64> = state.lines.iter().map(effect).collect();
            let mut order: Vec<usize> = (0..effects.len()).collect();
            order.sort_by(|a, b| effects[*a].total_cmp(&effects[*b]));
            for filter in order {
                let mut tries = state.tries.clone();
                tries.remove(filter);
                let without = self.merged(self.settled(self.state(tries))?)?;
                if self.error(&without) <= full + WORTH {
                    state = without;
                    continue 'again;
                }
            }
            return Ok(state);
        }
    }

    /// As they are shown and written in a file, so that nothing changes later,
    /// from the lowest frequency.
    fn rounded(&self, state: State) -> Result<Vec<Point>, HeadphoneError> {
        self.watch.check()?;
        let mut points: Vec<Point> = state
            .tries
            .iter()
            .map(|one| {
                let point = one.point();
                Point {
                    frequency: point.frequency.round(),
                    gain: (point.gain * 10.0).round() / 10.0,
                    q: (point.q * 100.0).round() / 100.0,
                    ..point
                }
            })
            .filter(|point| point.gain != 0.0)
            .collect();
        points.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
        Ok(points)
    }
}

/// Two bells that do the same thing at the same place, the first two there are.
fn twins(tries: &[Try]) -> Option<(usize, usize)> {
    let alike = |a: &Try, b: &Try| {
        a.kind == PointKind::Peak
            && b.kind == PointKind::Peak
            && a.gain * b.gain > 0.0
            && (a.gain + b.gain).abs() <= MOST_GAIN
            && (a.place - b.place).abs() < SAME_PLACE
            && (a.narrow - b.narrow).abs() < SAME_WIDTH
    };
    (0..tries.len()).find_map(|one| {
        let other = (one + 1..tries.len()).find(|other| alike(&tries[one], &tries[*other]))?;
        Some((one, other))
    })
}

fn sum(lines: &[Vec<f64>], at: usize) -> f64 {
    lines.iter().map(|line| line[at]).sum()
}

/// The solution of a system of equations whose matrix is symmetric and has
/// only positive values (Cholesky), or `None`.
fn solved(mut matrix: Vec<Vec<f64>>, mut side: Vec<f64>) -> Option<Vec<f64>> {
    let count = side.len();
    for row in 0..count {
        for column in 0..=row {
            let done: f64 = (0..column)
                .map(|at| matrix[row][at] * matrix[column][at])
                .sum();
            let left = matrix[row][column] - done;
            matrix[row][column] = if row != column {
                left / matrix[column][column]
            } else if left > 0.0 {
                left.sqrt()
            } else {
                return None;
            };
        }
    }
    for row in 0..count {
        let done: f64 = (0..row).map(|at| matrix[row][at] * side[at]).sum();
        side[row] = (side[row] - done) / matrix[row][row];
    }
    for row in (0..count).rev() {
        let done: f64 = (row + 1..count).map(|at| matrix[at][row] * side[at]).sum();
        side[row] = (side[row] - done) / matrix[row][row];
    }
    side.iter().all(|value| value.is_finite()).then_some(side)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tone::{Rules, Tone, Voice};
    use am_core::{ChannelLayout, Codec, SampleKind, SourceQuality};

    /// Twelve points an octave, from `from` to `to` Hz.
    fn drawn(from: f64, to: f64, level: impl Fn(f64) -> f64) -> Response {
        let steps = ((to / from).log2() * 12.0).ceil();
        let hertz = (0..=steps as usize).map(|i| from * (to / from).powf(i as f64 / steps));
        Response::new(hertz.map(|hertz| (hertz, level(hertz)))).expect("response")
    }

    fn flat() -> Response {
        drawn(20.0, 20_000.0, |_| 0.0)
    }

    fn corrected(measured: &Response) -> Correction {
        correct(measured, &flat(), &AtomicBool::new(false), LIMIT).expect("correction")
    }

    /// A rise or a dip so many octaves wide at half its height.
    fn bump(hertz: f64, at: f64, height: f64, width: f64) -> f64 {
        height * (-0.5 * ((hertz / at).log2() * 2.355 / width).powi(2)).exp()
    }

    /// The value at the step of the grid nearest to `hertz`.
    fn near(correction: &Correction, line: &[f32], hertz: f32) -> f32 {
        let at = correction.frequencies.partition_point(|f| *f < hertz);
        line[at]
    }

    /// The text of a file with a line for each of thirty frequencies.
    fn text(line: impl Fn(f64, f64) -> String) -> String {
        let points = (0..30).map(|i| (20.0 * 2f64.powf(f64::from(i) / 3.0), f64::from(i) / 4.0));
        let lines = points.map(|(hertz, level)| line(hertz, level));
        lines.collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn every_way_to_write_the_columns_is_read() {
        let usual = text(|f, d| format!("{f:.2},{d:.2}"));
        let wanted = Response::read(usual.as_bytes()).expect("usual");
        assert_eq!(wanted.points.len(), 30);
        let comma = |text: String| text.replace('.', ",");
        let files = [
            format!("\u{feff}frequency,raw\r\n{}", usual.replace('\n', "\r\n")),
            format!("# 20 Hz to 20 kHz\n// by me, twice\n\nFrequency (Hz), SPL (dB)\n{usual}"),
            text(|f, d| format!("{f:.2}, {d:.2}  # comment, 3")),
            text(|f, d| format!("{f:.2};{d:.2}")),
            comma(text(|f, d| format!("{f:.2};{d:.2}"))),
            comma(text(|f, d| format!("{f:.2}\t{d:.2}"))),
            comma(text(|f, d| format!("  {f:.2}   {d:.2}"))),
            comma(text(|f, d| format!("{f:.2} {d:.2}"))),
            text(|f, d| format!("{f:.2} {d:.2}")),
            // Room EQ Wizard, and a program that quotes.
            format!(
                "* Measurement 3 of 5\n* Freq(Hz) SPL(dB) Phase(degrees)\n{}",
                text(|f, d| format!("{f:.2} {d:.2} -12.5"))
            ),
            text(|f, d| format!("\"{f:.2}\",\"{d:.2}\"").replace('.', ",")),
            // Other columns, in another order.
            format!(
                "phase,raw,frequency\n{}",
                text(|f, d| format!("9,{d:.2},{f:.2}"))
            ),
            // From the highest frequency, all twice, with values that mean nothing.
            format!(
                "{}\n{usual}\n0,5\n-20,5\n30,NaN\n40,inf\n50,\nabc,3\n60,1e9",
                usual.lines().rev().collect::<Vec<_>>().join("\n")
            ),
        ];
        for file in files {
            assert_eq!(
                Response::read(file.as_bytes()).as_ref(),
                Ok(&wanted),
                "{file}"
            );
        }
        let wide = usual.replace(',', "\t");
        let wide = "\u{feff}".encode_utf16().chain(wide.encode_utf16());
        let wide: Vec<u8> = wide.flat_map(u16::to_le_bytes).collect();
        assert_eq!(Response::read(&wide), Ok(wanted));
    }

    #[test]
    fn files_that_say_too_little_are_refused() {
        assert_eq!(Response::read(b""), Err(HeadphoneError::TooFew(0)));
        assert_eq!(Response::read(b"ciao"), Err(HeadphoneError::TooFew(0)));
        let few = b"20,1\n100,2\n1000,0\n1000,0\n9000,3\n";
        assert_eq!(Response::read(few), Err(HeadphoneError::TooFew(4)));
        let only = |from: f64, to: f64| {
            let all = (0..400).map(|i| (10.0 * 1.02f64.powi(i), 0.0));
            Response::new(all.filter(|point| !(from..to).contains(&point.0)))
        };
        assert!(only(0.0, 1.0).is_ok());
        assert!(matches!(
            only(0.0, 120.0),
            Err(HeadphoneError::TooShort(..))
        ));
        assert!(matches!(
            only(7_000.0, 1e9),
            Err(HeadphoneError::TooShort(..))
        ));
        assert!(matches!(
            only(500.0, 2_000.0),
            Err(HeadphoneError::Hole(..))
        ));
    }

    #[test]
    fn duplicates_become_their_average() {
        let mut points: Vec<(f64, f64)> = (0..30)
            .map(|i| (20.0 * 2f64.powf(f64::from(i) / 3.0), 1.0))
            .collect();
        points.push((points[9].0, 4.0));
        points.push((points[9].0, -2.0));
        points.push((points[10].0, 2.0));
        let response = Response::new(points.clone()).expect("response");
        assert_eq!(response.points.len(), 30);
        assert_eq!(response.points[9].1, 1.0);
        assert_eq!(response.points[10].1, 1.5);
        points.reverse();
        assert_eq!(Response::new(points), Ok(response));
    }

    /// Whatever a file holds, the answer is a correction or an error.
    #[test]
    fn nothing_makes_it_panic() {
        let mut seed = 7u64;
        let mut random = |most: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % most
        };
        let pieces = [
            "20", ",", ";", "\t", " ", "\n", "\n", "-", ".", "1e308", "5", "nan", "#", "\"", "Hz",
            "db", "\u{e9}", "9000",
        ];
        for _ in 0..3_000 {
            let file: String = (0..random(60))
                .map(|_| pieces[random(pieces.len())])
                .collect();
            let _ = Response::read(file.as_bytes());
            let bytes: Vec<u8> = (0..random(60)).map(|_| random(256) as u8).collect();
            let _ = Response::read(&bytes);
        }
        for most in [1_999, 60, 3] {
            let all = (0..200).map(|i| (1e-3 * 1.2f64.powi(i), random(most) as f64 - 999.0));
            let wild = Response::new(all.collect::<Vec<_>>()).expect("response");
            let correction = corrected(&wild);
            assert!(correction.response.iter().all(|value| value.is_finite()));
            let limits = -CUT as f32..=BOOST as f32;
            assert!(correction.safe.iter().all(|value| limits.contains(value)));
            for filter in &correction.filters {
                assert_eq!(*filter, filter.sane());
                assert!(filter.gain.abs() <= MOST_GAIN as f32, "{filter:?}");
            }
        }
    }

    #[test]
    fn a_narrow_deep_dip_is_not_filled() {
        let dip = drawn(20.0, 20_000.0, |f| bump(f, 2_500.0, -15.0, 0.12));
        let correction = corrected(&dip);
        assert!(near(&correction, &correction.ideal_or_zero(), 2_500.0) > 6.0);
        let most = correction.response.iter().copied().fold(0.0, f32::max);
        assert!(most < 1.0, "{most}");
        // A wide one is filled: all that is missing, once the levels are even.
        let wide = drawn(20.0, 20_000.0, |f| bump(f, 2_500.0, -5.0, 1.0));
        let correction = corrected(&wide);
        let missing = near(&correction, &correction.ideal_or_zero(), 2_500.0);
        assert!(missing > 3.0, "{missing}");
        assert!((near(&correction, &correction.response, 2_500.0) - missing).abs() < 0.5);
        // A narrow peak is lowered: that takes nothing from the sound.
        let peak = drawn(20.0, 20_000.0, |f| bump(f, 2_500.0, 8.0, 0.3));
        let correction = corrected(&peak);
        assert!(near(&correction, &correction.response, 2_500.0) < -4.0);
    }

    impl Correction {
        fn ideal_or_zero(&self) -> Vec<f32> {
            self.ideal
                .iter()
                .map(|value| value.unwrap_or(0.0))
                .collect()
        }
    }

    #[test]
    fn nothing_to_correct_needs_no_filter() {
        let correction = corrected(&drawn(20.0, 20_000.0, |_| 73.0));
        assert_eq!(correction.filters, []);
        assert_eq!(correction.preamp(false), 0.0);
        assert!(correction.error_predicted() < 1e-3);
    }

    #[test]
    fn nothing_is_corrected_where_the_file_is_silent() {
        let short = drawn(95.0, 8_500.0, |f| {
            bump(f, 400.0, 6.0, 1.5) - bump(f, 6_000.0, 4.0, 1.0)
        });
        let correction = corrected(&short);
        assert!(correction.error_predicted() < 0.5);
        for (at, hertz) in correction.frequencies.iter().enumerate() {
            let covered = (95.0..=8_500.0).contains(hertz);
            assert_eq!(correction.ideal[at].is_some(), covered, "{hertz}");
            assert_eq!(correction.predicted[at].is_some(), covered, "{hertz}");
            if !covered {
                assert_eq!(correction.safe[at], 0.0);
            }
            if !(60.0..=14_000.0).contains(hertz) {
                let change = correction.response[at];
                assert!(change.abs() < 0.7, "{hertz}: {change}");
            }
        }
    }

    #[test]
    fn the_smoothing_is_much_wider_in_the_treble() {
        // Too shallow to be dips that are left alone.
        let waves = |f: f64| 1.2 * (std::f64::consts::TAU * 2.0 * f.log2()).sin();
        let correction = corrected(&drawn(20.0, 20_000.0, waves));
        let most = |from: f32, to: f32| {
            let asked = correction.frequencies.iter().zip(&correction.safe);
            let asked = asked.filter(|(hertz, _)| (from..to).contains(*hertz));
            asked.map(|(_, value)| value.abs()).fold(0.0, f32::max)
        };
        assert!(most(1_000.0, 5_000.0) > 0.6);
        assert!(most(9_000.0, 15_000.0) < 0.15);
    }

    #[test]
    fn it_can_be_stopped() {
        let odd = drawn(20.0, 20_000.0, |f| bump(f, 400.0, 6.0, 1.5));
        let stopped = correct(&odd, &flat(), &AtomicBool::new(true), LIMIT);
        assert_eq!(stopped, Err(HeadphoneError::Cancelled));
        for limit in [Duration::ZERO, Duration::from_micros(200)] {
            let late = correct(&odd, &flat(), &AtomicBool::new(false), limit);
            assert_eq!(late, Err(HeadphoneError::TooSlow));
        }
    }

    /// With and without `preamp_fit` the song comes out as loud, and nothing
    /// goes beyond the most there can be.
    #[test]
    fn the_preamp_is_never_counted_twice() {
        let correction = corrected(&drawn(20.0, 20_000.0, |f| bump(f, 1_000.0, -5.0, 1.5)));
        let loudest = |fit: bool| {
            let tone = Tone {
                equalizer: Some(correction.curve()),
                preamp: correction.preamp(fit),
                fit,
                ..Tone::default()
            };
            let wave = (0..48_000).flat_map(|i| {
                let turn = std::f32::consts::TAU * 1_000.0 * i as f32 / 48_000.0;
                turn.sin().to_le_bytes()
            });
            let wave: Vec<u8> = wave.collect();
            let mut out = vec![0; wave.len()];
            let quality =
                SourceQuality::new(Codec::Alac, SampleKind::F32, 48_000, ChannelLayout::Mono);
            let length = wave.len();
            Voice::new(Rules::default(), None).apply(wave, length, &mut out, &quality, &tone);
            let values = out[length / 2..].chunks_exact(4);
            let values = values.map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs());
            values.fold(0.0, f32::max)
        };
        let (with, without) = (loudest(true), loudest(false));
        assert!((with - without).abs() < 1e-4, "{with} {without}");
        assert!((0.97..1.001).contains(&with), "{with}");
    }
}
