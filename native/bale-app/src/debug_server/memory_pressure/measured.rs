//! What bale_gpu's memory probe measures with each step, as `memprobe` says it too.

use std::fmt;

use bale_core::dotnet::format_fixed;

/// How a step went, and what the device has after it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    pub hresult: i32,
    /// Where it failed.
    pub stage: u32,
    /// Why the device is gone, if it is.
    pub removed: i32,
    /// What the device holds by now.
    pub bytes: u64,
    /// How long a copy between its first two textures took.
    pub copy_ms: f64,
    pub local: Segment,
    pub non_local: Segment,
}

/// The graphics driver's numbers for one kind of memory, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Segment {
    pub budget: u64,
    pub usage: u64,
    pub available: u64,
    pub reservation: u64,
    /// Why there are none.
    pub hresult: i32,
}

fn mib(bytes: u64) -> String {
    format_fixed(bytes as f64 / 1_048_576.0, 1)
}

impl fmt::Display for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.hresult < 0 {
            return write!(f, "hr=0x{:08X}", self.hresult);
        }
        let [budget, usage, available, reservation] =
            [self.budget, self.usage, self.available, self.reservation].map(mib);
        write!(
            f,
            "budget_mib={budget},usage_mib={usage},available_mib={available},reservation_mib={reservation}"
        )
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let copy = if self.copy_ms.is_finite() && self.copy_ms >= 0.0 {
            format_fixed(self.copy_ms, 3)
        } else {
            "unavailable".to_owned()
        };
        write!(
            f,
            "gpu_mib={} copy_ms={copy} LOCAL[{}] NON_LOCAL[{}] removed=0x{:08X}",
            mib(self.bytes),
            self.local,
            self.non_local,
            self.removed
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_told_with_both_kinds_of_memory() {
        let mut step = Step {
            bytes: 192 * 1_048_576,
            copy_ms: 1.23456,
            local: Segment {
                budget: 2857 * 1_048_576,
                usage: 200 * 1_048_576,
                available: 1_048_576 / 2,
                reservation: 0,
                hresult: 0,
            },
            non_local: Segment {
                hresult: 0x887A_0001_u32.cast_signed(),
                ..Segment::default()
            },
            ..Step::default()
        };
        assert_eq!(
            step.to_string(),
            "gpu_mib=192.0 copy_ms=1.235 LOCAL[budget_mib=2857.0,usage_mib=200.0,available_mib=0.5,reservation_mib=0.0] \
             NON_LOCAL[hr=0x887A0001] removed=0x00000000"
        );
        step.copy_ms = -1.0;
        assert!(step.to_string().contains(" copy_ms=unavailable "));
    }
}
