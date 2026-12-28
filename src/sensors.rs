use std::{
    ffi::{OsString, c_void},
    fs::File,
    mem::{replace, size_of, size_of_val, transmute_copy},
    os::windows::{ffi::OsStringExt, io::AsRawHandle},
    ptr::null_mut,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

use windows::{
    Wdk::{
        Graphics::Direct3D::*,
        System::SystemInformation::{NtQuerySystemInformation, SystemProcessorPerformanceInformation},
    },
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW,
        },
        Foundation::{FreeLibrary, HANDLE, HMODULE, LUID},
        System::{
            IO::DeviceIoControl,
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            Performance::{
                PERF_COUNTER_DATA, PERF_COUNTER_HEADER, PERF_COUNTER_IDENTIFIER, PERF_DATA_HEADER, PERF_SINGLE_COUNTER, PerfAddCounters,
                PerfCloseQueryHandle, PerfOpenQueryHandle, PerfQueryCounterData,
            },
            Power::{GUID_DEVICE_ENERGY_METER, IOCTL_EMI_GET_MEASUREMENT, IOCTL_EMI_GET_METADATA},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
            WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION,
        },
    },
    core::{GUID, PCSTR, PCWSTR, s, w},
};

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Part {
    pub usage: Option<f32>,
    pub temp: Option<f32>,
    pub watts: Option<f32>,
}

/// GiB
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Memory {
    pub used: f32,
    pub total: f32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Reading {
    pub cpu: Part,
    pub gpu: Part,
    pub igpu: Part,
    pub vram: Option<Memory>,
    pub ram: Option<Memory>,
    pub more: Option<More>,
}

/// What only the overlay shows. Clocks are in MHz.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct More {
    pub cpu_clock: Option<f32>,
    /// Of the busiest logical processor
    pub core_usage: Option<f32>,
    pub gpu_clock: Option<f32>,
    /// How busy the way to the memory is
    pub vram_usage: Option<f32>,
    pub vram_clock: Option<f32>,
    pub igpu_clock: Option<f32>,
    /// The part of the memory that belongs to the iGPU alone
    pub igpu_vram: Option<Memory>,
    /// What programs have asked for, in memory and in the page file
    pub commit: Option<Memory>,
}

#[derive(Default)]
pub struct Sensors {
    core_times: Vec<(u64, u64)>,
    clock: Option<Clock>,
    thermometer: Option<Counter>,
    nvidia: Option<Nvidia>,
    amd: Option<Amd>,
    igpu_memory: Option<IgpuMemory>,
    /// (whole chip, sum of the CPU cores) in watts
    power: Option<Slow<(f32, f32)>>,
}

impl Sensors {
    /// CPU usage and the CPU and iGPU watts are averages since the previous call, so the first one only starts them.
    pub fn read(&mut self) -> Reading {
        let before = replace(&mut self.core_times, core_times());
        let cpu_usage = busy_percent(sum(&before), sum(&self.core_times));
        let cores = before.into_iter().zip(&self.core_times);
        let core_usage = cores.map(|(before, &after)| busy_percent(before, after)).reduce(f32::max);
        let cpu_clock = self.clock.as_mut().and_then(Clock::read);
        if cpu_clock.is_none() {
            self.clock = Clock::open(); // tells the clock from its second read on
        }

        let amd = read_or_reopen(&mut self.amd, Amd::open, Amd::read);
        let igpu_usage = amd.and_then(|a| a.igpu_usage);
        let power = self.power.get_or_insert_with(|| {
            let mut energy = None;
            Slow::new(move || {
                let power = energy.as_mut().and_then(Energy::read);
                if power.is_none() {
                    energy = Energy::open(); // tells the power from its second sample on
                }
                power
            })
        });
        let power = power.read();
        let nvidia = read_or_reopen(&mut self.nvidia, Nvidia::open, Nvidia::read);
        let memory = memory();

        Reading {
            cpu: Part {
                usage: Some(cpu_usage),
                temp: read_or_reopen(&mut self.thermometer, Counter::thermometer, Counter::read).map(|kelvin| kelvin as f32 / 10.0 - 273.15),
                watts: power.map(|(chip, _)| chip), // with the iGPU, like the "package power" of other programs
            },
            gpu: nvidia.map(|n| n.gpu).unwrap_or_default(),
            igpu: Part {
                usage: igpu_usage,
                temp: amd.and_then(|a| a.igpu_temp),
                watts: power.zip(igpu_usage).map(|((chip, cores), usage)| igpu_watts(chip, cores, usage)),
            },
            vram: nvidia.and_then(|n| n.vram),
            ram: memory.map(|m| m.0),
            more: Some(More {
                cpu_clock,
                core_usage,
                gpu_clock: nvidia.and_then(|n| n.clock),
                vram_usage: nvidia.and_then(|n| n.vram_usage),
                vram_clock: nvidia.and_then(|n| n.vram_clock),
                igpu_clock: amd.and_then(|a| a.igpu_clock),
                igpu_vram: read_or_reopen(&mut self.igpu_memory, IgpuMemory::open, IgpuMemory::read),
                commit: memory.map(|m| m.1),
            }),
        }
    }
}

/// A source that now and then takes a second to answer, as the energy meters do. It is read in a thread of its own, and
/// meanwhile its last answer has to do, so that the other numbers go on.
struct Slow<T> {
    requests: Sender<()>,
    answers: Receiver<Option<T>>,
    last: Option<T>,
    waiting: bool,
}

impl<T: Copy + Send + 'static> Slow<T> {
    fn new(mut read: impl FnMut() -> Option<T> + Send + 'static) -> Self {
        let (requests, requested) = channel();
        let (answer, answers) = channel();
        thread::spawn(move || requested.into_iter().try_for_each(|()| answer.send(read())));
        Self { requests, answers, last: None, waiting: false }
    }

    fn read(&mut self) -> Option<T> {
        if !self.waiting {
            let _ = self.requests.send(());
        }
        let answer = self.answers.recv_timeout(Duration::from_millis(20));
        self.waiting = answer.is_err();
        self.last = answer.unwrap_or(self.last);
        self.last
    }
}

/// Opens the source when needed and drops it when a read fails, so it comes back after a driver update.
fn read_or_reopen<S, R>(source: &mut Option<S>, open: fn() -> Option<S>, read: fn(&S) -> Option<R>) -> Option<R> {
    if source.is_none() {
        *source = open();
    }
    let reading = source.as_ref().and_then(read);
    if reading.is_none() {
        *source = None;
    }
    reading
}

fn gib(bytes: u64) -> f32 {
    bytes as f32 / (1u64 << 30) as f32
}

/// (idle, total) since boot for each logical processor
fn core_times() -> Vec<(u64, u64)> {
    let mut cores = [SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION::default(); 64];
    let mut written = 0;
    let _ = unsafe { NtQuerySystemInformation(SystemProcessorPerformanceInformation, cores.as_mut_ptr().cast(), size_of_val(&cores) as u32, &mut written) };
    let cores = &cores[..written as usize / size_of_val(&cores[0])];
    cores.iter().map(|core| (core.IdleTime as u64, (core.KernelTime + core.UserTime) as u64)).collect() // kernel time includes idle time
}

fn sum(cores: &[(u64, u64)]) -> (u64, u64) {
    cores.iter().fold((0, 0), |sum, core| (sum.0 + core.0, sum.1 + core.1))
}

fn busy_percent(before: (u64, u64), after: (u64, u64)) -> f32 {
    let (idle, total) = (after.0 - before.0, after.1 - before.1);
    100.0 * total.saturating_sub(idle) as f32 / total.max(1) as f32
}

/// (in use, asked for)
fn memory() -> Option<(Memory, Memory)> {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    let used = |total: u64, free: u64| Memory { used: gib(total.saturating_sub(free)), total: gib(total) };
    Some((used(status.ullTotalPhys, status.ullAvailPhys), used(status.ullTotalPageFile, status.ullAvailPageFile)))
}

/// The chip has no meter for its iGPU, only for itself and for each core. What the cores leave also feeds the rest of
/// the chip, so the iGPU gets the part it is busy for. That is within 3 W of the real value.
fn igpu_watts(chip: f32, cores: f32, igpu_usage: f32) -> f32 {
    (chip - cores).max(0.0) * igpu_usage / 100.0
}

/// Average power between two samples of (energy in pWh, time in 100 ns)
fn watts(before: (u64, u64), after: (u64, u64)) -> f32 {
    ((after.0 - before.0) as f64 / (after.1 - before.1).max(1) as f64 * 0.036) as f32
}

/// One of Windows' performance counters
struct Counter(HANDLE);

/// Asks for one counter of one instance.
#[repr(C)]
struct Question {
    counter: PERF_COUNTER_IDENTIFIER,
    instance: [u16; 12], // its name, filled up to a multiple of 8 bytes
}

#[repr(C)]
#[derive(Default)]
struct Answer {
    header: PERF_DATA_HEADER,
    counter: PERF_COUNTER_HEADER,
    data: PERF_COUNTER_DATA,
    value: [u32; 2], // some have only the first half
}

impl Counter {
    fn open(set: u128, id: u32, instance: &str) -> Option<Self> {
        let mut question = Question {
            counter: PERF_COUNTER_IDENTIFIER {
                CounterSetGuid: GUID::from_u128(set),
                Size: size_of::<Question>() as u32,
                CounterId: id,
                InstanceId: u32::MAX, // the name is enough
                ..Default::default()
            },
            instance: [0; 12],
        };
        for (place, letter) in question.instance.iter_mut().zip(instance.encode_utf16()) {
            *place = letter;
        }
        let mut query = HANDLE::default();
        unsafe {
            if PerfOpenQueryHandle(None, &mut query) != 0 {
                return None;
            }
            let counter = Self(query);
            PerfAddCounters(query, (&raw mut question).cast(), question.counter.Size);
            (question.counter.Status == 0).then_some(counter)
        }
    }

    /// Windows' sensor for the CPU temperature, in 0.1 K. It goes along with what other programs show as Tctl/Tdie,
    /// while the one of AMD's library jumps and is about 9 °C lower.
    fn thermometer() -> Option<Self> {
        // "High Precision Temperature" in "Thermal Zone Information"
        Self::open(0x52bc5412_dac2_449c_8bc2_96443888fe6b, 3, r"\_TZ.TZ01")
    }

    fn read(&self) -> Option<u64> {
        let (mut answer, mut written) = (Answer::default(), 0);
        unsafe { PerfQueryCounterData(self.0, Some((&raw mut answer).cast()), size_of_val(&answer) as u32, &mut written) };
        let [low, high] = answer.value.map(u64::from);
        let value = if answer.data.dwDataSize > 4 { high << 32 | low } else { low };
        (answer.counter.dwType == PERF_SINGLE_COUNTER).then_some(value)
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        unsafe { PerfCloseQueryHandle(self.0) };
    }
}

/// The clock of the CPU as the Task Manager shows it, from two counters: how much one grows for each step of the other
struct Clock {
    counters: [Counter; 2],
    last: [u64; 2],
}

impl Clock {
    fn open() -> Option<Self> {
        // "Actual Frequency" in "Processor Information", and what Windows divides it by
        let open = |id| Counter::open(0xb4fc721a_0378_476f_89ba_a5a79f810b36, id, "_Total");
        let counters = [open(33)?, open(34)?];
        let last = [counters[0].read()?, counters[1].read()?];
        Some(Self { counters, last })
    }

    /// The average in MHz since the previous call
    fn read(&mut self) -> Option<f32> {
        let now = [self.counters[0].read()?, self.counters[1].read()?];
        let last = replace(&mut self.last, now);
        let steps = now[1].checked_sub(last[1]).filter(|&steps| steps > 0)?;
        Some(now[0].checked_sub(last[0])? as f32 / steps as f32)
    }
}

/// Windows' energy meters: a device for each CPU core, one of which also meters the whole chip
struct Energy {
    devices: Vec<File>,
    channels: Vec<String>,
    last: Vec<(u64, u64)>, // a sample for each channel, see `watts`
}

impl Energy {
    fn open() -> Option<Self> {
        let (mut devices, mut channels) = (Vec::new(), Vec::new());
        for path in energy_meters() {
            let device = File::open(path).ok()?;
            let names = channel_names(&device).unwrap_or_default(); // AMD's meter for the socket refuses, and is not needed
            if names.iter().any(|name| name.ends_with("_CORE")) {
                devices.push(device);
                channels.extend(names);
            }
        }
        let last = sample(&devices)?;
        Some(Self { devices, channels, last })
    }

    /// (whole chip, sum of the CPU cores) in watts since the previous call
    fn read(&mut self) -> Option<(f32, f32)> {
        let last = replace(&mut self.last, sample(&self.devices)?);
        let (mut chip, mut cores) = (None, 0.0);
        for (name, (&before, &after)) in self.channels.iter().zip(last.iter().zip(&self.last)) {
            if name.ends_with("_PKG") {
                chip = Some(watts(before, after));
            } else if name.ends_with("_CORE") {
                cores += watts(before, after);
            }
        }
        Some((chip?, cores))
    }
}

fn energy_meters() -> Vec<OsString> {
    let mut length = 0;
    let mut paths;
    unsafe {
        CM_Get_Device_Interface_List_SizeW(&mut length, &GUID_DEVICE_ENERGY_METER, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
        paths = vec![0; length as usize];
        CM_Get_Device_Interface_ListW(&GUID_DEVICE_ENERGY_METER, None, &mut paths, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
    }
    paths.split(|&c| c == 0).filter(|path| !path.is_empty()).map(OsString::from_wide).collect()
}

/// Reads the names out of an EMI_METADATA_V2: after 34 words of header, each channel has its unit (2 words), the
/// length of its name in bytes, and the name.
fn channel_names(device: &File) -> Option<Vec<String>> {
    let mut words = [0u16; 512];
    control(device, IOCTL_EMI_GET_METADATA, &mut words)?;
    let mut at = 34;
    let names = (0..words[33]).map(|_| {
        let name = &words[at + 3..][..words[at + 2] as usize / 2];
        at += 3 + name.len();
        String::from_utf16_lossy(name).trim_end_matches('\0').to_owned()
    });
    Some(names.collect())
}

fn sample(devices: &[File]) -> Option<Vec<(u64, u64)>> {
    let mut all = Vec::new();
    for device in devices {
        let mut channels = [[0u64; 2]; 16];
        let bytes = control(device, IOCTL_EMI_GET_MEASUREMENT, &mut channels)?;
        all.extend(channels[..bytes / 16].iter().map(|&[energy, time]| (energy, time)));
    }
    Some(all)
}

/// Asks a device for data and returns how many bytes it wrote.
fn control<T>(device: &File, code: u32, output: &mut [T]) -> Option<usize> {
    let (handle, size) = (HANDLE(device.as_raw_handle()), size_of_val(output) as u32);
    let mut written = 0;
    unsafe { DeviceIoControl(handle, code, None, 0, Some(output.as_mut_ptr().cast()), size, Some(&mut written), None) }.ok()?;
    Some(written as usize)
}

/// A driver's library. Dropping it unloads it: after a driver update the next `load` has to find the new one.
struct Library(HMODULE);

impl Library {
    fn load(name: PCWSTR) -> Option<Self> {
        unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok().map(Self)
    }

    /// `F` must be the type of that function.
    unsafe fn find<F>(&self, name: PCSTR) -> Option<F> {
        unsafe { GetProcAddress(self.0, name).map(|function| transmute_copy(&function)) }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

/// NVIDIA's management library (NVML), which `nvidia-smi` reads from as well
struct Nvidia {
    library: Library,
    gpu: *mut c_void,
    usage: unsafe extern "system" fn(*mut c_void, *mut [u32; 2]) -> i32, // of the GPU and of its memory bus
    temp: unsafe extern "system" fn(*mut c_void, i32, *mut u32) -> i32,
    power: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32, // in mW
    memory: unsafe extern "system" fn(*mut c_void, *mut NvmlMemory) -> i32,
    clock: unsafe extern "system" fn(*mut c_void, i32, *mut u32) -> i32, // in MHz
}

#[derive(Clone, Copy)]
struct NvidiaReading {
    gpu: Part,
    clock: Option<f32>,
    vram: Option<Memory>,
    vram_usage: Option<f32>,
    vram_clock: Option<f32>,
}

#[repr(C)]
#[derive(Default)]
struct NvmlMemory {
    version: u32,
    total: u64,
    reserved: u64,
    free: u64,
    used: u64,
}

impl Nvidia {
    fn open() -> Option<Self> {
        unsafe {
            let library = Library::load(w!("nvml.dll"))?;
            let init: unsafe extern "system" fn() -> i32 = library.find(s!("nvmlInit_v2"))?;
            let get_gpu: unsafe extern "system" fn(u32, *mut *mut c_void) -> i32 = library.find(s!("nvmlDeviceGetHandleByIndex_v2"))?;
            let mut nvidia = Self {
                gpu: null_mut(),
                usage: library.find(s!("nvmlDeviceGetUtilizationRates"))?,
                temp: library.find(s!("nvmlDeviceGetTemperature"))?,
                power: library.find(s!("nvmlDeviceGetPowerUsage"))?,
                memory: library.find(s!("nvmlDeviceGetMemoryInfo_v2"))?,
                clock: library.find(s!("nvmlDeviceGetClockInfo"))?,
                library,
            };
            let ready = init() == 0 && get_gpu(0, &mut nvidia.gpu) == 0;
            // Starting NVML fills 20 MB that it never looks at again. This hands them back to Windows.
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
            ready.then_some(nvidia)
        }
    }

    fn read(&self) -> Option<NvidiaReading> {
        let (mut usage, mut temp, mut milliwatts) = ([0; 2], 0, 0);
        let mut memory = NvmlMemory { version: size_of::<NvmlMemory>() as u32 | 2 << 24, ..Default::default() };
        unsafe {
            // 0 is the sensor on the chip
            if (self.temp)(self.gpu, 0, &mut temp) != 0 {
                return None;
            }
            let usage = ((self.usage)(self.gpu, &mut usage) == 0).then(|| usage.map(|percent| percent as f32));
            let clock = |of| {
                let mut clock = 0;
                ((self.clock)(self.gpu, of, &mut clock) == 0).then_some(clock as f32)
            };
            let gpu = Part {
                usage: usage.map(|usage| usage[0]),
                temp: Some(temp as f32),
                watts: ((self.power)(self.gpu, &mut milliwatts) == 0).then(|| milliwatts as f32 / 1000.0),
            };
            let known = (self.memory)(self.gpu, &mut memory) == 0;
            Some(NvidiaReading {
                gpu,
                clock: clock(0), // of the graphics part
                vram: known.then(|| Memory { used: gib(memory.used), total: gib(memory.total) }),
                vram_usage: usage.map(|usage| usage[1]),
                vram_clock: clock(2),
            })
        }
    }
}

impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            if let Some(shutdown) = self.library.find::<unsafe extern "system" fn() -> i32>(s!("nvmlShutdown")) {
                shutdown();
            }
        }
    }
}

/// AMD's display driver library (ADL)
struct Amd {
    library: Library,
    context: *mut c_void,
    adapter: i32,
    query: AdlQuery,
}

#[derive(Clone, Copy)]
struct AmdReading {
    igpu_usage: Option<f32>,
    igpu_temp: Option<f32>,
    igpu_clock: Option<f32>,
}

type AdlMalloc = extern "system" fn(i32) -> *mut c_void;
type AdlCreate = unsafe extern "system" fn(AdlMalloc, i32, *mut *mut c_void) -> i32;
type AdlDestroy = unsafe extern "system" fn(*mut c_void) -> i32;
type AdlCount = unsafe extern "system" fn(*mut c_void, *mut i32) -> i32;
type AdlQuery = unsafe extern "system" fn(*mut c_void, i32, *mut AdlLog) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct AdlSensor {
    supported: i32,
    value: i32,
}

#[repr(C)]
struct AdlLog {
    size: i32,
    sensors: [AdlSensor; 256],
}

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
}

extern "system" fn adl_malloc(size: i32) -> *mut c_void {
    unsafe { malloc(size as usize) }
}

impl Amd {
    fn open() -> Option<Self> {
        unsafe {
            let library = Library::load(w!("atiadlxx.dll"))?;
            let create: AdlCreate = library.find(s!("ADL2_Main_Control_Create"))?;
            let count: AdlCount = library.find(s!("ADL2_Adapter_NumberOfAdapters_Get"))?;
            let query: AdlQuery = library.find(s!("ADL2_New_QueryPMLogData_Get"))?;

            let mut amd = Self { library, context: null_mut(), adapter: 0, query };
            let mut adapters = 0;
            if create(adl_malloc, 1, &mut amd.context) != 0 || count(amd.context, &mut adapters) != 0 {
                return None;
            }
            // Only the AMD adapter answers; the list also holds the NVIDIA card.
            amd.adapter = (0..adapters).find(|&i| amd.log(i).is_some())?;
            Some(amd)
        }
    }

    fn log(&self, adapter: i32) -> Option<AdlLog> {
        let mut log = AdlLog { size: size_of::<AdlLog>() as i32, sensors: [AdlSensor { supported: 0, value: 0 }; 256] };
        (unsafe { (self.query)(self.context, adapter, &mut log) } == 0).then_some(log)
    }

    fn read(&self) -> Option<AmdReading> {
        let log = self.log(self.adapter)?;
        let sensor = |i: usize| (log.sensors[i].supported != 0).then_some(log.sensors[i].value as f32);
        Some(AmdReading {
            igpu_usage: sensor(19), // ADL_PMLOG_INFO_ACTIVITY_GFX
            igpu_temp: sensor(28),  // ADL_PMLOG_TEMPERATURE_GFX
            igpu_clock: sensor(1),  // ADL_PMLOG_CLK_GFXCLK
        })
    }
}

impl Drop for Amd {
    fn drop(&mut self) {
        unsafe {
            if let Some(destroy) = self.library.find::<AdlDestroy>(s!("ADL2_Main_Control_Destroy")) {
                destroy(self.context);
            }
        }
    }
}

/// The memory of the iGPU as Windows' graphics kernel knows it. AMD's library tells the same, but needs 200 ms and 3 MB to
/// start with that.
struct IgpuMemory {
    adapter: LUID,
    total: u64,
}

impl IgpuMemory {
    fn open() -> Option<Self> {
        let mut adapters = [D3DKMT_ADAPTERINFO::default(); 16];
        let mut list = D3DKMT_ENUMADAPTERS2 { NumAdapters: adapters.len() as u32, pAdapters: adapters.as_mut_ptr() };
        unsafe { D3DKMTEnumAdapters2(&mut list) }.ok().ok()?;
        let mut amd = None;
        for adapter in &adapters[..list.NumAdapters as usize] {
            let (mut ids, mut size) = (D3DKMT_QUERY_DEVICE_IDS::default(), D3DKMT_SEGMENTSIZEINFO::default());
            adapter_info(adapter.hAdapter, KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, &mut ids);
            adapter_info(adapter.hAdapter, KMTQAITYPE_GETSEGMENTSIZE, &mut size);
            let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: adapter.hAdapter }) };
            if ids.DeviceIds.VendorID == 0x1002 {
                amd = Some(Self { adapter: adapter.AdapterLuid, total: size.DedicatedVideoMemorySize });
            }
        }
        amd
    }

    fn read(&self) -> Option<Memory> {
        let mut used = 0;
        let segments = unsafe { self.ask(D3DKMT_QUERYSTATISTICS_ADAPTER, 0)?.AdapterInformation.NbSegments };
        for segment in 0..segments {
            let segment = unsafe { self.ask(D3DKMT_QUERYSTATISTICS_SEGMENT, segment)?.SegmentInformation };
            if segment.Aperture == 0 {
                used += segment.BytesResident; // the others are the part of the RAM that it shares
            }
        }
        Some(Memory { used: gib(used), total: gib(self.total) })
    }

    fn ask(&self, about: D3DKMT_QUERYSTATISTICS_TYPE, segment: u32) -> Option<D3DKMT_QUERYSTATISTICS_RESULT> {
        let mut question = D3DKMT_QUERYSTATISTICS { Type: about, AdapterLuid: self.adapter, ..Default::default() };
        question.Anonymous.QuerySegment.SegmentId = segment;
        unsafe { D3DKMTQueryStatistics(&raw mut question) }.is_ok().then_some(question.QueryResult)
    }
}

/// Stays as it is if Windows does not know it.
fn adapter_info<T>(adapter: u32, about: KMTQUERYADAPTERINFOTYPE, info: &mut T) {
    let mut question = D3DKMT_QUERYADAPTERINFO { hAdapter: adapter, Type: about, pPrivateDriverData: (&raw mut *info).cast(), PrivateDriverDataSize: size_of::<T>() as u32 };
    let _ = unsafe { D3DKMTQueryAdapterInfo(&mut question) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread::sleep, time::Instant};

    #[test]
    fn cpu_usage_is_the_busy_share_between_two_samples() {
        assert_eq!(busy_percent((100, 1000), (150, 1200)), 75.0);
    }

    #[test]
    fn cpu_usage_is_zero_when_no_time_has_passed() {
        assert_eq!(busy_percent((100, 1000), (100, 1000)), 0.0);
    }

    #[test]
    fn one_joule_per_second_is_one_watt() {
        let second = 10_000_000; // in 100 ns
        let joule = 277_777_778; // in pWh
        assert_eq!(watts((5, 7), (5 + joule, 7 + second)), 1.0);
    }

    #[test]
    fn an_idle_igpu_takes_no_watts() {
        assert_eq!(igpu_watts(16.0, 10.0, 0.0), 0.0);
    }

    #[test]
    fn a_busy_igpu_gets_its_share_of_what_the_cores_leave() {
        assert_eq!(igpu_watts(50.0, 10.0, 100.0), 40.0);
        assert_eq!(igpu_watts(30.0, 10.0, 50.0), 10.0);
    }

    #[test]
    fn igpu_watts_never_go_negative() {
        assert_eq!(igpu_watts(32.7, 33.4, 50.0), 0.0);
    }

    #[test]
    fn a_failed_source_is_reopened_on_the_next_read() {
        let mut source = Some(-1); // reads from it fail
        let mut read = || read_or_reopen(&mut source, || Some(7), |s| (*s > 0).then_some(*s));
        assert_eq!(read(), None);
        assert_eq!(read(), Some(7));
    }

    #[test]
    fn a_slow_source_does_not_hold_up_the_others() {
        let mut count = 0;
        let mut slow = Slow::new(move || {
            count += 1;
            sleep(Duration::from_millis(if count == 2 { 1000 } else { 0 }));
            Some(count)
        });
        let next = |slow: &mut Slow<i32>, last| (0..200).map(|_| slow.read()).find(|now| *now != last);
        assert_eq!(next(&mut slow, None), Some(Some(1)));
        let start = Instant::now();
        assert_eq!([slow.read(), slow.read()], [Some(1); 2], "the last answer, while the second one takes its time");
        assert!(start.elapsed() < Duration::from_millis(700));
        assert_eq!(next(&mut slow, Some(1)), Some(Some(2)));
        assert_eq!(next(&mut slow, Some(2)), Some(Some(3)));
    }

    #[test]
    fn live_reading_is_complete_and_plausible() {
        let mut sensors = Sensors::default();
        sensors.read();
        sleep(Duration::from_millis(1100));
        let r = read_with_watts(&mut sensors);
        println!("{r:#?}");
        for part in [r.cpu, r.gpu, r.igpu] {
            assert!((0.0..=100.0).contains(&part.usage.unwrap()));
            assert!((20.0..=105.0).contains(&part.temp.unwrap()));
            assert!((0.0..=200.0).contains(&part.watts.unwrap()));
        }
        let more = r.more.unwrap();
        for memory in [r.vram.unwrap(), r.ram.unwrap(), more.igpu_vram.unwrap()] {
            assert!(memory.used > 0.0 && memory.used < memory.total);
        }
        for clock in [more.cpu_clock, more.gpu_clock, more.vram_clock, more.igpu_clock] {
            assert!((100.0..=20000.0).contains(&clock.unwrap()));
        }
        for usage in [more.core_usage, more.vram_usage] {
            assert!((0.0..=100.0).contains(&usage.unwrap()));
        }
        assert!(more.core_usage >= r.cpu.usage.map(|usage| usage - 1.0), "the busiest core is not below the average");
        let commit = more.commit.unwrap();
        assert!(commit.used > r.ram.unwrap().used / 2.0 && commit.used < commit.total);
    }

    #[test]
    fn an_opened_meter_shows_nothing_until_its_second_sample() {
        let mut sensors = Sensors::default();
        assert_eq!(sensors.read().cpu.watts, None);
        read_with_watts(&mut sensors);
    }

    /// The meters may answer too late for a reading while the computer is busy.
    fn read_with_watts(sensors: &mut Sensors) -> Reading {
        let mut readings = (0..50).map(|_| {
            sleep(Duration::from_millis(100));
            sensors.read()
        });
        readings.find(|reading| reading.cpu.watts.is_some()).expect("watts within 5 seconds")
    }
}
