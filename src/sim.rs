use crate::level::{Level, MAX_SLOPE, START};
use glam::{Quat, Vec2, Vec3, Vec3Swizzles, vec3};
use std::time::Duration;

pub const DT: f32 = 1. / 60.;
pub const RADIUS: f32 = 0.32;
pub const STAND: f32 = 1.78;
pub const CROUCH: f32 = 1.04;
pub const STEP: f32 = 0.24;
pub const WALK: f32 = 2.1;
pub const RUN: f32 = 4.4;
pub const SPRINT: f32 = 6.7;
pub const LOW: f32 = 1.45;
pub const ACCEL: f32 = 22.;
pub const BRAKE: f32 = 29.;
pub const GRAVITY: f32 = 18.;
pub const JUMP: f32 = 5.65;
pub const NEAR: f32 = 0.08;
pub const FOV: f32 = 65. * std::f32::consts::PI / 180.;

#[derive(Default, Debug, Clone, Copy)]
pub struct Command {
    pub stick: Vec2,
    pub look: Vec2,
    pub sprint: bool,
    pub crouch: bool,
    pub jump: bool,
    pub reset: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub feet: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub height: f32,
    pub camera: Vec3,
}

#[derive(Debug)]
pub struct Player {
    pub pose: Pose,
    pub velocity: Vec3,
    pub grounded: bool,
    pub running: bool,
    pub crouched: bool,
    pub aspect: f32,
    camera_fraction: f32,
}

impl Player {
    pub fn new(level: &Level, aspect: f32) -> Self {
        let mut player = Self {
            pose: Pose {
                feet: START,
                yaw: 0.,
                pitch: -0.13,
                height: STAND,
                camera: Vec3::ZERO,
            },
            velocity: Vec3::ZERO,
            grounded: true,
            running: false,
            crouched: false,
            aspect,
            camera_fraction: 1.,
        };
        player.camera(level);
        player
    }

    pub fn step(&mut self, level: &Level, cmd: Command) {
        if cmd.reset {
            *self = Self::new(level, self.aspect);
            return;
        }
        self.pose.yaw += cmd.look.x;
        self.pose.pitch = (self.pose.pitch + cmd.look.y).clamp(-0.9, 0.65);
        let pos = self.pose.feet;
        self.crouched = cmd.crouch || !level.clear(pos.xz(), pos.y, STAND, RADIUS);
        self.pose.height = if self.crouched { CROUCH } else { STAND };
        let magnitude = cmd.stick.length().min(1.);
        self.running = magnitude >= if self.running { 0.52 } else { 0.68 };
        let speed = if self.crouched {
            LOW
        } else if cmd.sprint && magnitude > 0.1 {
            SPRINT
        } else if self.running {
            RUN
        } else {
            WALK
        };
        let input = cmd.stick.clamp_length_max(1.);
        let wish = Quat::from_rotation_y(self.pose.yaw) * vec3(input.x, 0., input.y) * speed;
        let rate = if magnitude < 0.01 { BRAKE } else { ACCEL };
        let friction = if self.grounded {
            level.traction(pos.xz())
        } else {
            0.35
        };
        let delta = (wish - self.velocity.with_y(0.)).clamp_length_max(rate * friction * DT);
        self.velocity += delta;
        if cmd.jump && self.grounded && !self.crouched {
            self.grounded = false;
            self.velocity.y = JUMP;
        }
        // Подшаги ограничивают перемещение по каждой оси. Раздельные оси
        // оставляют касательную скорость при контакте со стеной.
        self.velocity.y -= GRAVITY * DT;
        let slices = (self.velocity.length() * DT / 0.045).ceil().max(1.) as u32;
        let dt = DT / slices as f32;
        for _ in 0..slices {
            self.horizontal(level, 0, dt);
            self.horizontal(level, 2, dt);
            self.vertical(level, dt);
        }
        self.camera(level);
    }

    fn horizontal(&mut self, level: &Level, axis: usize, dt: f32) {
        let mut next = self.pose.feet;
        next[axis] += self.velocity[axis] * dt;
        if self.grounded {
            let ground = level.ground(next.xz(), RADIUS, next.y + STEP, MAX_SLOPE);
            if ground >= next.y - STEP {
                next.y = ground;
            }
        }
        if level.clear(next.xz(), next.y, self.pose.height, RADIUS) {
            self.pose.feet = next;
        } else {
            self.velocity[axis] = 0.;
        }
    }

    fn vertical(&mut self, level: &Level, dt: f32) {
        let p = self.pose.feet;
        let ground = level.ground(p.xz(), RADIUS, p.y, MAX_SLOPE);
        let next = p.y + self.velocity.y * dt;
        if next <= ground {
            self.pose.feet.y = ground;
            self.velocity.y = 0.;
            self.grounded = true;
        } else {
            self.grounded = false;
            if level.clear(p.xz(), next, self.pose.height, RADIUS) {
                self.pose.feet.y = next;
            } else {
                self.velocity.y = 0.;
            }
        }
    }

    pub fn camera(&mut self, level: &Level) {
        let pivot = self.pose.feet + Vec3::Y * (self.pose.height - 0.16);
        let rotation =
            Quat::from_rotation_y(self.pose.yaw) * Quat::from_rotation_x(-self.pose.pitch);
        let offset = rotation * vec3(0.61, 0.28, -3.1);
        // Радиус охватывает углы ближней плоскости при текущем соотношении сторон.
        let half = NEAR * (FOV * 0.5).tan();
        let radius = vec3(half * self.aspect, half, NEAR).length() + 0.04;
        let mut limit: f32 = 1.;
        for b in &level.solids {
            let lo = b.min - Vec3::splat(radius);
            let hi = b.max + vec3(radius, radius + b.rise.max(0.), radius);
            let mut start: f32 = 0.;
            let mut end: f32 = 1.;
            for a in 0..3 {
                if offset[a].abs() < 0.00001 {
                    if pivot[a] < lo[a] || pivot[a] > hi[a] {
                        end = -1.;
                    }
                } else {
                    let a0 = (lo[a] - pivot[a]) / offset[a];
                    let a1 = (hi[a] - pivot[a]) / offset[a];
                    start = start.max(a0.min(a1));
                    end = end.min(a0.max(a1));
                }
            }
            if start <= end {
                limit = limit.min((start - 0.015).max(0.));
            }
        }
        if offset.y < 0. {
            limit = limit.min(((pivot.y - radius) / -offset.y).max(0.));
        }
        self.camera_fraction = limit.min(self.camera_fraction + 1.7 * DT);
        self.pose.camera = pivot + offset * self.camera_fraction;
    }
}

#[derive(Default)]
pub struct Clock {
    units: u64,
    pub tick: u64,
}

impl Clock {
    pub fn advance(&mut self, elapsed: Duration) -> u32 {
        self.units += elapsed.as_nanos().min(100_000_000) as u64 * 60;
        let count = self.units / 1_000_000_000;
        self.units %= 1_000_000_000;
        self.tick += count;
        count as u32
    }

    pub fn alpha(&self) -> f32 {
        self.units as f32 / 1e9
    }
    pub fn pause(&mut self) {
        self.units = 0;
    }
}

impl Pose {
    pub fn interpolate(self, next: Self, alpha: f32) -> Self {
        Self {
            feet: self.feet.lerp(next.feet, alpha),
            yaw: self.yaw + (next.yaw - self.yaw) * alpha,
            pitch: self.pitch + (next.pitch - self.pitch) * alpha,
            height: next.height,
            camera: self.camera.lerp(next.camera, alpha),
        }
    }
}
