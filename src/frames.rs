//! Frames per second of the program in front. Windows itself reports every frame that a program shows, so nothing has
//! to be put into the game. It tells that only to members of its group "Performance Log Users", and administrators.

use std::{
    collections::VecDeque,
    mem::{size_of, take},
    sync::Mutex,
    thread,
};

use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Diagnostics::Etw::*,
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
    core::{GUID, PCWSTR, PWSTR, w},
};

const NAME: PCWSTR = w!("hardware-monitor");
/// Windows' graphics kernel, "Microsoft-Windows-DxgKrnl"
const GRAPHICS: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);
const PRESENT: u64 = 0x8000000;
/// Sent once for every frame, no matter whether by Direct3D, OpenGL or Vulkan
const PRESENT_INFO: u16 = 184;
/// Counts `FlushTimer` in ms. The `windows` crate does not have it.
const EVENT_TRACE_USE_MS_FLUSH_TIMER: u32 = 0x10;

/// The process and the time, in 100 ns, of each frame since the last `read`
static SHOWN: Mutex<Vec<(u32, i64)>> = Mutex::new(Vec::new());

/// Listens for frames until it is dropped.
pub struct Frames {
    session: CONTROLTRACE_HANDLE,
    pace: Pace,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rate {
    /// The average since the previous call
    pub fps: f32,
    /// The average of the slowest hundredth of the frames in the last 30 seconds, as soon as there are 100
    pub low: Option<f32>,
}

/// How fast a program shows its frames. All times are in 100 ns.
#[derive(Default)]
struct Pace {
    process: u32,
    newest: Option<i64>,
    /// How long each frame of the last 30 seconds took, and the sum of that
    durations: VecDeque<i64>,
    total: i64,
}

const SECOND: i64 = 10_000_000;

#[repr(C)]
#[derive(Default)]
struct Properties {
    session: EVENT_TRACE_PROPERTIES,
    name: [u16; 32], // filled in by Windows
}

fn properties() -> Properties {
    let mut all = Properties::default();
    all.session.Wnode.BufferSize = size_of::<Properties>() as u32;
    all.session.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    all.session.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING | EVENT_TRACE_USE_MS_FLUSH_TIMER;
    all.session.BufferSize = 16; // KB
    all.session.FlushTimer = 500; // twice in each second, so that every `read` finds new ones
    all.session.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    all
}

impl Frames {
    pub fn open() -> Option<Self> {
        unsafe {
            // Windows keeps the session of a program that got killed.
            let _ = ControlTraceW(CONTROLTRACE_HANDLE::default(), NAME, &mut properties().session, EVENT_TRACE_CONTROL_STOP);
            let mut session = CONTROLTRACE_HANDLE::default();
            if StartTraceW(&mut session, NAME, &mut properties().session) != ERROR_SUCCESS {
                return None;
            }
            let frames = Self { session, pace: Pace::default() };

            let only = EVENT_FILTER_EVENT_ID { FilterIn: 1, Count: 1, Events: [PRESENT_INFO], ..Default::default() };
            let mut filter = EVENT_FILTER_DESCRIPTOR { Ptr: &raw const only as u64, Size: size_of_val(&only) as u32, Type: EVENT_FILTER_TYPE_EVENT_ID };
            let parameters = ENABLE_TRACE_PARAMETERS {
                Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
                EnableFilterDesc: &mut filter,
                FilterDescCount: 1,
                ..Default::default()
            };
            let enable = EVENT_CONTROL_CODE_ENABLE_PROVIDER.0 as u32;
            if EnableTraceEx2(session, &GRAPHICS, enable, TRACE_LEVEL_INFORMATION as u8, PRESENT, 0, 0, Some(&parameters)) != ERROR_SUCCESS {
                return None;
            }

            let mut source = EVENT_TRACE_LOGFILEW { LoggerName: PWSTR(NAME.0.cast_mut()), ..Default::default() };
            source.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            source.Anonymous2.EventRecordCallback = Some(on_frame);
            let trace = OpenTraceW(&mut source);
            thread::spawn(move || {
                let _ = ProcessTrace(&[trace], None, None); // until the session stops
                let _ = CloseTrace(trace);
            });
            Some(frames)
        }
    }

    pub fn read(&mut self) -> Option<Rate> {
        let mut front = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut front)) };
        let shown = take(&mut *SHOWN.lock().unwrap());
        let times: Vec<i64> = shown.into_iter().filter(|frame| frame.0 == front).map(|frame| frame.1).collect();
        self.pace.add(front, times)
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        let _ = unsafe { ControlTraceW(self.session, None, &mut properties().session, EVENT_TRACE_CONTROL_STOP) };
    }
}

unsafe extern "system" fn on_frame(event: *mut EVENT_RECORD) {
    let header = unsafe { &(*event).EventHeader };
    if header.ProviderId == GRAPHICS {
        SHOWN.lock().unwrap().push((header.ProcessId, header.TimeStamp));
    }
}

impl Pace {
    /// Counts from the newest frame of the previous call to the newest one now. Frames arrive in batches, so the time
    /// between the calls themselves would not do.
    fn add(&mut self, process: u32, mut times: Vec<i64>) -> Option<Rate> {
        if process != self.process {
            *self = Self { process, ..Default::default() };
        }
        times.sort_unstable(); // each processor reports its own
        let steps: Vec<i64> = self.newest.into_iter().chain(times.iter().copied()).collect();
        self.newest = times.last().copied();
        let fresh = steps.windows(2).map(|pair| (pair[1] - pair[0]).max(0));
        let (frames, time) = fresh.clone().fold((0, 0), |(frames, time), step| (frames + 1, time + step));
        self.durations.extend(fresh);
        self.total += time;
        while self.total > 30 * SECOND {
            self.total -= self.durations.pop_front().unwrap_or(self.total);
        }
        (time > 0).then(|| Rate { fps: per_second(frames, time), low: self.low() })
    }

    fn low(&self) -> Option<f32> {
        let slowest = self.durations.len() / 100;
        if slowest == 0 {
            return None;
        }
        let mut sorted: Vec<i64> = self.durations.iter().copied().collect();
        sorted.select_nth_unstable_by(slowest - 1, |a, b| b.cmp(a));
        Some(per_second(slowest, sorted[..slowest].iter().sum()))
    }
}

fn per_second(frames: usize, time: i64) -> f32 {
    frames as f32 * SECOND as f32 / time as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fps(pace: &mut Pace, process: u32, times: &[i64]) -> Option<f32> {
        pace.add(process, times.to_vec()).map(|rate| rate.fps)
    }

    #[test]
    fn counts_from_the_newest_frame_of_the_previous_batch() {
        let mut pace = Pace::default();
        assert_eq!(fps(&mut pace, 7, &[0, SECOND / 50, SECOND / 100]), Some(100.0)); // three frames, two steps
        assert_eq!(fps(&mut pace, 7, &[SECOND * 3 / 100, SECOND / 25]), Some(100.0));
        assert_eq!(fps(&mut pace, 7, &[SECOND + SECOND / 25]), Some(1.0));
    }

    #[test]
    fn another_program_starts_anew() {
        let mut pace = Pace::default();
        pace.add(7, (0..200).map(|frame| frame * SECOND / 100).collect());
        let rate = pace.add(8, vec![5 * SECOND, 5 * SECOND + SECOND / 50]);
        assert_eq!(rate, Some(Rate { fps: 50.0, low: None }));
    }

    #[test]
    fn a_program_without_frames_has_no_rate() {
        let mut pace = Pace::default();
        assert_eq!(fps(&mut pace, 7, &[0]), None);
        assert_eq!(fps(&mut pace, 7, &[]), None);
        assert_eq!(fps(&mut pace, 7, &[9 * SECOND]), None, "a single frame after a break says nothing");
    }

    #[test]
    fn the_low_tells_about_the_slowest_hundredth_of_30_seconds() {
        let mut pace = Pace::default();
        // 100 frames a second, but the last one of every hundred takes 100 ms.
        let mut time = 0;
        let mut second = |pace: &mut Pace, slow: i64| {
            let times = (0..100).map(|frame| {
                time += if frame == 99 { slow } else { SECOND / 100 };
                time
            });
            pace.add(7, times.collect()).unwrap()
        };
        assert_eq!(second(&mut pace, SECOND / 10).low, None, "99 steps so far");
        assert_eq!(second(&mut pace, SECOND / 10).low, Some(10.0));
        for _ in 0..31 {
            second(&mut pace, SECOND / 100);
        }
        assert_eq!(second(&mut pace, SECOND / 100).low, Some(100.0), "the slow ones are too long ago");
        assert!(pace.total <= 30 * SECOND && pace.durations.len() <= 3000);
    }
}
