# Third-party and derived code

## hiro — parts of `crates/am-auth`

- Upstream: <https://github.com/WorldObservationLog/hiro>
- License: **AGPL-3.0-only**; the full text is in `crates/am-auth/LICENSE-hiro`.
- What was taken: the Apple device protocol code that this project ports to Rust,
  including ADI/Anisette state and Windows device parameters, the SAP setup handshake,
  Store/GrandSlam authentication, and the ADI provisioning tables, hardware-digest
  adjustment/mixer and provisioning sessions. The port keeps the reference constants
  and packet layouts.
- What was changed: Rust types and error handling, our own HTTP/plist layer, the
  `identity.json`/profile layout and the first-run provisioning flow. The provisioning
  vectors in `testdata/adi_provisioning_vector.json` were generated from the reference
  implementation and are used as a parity check.
- What this means: these modules remain under AGPL-3.0-only. The MIT OR Apache-2.0
  grant of the project applies to original code, not to the hiro-derived portions. A
  binary or source distribution that combines the hiro-derived modules with the rest
  of the project must comply with AGPL-3.0.

## kotone — `crates/am-fps`

- Upstream: <https://pypi.org/project/kotone/>
- License: MIT (full text in `crates/am-fps/LICENSE-kotone`)
- What was taken: the FairPlay Streaming SPC v2 / CKC / `cbcs` algorithms, ported to
  Rust and split into the modules listed in `crates/am-fps/src/lib.rs`.

## Kim_Vocal_2 — the model of Sing

- Author: Kimberley Jensen. An MDX-Net model (architecture by KUIELab), published with
  the models of [Ultimate Vocal Remover](https://github.com/Anjok07/ultimatevocalremovergui).
- Terms: no licence file; on 2026-10-02 the author answered another developer that `Kim_Vocal_2.onnx` may be
  used "in any way you like, including for commercial use"
  ([comment](https://github.com/KimberleyJensen/kmdx-net_music-source-separation/issues/3#issuecomment-5959739555)).
- It isn't part of the source or of the downloads: the app fetches it from
  <https://huggingface.co/seanghay/uvr_models> the first time Sing is turned on, and
  checks its SHA-256.

## OpenH264 — animated covers outside Windows

- Upstream: <https://github.com/cisco/openh264>, compiled in through the `openh264` crate
- License: BSD-2-Clause, Copyright (c) 2013, Cisco Systems. All rights reserved. The
  text is in <https://github.com/cisco/openh264/blob/master/LICENSE>.

## AutoEq — measurements used by the tests of `crates/am-audio`

- Upstream: <https://github.com/jaakkopasanen/AutoEq>, commit `7ae0f56d53074872b028649617a22bbb4232feb7`
- License: MIT, Copyright (c) 2018-2022 Jaakko Pasanen; the full text is in
  `crates/am-audio/tests/assets/headphone/LICENSE-AutoEq`.
- What was taken: the files in that folder. They are two measurements (Oriveti OD200 by
  Jaytiss, Sennheiser HD 600 by oratory1990), two Harman targets, and the results of AutoEq
  for the same two headphones, with the target it used for the first.
- They are used only by the tests and aren't part of the program. No code was copied.

## AutoEq — the list of headphones and the targets of `crates/am-headphones`

- Upstream: <https://github.com/jaakkopasanen/AutoEq>, commit `7ae0f56d53074872b028649617a22bbb4232feb7`
- License: MIT, Copyright (c) 2018-2022 Jaakko Pasanen; the full text is in
  `crates/am-headphones/LICENSE-AutoEq`.
- What was taken: the names of the headphones that were measured, with who measured them, and
  four targets: Harman in-ear 2019 and Harman over-ear 2018, each with and without bass.
  `scripts/headphone-list.py` makes these files. No code was copied.
- The measurements aren't part of the source or of the downloads: the app fetches one from
  AutoEq when its headphones are chosen.
- The measurements are the work of Auriculares Argentina, Bakkwatan, DHRME, Fahryst, Filk,
  freeryder05, Harpo, Hi End Portable, HypetheSonics, Jaytiss, Kazi, kr0mka, Kuulokenurkka,
  oratory1990, Regan Cipher, RikudouGoku, Super Review, Ted's Squig Hoard and ToneDeafMonk.

## References (no code copied)

| Project | License | Used for |
|---|---|---|
| AppleMusicDecrypt | AGPL-3.0 | architecture, manifest grammar, protocol details |
| pyatv | MIT | AirPlay pairing and streaming protocol |
| Sidra | Blue Oak 1.0.0 | UX and desktop behaviour |
| Temari | MIT | early FairPlay analysis (now historical) |
| wrapper | AGPL-3.0 | early FairPlay context investigation (now historical) |

The licence text of AppleMusicDecrypt is kept in `docs/APPLEMUSICDECRYPT-LICENSE.txt`
for reference even though no source was copied.
