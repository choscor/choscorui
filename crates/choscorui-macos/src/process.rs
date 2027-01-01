use crate::ffi::process::{
    RUSAGE_SELF, Rusage, RusageInfoV2, Timeval, getpid, getrusage, process_rusage,
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProcessUsage {
    pub cpu: Duration,
    pub peak_rss: u64,
    pub resident: u64,
    pub footprint: u64,
    pub idle_wakeups: u64,
    pub interrupt_wakeups: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessUsageError {
    ResourceUsage,
    ProcessInfo,
}

impl std::fmt::Display for ProcessUsageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ResourceUsage => f.write_str("getrusage failed"),
            Self::ProcessInfo => f.write_str("proc_pid_rusage failed"),
        }
    }
}

impl std::error::Error for ProcessUsageError {}

fn duration(time: Timeval) -> Duration {
    let seconds = u64::try_from(time.seconds).unwrap_or(0);
    let micros = u64::try_from(time.microseconds).unwrap_or(0);
    Duration::from_secs(seconds) + Duration::from_micros(micros)
}

pub(crate) fn is_running(process: u32) -> bool {
    i32::try_from(process)
        .is_ok_and(|process| process_rusage(process, &mut RusageInfoV2::default()))
}

pub fn process_usage() -> Result<ProcessUsage, ProcessUsageError> {
    let mut usage = Rusage::default();
    if getrusage(RUSAGE_SELF, &mut usage) != 0 {
        return Err(ProcessUsageError::ResourceUsage);
    }
    let mut info = RusageInfoV2::default();
    if !process_rusage(getpid(), &mut info) {
        return Err(ProcessUsageError::ProcessInfo);
    }
    Ok(ProcessUsage {
        cpu: duration(usage.user) + duration(usage.system),
        peak_rss: u64::try_from(usage.max_rss).unwrap_or(0),
        resident: info.resident,
        footprint: info.footprint,
        idle_wakeups: info.idle_wakeups,
        interrupt_wakeups: info.interrupt_wakeups,
    })
}
