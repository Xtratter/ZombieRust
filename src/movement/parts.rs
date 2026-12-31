use super::Rig;
use crate::sim::{Pose, STAND};
use glam::{Mat3, Quat, Vec3, vec3};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Part {
    pub center: Vec3,
    pub rotation: Quat,
    pub half: Vec3,
}

impl Part {
    pub fn axes(self) -> [Vec3; 3] {
        [Vec3::X, Vec3::Y, Vec3::Z].map(|v| self.rotation * v)
    }
}

impl Rig {
    // Размеры идут непосредственно в меш. Аудит проверяет именно эти объёмы.
    pub(crate) fn leg_parts(self, pose: Pose, pelvis: Vec3, i: usize) -> [Part; 3] {
        let h = pose.height / STAND;
        let points = self.leg(pose, pelvis, i);
        let forward = Quat::from_rotation_y(pose.yaw) * Vec3::Z;
        let segments = [0, 1].map(|j| {
            let delta = points[j] - points[j + 1];
            let axis = delta.normalize_or_zero();
            let right = axis.cross(forward).normalize_or_zero();
            Part {
                center: (points[j] + points[j + 1]) * 0.5,
                rotation: Quat::from_mat3(&Mat3::from_cols(right, axis, right.cross(axis))),
                half: vec3(
                    if j == 0 { 0.18 } else { 0.165 },
                    delta.length() + 0.055 * h,
                    0.19,
                ) * 0.5,
            }
        });
        let shoe = self.feet[i];
        [
            segments[0],
            segments[1],
            Part {
                center: shoe.sole + shoe.rotation * Vec3::Y * (0.09 * h),
                rotation: shoe.rotation,
                half: vec3(0.095, 0.09 * h, 0.18),
            },
        ]
    }
}
