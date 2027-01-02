use crate::{
    level::Level,
    sim::{DT, FOV, NEAR, Player, Pose, SPRINT, STAND},
};
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    First,
    Third,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub fov: u8,
    pub sensitivity: u8,
    pub invert_x: bool,
    pub invert_y: bool,
    pub body: bool,
    pub hands: bool,
    pub comfort: bool,
    pub bob: u8,
    pub vertical: u8,
    pub horizontal: u8,
    pub roll: u8,
    pub sprint_fov: u8,
    pub landing: u8,
    pub stairs: u8,
    pub crouch: u8,
    pub shoulder: bool,
}

impl Preset {
    const fn new(bob: u8, inertia: u8, landing: u8, crouch: u8) -> Self {
        Self {
            fov: 2,
            sensitivity: 2,
            invert_x: false,
            invert_y: false,
            body: true,
            hands: true,
            comfort: false,
            bob,
            vertical: inertia,
            horizontal: inertia,
            roll: bob,
            sprint_fov: bob,
            landing,
            stairs: crouch,
            crouch,
            shoulder: false,
        }
    }

    pub const FOV_DEG: [u8; 7] = [50, 58, 65, 72, 80, 90, 100];
    pub const SENSITIVITY: [f32; 5] = [0.5, 0.75, 1., 1.25, 1.5];

    pub fn look(self, delta: Vec2) -> Vec2 {
        delta
            * Self::SENSITIVITY[self.sensitivity as usize]
            * vec2(
                if self.invert_x { -1. } else { 1. },
                if self.invert_y { -1. } else { 1. },
            )
    }

    fn fov(self) -> f32 {
        f32::from(Self::FOV_DEG[self.fov as usize]).to_radians()
    }

    fn encode(self) -> String {
        let flags = [
            self.invert_x,
            self.invert_y,
            self.body,
            self.hands,
            self.comfort,
            self.shoulder,
        ]
        .into_iter()
        .enumerate()
        .fold(0u8, |bits, (i, flag)| bits | u8::from(flag) << i);
        [
            flags,
            self.fov,
            self.sensitivity,
            self.bob,
            self.vertical,
            self.horizontal,
            self.roll,
            self.sprint_fov,
            self.landing,
            self.stairs,
            self.crouch,
        ]
        .into_iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(",")
    }

    fn parse(raw: &str) -> Option<Self> {
        let mut fields = raw.split(',');
        let mut v = [0u8; 11];
        for item in &mut v {
            *item = fields.next()?.parse().ok()?;
        }
        let [
            flags,
            fov,
            sensitivity,
            bob,
            vertical,
            horizontal,
            roll,
            sprint_fov,
            landing,
            stairs,
            crouch,
        ] = v;
        if fields.next().is_some()
            || flags > 63
            || fov as usize >= Self::FOV_DEG.len()
            || sensitivity as usize >= Self::SENSITIVITY.len()
            || v[3..].iter().any(|&v| v > 3)
        {
            return None;
        }
        Some(Self {
            fov,
            sensitivity,
            invert_x: flags & 1 != 0,
            invert_y: flags & 2 != 0,
            body: flags & 4 != 0,
            hands: flags & 8 != 0,
            comfort: flags & 16 != 0,
            shoulder: flags & 32 != 0,
            bob,
            vertical,
            horizontal,
            roll,
            sprint_fov,
            landing,
            stairs,
            crouch,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    first: Preset,
    third: Preset,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::First,
            first: Preset::new(1, 1, 1, 2),
            third: Preset::new(0, 0, 0, 0),
        }
    }
}

impl Settings {
    pub fn preset(&self) -> &Preset {
        match self.mode {
            Mode::First => &self.first,
            Mode::Third => &self.third,
        }
    }

    pub fn preset_mut(&mut self) -> &mut Preset {
        match self.mode {
            Mode::First => &mut self.first,
            Mode::Third => &mut self.third,
        }
    }

    pub fn encode(self) -> String {
        format!(
            "{}:{}:{}",
            u8::from(self.mode == Mode::Third),
            self.first.encode(),
            self.third.encode()
        )
    }

    pub fn parse(token: &str) -> Option<Self> {
        let mut fields = token.split(':');
        let mode = match fields.next()? {
            "0" => Mode::First,
            "1" => Mode::Third,
            _ => return None,
        };
        let first = Preset::parse(fields.next()?)?;
        let third = Preset::parse(fields.next()?)?;
        fields
            .next()
            .is_none()
            .then_some(Self { mode, first, third })
    }
}

pub const LOOK_LIMIT: f32 = std::f32::consts::FRAC_PI_2 - 0.001;
const FIRST_NEAR: f32 = 0.035;
const EYE_HEIGHT: f32 = 1.66;
const EYE_FORWARD: f32 = 0.17;

pub fn pitch(previous: f32, delta: f32, mode: Mode) -> f32 {
    // При смене режима сохраняем даже вертикальное направление первого лица.
    let (low, high) = match mode {
        Mode::First => (-LOOK_LIMIT, LOOK_LIMIT),
        Mode::Third => (previous.min(-0.9), previous.max(0.65)),
    };
    (previous + delta).clamp(low, high)
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub fov: f32,
    pub near: f32,
}

impl View {
    pub fn from_pose(pose: Pose) -> Self {
        Self {
            eye: pose.camera,
            yaw: pose.yaw,
            pitch: pose.pitch,
            roll: 0.,
            fov: FOV,
            near: NEAR,
        }
    }

    fn rotation(self) -> Quat {
        Quat::from_rotation_y(self.yaw)
            * Quat::from_rotation_x(-self.pitch)
            * Quat::from_rotation_z(self.roll)
    }

    pub fn direction(self) -> Vec3 {
        self.rotation() * Vec3::Z
    }

    pub fn projection(self, aspect: f32) -> Mat4 {
        let view = Mat4::look_to_lh(self.eye, self.direction(), self.rotation() * Vec3::Y);
        let mut projection = Mat4::perspective_lh(self.fov, aspect, self.near, 100.);
        projection.y_axis.y *= -1.;
        projection * view
    }

    pub fn clearance(self, aspect: f32) -> f32 {
        let h = self.near * (self.fov * 0.5).tan();
        vec3(h * aspect, h, self.near).length() + 0.005
    }
}

#[derive(Clone, Copy, Default)]
struct Effects {
    crouch: f32,
    stairs: f32,
    inertia: Vec3,
    landing: f32,
    wave: Vec2,
    roll: f32,
    fov: f32,
}

#[derive(Default)]
pub struct Controller {
    previous: Effects,
    current: Effects,
    phase: f32,
}

impl Controller {
    pub fn tick(
        &mut self,
        before: Pose,
        old_speed: Vec3,
        grounded: bool,
        player: &Player,
        settings: Settings,
        sprint: bool,
    ) {
        self.previous = self.current;
        let p = settings.preset();
        let gain = |v| f32::from(v) / 3.;
        let settle = |v: f32, target: f32, rate: f32| {
            let value = v + (target - v) * (1. - (-rate * DT).exp());
            if (value - target).abs() < 0.00005 {
                target
            } else {
                value
            }
        };
        let velocity = player.velocity;
        let distance = (player.pose.feet - before.feet).with_y(0.).length();
        let speed = velocity.with_y(0.).length();
        let change = velocity - old_speed;
        let e = &mut self.current;
        e.crouch = settle(
            e.crouch + (before.height - player.pose.height) * (EYE_HEIGHT / STAND) * gain(p.crouch),
            0.,
            18.,
        );
        let stair = if grounded && player.grounded {
            (before.feet.y - player.pose.feet.y).clamp(-0.24, 0.24) * gain(p.stairs)
        } else {
            0.
        };
        e.stairs = settle((e.stairs + stair).clamp(-0.16, 0.16), 0., 20.);
        let push = -change.with_y(0.).clamp_length_max(1.) * (0.014 * gain(p.horizontal))
            + Vec3::Y * (-change.y.clamp(-2., 2.) * 0.006 * gain(p.vertical));
        e.inertia = (e.inertia + push).clamp_length_max(0.08) * (-13. * DT).exp();
        if e.inertia.length_squared() < 0.0000000025 {
            e.inertia = Vec3::ZERO;
        }
        let impact = if !grounded && player.grounded {
            old_speed.y.min(0.) * 0.015 * gain(p.landing)
        } else {
            0.
        };
        e.landing = settle((e.landing + impact).max(-0.10), 0., 18.);
        self.phase = (self.phase + distance * 5.7) % std::f32::consts::TAU;
        let bob = if player.grounded && !p.comfort {
            gain(p.bob) * (speed / 4.4).min(1.3)
        } else {
            0.
        };
        e.wave.x = settle(e.wave.x, self.phase.sin() * bob * 0.036, 19.);
        e.wave.y = settle(e.wave.y, (self.phase * 2.).cos() * bob * 0.06, 19.);
        let local = Quat::from_rotation_y(-player.pose.yaw) * velocity;
        let roll = if p.comfort {
            0.
        } else {
            -(local.x / SPRINT) * 0.17 * gain(p.roll)
        };
        e.roll = settle(e.roll, roll, 14.);
        let zoom = if p.comfort || !sprint || player.crouched {
            0.
        } else {
            (speed / SPRINT).min(1.) * 0.21 * gain(p.sprint_fov)
        };
        e.fov = settle(e.fov, zoom, 10.);
    }

    pub fn sample(
        &self,
        level: &Level,
        player: &Player,
        pose: Pose,
        look: Vec2,
        alpha: f32,
        settings: Settings,
    ) -> View {
        let p = settings.preset();
        let mut view = View::from_pose(pose);
        view.yaw += look.x;
        view.pitch = pitch(pose.pitch, look.y, settings.mode);
        let a = self.previous;
        let b = self.current;
        let mix = |x, y| x + (y - x) * alpha;
        let heading = Quat::from_rotation_y(view.yaw);
        let sway = if p.comfort || p.bob == 0 {
            Vec2::ZERO
        } else {
            a.wave.lerp(b.wave, alpha)
        };
        view.roll = if p.comfort || p.roll == 0 {
            0.
        } else {
            mix(a.roll, b.roll)
        };
        view.fov = p.fov()
            + if p.comfort || p.sprint_fov == 0 {
                0.
            } else {
                mix(a.fov, b.fov)
            };
        let mut shift = a.inertia.lerp(b.inertia, alpha);
        if p.vertical == 0 {
            shift.y = 0.;
        }
        if p.horizontal == 0 {
            shift = Vec3::Y * shift.y;
        }
        shift += heading * vec3(sway.x, sway.y, 0.);
        if p.landing != 0 {
            shift.y += mix(a.landing, b.landing);
        }
        if p.stairs != 0 {
            shift.y += mix(a.stairs, b.stairs);
        }
        let radius = |v: View| v.clearance(player.aspect);
        if settings.mode == Mode::First {
            view.near = FIRST_NEAR;
            let r = radius(view).min(0.22);
            let anchor = player.pose.feet + Vec3::Y * (player.pose.height - r - 0.018);
            let nominal = pose.feet + Vec3::Y * (pose.height * EYE_HEIGHT / STAND);
            if p.crouch != 0 {
                shift.y += mix(a.crouch, b.crouch);
            }
            view.eye = clip(
                level,
                anchor,
                nominal + heading * Vec3::Z * EYE_FORWARD + shift,
                r,
            );
        } else {
            if p.crouch != 0 {
                shift.y += mix(a.crouch, b.crouch);
            }
            let pivot = pose.pivot();
            let desired = if p.shoulder {
                let lateral = heading * Vec3::X;
                pose.camera - lateral * (2. * (pose.camera - pivot).dot(lateral))
            } else {
                pose.camera
            };
            // При штатном профиле используем штатную плечевую камеру.
            if p.shoulder || view.fov != FOV || shift != Vec3::ZERO {
                view.eye = clip(level, pivot, desired + shift, radius(view));
            }
        }
        view
    }
}

// Пересечение отрезка с расширенными гранями выпуклого объёма.
// Верхняя грань рампы учитывается как плоскость с её фактическим наклоном.
fn clip(level: &Level, start: Vec3, end: Vec3, radius: f32) -> Vec3 {
    let delta = end - start;
    let mut limit = 1.0f32;
    if end.y < radius && delta.y < 0. {
        limit = limit.min(((radius - start.y) / delta.y).max(0.));
    }
    for solid in level.camera_solids() {
        let lo = solid.min - Vec3::splat(radius);
        let hi = solid.max + Vec3::splat(radius);
        let slope = solid.rise / (solid.max.z - solid.min.z);
        let top = solid.max.y + slope * (start.z - solid.min.z) + radius * (1. + slope.abs());
        let mut enter = 0.0f32;
        let mut exit = limit;
        for (gap, speed) in [
            (start.x - lo.x, delta.x),
            (hi.x - start.x, -delta.x),
            (start.z - lo.z, delta.z),
            (hi.z - start.z, -delta.z),
            (start.y - lo.y, delta.y),
            (top - start.y, slope * delta.z - delta.y),
        ] {
            if speed > 1e-7 {
                enter = enter.max(-gap / speed);
            } else if speed < -1e-7 {
                exit = exit.min(-gap / speed);
            } else if gap < 0. {
                exit = -1.;
            }
        }
        if enter <= exit {
            limit = limit.min((enter - 0.002).max(0.));
        }
    }
    if limit == 1. {
        end
    } else {
        start + delta * limit
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    View,
    Fov,
    Sensitivity,
    InvertX,
    InvertY,
    Body,
    Hands,
    Bob,
    Vertical,
    Horizontal,
    Roll,
    SprintFov,
    Landing,
    Stairs,
    Crouch,
    Comfort,
    Shoulder,
    Reset,
}

impl Item {
    pub fn help(self) -> (&'static str, &'static str, &'static str) {
        use Item::*;
        match self {
            View => (
                "game.camera.view",
                "Вид",
                "Переключает камеру. Координаты, скорость и направление взгляда сохраняются.",
            ),
            Fov => (
                "game.camera.fov",
                "Поле зрения",
                "Вертикальный угол обзора. Широкое поле показывает больше объектов.",
            ),
            Sensitivity => (
                "game.camera.sensitivity",
                "Чувствительность",
                "Изменяет угловой отклик на движение пальца.",
            ),
            InvertX => (
                "game.camera.invert-x",
                "Инверсия по горизонтали",
                "Меняет направление горизонтального поворота.",
            ),
            InvertY => (
                "game.camera.invert-y",
                "Инверсия по вертикали",
                "Меняет направление вертикального поворота.",
            ),
            Body => (
                "game.camera.body",
                "Собственное тело",
                "Показывает корпус и ноги в первом лице. Тени и вторичные лучи сохраняют тело.",
            ),
            Hands => (
                "game.camera.hands",
                "Отображение рук",
                "Показывает руки в первом лице независимо от корпуса.",
            ),
            Bob => (
                "game.camera.bob",
                "Покачивание",
                "Плавное покачивание по пройденному расстоянию при движении по земле.",
            ),
            Vertical => (
                "game.camera.vertical",
                "Вертикальная инерция",
                "Мягкий вертикальный отклик позиции камеры на изменение скорости.",
            ),
            Horizontal => (
                "game.camera.horizontal",
                "Горизонтальная инерция",
                "Мягкий отклик позиции при разгоне и остановке. Поворот остаётся прямым.",
            ),
            Roll => (
                "game.camera.roll",
                "Наклоны",
                "Наклон горизонта при боковом движении.",
            ),
            SprintFov => (
                "game.camera.sprint-fov",
                "Динамический FOV",
                "Плавно расширяет поле зрения при спринте.",
            ),
            Landing => (
                "game.camera.landing",
                "Реакция на приземление",
                "Короткое смещение камеры при контакте с землёй после прыжка.",
            ),
            Stairs => (
                "game.camera.stairs",
                "Стабилизация на ступенях",
                "Сглаживает перепады высоты камеры на лестницах.",
            ),
            Crouch => (
                "game.camera.crouch",
                "Сглаживание приседания",
                "Регулирует плавность изменения высоты. Коллизии сразу учитывают потолок.",
            ),
            Comfort => (
                "game.camera.comfort",
                "Комфортный режим",
                "Отключает покачивание, наклоны и расширение угла при беге. Прежние значения сохраняются.",
            ),
            Shoulder => (
                "game.camera.shoulder",
                "Плечо камеры",
                "Переносит камеру третьего лица на другую сторону с проверкой препятствий.",
            ),
            Reset => (
                "game.camera.reset",
                "Сброс настроек камеры",
                "Восстанавливает оба профиля и выбирает вид от первого лица.",
            ),
        }
    }

    pub fn options(self) -> &'static [&'static str] {
        use Item::*;
        match self {
            View => &["От первого лица", "От третьего лица"],
            Fov => &["50°", "58°", "65°", "72°", "80°", "90°", "100°"],
            Sensitivity => &["50%", "75%", "100%", "125%", "150%"],
            Bob | Vertical | Horizontal | Roll | SprintFov | Landing | Stairs | Crouch => {
                &["Выкл.", "Слабо", "Средне", "Сильно"]
            }
            Shoulder => &["Правое", "Левое"],
            Reset => &[],
            _ => &["Выкл.", "Вкл."],
        }
    }

    pub fn value(self, s: Settings) -> usize {
        use Item::*;
        let p = s.preset();
        match self {
            View => usize::from(s.mode == Mode::Third),
            Fov => p.fov.into(),
            Sensitivity => p.sensitivity.into(),
            InvertX => p.invert_x.into(),
            InvertY => p.invert_y.into(),
            Body => p.body.into(),
            Hands => p.hands.into(),
            Bob => p.bob.into(),
            Vertical => p.vertical.into(),
            Horizontal => p.horizontal.into(),
            Roll => p.roll.into(),
            SprintFov => p.sprint_fov.into(),
            Landing => p.landing.into(),
            Stairs => p.stairs.into(),
            Crouch => p.crouch.into(),
            Comfort => p.comfort.into(),
            Shoulder => p.shoulder.into(),
            Reset => 0,
        }
    }

    pub fn set(self, settings: &mut Settings, value: usize) {
        use Item::*;
        if self == Reset {
            *settings = Settings::default();
            return;
        }
        if value >= self.options().len() {
            return;
        }
        let p = settings.preset_mut();
        let flag = value != 0;
        let strength = value as u8;
        match self {
            View => settings.mode = if flag { Mode::Third } else { Mode::First },
            Fov => p.fov = strength,
            Sensitivity => p.sensitivity = strength,
            InvertX => p.invert_x = flag,
            InvertY => p.invert_y = flag,
            Body => p.body = flag,
            Hands => p.hands = flag,
            Bob => p.bob = strength,
            Vertical => p.vertical = strength,
            Horizontal => p.horizontal = strength,
            Roll => p.roll = strength,
            SprintFov => p.sprint_fov = strength,
            Landing => p.landing = strength,
            Stairs => p.stairs = strength,
            Crouch => p.crouch = strength,
            Comfort => p.comfort = flag,
            Shoulder => p.shoulder = flag,
            Reset => {}
        }
    }

    pub fn cost(self) -> &'static str {
        match self {
            Self::View | Self::Fov | Self::Body | Self::Hands | Self::Shoulder => {
                "GPU · меняется состав видимого кадра. Тени и вторичная геометрия сохраняются."
            }
            _ => "CPU · преобразование ввода или камеры на фиксированном шаге.",
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
