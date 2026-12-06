//! The audio thread must not allocate (SPEC 4): count allocations made while
//! messages travel through the rtrb ring and the synthesizer renders, as the
//! cpal callback does.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use bitfrost_audio::synth::{Synth, SynthConfig};
use bitfrost_audio::{Hit, Msg, RING, Sound};

struct Counting;

thread_local! {
    /// Armed on the thread that plays the audio callback only: the test
    /// harness's own threads may allocate meanwhile (that made the test
    /// flaky when the counter was global).
    static ARMED: Cell<bool> = const { Cell::new(false) };
}

fn armed() -> bool {
    ARMED.try_with(Cell::get).unwrap_or(false)
}
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if armed() {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: forwarding to the system allocator with the same layout.
        unsafe { System.alloc(l) }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: `p` was allocated by `System.alloc` with layout `l`.
        unsafe { System.dealloc(p, l) }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if armed() {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: as above.
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn audio_path_does_not_allocate() {
    let (mut prod, mut cons) = rtrb::RingBuffer::<Msg>::new(RING);
    let mut synth = Synth::new(SynthConfig::default());
    let mut buf = [0.0f32; 1024];
    let t = std::time::Instant::now();
    ARMED.with(|a| a.set(true));
    for block in 0..2_000u32 {
        for k in 0..40u32 {
            let sound = Sound::ALL[((block + k) % Sound::ALL.len() as u32) as usize];
            let _ = prod.push(Msg::Hit(Hit {
                sound,
                key: block * 31 + k,
                pan: if k % 2 == 0 { -0.7 } else { 0.7 },
                gain: 0.8,
            }));
        }
        let _ = prod.push(Msg::Level {
            total_mbps: (block % 400) as f32,
            plain_mbps: (block % 50) as f32 * 0.1,
            dominant: ((block / 300) % 5) as u8,
            second: ((block / 200) % 6) as u8,
            phase: ((block / 100) % 4) as u8,
        });
        if block % 500 == 0 {
            let _ = prod.push(Msg::Scheme(
                bitfrost_audio::Scheme::ALL[(block / 500) as usize % 4],
            ));
        }
        let _ = prod.push(Msg::Drone {
            slot: (block % 3) as u8,
            key: block,
            level: (block % 7) as f32 / 7.0,
        });
        if block == 1_000 {
            let _ = prod.push(Msg::Mute(true));
        }
        if block == 1_200 {
            let _ = prod.push(Msg::Mute(false));
            let _ = prod.push(Msg::Volume(0.9));
        }
        while let Ok(m) = cons.pop() {
            synth.handle(m);
        }
        synth.render(&mut buf);
    }
    ARMED.with(|a| a.set(false));
    let n = ALLOCS.load(Ordering::SeqCst);
    let secs = 2_000.0 * 512.0 / 48_000.0;
    eprintln!(
        "{secs:.1} s of audio with up to {} voices rendered in {:.2} s",
        synth.stats.max_active,
        t.elapsed().as_secs_f64()
    );
    assert_eq!(n, 0, "the audio path allocated {n} times");
    assert!(synth.stats.max_active > 12);
}
