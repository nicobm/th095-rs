//! Published camera and fog state shared by ANM 3D/photo rendering.

use crate::core::fmath;
use crate::core::types::{Float3, Matrix};
use crate::out::drawlist::Rect;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StageFog {
    pub start: f32,
    pub end: f32,
    pub blue: f32,
    pub green: f32,
    pub red: f32,
    pub alpha: f32,
    pub packed_color: u32,
}

impl StageFog {
    pub fn new(start: f32, end: f32, blue: f32, green: f32, red: f32, alpha: f32) -> Self {
        Self::default().set(start, end, blue, green, red, alpha)
    }

    pub fn set(mut self, start: f32, end: f32, blue: f32, green: f32, red: f32, alpha: f32) -> Self {
        self.start = start;
        self.end = end;
        self.blue = blue;
        self.green = green;
        self.red = red;
        self.alpha = alpha;
        let bytes = [
            blue as i32 as u8,
            green as i32 as u8,
            red as i32 as u8,
            alpha as i32 as u8,
        ];
        self.packed_color = u32::from_le_bytes(bytes);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageCamera {
    pub position: Float3,
    pub direction: Float3,
    pub up: Float3,
    pub normalized_direction: Float3,
    pub camera_right: Float3,
    pub rocking_offset: Float3,
    pub value_048: f32,
    pub view_matrix: Matrix,
    pub projection_matrix: Matrix,
    pub viewport: Rect,
    pub viewport_min_z: f32,
    pub viewport_max_z: f32,
    pub value_0e4: u32,
    pub value_0e8: f32,
    pub value_0ec: f32,
    pub position_delta: Float3,
    pub fog: StageFog,
}

impl Default for StageCamera {
    fn default() -> Self {
        Self {
            position: Float3::new(0.0, 0.0, 1000.0),
            direction: Float3::ZERO,
            up: Float3::new(0.0, 1.0, 0.0),
            normalized_direction: Float3::ZERO,
            camera_right: Float3::ZERO,
            rocking_offset: Float3::ZERO,
            value_048: std::f32::consts::FRAC_PI_6,
            view_matrix: Matrix::identity(),
            projection_matrix: Matrix::identity(),
            viewport: Rect::PLAYFIELD,
            viewport_min_z: 0.0,
            viewport_max_z: 1.0,
            value_0e4: 0,
            value_0e8: 0.0,
            value_0ec: 0.0,
            position_delta: Float3::ZERO,
            fog: StageFog::default(),
        }
    }
}

impl StageCamera {
    pub fn secondary_default() -> Self {
        Self {
            position: Float3::new(0.0, 0.0, 1000.0),
            direction: Float3::ZERO,
            up: Float3::new(0.0, 1.0, 0.0),
            value_048: std::f32::consts::FRAC_PI_6,
            viewport: Rect::new(0.0, 0.0, 640.0, 480.0),
            viewport_min_z: 0.0,
            viewport_max_z: 1.0,
            value_0e4: 1,
            rocking_offset: Float3::ZERO,
            ..Self::default()
        }
    }

    pub fn reset_published_cameras() -> (Self, Self) {
        (Self::default(), Self::secondary_default())
    }

    /// `Supervisor::ApplyBackgroundViewport` / `ConfigureGameplayViewport`:
    /// rebuild the view/projection matrices from camera position, look-at and
    /// up vectors, aspect, and FOV.
    pub fn configure(&mut self) {
        let eye = self.position.add(self.rocking_offset);
        let at = eye.add(self.direction);
        self.view_matrix = look_at_lh(eye, at, self.up);
        let aspect = if self.viewport.h > 0.0 {
            self.viewport.w / self.viewport.h
        } else {
            1.0
        };
        self.projection_matrix = perspective_fov_lh(self.value_048, aspect, 30.0, 1800.0);
        let cross = [
            self.direction.y * self.up.z - self.direction.z * self.up.y,
            self.direction.z * self.up.x - self.direction.x * self.up.z,
            self.direction.x * self.up.y - self.direction.y * self.up.x,
        ];
        let len = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
        self.camera_right = if len != 0.0 {
            Float3::new(cross[0] / len, cross[1] / len, cross[2] / len)
        } else {
            Float3::ZERO
        };
    }

    /// D3D `D3DXVec3Project`.
    pub fn project(&self, p: Float3, world: &Matrix) -> Float3 {
        let v = world.transform_point(p);
        let f = &self.view_matrix.values;
        let vx = v.x * f[0] + v.y * f[4] + v.z * f[8] + f[12];
        let vy = v.x * f[1] + v.y * f[5] + v.z * f[9] + f[13];
        let vz = v.x * f[2] + v.y * f[6] + v.z * f[10] + f[14];
        let vw = v.x * f[3] + v.y * f[7] + v.z * f[11] + f[15];
        let p = &self.projection_matrix.values;
        let px = vx * p[0] + vy * p[4] + vz * p[8] + vw * p[12];
        let py = vx * p[1] + vy * p[5] + vz * p[9] + vw * p[13];
        let pz = vx * p[2] + vy * p[6] + vz * p[10] + vw * p[14];
        let pw = vx * p[3] + vy * p[7] + vz * p[11] + vw * p[15];
        if pw == 0.0 {
            return Float3::new(0.0, 0.0, 0.0);
        }
        Float3::new(
            (px / pw + 1.0) * 0.5 * self.viewport.w + self.viewport.x,
            (1.0 - py / pw) * 0.5 * self.viewport.h + self.viewport.y,
            pz / pw,
        )
    }
}

pub fn look_at_lh(eye: Float3, at: Float3, up: Float3) -> Matrix {
    let z = at.sub(eye);
    let z = if z.length() != 0.0 {
        z.scale(1.0 / z.length())
    } else {
        Float3::ZERO
    };
    let x = [
        up.y * z.z - up.z * z.y,
        up.z * z.x - up.x * z.z,
        up.x * z.y - up.y * z.x,
    ];
    let x_len = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
    let (x0, x1, x2) = if x_len != 0.0 {
        (x[0] / x_len, x[1] / x_len, x[2] / x_len)
    } else {
        (0.0, 0.0, 0.0)
    };
    let y = [
        z.y * x2 - z.z * x1,
        z.z * x0 - z.x * x2,
        z.x * x1 - z.y * x0,
    ];
    Matrix {
        values: [
            x0,
            y[0],
            z.x,
            0.0,
            x1,
            y[1],
            z.y,
            0.0,
            x2,
            y[2],
            z.z,
            0.0,
            -(x0 * eye.x + x1 * eye.y + x2 * eye.z),
            -(y[0] * eye.x + y[1] * eye.y + y[2] * eye.z),
            -(z.x * eye.x + z.y * eye.y + z.z * eye.z),
            1.0,
        ],
    }
}

pub fn perspective_fov_lh(fov: f32, aspect: f32, near: f32, far: f32) -> Matrix {
    let y_scale = fmath::cos_f(fov * 0.5) / fmath::sin_f(fov * 0.5);
    let x_scale = if aspect != 0.0 {
        y_scale / aspect
    } else {
        y_scale
    };
    let range = far / (far - near);
    Matrix {
        values: [
            x_scale,
            0.0,
            0.0,
            0.0,
            0.0,
            y_scale,
            0.0,
            0.0,
            0.0,
            0.0,
            range,
            1.0,
            0.0,
            0.0,
            -range * near,
            0.0,
        ],
    }
}
