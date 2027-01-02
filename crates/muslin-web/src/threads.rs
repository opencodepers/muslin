//! Shared-memory worker pool dispatch for the per-particle integration phase.
//!
//! The threaded wasm build (`--features threads`, nightly + build-std with
//! atomics) imports one shared `WebAssembly.Memory`. The page starts N Web
//! Workers; each worker instantiates the same module on that memory, gets its
//! own stack pointer (set from JS) and calls [`tm_worker_run`]. During a solve
//! the main instance publishes one small job descriptor per substep, wakes the
//! workers with an atomic notify, and every participant (main + workers)
//! claims fixed chunks of the particle range. Workers call
//! `muslin_core::sim::integrate_range`, the same function the single-thread
//! solver calls, so the arithmetic for every particle is identical.

use crate::MuslinJobMarker;
use core::cell::UnsafeCell;
use muslin_core::math::Vec3;
use muslin_core::sim::{integrate_range, IntegrateJob, IntegrateParams, PressureMode};
use std::sync::atomic::{AtomicU32, Ordering};

const CHUNK: usize = 16;
const MAX_WORKERS: u32 = 7;

#[derive(Clone, Copy)]
struct RawJob {
    n: u32,
    positions: usize,
    previous: usize,
    velocities: usize,
    normals: usize,
    inv_mass: usize,
    masses: usize,
    particle_area: usize,
    pressure_particle: usize,
    pressure_scale_particle: usize,
    drag_particle: usize,
    gravity: f64,
    dt: f64,
    wind_speed: f64,
    wind_x: f64,
    wind_y: f64,
    wind_z: f64,
    wind_drag: f64,
    pressure_active: u32,
    pressure_pa: f64,
    pressure_mode: u32,
    spacing_mm: f64,
}

const EMPTY_JOB: RawJob = RawJob {
    n: 0,
    positions: 0,
    previous: 0,
    velocities: 0,
    normals: 0,
    inv_mass: 0,
    masses: 0,
    particle_area: 0,
    pressure_particle: 0,
    pressure_scale_particle: 0,
    drag_particle: 0,
    gravity: 0.0,
    dt: 0.0,
    wind_speed: 0.0,
    wind_x: 0.0,
    wind_y: 0.0,
    wind_z: 0.0,
    wind_drag: 0.0,
    pressure_active: 0,
    pressure_pa: 0.0,
    pressure_mode: 0,
    spacing_mm: 0.0,
};

#[repr(C)]
struct SharedControl {
    generation: AtomicU32,
    next_chunk: AtomicU32,
    done: AtomicU32,
    chunks: AtomicU32,
    worker_count: AtomicU32,
    job: UnsafeCell<RawJob>,
}

// The control block lives in wasm linear memory shared by all worker
// instances; the atomics order every access to the job descriptor.
unsafe impl Sync for SharedControl {}

static CONTROL: SharedControl = SharedControl {
    generation: AtomicU32::new(0),
    next_chunk: AtomicU32::new(0),
    done: AtomicU32::new(0),
    chunks: AtomicU32::new(0),
    worker_count: AtomicU32::new(0),
    job: UnsafeCell::new(EMPTY_JOB),
};

fn params_of(job: &RawJob) -> IntegrateParams {
    IntegrateParams {
        gravity_m_s2: job.gravity,
        dt: job.dt,
        wind_speed: job.wind_speed,
        wind_velocity: Vec3::new(job.wind_x, job.wind_y, job.wind_z),
        wind_drag_coefficient: job.wind_drag,
        pressure_active: job.pressure_active != 0,
        pressure_pa: job.pressure_pa,
        pressure_mode: if job.pressure_mode == 0 {
            PressureMode::Direct
        } else {
            PressureMode::Implicit
        },
        spacing_mm: job.spacing_mm,
    }
}

#[inline]
unsafe fn process_range(job: &RawJob, start: usize, end: usize) {
    let n = job.n as usize;
    let positions = std::slice::from_raw_parts_mut(job.positions as *mut Vec3, n);
    let previous = std::slice::from_raw_parts_mut(job.previous as *mut Vec3, n);
    let velocities = std::slice::from_raw_parts_mut(job.velocities as *mut Vec3, n);
    let normals = std::slice::from_raw_parts(job.normals as *const Vec3, n);
    let inv_mass = std::slice::from_raw_parts(job.inv_mass as *const f64, n);
    let masses = std::slice::from_raw_parts(job.masses as *const f64, n);
    let particle_area = std::slice::from_raw_parts(job.particle_area as *const f64, n);
    let pressure_particle = std::slice::from_raw_parts(job.pressure_particle as *const bool, n);
    let pressure_scale_particle =
        std::slice::from_raw_parts(job.pressure_scale_particle as *const f64, n);
    let drag_particle = std::slice::from_raw_parts(job.drag_particle as *const f64, n);
    let params = params_of(job);
    integrate_range(
        start,
        end,
        positions,
        previous,
        velocities,
        normals,
        inv_mass,
        masses,
        particle_area,
        pressure_particle,
        pressure_scale_particle,
        drag_particle,
        &params,
    );
}

fn hook(job: &mut IntegrateJob) {
    let workers = CONTROL.worker_count.load(Ordering::Acquire);
    if workers == 0 || job.n == 0 {
        integrate_range(
            0,
            job.n,
            job.positions,
            job.previous,
            job.velocities,
            job.normals,
            job.inv_mass,
            job.masses,
            job.particle_area,
            job.pressure_particle,
            job.pressure_scale_particle,
            job.drag_particle,
            &job.params,
        );
        return;
    }
    let n = job.n;
    let raw = RawJob {
        n: n as u32,
        positions: job.positions.as_mut_ptr() as usize,
        previous: job.previous.as_mut_ptr() as usize,
        velocities: job.velocities.as_mut_ptr() as usize,
        normals: if job.params.pressure_active && !job.normals.is_empty() {
            job.normals.as_ptr() as usize
        } else {
            0
        },
        inv_mass: job.inv_mass.as_ptr() as usize,
        masses: job.masses.as_ptr() as usize,
        particle_area: job.particle_area.as_ptr() as usize,
        pressure_particle: job.pressure_particle.as_ptr() as usize,
        pressure_scale_particle: job.pressure_scale_particle.as_ptr() as usize,
        drag_particle: job.drag_particle.as_ptr() as usize,
        gravity: job.params.gravity_m_s2,
        dt: job.params.dt,
        wind_speed: job.params.wind_speed,
        wind_x: job.params.wind_velocity.x,
        wind_y: job.params.wind_velocity.y,
        wind_z: job.params.wind_velocity.z,
        wind_drag: job.params.wind_drag_coefficient,
        pressure_active: if job.params.pressure_active { 1 } else { 0 },
        pressure_pa: job.params.pressure_pa,
        pressure_mode: if matches!(job.params.pressure_mode, PressureMode::Direct) {
            0
        } else {
            1
        },
        spacing_mm: job.params.spacing_mm,
    };
    unsafe {
        *CONTROL.job.get() = raw;
    }
    let chunks = n.div_ceil(CHUNK) as u32;
    CONTROL.chunks.store(chunks, Ordering::Relaxed);
    CONTROL.next_chunk.store(0, Ordering::Relaxed);
    CONTROL.done.store(0, Ordering::SeqCst);
    CONTROL.generation.fetch_add(1, Ordering::SeqCst);
    #[cfg(target_feature = "atomics")]
    unsafe {
        core::arch::wasm32::memory_atomic_notify(CONTROL.generation.as_ptr() as *mut i32, u32::MAX);
    }
    // Main thread participates in the same chunk queue.
    loop {
        let chunk = CONTROL.next_chunk.fetch_add(1, Ordering::AcqRel);
        if chunk >= chunks {
            break;
        }
        let start = chunk as usize * CHUNK;
        let end = (start + CHUNK).min(n);
        unsafe {
            process_range(&raw, start, end);
        }
    }
    // Wait for every worker to finish its share of this job.
    while CONTROL.done.load(Ordering::Acquire) < workers {
        std::hint::spin_loop();
    }
    let _ = CONTROL.chunks.load(Ordering::Acquire);
}

/// Reserve stack bytes for workers. Must be called after all worker instances
/// are created (so their data segments do not reset the allocator state).
#[no_mangle]
pub extern "C" fn tm_thread_reserve(size: u32) -> *mut u8 {
    let mut bytes = vec![0u8; size as usize];
    let ptr = bytes.as_mut_ptr();
    std::mem::forget(bytes);
    ptr
}

/// Enable the worker pool with `workers` workers (1..=7). Returns the count.
#[no_mangle]
pub extern "C" fn tm_thread_start(workers: u32) -> u32 {
    let count = workers.min(MAX_WORKERS);
    CONTROL.worker_count.store(count, Ordering::SeqCst);
    muslin_core::sim::set_integrate_hook(hook);
    let _ = MuslinJobMarker;
    count
}

/// Worker entry. Blocks in the shared-memory job loop for the page lifetime.
#[no_mangle]
pub extern "C" fn tm_worker_run(_worker_id: u32) -> u32 {
    let mut last = 0u32;
    loop {
        let generation = CONTROL.generation.load(Ordering::Acquire);
        if generation == last {
            #[cfg(target_feature = "atomics")]
            unsafe {
                core::arch::wasm32::memory_atomic_wait32(
                    CONTROL.generation.as_ptr() as *mut i32,
                    generation as i32,
                    -1,
                );
            }
            continue;
        }
        last = generation;
        let job = unsafe { *CONTROL.job.get() };
        let chunks = CONTROL.chunks.load(Ordering::Acquire);
        let n = job.n as usize;
        loop {
            let chunk = CONTROL.next_chunk.fetch_add(1, Ordering::AcqRel);
            if chunk >= chunks {
                break;
            }
            let start = chunk as usize * CHUNK;
            let end = (start + CHUNK).min(n);
            unsafe {
                process_range(&job, start, end);
            }
        }
        CONTROL.done.fetch_add(1, Ordering::SeqCst);
    }
}
