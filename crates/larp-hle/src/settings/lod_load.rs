//! Lets the object detail distance ease off while frames miss the frame rate
//! cap (`lod_floor`), and brings it back once they keep it. Off by default.
//!
//! The title's scale is written once a frame anyway (`hold_lod_scale`), so a
//! step costs nothing by itself. At the cap there is no telling how much room
//! is left, so going back up is a try: one that fails makes the next wait
//! longer, or the distance would swing for as long as the scene is heavy.

/// A frame this long is a load, a pause or a stall, not a slow scene.
const STALL_MS: f32 = 150.0;
/// What is judged at a time.
const WINDOW_MS: f32 = 1000.0;
/// The mean frame over the cap's from which a window counts as missed. The two
/// longest frames are left out, so a single hitch does not.
const LATE: f32 = 1.02;
const DOWN: f32 = 0.1;
const UP: f32 = 0.05;
/// Windows in a row that keep the cap before a step up, and the most failed
/// tries can make of it for a step back to the scale that missed.
const WAIT: u32 = 6;
const WAIT_MOST: u32 = 96;
/// Windows after a step up in which a miss is put down to it.
const ON_TRIAL: u32 = 3;

pub(super) struct Load {
    /// 0: not started.
    scale: f32,
    count: u32,
    sum: f32,
    longest: [f32; 2],
    kept: u32,
    wait: u32,
    trial: u32,
    /// The scale that last missed the cap; 0: none since it was last kept there.
    missed: f32,
}

impl Load {
    pub(super) const fn new() -> Self {
        Self { scale: 0.0, count: 0, sum: 0.0, longest: [0.0; 2], kept: 0, wait: WAIT, trial: 0, missed: 0.0 }
    }

    fn clear_window(&mut self) {
        (self.count, self.sum, self.longest) = (0, 0.0, [0.0; 2]);
    }

    /// The scale to hold after a frame of `ms`, with `want` asked for, `floor` the
    /// least it may fall to (0: the option is off) and `budget` the cap's frame time
    /// (0: no cap known).
    pub(super) fn frame(&mut self, ms: f32, budget: f32, want: f32, floor: f32) -> f32 {
        if floor <= 0.0 || floor >= want || budget <= 0.0 {
            *self = Self::new();
            return want;
        }
        if self.scale == 0.0 {
            self.scale = want;
        }
        self.scale = self.scale.clamp(floor, want);
        if !(ms > 0.0 && ms < STALL_MS) {
            self.clear_window();
            return self.scale;
        }
        self.count += 1;
        self.sum += ms;
        if ms > self.longest[0] {
            self.longest = [ms, self.longest[0]];
        } else if ms > self.longest[1] {
            self.longest[1] = ms;
        }
        if self.sum < WINDOW_MS || self.count < 6 {
            return self.scale;
        }
        let mean = (self.sum - self.longest[0] - self.longest[1]) / (self.count - 2) as f32;
        self.clear_window();
        if mean > budget * LATE {
            if self.trial > 0 {
                self.wait = (self.wait * 2).min(WAIT_MOST);
            }
            (self.trial, self.kept, self.missed) = (0, 0, self.scale);
            self.scale = (self.scale - DOWN).max(floor);
        } else {
            if self.trial > 0 {
                self.trial -= 1;
                if self.trial == 0 && self.scale >= self.missed - 0.001 {
                    (self.wait, self.missed) = (WAIT, 0.0);
                }
            }
            self.kept += 1;
            let next = (self.scale + UP).min(want);
            let wait = if self.missed > 0.0 && next >= self.missed - 0.001 { self.wait } else { WAIT };
            if self.kept >= wait && self.scale < want {
                self.scale = next;
                (self.kept, self.trial) = (0, ON_TRIAL);
            }
        }
        self.scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAP: f32 = 1000.0 / 30.0;

    /// `seconds` of a scene whose frame takes `at_one` ms at scale 1 and `more` for each 1 above it.
    fn play(load: &mut Load, seconds: f32, at_one: f32, more: f32) -> Vec<(f32, f32)> {
        let (mut time, mut scale, mut seen) = (0.0, if load.scale == 0.0 { 1.5 } else { load.scale }, Vec::new());
        while time < seconds * 1000.0 {
            let ms = (at_one + more * (scale - 1.0)).max(CAP);
            time += ms;
            scale = load.frame(ms, CAP, 1.5, 1.0);
            seen.push((ms, scale));
        }
        seen
    }

    #[test]
    fn a_scene_that_keeps_the_cap_keeps_the_whole_distance() {
        assert!(play(&mut Load::new(), 120.0, 27.0, 10.0).iter().all(|&(_, s)| s == 1.5));
    }

    #[test]
    fn a_heavy_scene_eases_off_only_as_far_as_it_must_and_settles() {
        let mut load = Load::new();
        // Keeps the cap up to about 1.33.
        let seen = play(&mut load, 600.0, 30.0, 12.0);
        let settled = &seen[seen.len() / 2..];
        let late = settled.iter().filter(|(ms, _)| *ms > CAP * LATE).count();
        assert!(late * 100 < settled.len() * 2, "{late} of {}", settled.len());
        assert!(settled.iter().all(|&(_, s)| s > 1.15 && s < 1.5));
        // A lighter scene brings it all back.
        play(&mut load, 1200.0, 25.0, 10.0);
        assert_eq!(load.scale, 1.5);
    }

    #[test]
    fn it_never_falls_under_the_floor() {
        let mut load = Load::new();
        assert!(play(&mut load, 60.0, 50.0, 20.0).iter().all(|&(_, s)| s >= 1.0));
        assert_eq!(load.scale, 1.0);
    }

    #[test]
    fn hitches_loads_and_pauses_are_not_a_heavy_scene() {
        let mut load = Load::new();
        for i in 0..3000 {
            let ms = match i % 300 {
                0 => 120.0,
                150 => 2500.0,
                _ => CAP,
            };
            assert_eq!(load.frame(ms, CAP, 1.5, 1.0), 1.5);
        }
    }

    #[test]
    fn off_without_a_floor_a_cap_or_anything_above_the_floor() {
        for (budget, want, floor) in [(CAP, 1.5, 0.0), (0.0, 1.5, 1.0), (CAP, 1.0, 1.0), (CAP, 0.5, 1.0)] {
            let mut load = Load::new();
            assert!((0..300).all(|_| load.frame(90.0, budget, want, floor) == want));
        }
    }
}
