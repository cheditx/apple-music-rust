//! Finds the voice of the singer in a passage of a song, on the processor of
//! this computer: nothing is sent anywhere.
//!
//! The network is an MDX-Net vocals model, run by `rten`. It reads the spectrum of the song and writes
//! that of the voice; the spectra are made and taken apart here.

mod kept;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use am_audio::Separator;
use kept::Kept;
use rten::{Model, RunOptions, ThreadPool};
use rten_tensor::prelude::*;
use rten_tensor::NdTensor;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Samples between two transforms.
const HOP: usize = 1024;
/// What a model was taught with, and how it is given the song.
#[derive(Clone, Copy)]
struct Shape {
    /// Points of one transform.
    window: usize,
    /// Frequencies the network reads, from the lowest.
    bins: usize,
    /// The network gives the voice a little quieter than it is; the same
    /// figures as in Ultimate Vocal Remover.
    gain: f32,
    /// Transforms in one passage. A longer passage takes more memory.
    times: usize,
    /// Quarters of a passage between one and the next.
    quarters: usize,
}

impl Shape {
    /// Samples of one passage.
    fn frames(self) -> usize {
        HOP * (self.times - 1)
    }
}

/// The small one: `kuielab_a_vocals`, which hears up to about 14.7 kHz.
const SMALL: Shape = Shape {
    window: 6144,
    bins: 2048,
    gain: 1.035,
    times: 128,
    quarters: 2,
};
/// The stronger one: `Kim_Vocal_2`, which hears up to about 17.6 kHz. It needs
/// more memory and processor, so its passages are short and overlap less.
const STRONG: Shape = Shape {
    window: 7680,
    bins: 3072,
    gain: 1.009,
    times: 64,
    quarters: 3,
};

/// Time without a passage after which the network leaves the memory. While a
/// song plays with the voice turned down, one comes about every second.
const IDLE: Duration = Duration::from_secs(2);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the model could not be loaded: {0}")]
    Load(String),
}

/// What takes memory: there only while passages are coming.
struct Loaded {
    model: Model,
    pool: Arc<ThreadPool>,
}

impl Loaded {
    fn read(path: &Path) -> Result<Self, Error> {
        Ok(Self {
            model: Model::load_file(path).map_err(|e| Error::Load(e.to_string()))?,
            pool: Arc::new(ThreadPool::with_num_threads(threads())),
        })
    }
}

/// The network, ready to hear.
pub struct Network {
    path: PathBuf,
    /// Also keeps to one passage at a time: two would take twice the memory.
    loaded: Kept<Loaded>,
    shape: Shape,
    window: Vec<f32>,
    forward: Arc<dyn Fft<f32>>,
    backward: Arc<dyn Fft<f32>>,
}

/// Threads given to the network: half of the computer is left to the rest.
fn threads() -> usize {
    let there = std::thread::available_parallelism().map_or(4, usize::from);
    (there / 2).clamp(1, 4)
}

impl Network {
    pub fn load(path: &Path) -> Result<Self, Error> {
        let loaded = Loaded::read(path)?;
        let mut planner = FftPlanner::new();
        let bins = loaded
            .model
            .input_shape(0)
            .and_then(|shape| shape.get(2).map(|bins| format!("{bins:?}")));
        let shape = match bins {
            Some(bins) if bins.contains("3072") => STRONG,
            _ => SMALL,
        };
        Ok(Self {
            path: path.to_owned(),
            loaded: Kept::new(loaded, IDLE),
            shape,
            // Periodic Hann, as the network was taught.
            window: (0..shape.window)
                .map(|i| {
                    let turn = i as f32 / shape.window as f32;
                    0.5 - 0.5 * (std::f32::consts::TAU * turn).cos()
                })
                .collect(),
            forward: planner.plan_fft_forward(shape.window),
            backward: planner.plan_fft_inverse(shape.window),
        })
    }

    /// The spectrum of one channel into planes `plane` (real) and `plane + 1`
    /// (imaginary) of `spectra`.
    fn analyse(&self, samples: &[f32], spectra: &mut [f32], plane: usize) {
        let Shape {
            window,
            bins,
            times,
            ..
        } = self.shape;
        let half = window / 2;
        // Mirrored at both ends, for the first and last transforms to be whole.
        let at = |i: isize| {
            let last = samples.len() as isize - 1;
            let i = i.abs();
            samples[if i > last { 2 * last - i } else { i } as usize]
        };
        let mut buffer = vec![Complex::default(); window];
        let mut scratch = vec![Complex::default(); self.forward.get_inplace_scratch_len()];
        for time in 0..times {
            let start = (time * HOP) as isize - half as isize;
            for (i, slot) in buffer.iter_mut().enumerate() {
                *slot = Complex::new(at(start + i as isize) * self.window[i], 0.0);
            }
            self.forward.process_with_scratch(&mut buffer, &mut scratch);
            for (bin, value) in buffer.iter().take(bins).enumerate() {
                spectra[(plane * bins + bin) * times + time] = value.re;
                spectra[((plane + 1) * bins + bin) * times + time] = value.im;
            }
        }
    }

    /// One channel back from its spectrum.
    fn synthesise(&self, spectra: &[f32], plane: usize) -> Vec<f32> {
        let Shape {
            window,
            bins,
            times,
            ..
        } = self.shape;
        let half = window / 2;
        let frames = self.shape.frames();
        let length = frames + window;
        let mut samples = vec![0.0f32; length];
        let mut weights = vec![0.0f32; length];
        let mut buffer = vec![Complex::default(); window];
        let mut scratch = vec![Complex::default(); self.backward.get_inplace_scratch_len()];
        for time in 0..times {
            buffer.fill(Complex::default());
            for bin in 0..bins {
                let value = Complex::new(
                    spectra[(plane * bins + bin) * times + time],
                    spectra[((plane + 1) * bins + bin) * times + time],
                );
                buffer[bin] = value;
                if bin > 0 {
                    buffer[window - bin] = value.conj();
                }
            }
            self.backward
                .process_with_scratch(&mut buffer, &mut scratch);
            let start = time * HOP;
            for (i, value) in buffer.iter().enumerate() {
                samples[start + i] += value.re / window as f32 * self.window[i];
                weights[start + i] += self.window[i] * self.window[i];
            }
        }
        (half..half + frames)
            .map(|i| samples[i] / weights[i].max(1e-8))
            .collect()
    }
}

impl Separator for Network {
    fn frames(&self) -> usize {
        self.shape.frames()
    }

    fn hop(&self) -> usize {
        self.shape.frames() * self.shape.quarters / 4
    }

    fn margin(&self) -> usize {
        self.shape.window / 2
    }

    fn rest(&self) {
        self.loaded.rest();
    }

    fn voice(&self, song: &[f32]) -> Result<Vec<f32>, String> {
        let (frames, times) = (self.shape.frames(), self.shape.times);
        if song.len() != frames * 2 {
            return Err(format!("a passage of {} samples", song.len()));
        }
        // Nothing sings in silence.
        if song.iter().all(|sample| sample.abs() < 1e-5) {
            return Ok(vec![0.0; frames * 2]);
        }
        let bins = self.shape.bins;
        let load = || Loaded::read(&self.path).map_err(|e| e.to_string());
        let output = self.loaded.with(load, |loaded| {
            let mut spectra = vec![0.0f32; 4 * bins * times];
            for channel in 0..2 {
                let samples: Vec<f32> = song.iter().skip(channel).step_by(2).copied().collect();
                self.analyse(&samples, &mut spectra, channel * 2);
            }
            let input = NdTensor::from_data([1, 4, bins, times], spectra);
            let mut options = RunOptions::default();
            options.thread_pool = Some(loaded.pool.clone());
            loaded
                .model
                .run_one(input.view().into(), Some(options))
                .map_err(|e| e.to_string())
        })??;
        let output: NdTensor<f32, 4> = output.try_into().map_err(|_| "not a spectrum")?;
        if output.shape() != [1, 4, bins, times] {
            return Err(format!("a spectrum of {:?}", output.shape()));
        }
        let output = output.to_vec();
        let mut voice = vec![0.0; frames * 2];
        for channel in 0..2 {
            let samples = self.synthesise(&output, channel * 2);
            for (frame, sample) in voice.chunks_exact_mut(2).zip(samples) {
                frame[channel] = sample * self.shape.gain;
            }
        }
        Ok(voice)
    }
}
