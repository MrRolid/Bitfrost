//! GPU particle systems. Particles live in a storage buffer and are advanced
//! by a compute shader; the CPU only uploads new spawns (scattered into free
//! slots by a compute pass) and never touches live particles.
//!
//! Slots are recycled through a free list that prefers low indices, so the
//! instance count of the draw call stays close to the number of live
//! particles. Particle lifetimes are deterministic (set at spawn), which lets
//! the CPU know when a slot becomes free without reading anything back.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::marker::PhantomData;

use bytemuck::Pod;

use crate::gpu;

pub struct SlotAlloc {
    cap: u32,
    fresh: u32,
    high: u32,
    alive: Vec<bool>,
    live: u32,
    free: BinaryHeap<Reverse<u32>>,
    deaths: BinaryHeap<Reverse<(u64, u32)>>,
}

impl SlotAlloc {
    pub fn new(cap: u32) -> SlotAlloc {
        SlotAlloc {
            cap,
            fresh: 0,
            high: 0,
            alive: vec![false; cap as usize],
            live: 0,
            free: BinaryHeap::new(),
            deaths: BinaryHeap::new(),
        }
    }

    /// Allocate a slot that dies at `death` (seconds, simulation time).
    pub fn alloc(&mut self, death: f64) -> Option<u32> {
        let slot = if let Some(Reverse(s)) = self.free.pop() {
            s
        } else if self.fresh < self.cap {
            self.fresh += 1;
            self.fresh - 1
        } else {
            return None;
        };
        self.alive[slot as usize] = true;
        self.live += 1;
        self.high = self.high.max(slot + 1);
        self.deaths
            .push(Reverse(((death.max(0.0) * 1e6) as u64, slot)));
        Some(slot)
    }

    /// Free every slot whose death time is <= `now`.
    pub fn reclaim(&mut self, now: f64) {
        let now_us = (now.max(0.0) * 1e6) as u64;
        while let Some(&Reverse((t, slot))) = self.deaths.peek() {
            if t > now_us {
                break;
            }
            self.deaths.pop();
            if self.alive[slot as usize] {
                self.alive[slot as usize] = false;
                self.live -= 1;
                self.free.push(Reverse(slot));
            }
        }
        while self.high > 0 && !self.alive[(self.high - 1) as usize] {
            self.high -= 1;
        }
    }

    /// Instance count to draw (highest live slot + 1).
    pub fn high(&self) -> u32 {
        self.high
    }

    pub fn live(&self) -> u32 {
        self.live
    }

    pub fn cap(&self) -> u32 {
        self.cap
    }
}

pub struct ParticleSystem<T: Pod> {
    pub buffer: crate::gpu::TrackedBuffer,
    spawn_slots: crate::gpu::TrackedBuffer,
    spawn_data: crate::gpu::TrackedBuffer,
    params: crate::gpu::TrackedBuffer,
    pub alloc: SlotAlloc,
    pending_slots: Vec<u32>,
    pending: Vec<T>,
    max_spawn: usize,
    sim_bg: wgpu::BindGroup,
    spawned_this_frame: u32,
    pub dropped_spawns: u64,
    /// Reduced mode: only every `keep`-th spawn is kept (1 = all).
    keep: u32,
    offered: u32,
    _t: PhantomData<T>,
}

impl<T: Pod> ParticleSystem<T> {
    pub fn new(
        device: &wgpu::Device,
        label: &str,
        cap: u32,
        max_spawn: usize,
        sim_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let sz = std::mem::size_of::<T>() as u64;
        let buffer = gpu::storage_buffer(device, label, cap as u64 * sz);
        let spawn_slots = gpu::storage_buffer(device, label, max_spawn as u64 * 4);
        let spawn_data = gpu::storage_buffer(device, label, max_spawn as u64 * sz);
        let params = gpu::uniform_buffer(device, label, 16);
        let sim_bg = gpu::bind_group(
            device,
            label,
            sim_layout,
            &[
                buffer.as_entire_binding(),
                spawn_slots.as_entire_binding(),
                spawn_data.as_entire_binding(),
                params.as_entire_binding(),
            ],
        );
        ParticleSystem {
            buffer,
            spawn_slots,
            spawn_data,
            params,
            alloc: SlotAlloc::new(cap),
            pending_slots: Vec::with_capacity(max_spawn),
            pending: Vec::with_capacity(max_spawn),
            max_spawn,
            sim_bg,
            spawned_this_frame: 0,
            dropped_spawns: 0,
            keep: 1,
            offered: 0,
            _t: PhantomData,
        }
    }

    /// Keep only every `n`-th spawn (reduced mode: fewer particles).
    pub fn thin(&mut self, n: u32) {
        self.keep = n.max(1);
    }

    /// Queue a particle; `death` is the absolute simulation time it ends.
    pub fn spawn(&mut self, p: T, death: f64) -> bool {
        if self.keep > 1 {
            self.offered = self.offered.wrapping_add(1);
            if !self.offered.is_multiple_of(self.keep) {
                return false;
            }
        }
        if self.pending.len() >= self.max_spawn {
            self.dropped_spawns += 1;
            return false;
        }
        match self.alloc.alloc(death) {
            Some(slot) => {
                self.pending_slots.push(slot);
                self.pending.push(p);
                true
            }
            None => {
                self.dropped_spawns += 1;
                false
            }
        }
    }

    pub fn reclaim(&mut self, now: f64) {
        self.alloc.reclaim(now);
    }

    /// Upload queued spawns and the per-frame params.
    pub fn upload(&mut self, queue: &wgpu::Queue) {
        let n = self.pending.len() as u32;
        if n > 0 {
            queue.write_buffer(
                &self.spawn_slots,
                0,
                bytemuck::cast_slice(&self.pending_slots),
            );
            queue.write_buffer(&self.spawn_data, 0, bytemuck::cast_slice(&self.pending));
        }
        let params = [self.alloc.high(), n, 0, 0];
        queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&params));
        self.spawned_this_frame = n;
        self.pending.clear();
        self.pending_slots.clear();
    }

    pub fn dispatch(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        scatter: &wgpu::ComputePipeline,
        update: &wgpu::ComputePipeline,
    ) {
        pass.set_bind_group(2, &self.sim_bg, &[]);
        if self.spawned_this_frame > 0 {
            pass.set_pipeline(scatter);
            pass.dispatch_workgroups(self.spawned_this_frame.div_ceil(64), 1, 1);
        }
        let n = self.alloc.high();
        if n > 0 {
            pass.set_pipeline(update);
            pass.dispatch_workgroups(n.div_ceil(64), 1, 1);
        }
    }

    pub fn draw_count(&self) -> u32 {
        self.alloc.high()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_prefers_low_slots_and_shrinks() {
        let mut a = SlotAlloc::new(4);
        assert_eq!(a.alloc(1.0), Some(0));
        assert_eq!(a.alloc(5.0), Some(1));
        assert_eq!(a.alloc(1.0), Some(2));
        assert_eq!(a.high(), 3);
        a.reclaim(2.0);
        assert_eq!(a.live(), 1);
        assert_eq!(a.high(), 2);
        assert_eq!(a.alloc(9.0), Some(0));
        assert_eq!(a.alloc(9.0), Some(2));
        assert_eq!(a.alloc(9.0), Some(3));
        assert_eq!(a.alloc(9.0), None);
        a.reclaim(10.0);
        assert_eq!(a.high(), 0);
        assert_eq!(a.live(), 0);
    }
}
