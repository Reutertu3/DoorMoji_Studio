//! End-to-end test against the DoorMoji simulator (the firmware code on the computer). It runs only when
//! DOORMOJI_SIM gives the address:
//!
//!   sim/build/doormoji-sim --shot /tmp/shot.ppm &      (in the DoorMoji firmware project)
//!   DOORMOJI_SIM=127.0.0.1:7777 cargo test --test simulator -- --nocapture

use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant};

use doormojistudio::link::{Conn, Shared};
use doormojistudio::sequence::{Sequence, Step, Transition};
use doormojistudio::{emotes, media, proto};

fn wait(shared: &Shared, f: impl Fn(&doormojistudio::link::State) -> bool) {
    let start = Instant::now();
    while !f(&shared.state()) {
        assert!(start.elapsed() < Duration::from_secs(15), "timeout");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn send(shared: &Arc<Shared>, name: &str, data: Vec<u8>) {
    assert!(shared.begin_send(&data));
    shared.tcp_send(data);
    wait(shared, |s| s.sending.is_none());
    let message = shared.state().message.clone();
    println!("{name}: {message:?}");
    assert_eq!(message.map(|m| m.0), Some(true), "{name}");
}

/// A message in more than one frame: each frame goes after the RESULT OK of the frame before.
fn send_frames(shared: &Arc<Shared>, name: &str, frames: Vec<Vec<u8>>) {
    let count = frames.len();
    shared.tcp_send(shared.begin_frames(frames).expect("idle link"));
    let mut sent = 1;
    let start = Instant::now();
    while shared.state().sending.is_some() {
        assert!(start.elapsed() < Duration::from_secs(30), "timeout");
        if let Some(next) = shared.take_outbox() {
            shared.tcp_send(next);
            sent += 1;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let message = shared.state().message.clone();
    println!("{name}: {sent} of {count} frames, {message:?}");
    assert_eq!(message.map(|m| m.0), Some(true), "{name}");
    assert_eq!(sent, count, "{name}");
}

#[test]
fn simulator_shows_all_kinds() {
    let Ok(addr) = std::env::var("DOORMOJI_SIM") else {
        eprintln!("DOORMOJI_SIM is not set: test skipped");
        return;
    };
    let shared = Arc::new(Shared::default());
    shared.tcp_connect(addr);
    wait(&shared, |s| s.conn == Conn::Ready);

    send(&shared, "brightness", proto::brightness(255));
    send(&shared, "pin", proto::pin("2580").expect("valid PIN"));
    let text = proto::Text {
        text: "Bitte nicht stören",
        fg: [255, 214, 10],
        bg: [16, 16, 12],
        size: 96,
        scroll: false,
    };
    send(&shared, "text", proto::text(&text));
    send(&shared, "emote", proto::image(&emotes::EMOTES[0].image()).unwrap());

    // An animated GIF: 12 frames of a moving bar, 320 x 192.
    let mut gif = Vec::new();
    {
        let mut enc = image::codecs::gif::GifEncoder::new(Cursor::new(&mut gif));
        for i in 0..12u32 {
            let img = image::RgbaImage::from_fn(320, 192, |x, _| {
                if (x / 20) % 12 == i {
                    image::Rgba([242, 156, 114, 255])
                } else {
                    image::Rgba([27, 27, 37, 255])
                }
            });
            let delay = image::Delay::from_numer_denom_ms(80, 1);
            enc.encode_frame(image::Frame::from_parts(img, 0, 0, delay)).unwrap();
        }
    }
    let loaded = media::load(&gif, media::Fit::Fit, [0, 0, 0]).unwrap();
    assert_eq!(loaded.image.frames.len(), 12);
    send(&shared, "gif", loaded.message);

    // A corrupted frame: the display answers with a CRC error and stays usable.
    let mut bad = proto::text(&text);
    let n = bad.len();
    bad[n - 1] ^= 0xFF;
    assert!(shared.begin_send(&bad));
    shared.tcp_send(bad);
    wait(&shared, |s| s.sending.is_none());
    assert_eq!(shared.state().message.clone().map(|m| m.0), Some(false));
    send(&shared, "text after error", proto::text(&text));

    // Effects above a text and above an image.
    let fx = proto::effect(&[(1, 4), (4, 6)], &proto::text(&text)).unwrap();
    send(&shared, "effect over text", fx.clone());
    let im = proto::image(&emotes::EMOTES[1].image()).unwrap();
    send(
        &shared,
        "effect over image",
        proto::effect(&[(2, 6), (3, 5)], &im).unwrap(),
    );

    // A sequence of three screens with transitions; then a text stops it.
    let step = |frame: Vec<u8>, transition| {
        let (kind, payload) = proto::unframe(&frame).map(|(k, p)| (k, p.to_vec())).unwrap();
        Step {
            kind,
            payload,
            hold_ms: 1500,
            transition,
            transition_ms: 400,
        }
    };
    let seq = Sequence {
        name: "End-to-end".into(),
        random: false,
        steps: vec![
            step(proto::text(&text), Transition::Cut),
            step(proto::image(&emotes::EMOTES[1].image()).unwrap(), Transition::FlipClock),
            step(fx, Transition::Fade),
            step(
                proto::text(&proto::Text {
                    text: "Back soon",
                    ..text
                }),
                Transition::Dissolve,
            ),
        ],
    };
    send_frames(&shared, "sequence", seq.frames());
    assert_eq!(
        shared.state().message.clone().unwrap().1,
        "The DoorMoji plays the sequence."
    );
    std::thread::sleep(Duration::from_millis(2500));
    send(&shared, "text stops the sequence", proto::text(&text));

    // A new name, and a quick status with an emote and snow; then back to the built-in one.
    send(&shared, "rename", proto::rename("Front door").unwrap());
    let emote = proto::image(&emotes::EMOTES[2].image()).unwrap();
    let snow = proto::effect(&[(1, 6)], &emote).unwrap();
    let (kind, payload) = proto::unframe(&snow).unwrap();
    send(
        &shared,
        "quick status",
        proto::preset(4, "Lunch 🍕", kind, payload).unwrap(),
    );
    send(
        &shared,
        "quick status back to built-in",
        proto::preset_reset(4).unwrap(),
    );
    send(&shared, "colours", proto::calib([90, 100, 100, 100, 80, 100]).unwrap());
    send(
        &shared,
        "colours back to neutral",
        proto::calib(proto::CALIB_NEUTRAL).unwrap(),
    );
    // The display refuses a bad name.
    let bad = proto::frame(proto::RENAME, b" door");
    assert!(shared.begin_send(&bad));
    shared.tcp_send(bad);
    wait(&shared, |s| s.sending.is_none());
    assert_eq!(shared.state().message.clone().map(|m| m.0), Some(false));
    // The display refuses colours out of their limits.
    let bad = proto::frame(proto::CALIB, &[100, 200, 100, 100, 100, 100]);
    assert!(shared.begin_send(&bad));
    shared.tcp_send(bad);
    wait(&shared, |s| s.sending.is_none());
    assert_eq!(shared.state().message.clone().map(|m| m.0), Some(false));
}
