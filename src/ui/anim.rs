/// Damped spring. Slightly underdamped by default, so motion overshoots a bit.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
    stiffness: f32,
    damping: f32,
}

const STIFFNESS: f32 = 420.0;
const DAMPING: f32 = 30.0;
const SUBSTEP: f32 = 1.0 / 480.0;

impl Spring {
    pub fn new(value: f32) -> Self {
        Self {
            value,
            target: value,
            velocity: 0.0,
            stiffness: STIFFNESS,
            damping: DAMPING,
        }
    }

    /// Critically damped: for heights, where overshoot looks like a glitch.
    pub fn firm(value: f32) -> Self {
        Self {
            stiffness: 600.0,
            damping: 49.0,
            ..Self::new(value)
        }
    }

    /// Advances by `dt` seconds and returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        let mut left = dt;
        while left > 0.0 {
            let h = left.min(SUBSTEP);
            let force = self.stiffness * (self.target - self.value) - self.damping * self.velocity;
            self.velocity += force * h;
            self.value += self.velocity * h;
            left -= h;
        }
        let moving = (self.target - self.value).abs() > 0.01 || self.velocity.abs() > 0.1;
        if !moving {
            self.value = self.target;
            self.velocity = 0.0;
        }
        moving
    }
}
