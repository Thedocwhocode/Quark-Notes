//! How much this computer can carry, so the assistant suggests a model
//! that answers at a usable speed instead of one that swaps to disk.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Machine {
    /// Total memory, in bytes.
    pub ram: u64,
    /// Memory free right now, in bytes.
    pub available: u64,
    /// Logical processors.
    pub cpus: usize,
}

/// Reads the memory and processor count. GPU memory is not measured yet:
/// the bundled llama-server is the CPU build, and the Vulkan build that
/// would use a graphics card comes as an optional download later.
pub fn measure() -> Machine {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    Machine {
        ram: sys.total_memory(),
        available: sys.available_memory(),
        cpus: std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
    }
}

/// The processor has the instructions the bundled llama-server was built
/// for (see `scripts/stage-llama.sh`). On x86-64 that is AVX2 with FMA,
/// F16C and BMI2; an older processor would stop the server with "illegal
/// instruction" at the first answer, so the app refuses to start it and
/// says why. ARM builds use the baseline every 64-bit ARM chip has.
pub fn cpu_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("sse4.2")
            && std::arch::is_x86_feature_detected!("avx")
            && std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("fma")
            && std::arch::is_x86_feature_detected!("f16c")
            && std::arch::is_x86_feature_detected!("bmi2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        true
    }
}

/// Threads for generation: all cores but one, so the window stays
/// responsive, and at least one.
pub fn threads(m: &Machine) -> usize {
    m.cpus.saturating_sub(1).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_has_memory_and_a_processor() {
        let m = measure();
        assert!(m.ram > 0 && m.cpus >= 1);
        assert!(m.available <= m.ram);
    }

    #[test]
    fn one_core_is_left_for_the_window() {
        let m = |cpus| Machine {
            ram: 1,
            available: 1,
            cpus,
        };
        assert_eq!(threads(&m(1)), 1);
        assert_eq!(threads(&m(8)), 7);
    }
}
