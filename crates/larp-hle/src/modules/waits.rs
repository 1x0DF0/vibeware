//! The title's `Sleep`, passed to the host with the call's place in the
//! title noted for the frame's waits (`larp_gpu::framewaits`): its
//! polls sleep where its render thread ends a frame and where one of its
//! pools has run out, and only the place tells those apart.
#![allow(non_snake_case)]

use crate::{HleModule, hle_export, runtime};

/// `Sleep(ms)`: the return address is the place, and it is on the stack
/// only here, before any frame of ours.
#[unsafe(naked)]
extern "system" fn Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from)
}

/// `Sleep(ms)` called from `caller`.
extern "system" fn sleep_from(ms: u32, caller: usize) {
    // An offset past the image's end is a caller above the title, and
    // reads as one.
    let place = runtime::main_image().and_then(|base| caller.checked_sub(base)).unwrap_or(0);
    // Only real 1-2 ms sleeps mark a pacing thread: a Sleep(0) poller must not
    // be raised into Pro Audio, where it would spin over the thread it waits on.
    if (1..=2).contains(&ms) {
        pacer();
    }
    // SAFETY: plain wait.
    larp_gpu::framewaits::title_sleep(place, ms, || unsafe { windows_sys::Win32::System::Threading::Sleep(ms) });
}

thread_local! {
    /// This thread's sleeps of 2 ms or less so far, and its processor time
    /// and the clock at the 100th.
    static SHORT: std::cell::Cell<(u32, u64, Option<std::time::Instant>)> =
        const { std::cell::Cell::new((0, 0, None)) };
}

/// The threads [`pacer`] has put in the sound class.
static PACERS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The most threads [`pacer`] puts in the sound class.
const MOST_PACERS: u32 = 3;

/// The title paces its sound with threads that sleep 1 and 2 ms over and
/// over and signal the mixer between: clocks, not workers. Left at normal
/// priority beside a dozen of its own at the highest, on a PC whose cores
/// are all busy their signal came 9 to 25 ms late about once a frame, and
/// the sound broke up with it (LarpCity c2e107838). A thread that has slept
/// 2 ms or less 600 times and worked under 30 % of the time between its
/// 100th and 600th such sleep is taken for one of them: up to three go in
/// Windows' class for sound threads (`LARP_SOUND_THREADS=0`: none).
fn pacer() {
    let (n, cpu, at) = SHORT.get();
    if n > 600 {
        return;
    }
    let n = n + 1;
    if n == 100 {
        SHORT.set((n, thread_cpu(), Some(std::time::Instant::now())));
        return;
    }
    SHORT.set((n, cpu, at));
    if n != 600 || !super::audio::sound_threads() {
        return;
    }
    let Some(at) = at else { return };
    let wall = (at.elapsed().as_nanos() / 100) as u64;
    let busy = busy_percent(thread_cpu().saturating_sub(cpu), wall);
    let class = busy < 30
        && PACERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < MOST_PACERS
        && super::audio::sound_class();
    // SAFETY: the current thread's id.
    let thread = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    tracing::info!(
        thread,
        busy_percent = busy,
        class,
        "a thread of the title sleeps 1 and 2 ms over and over (sound class if `class`, LARP_SOUND_THREADS)"
    );
}

/// Processor time `cpu` over clock time `wall` (both in 100 ns), in percent.
fn busy_percent(cpu: u64, wall: u64) -> u64 {
    cpu.saturating_mul(100) / wall.max(1)
}

/// The calling thread's processor time, in 100 ns.
fn thread_cpu() -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut made, mut ended, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the current thread's pseudo-handle and outputs of the right kind.
    unsafe { GetThreadTimes(GetCurrentThread(), &mut made, &mut ended, &mut kernel, &mut user) };
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    ticks(kernel) + ticks(user)
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "waits",
        dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-synch-*"],
        exports: vec![hle_export!(Sleep)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_percent_of_a_clock_thread() {
        assert_eq!(busy_percent(0, 0), 0);
        assert_eq!(busy_percent(29, 100), 29);
        assert_eq!(busy_percent(100, 100), 100);
        assert_eq!(busy_percent(u64::MAX, 1), u64::MAX);
    }

    #[test]
    fn thread_cpu_counts_work() {
        let before = thread_cpu();
        let mut x = 0u64;
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_millis(50) {
            x = std::hint::black_box(x.wrapping_add(1));
        }
        assert!(thread_cpu() > before);
    }
}
