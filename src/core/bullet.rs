//! `BulletManager.cpp`: TH095 photography bullets (0x640-slot rotating pool,
//! 18-record transform program, six draw buckets, capture and nearby scoring).

use crate::core::anm::{AnmManager, AnmVm, LoadedId};
use crate::core::fmath;
use crate::core::player::{
    PhotoPlayer, photo_to_screen,
};
use crate::core::sound::SoundQueue;
use crate::core::task::PhotoTask;
use crate::core::timer::{Timer, anm_game_speed};
use crate::core::types::Float3;
use crate::out::drawlist::Recorder;

pub const PHOTO_BULLET_POOL_CAPACITY: usize = 0x640;
pub const PHOTO_BULLET_DRAW_BUCKET_COUNT: usize = 6;
pub const PHOTO_BULLET_TRANSFORM_PROGRAM_CAPACITY: usize = 18;
pub const PHOTO_BULLET_TRANSFORM_SLOT_COUNT: usize = 7;

pub const PHOTO_BULLET_KEEP_ANGLE: f32 = -990.0;
pub const PHOTO_BULLET_KEEP_SPEED: f32 = -999.0;
pub const PHOTO_BULLET_WIDTH_TINY: f32 = 8.0;
pub const PHOTO_BULLET_WIDTH_SMALL: f32 = 16.0;
pub const PHOTO_BULLET_WIDTH_MEDIUM: f32 = 32.0;
pub const PHOTO_BULLET_WIDTH_LARGE: f32 = 64.0;

pub const PHOTO_BULLET_STATE_INACTIVE: u16 = 0;
pub const PHOTO_BULLET_STATE_ACTIVE: u16 = 1;
pub const PHOTO_BULLET_STATE_SPAWN_TRANSITION: u16 = 2;
pub const PHOTO_BULLET_STATE_DESPAWN_TRANSITION: u16 = 3;

pub const PHOTO_BULLET_SLOT_DECELERATION: usize = 0;
pub const PHOTO_BULLET_SLOT_VECTOR_ACCELERATION: usize = 1;
pub const PHOTO_BULLET_SLOT_POLAR_ACCELERATION: usize = 2;
pub const PHOTO_BULLET_SLOT_DIRECTION_CHANGE: usize = 3;
pub const PHOTO_BULLET_SLOT_BOUNDARY_BOUNCE: usize = 4;
pub const PHOTO_BULLET_SLOT_WAIT: usize = 5;
pub const PHOTO_BULLET_SLOT_WRAP: usize = 6;

pub const PHOTO_BULLET_TRANSFORM_NONE: u32 = 0;
pub const PHOTO_BULLET_TRANSFORM_DECELERATE: u32 = 0x0000_0001;
pub const PHOTO_BULLET_TRANSFORM_SPAWN_FAST: u32 = 0x0000_0002;
pub const PHOTO_BULLET_TRANSFORM_SPAWN_NORMAL: u32 = 0x0000_0004;
pub const PHOTO_BULLET_TRANSFORM_SPAWN_SLOW: u32 = 0x0000_0008;
pub const PHOTO_BULLET_TRANSFORM_ACCELERATE_VECTOR: u32 = 0x0000_0010;
pub const PHOTO_BULLET_TRANSFORM_ACCELERATE_POLAR: u32 = 0x0000_0020;
pub const PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE: u32 = 0x0000_0040;
pub const PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED: u32 = 0x0000_0080;
pub const PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE: u32 = 0x0000_0100;
pub const PHOTO_BULLET_TRANSFORM_PLAY_SPAWN_SOUND: u32 = 0x0000_0200;
pub const PHOTO_BULLET_TRANSFORM_BOUNCE_ALL_EDGES: u32 = 0x0000_0400;
pub const PHOTO_BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM: u32 = 0x0000_0800;
pub const PHOTO_BULLET_TRANSFORM_CANCEL_IMMUNE: u32 = 0x0000_1000;
pub const PHOTO_BULLET_TRANSFORM_SET_CULL_DELAY: u32 = 0x0000_2000;
pub const PHOTO_BULLET_TRANSFORM_SET_SPRITE: u32 = 0x0000_4000;
pub const PHOTO_BULLET_TRANSFORM_WAIT: u32 = 0x0000_8000;
pub const PHOTO_BULLET_TRANSFORM_DESPAWN: u32 = 0x0001_0000;
pub const PHOTO_BULLET_TRANSFORM_PLAY_SOUND: u32 = 0x0002_0000;
pub const PHOTO_BULLET_TRANSFORM_WRAP_X: u32 = 0x0010_0000;
pub const PHOTO_BULLET_TRANSFORM_WRAP_Y: u32 = 0x0020_0000;
pub const PHOTO_BULLET_TRANSFORM_SPAWN_CHILD_PATTERN: u32 = 0x0040_0000;
pub const PHOTO_BULLET_TRANSFORM_SET_OWNER_TAG: u32 = 0x0100_0000;
pub const PHOTO_BULLET_TRANSFORM_JUMP: u32 = 0x0200_0000;

pub const PHOTO_BULLET_AIM_FAN_AIMED: u16 = 0;
pub const PHOTO_BULLET_AIM_FAN: u16 = 1;
pub const PHOTO_BULLET_AIM_CIRCLE_AIMED: u16 = 2;
pub const PHOTO_BULLET_AIM_CIRCLE: u16 = 3;
pub const PHOTO_BULLET_AIM_OFFSET_CIRCLE_AIMED: u16 = 4;
pub const PHOTO_BULLET_AIM_OFFSET_CIRCLE: u16 = 5;
pub const PHOTO_BULLET_AIM_RANDOM_ANGLE: u16 = 6;
pub const PHOTO_BULLET_AIM_RANDOM_SPEED: u16 = 7;
pub const PHOTO_BULLET_AIM_RANDOM: u16 = 8;

pub const PHOTO_BULLET_ANM_INTERRUPT_DESPAWN: i16 = 1;
pub const PHOTO_BULLET_ANM_INTERRUPT_ACTIVATE: i16 = 2;
pub const PHOTO_BULLET_ANM_INTERRUPT_SPAWN_FAST: i16 = 7;
pub const PHOTO_BULLET_ANM_INTERRUPT_SPAWN_NORMAL: i16 = 8;
pub const PHOTO_BULLET_ANM_INTERRUPT_SPAWN_SLOW: i16 = 9;

pub const PHOTO_BULLET_NO_TRANSFORM_SOUND: i32 = -1;
pub const PHOTO_BULLET_DEPTH: f32 = 0.1;
pub const PHOTO_BULLET_SPAWN_REWIND_FRAMES: f32 = 4.0;
pub const PHOTO_BULLET_DECELERATION_BOOST: f32 = 5.0;
pub const PHOTO_BULLET_STILL_SPEED: f32 = 0.0001;
pub const PHOTO_BULLET_DECELERATION_FRAMES: i32 = 16;
pub const PHOTO_NEARBY_MEDIUM_BULLET_COUNT: i32 = 4;
pub const PHOTO_NEARBY_LARGE_BULLET_COUNT: i32 = 10;

pub const BULLET_ANM_SCRIPT_PROJECTILE_REMOVAL_PARTICLE: i32 = 0x126;

pub const PHOTO_BULLET_SCRIPT_BASES: [i32; 24] = [
    0, 16, 32, 48, 64, 80, 96, 111, 127, 143, 159, 175, 211, 219, 227, 235, 243, 283, 296,
    251, 259, 267, 275, 191,
];
pub const PHOTO_BULLET_COLLISION_SIZES: [f32; 24] = [
    4.0, 6.0, 6.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 0.0, 4.0, 6.0, 10.0, 8.0, 8.0, 8.0, 8.0,
    28.0, 6.0, 10.0, 8.0, 8.0, 8.0, 6.0,
];
pub const PHOTO_BULLET_DRAW_BUCKET_INDICES: [i32; 24] = [
    5, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 3, 1, 2, 1, 2, 2, 0, 2, 2, 2, 1, 2, 3,
];
pub const PHOTO_BULLET_COLORS_16: [u32; 16] = [
    0xff80_8080, 0xffff_1010, 0xffff_1010, 0xff80_1080, 0xff80_1080, 0xff10_10ff,
    0xff10_10ff, 0xff10_8080, 0xff10_8080, 0xff10_ff10, 0xff10_ff10, 0xff10_ff10,
    0xff80_8010, 0xff80_8010, 0xff80_8010, 0xff80_8080,
];
pub const PHOTO_BULLET_COLORS_8: [u32; 8] =
    [0xff80_8080, 0xffff_1010, 0xff80_1080, 0xff10_10ff, 0xff10_8080, 0xff10_ff10, 0xff80_8010, 0xff80_8080];
pub const PHOTO_BULLET_COLORS_4: [u32; 4] = [0xffff_1010, 0xff10_10ff, 0xff10_ff10, 0xff80_8010];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TransformPayload {
    pub words: [u32; 4],
}

impl TransformPayload {
    pub fn from_f32_f32_i32_i32(f0: f32, f1: f32, i2: i32, i3: i32) -> Self {
        Self {
            words: [f0.to_bits(), f1.to_bits(), i2 as u32, i3 as u32],
        }
    }
    pub fn f0(&self) -> f32 {
        f32::from_bits(self.words[0])
    }
    pub fn f1(&self) -> f32 {
        f32::from_bits(self.words[1])
    }
    pub fn i2(&self) -> i32 {
        self.words[2] as i32
    }
    pub fn i3(&self) -> i32 {
        self.words[3] as i32
    }
    pub fn set_f0(&mut self, v: f32) {
        self.words[0] = v.to_bits();
    }
    pub fn set_f1(&mut self, v: f32) {
        self.words[1] = v.to_bits();
    }
    pub fn set_i2(&mut self, v: i32) {
        self.words[2] = v as u32;
    }
    pub fn set_i3(&mut self, v: i32) {
        self.words[3] = v as u32;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhotoBulletTransformRecord {
    pub payload: TransformPayload,
    pub kind: u32,
    pub allow_while_active: i32,
}

#[derive(Clone, Debug)]
pub struct PhotoBulletSpawnDescriptor {
    pub bullet_type: i16,
    pub color: i16,
    pub position: Float3,
    pub angle: f32,
    pub angle_step: f32,
    pub speed1: f32,
    pub speed2: f32,
    pub transforms: [PhotoBulletTransformRecord; PHOTO_BULLET_TRANSFORM_PROGRAM_CAPACITY],
    pub laser_fields: [u8; 0x24],
    pub count1: i16,
    pub count2: i16,
    pub aim_mode: u16,
    pub unknown1fa: u16,
    pub transform_flags: u32,
    pub spawn_sound: i32,
    pub transform_sound: i32,
    pub transform_start_index: i32,
}

impl Default for PhotoBulletSpawnDescriptor {
    fn default() -> Self {
        Self {
            bullet_type: 0,
            color: 0,
            position: Float3::ZERO,
            angle: 0.0,
            angle_step: 0.0,
            speed1: 0.0,
            speed2: 0.0,
            transforms: [PhotoBulletTransformRecord::default(); PHOTO_BULLET_TRANSFORM_PROGRAM_CAPACITY],
            laser_fields: [0; 0x24],
            count1: 0,
            count2: 0,
            aim_mode: 0,
            unknown1fa: 0,
            transform_flags: 0,
            spawn_sound: 0,
            transform_sound: PHOTO_BULLET_NO_TRANSFORM_SOUND,
            transform_start_index: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PhotoBulletTransformState {
    pub timer: Timer,
    pub a: f32,
    pub b: f32,
    pub vector: Float3,
    pub duration: i32,
    pub extra: i32,
    pub completed: i32,
}

impl Default for PhotoBulletTransformState {
    fn default() -> Self {
        Self {
            timer: Timer::new(),
            a: 0.0,
            b: 0.0,
            vector: Float3::ZERO,
            duration: 0,
            extra: 0,
            completed: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PhotoBullet {
    // control bitfield
    pub capture_disabled: bool,
    pub collidable: bool,
    pub vm: AnmVm,
    pub position: Float3,
    pub velocity: Float3,
    pub acceleration: Float3,
    pub speed: f32,
    pub angle: f32,
    pub collision_size: Float3,
    pub state_timer: Timer,
    pub active_timer: Timer,
    pub owner_tag: i32,
    pub offscreen_cull_delay_frames: i32,
    pub active_transform_flags: u32,
    pub transform_flags: u32,
    pub state: u16,
    pub transform_sound: i32,
    pub transform_index: i32,
    pub draw_bucket_index: i32,
    pub transforms: [PhotoBulletTransformRecord; PHOTO_BULLET_TRANSFORM_PROGRAM_CAPACITY],
    pub transform_states: [PhotoBulletTransformState; PHOTO_BULLET_TRANSFORM_SLOT_COUNT],
    pub bullet_type: i16,
    pub color: i16,
}

impl Default for PhotoBullet {
    fn default() -> Self {
        Self {
            capture_disabled: false,
            collidable: false,
            vm: AnmVm::default(),
            position: Float3::ZERO,
            velocity: Float3::ZERO,
            acceleration: Float3::ZERO,
            speed: 0.0,
            angle: 0.0,
            collision_size: Float3::ZERO,
            state_timer: Timer::new(),
            active_timer: Timer::new(),
            owner_tag: 0,
            offscreen_cull_delay_frames: 0,
            active_transform_flags: 0,
            transform_flags: 0,
            state: PHOTO_BULLET_STATE_INACTIVE,
            transform_sound: PHOTO_BULLET_NO_TRANSFORM_SOUND,
            transform_index: 0,
            draw_bucket_index: 0,
            transforms: [PhotoBulletTransformRecord::default(); PHOTO_BULLET_TRANSFORM_PROGRAM_CAPACITY],
            transform_states: std::array::from_fn(|_| PhotoBulletTransformState::default()),
            bullet_type: 0,
            color: 0,
        }
    }
}

impl PhotoBullet {
    pub fn deactivate(&mut self) {
        self.state = PHOTO_BULLET_STATE_INACTIVE;
        self.state_timer = Timer::new();
        self.active_timer = Timer::new();
    }

    pub fn begin_despawn(&mut self) -> bool {
        if self.state == PHOTO_BULLET_STATE_SPAWN_TRANSITION
            || self.state == PHOTO_BULLET_STATE_ACTIVE
        {
            self.state = PHOTO_BULLET_STATE_DESPAWN_TRANSITION;
            self.vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_DESPAWN;
            self.state_timer = Timer::new();
            true
        } else {
            false
        }
    }

    fn is_outside_playfield(&self, width: f32, height: f32) -> bool {
        let p = self.position;
        p.x + width <= -crate::core::player::PLAYFIELD_HALF_WIDTH
            || p.x - width >= crate::core::player::PLAYFIELD_HALF_WIDTH
            || p.y + height <= 0.0
            || p.y - height >= crate::core::player::PLAYFIELD_HEIGHT
    }

    fn update_deceleration(&mut self) {
        let state = &mut self.transform_states[PHOTO_BULLET_SLOT_DECELERATION];
        if state.timer.current <= PHOTO_BULLET_DECELERATION_FRAMES {
            let magnitude = PHOTO_BULLET_DECELERATION_BOOST
                - (PHOTO_BULLET_DECELERATION_BOOST * state.timer.current as f32)
                    / PHOTO_BULLET_DECELERATION_FRAMES as f32;
            self.velocity.from_angle_magnitude(self.angle, magnitude + self.speed);
        } else {
            self.active_transform_flags ^= PHOTO_BULLET_TRANSFORM_DECELERATE;
        }
        self.transform_states[PHOTO_BULLET_SLOT_DECELERATION].timer.tick();
    }

    fn update_vector_acceleration(&mut self) {
        let state = &mut self.transform_states[PHOTO_BULLET_SLOT_VECTOR_ACCELERATION];
        if state.timer.current >= state.duration {
            self.active_transform_flags &= !PHOTO_BULLET_TRANSFORM_ACCELERATE_VECTOR;
        } else {
            let speed = anm_game_speed();
            self.speed += speed * state.a;
            let vec = state.vector;
            self.velocity.x += vec.x * speed;
            self.velocity.y += vec.y * speed;
            self.velocity.z += vec.z * speed;
            if self.velocity.x.abs() > PHOTO_BULLET_STILL_SPEED
                || self.velocity.y.abs() > PHOTO_BULLET_STILL_SPEED
            {
                self.angle = fmath::atan2_f(self.velocity.y, self.velocity.x);
            }
        }
        self.transform_states[PHOTO_BULLET_SLOT_VECTOR_ACCELERATION].timer.tick();
    }

    fn update_polar_acceleration(&mut self) {
        let speed = anm_game_speed();
        let state = &self.transform_states[PHOTO_BULLET_SLOT_POLAR_ACCELERATION];
        if state.timer.current >= state.duration {
            self.active_transform_flags &= !PHOTO_BULLET_TRANSFORM_ACCELERATE_POLAR;
        } else {
            let angle_delta = state.b;
            let speed_delta = state.a;
            self.angle = fmath::add_normalize_angle(self.angle, speed * angle_delta);
            self.speed += speed * speed_delta;
            self.velocity.from_angle_magnitude(self.angle, self.speed);
        }
        self.transform_states[PHOTO_BULLET_SLOT_POLAR_ACCELERATION].timer.tick();
    }

    fn update_relative_direction_change(&mut self, sound: &mut SoundQueue) {
        let interval = self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].duration;
        let current = self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].timer.current;
        let magnitude;
        if current >= interval {
            if self.transform_sound >= 0 {
                sound.queue_effect(self.transform_sound, 0);
            }
            let st = &mut self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE];
            st.completed += 1;
            if st.completed >= st.extra {
                self.active_transform_flags &= !PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE;
            }
            self.angle += st.b;
            self.speed = st.a;
            magnitude = self.speed;
            self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].timer.set_current(0);
        } else {
            let st = &self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE];
            magnitude = self.speed - (st.timer.current as f32 * self.speed) / interval as f32;
        }
        self.velocity.from_angle_magnitude(self.angle, magnitude);
        self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].timer.tick();
    }

    fn update_absolute_direction_change(&mut self, sound: &mut SoundQueue) {
        let interval = self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].duration;
        let current = self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].timer.current;
        let magnitude;
        if current >= interval {
            if self.transform_sound >= 0 {
                sound.queue_effect(self.transform_sound, 0);
            }
            let st = &mut self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE];
            st.completed += 1;
            if st.completed >= st.extra {
                self.active_transform_flags &= !PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE;
            }
            self.angle = st.b;
            self.speed = st.a;
            magnitude = self.speed;
            self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].timer.set_current(0);
        } else {
            let st = &self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE];
            magnitude = self.speed - (st.timer.current as f32 * self.speed) / interval as f32;
        }
        self.velocity.from_angle_magnitude(self.angle, magnitude);
        self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].timer.tick();
    }

    fn update_aimed_direction_change(&mut self, player: &PhotoPlayer, sound: &mut SoundQueue) {
        let interval = self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].duration;
        let current = self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].timer.current;
        let magnitude;
        if current >= interval {
            if self.transform_sound >= 0 {
                sound.queue_effect(self.transform_sound, 0);
            }
            let st = &mut self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE];
            st.completed += 1;
            if st.completed >= st.extra {
                self.active_transform_flags &= !PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED;
            }
            let angle_to_player = player.angle_from_point(self.position);
            self.angle = fmath::add_normalize_angle(angle_to_player, st.b);
            self.speed = st.a;
            magnitude = self.speed;
            self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].timer.set_current(0);
        } else {
            let st = &self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE];
            magnitude = self.speed - (st.timer.current as f32 * self.speed) / interval as f32;
        }
        self.velocity.from_angle_magnitude(self.angle, magnitude);
        self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE].timer.tick();
    }

    fn update_boundary_bounce(&mut self, sound: &mut SoundQueue) {
        if self.is_outside_playfield(0.0, 0.0) {
            if self.transform_sound >= 0 {
                sound.queue_effect(self.transform_sound, 0);
            }
            if self.position.x < -crate::core::player::PLAYFIELD_HALF_WIDTH
                || self.position.x >= crate::core::player::PLAYFIELD_HALF_WIDTH
            {
                self.angle = -self.angle - fmath::PI;
                self.angle = fmath::add_normalize_angle(self.angle, 0.0);
            }
            if self.position.y < 0.0
                || (self.position.y >= crate::core::player::PLAYFIELD_HEIGHT
                    && (self.active_transform_flags & PHOTO_BULLET_TRANSFORM_BOUNCE_ALL_EDGES) != 0)
            {
                self.angle = -self.angle;
            }
            let magnitude = self.transform_states[PHOTO_BULLET_SLOT_BOUNDARY_BOUNCE].a;
            self.velocity.from_angle_magnitude(self.angle, magnitude);
            let st = &mut self.transform_states[PHOTO_BULLET_SLOT_BOUNDARY_BOUNCE];
            st.completed += 1;
            if st.completed >= st.extra {
                self.active_transform_flags &= !(PHOTO_BULLET_TRANSFORM_BOUNCE_ALL_EDGES
                    | PHOTO_BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM);
            }
        }
    }

    fn update_horizontal_wrap(&mut self) {
        if self.position.x < -crate::core::player::PLAYFIELD_HALF_WIDTH {
            self.position.x += crate::core::player::PLAYFIELD_WIDTH;
        } else if self.position.x > crate::core::player::PLAYFIELD_HALF_WIDTH {
            self.position.x -= crate::core::player::PLAYFIELD_WIDTH;
        }
        if self.transform_states[PHOTO_BULLET_SLOT_WRAP].timer.current <= 0 {
            self.active_transform_flags ^= PHOTO_BULLET_TRANSFORM_WRAP_X;
        } else {
            self.transform_states[PHOTO_BULLET_SLOT_WRAP].timer.decrement(1);
        }
    }

    fn update_vertical_wrap(&mut self) {
        if self.position.y < 0.0 {
            self.position.y += crate::core::player::PLAYFIELD_HEIGHT;
        } else if self.position.y > crate::core::player::PLAYFIELD_HEIGHT {
            self.position.y -= crate::core::player::PLAYFIELD_HEIGHT;
        }
        if self.transform_states[PHOTO_BULLET_SLOT_WRAP].timer.current <= 0 {
            self.active_transform_flags ^= PHOTO_BULLET_TRANSFORM_WRAP_Y;
        } else {
            self.transform_states[PHOTO_BULLET_SLOT_WRAP].timer.decrement(1);
        }
    }

    /// `PhotoBullet::AdvanceTransformProgram` (0x406??). Child pattern spawns
    /// are queued in `pending_children` so the pool borrow is released before
    /// spawning.
    pub fn advance_transform_program(
        &mut self,
        anm: &mut AnmManager,
        bullet_anm: LoadedId,
        sound: &mut SoundQueue,
        pending_children: &mut Vec<PhotoBulletSpawnDescriptor>,
    ) {
        loop {
            if self.transform_index < 0
                || self.transform_index as usize >= PHOTO_BULLET_TRANSFORM_PROGRAM_CAPACITY
            {
                return;
            }
            let idx = self.transform_index as usize;
            let record = self.transforms[idx];
            if record.kind == PHOTO_BULLET_TRANSFORM_NONE {
                return;
            }
            if record.allow_while_active == 0 && self.active_transform_flags != 0 {
                return;
            }
            if (self.transform_flags & record.kind) == 0 {
                self.transform_index += 1;
                continue;
            }
            match record.kind {
                PHOTO_BULLET_TRANSFORM_DECELERATE => {
                    self.active_transform_flags |= PHOTO_BULLET_TRANSFORM_DECELERATE;
                    self.transform_states[PHOTO_BULLET_SLOT_DECELERATION].timer = Timer::new();
                    self.transform_states[PHOTO_BULLET_SLOT_DECELERATION].vector.z = 0.0;
                }
                PHOTO_BULLET_TRANSFORM_ACCELERATE_VECTOR => {
                    self.active_transform_flags |= PHOTO_BULLET_TRANSFORM_ACCELERATE_VECTOR;
                    let st = &mut self.transform_states[PHOTO_BULLET_SLOT_VECTOR_ACCELERATION];
                    st.a = record.payload.f0();
                    st.b = if record.payload.f1() > PHOTO_BULLET_KEEP_ANGLE {
                        record.payload.f1()
                    } else {
                        self.angle
                    };
                    st.timer = Timer::new();
                    st.duration = record.payload.i2();
                    st.vector.from_angle_magnitude(st.b, st.a);
                    if self.transform_index != 0 && self.transform_sound >= 0 {
                        sound.queue_effect(self.transform_sound, 0);
                    }
                }
                PHOTO_BULLET_TRANSFORM_ACCELERATE_POLAR => {
                    self.active_transform_flags |= PHOTO_BULLET_TRANSFORM_ACCELERATE_POLAR;
                    let st = &mut self.transform_states[PHOTO_BULLET_SLOT_POLAR_ACCELERATION];
                    st.a = record.payload.f0();
                    st.b = record.payload.f1();
                    st.timer = Timer::new();
                    st.duration = record.payload.i2();
                    if self.transform_index != 0 && self.transform_sound >= 0 {
                        sound.queue_effect(self.transform_sound, 0);
                    }
                }
                PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE
                | PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED
                | PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE => {
                    self.active_transform_flags |= record.kind;
                    let st = &mut self.transform_states[PHOTO_BULLET_SLOT_DIRECTION_CHANGE];
                    st.b = record.payload.f0();
                    st.a = if record.payload.f1() > PHOTO_BULLET_KEEP_SPEED {
                        record.payload.f1()
                    } else {
                        self.speed
                    };
                    st.timer = Timer::new();
                    st.duration = record.payload.i2();
                    st.extra = record.payload.i3();
                    st.completed = 0;
                }
                PHOTO_BULLET_TRANSFORM_BOUNCE_ALL_EDGES
                | PHOTO_BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM => {
                    self.active_transform_flags |= record.kind;
                    let speed = if record.payload.f0() >= 0.0 {
                        record.payload.f0()
                    } else {
                        self.speed
                    };
                    let st = &mut self.transform_states[PHOTO_BULLET_SLOT_BOUNDARY_BOUNCE];
                    st.a = speed;
                    st.extra = record.payload.i2();
                    st.completed = 0;
                }
                PHOTO_BULLET_TRANSFORM_WRAP_X | PHOTO_BULLET_TRANSFORM_WRAP_Y => {
                    self.active_transform_flags |= record.kind;
                    self.transform_states[PHOTO_BULLET_SLOT_WRAP].timer.set_current(record.payload.i2());
                }
                PHOTO_BULLET_TRANSFORM_WAIT => {
                    self.active_transform_flags |= PHOTO_BULLET_TRANSFORM_WAIT;
                    self.transform_states[PHOTO_BULLET_SLOT_WAIT].timer.set_current(record.payload.i2());
                }
                PHOTO_BULLET_TRANSFORM_SET_CULL_DELAY => {
                    self.offscreen_cull_delay_frames = record.payload.i2();
                    self.transform_index += 1;
                    continue;
                }
                PHOTO_BULLET_TRANSFORM_SET_SPRITE => {
                    let type_idx = record.payload.i2();
                    let base = PHOTO_BULLET_SCRIPT_BASES
                        .get(type_idx as usize)
                        .copied()
                        .unwrap_or(0);
                    anm.initialize_vm_ref(&mut self.vm, bullet_anm, base + record.payload.i3());
                    self.transform_index += 1;
                    continue;
                }
                PHOTO_BULLET_TRANSFORM_DESPAWN => {
                    self.state = PHOTO_BULLET_STATE_DESPAWN_TRANSITION;
                }
                PHOTO_BULLET_TRANSFORM_PLAY_SOUND => {
                    sound.queue_cue(record.payload.i2(), self.position.x);
                    self.transform_index += 1;
                    continue;
                }
                PHOTO_BULLET_TRANSFORM_SPAWN_CHILD_PATTERN => {
                    let packed = record.payload.i2() as u32;
                    let mut pattern = PhotoBulletSpawnDescriptor::default();
                    pattern.position = self.position;
                    let fade_parent = packed & 0x8000_0000 != 0;
                    pattern.aim_mode = ((packed & 0x7f00_0000) >> 24) as u16;
                    pattern.bullet_type = ((packed & 0x00ff_0000) >> 16) as i16;
                    pattern.color = ((packed & 0x0000_ff00) >> 8) as i16;
                    pattern.transform_start_index = (packed & 0xff) as i32;
                    pattern.count1 = record.payload.i3() as i16;
                    pattern.speed1 = record.payload.f0();
                    pattern.speed2 = record.payload.f1();
                    let next_idx = idx + 1;
                    if next_idx < PHOTO_BULLET_TRANSFORM_PROGRAM_CAPACITY {
                        let next = self.transforms[next_idx];
                        pattern.count2 = next.payload.i2() as i16;
                        pattern.transform_flags = next.payload.i3() as u32;
                        pattern.angle = next.payload.f0();
                        pattern.angle_step = next.payload.f1();
                    }
                    pattern.transforms = self.transforms;
                    pending_children.push(pattern);
                    self.transform_index += 2;
                    if fade_parent {
                        self.begin_despawn();
                        self.transform_index += 1;
                        return;
                    }
                    continue;
                }
                PHOTO_BULLET_TRANSFORM_SET_OWNER_TAG => {
                    self.owner_tag = record.payload.i2();
                    self.transform_index += 1;
                    continue;
                }
                PHOTO_BULLET_TRANSFORM_JUMP => {
                    self.transform_index = record.payload.i2();
                    continue;
                }
                _ => {}
            }
            // The original `break`s out of the transform switch and runs the
            // single shared ++transformIndex before returning.
            self.transform_index += 1;
            return;
        }
    }
}

#[derive(Clone, Debug)]
pub struct PhotoBulletManager {
    pub bullets: Vec<PhotoBullet>,
    pub bullet_cursor: usize,
    pub draw_buckets: Vec<Vec<usize>>,
    pub capture_position: Float3,
    pub capture_size: Float3,
    pub active_bullet_count: i32,
    pub bullet_anm: Option<LoadedId>,
}

impl Default for PhotoBulletManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PhotoBulletManager {
    pub fn new() -> Self {
        Self {
            bullets: vec![PhotoBullet::default(); PHOTO_BULLET_POOL_CAPACITY],
            bullet_cursor: 0,
            draw_buckets: vec![Vec::new(); PHOTO_BULLET_DRAW_BUCKET_COUNT],
            capture_position: Float3::ZERO,
            capture_size: Float3::ZERO,
            active_bullet_count: 0,
            bullet_anm: None,
        }
    }

    pub fn initialize(&mut self, bullet_anm: LoadedId) {
        self.bullet_anm = Some(bullet_anm);
        self.bullet_cursor = 0;
    }

    fn allocate_bullet(&mut self) -> Option<usize> {
        let cap = self.bullets.len();
        let mut idx = self.bullet_cursor % cap;
        for _ in 0..cap {
            if self.bullets[idx].state == PHOTO_BULLET_STATE_INACTIVE {
                self.bullet_cursor = (idx + 1) % cap;
                return Some(idx);
            }
            idx = (idx + 1) % cap;
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_bullet_pattern(
        &mut self,
        descriptor: &PhotoBulletSpawnDescriptor,
        anm: &mut AnmManager,
        sound: &mut SoundQueue,
        player: &PhotoPlayer,
        task: &PhotoTask,
    ) -> bool {
        let Some(bullet_anm) = self.bullet_anm else {
            return false;
        };
        let angle_to_player = player.angle_from_point(descriptor.position);
        let mut failed = false;
        for index2 in 0..descriptor.count2 as i32 {
            for index1 in 0..descriptor.count1 as i32 {
                if self
                    .spawn_single_bullet(
                        descriptor,
                        index1,
                        index2,
                        angle_to_player,
                        bullet_anm,
                        anm,
                        sound,
                        player,
                        task,
                    )
                    .is_err()
                {
                    failed = true;
                    break;
                }
            }
            if failed {
                break;
            }
        }
        if descriptor.transform_flags & PHOTO_BULLET_TRANSFORM_PLAY_SPAWN_SOUND != 0 {
            let pan = (descriptor.position.x * 1000.0 / crate::core::player::PLAYFIELD_HALF_WIDTH) as i32;
            sound.queue_effect(descriptor.spawn_sound, pan);
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_single_bullet(
        &mut self,
        descriptor: &PhotoBulletSpawnDescriptor,
        index1: i32,
        index2: i32,
        angle_to_player: f32,
        bullet_anm: LoadedId,
        anm: &mut AnmManager,
        sound: &mut SoundQueue,
        player: &PhotoPlayer,
        task: &PhotoTask,
    ) -> Result<(), ()> {
        let Some(index) = self.allocate_bullet() else {
            return Err(());
        };
        let bullet_type = descriptor.bullet_type as usize;
        let script_base = PHOTO_BULLET_SCRIPT_BASES.get(bullet_type).copied().unwrap_or(0);
        let bucket = PHOTO_BULLET_DRAW_BUCKET_INDICES.get(bullet_type).copied().unwrap_or(0);
        let collision_y = PHOTO_BULLET_COLLISION_SIZES.get(bullet_type).copied().unwrap_or(0.0);

        let mut bullet_angle = 0.0f32;
        let mut launch_speed = if descriptor.count2 > 1 {
            descriptor.speed1
                - (descriptor.speed1 - descriptor.speed2) * index2 as f32
                    / descriptor.count2 as f32
        } else {
            descriptor.speed1
        };
        match descriptor.aim_mode {
            PHOTO_BULLET_AIM_FAN_AIMED | PHOTO_BULLET_AIM_FAN => {
                bullet_angle += if descriptor.count1 & 1 != 0 {
                    ((index1 + 1) / 2) as f32 * descriptor.angle_step
                } else {
                    (index1 / 2) as f32 * descriptor.angle_step + descriptor.angle_step * 0.5
                };
                if index1 & 1 != 0 {
                    bullet_angle *= -1.0;
                }
                if descriptor.aim_mode == PHOTO_BULLET_AIM_FAN_AIMED {
                    bullet_angle += angle_to_player;
                }
                bullet_angle += descriptor.angle;
            }
            PHOTO_BULLET_AIM_CIRCLE_AIMED | PHOTO_BULLET_AIM_CIRCLE => {
                if descriptor.aim_mode == PHOTO_BULLET_AIM_CIRCLE_AIMED {
                    bullet_angle += angle_to_player;
                }
                bullet_angle += index1 as f32 * fmath::TWO_PI / descriptor.count1 as f32;
                bullet_angle += index2 as f32 * descriptor.angle_step + descriptor.angle;
            }
            PHOTO_BULLET_AIM_OFFSET_CIRCLE_AIMED | PHOTO_BULLET_AIM_OFFSET_CIRCLE => {
                if descriptor.aim_mode == PHOTO_BULLET_AIM_OFFSET_CIRCLE_AIMED {
                    bullet_angle += angle_to_player;
                }
                bullet_angle += fmath::PI / descriptor.count1 as f32;
                bullet_angle += index1 as f32 * fmath::TWO_PI / descriptor.count1 as f32;
                bullet_angle += descriptor.angle;
            }
            PHOTO_BULLET_AIM_RANDOM_ANGLE => {
                bullet_angle = anm.rng.next_f32_in_range(descriptor.angle - descriptor.angle_step)
                    + descriptor.angle_step;
            }
            PHOTO_BULLET_AIM_RANDOM_SPEED => {
                launch_speed = anm.rng.next_f32_in_range(descriptor.speed1 - descriptor.speed2)
                    + descriptor.speed2;
                bullet_angle += index1 as f32 * fmath::TWO_PI / descriptor.count1 as f32;
                bullet_angle += index2 as f32 * descriptor.angle_step + descriptor.angle;
            }
            PHOTO_BULLET_AIM_RANDOM => {
                bullet_angle = anm.rng.next_f32_in_range(descriptor.angle - descriptor.angle_step)
                    + descriptor.angle_step;
                launch_speed = anm.rng.next_f32_in_range(descriptor.speed1 - descriptor.speed2)
                    + descriptor.speed2;
            }
            _ => {}
        }

        let mut pending_children: Vec<PhotoBulletSpawnDescriptor> = Vec::new();
        {
            let spawned = &mut self.bullets[index];
            *spawned = PhotoBullet::default();
            spawned.state = PHOTO_BULLET_STATE_ACTIVE;
            spawned.capture_disabled = false;
            spawned.collidable = true;
            spawned.speed = launch_speed;
            spawned.angle = fmath::add_normalize_angle(bullet_angle, 0.0);
            spawned.position = descriptor.position;
            spawned.position.z = PHOTO_BULLET_DEPTH;
            spawned.velocity.from_angle_magnitude(bullet_angle, launch_speed);
            spawned.transform_flags = descriptor.transform_flags;
            spawned.color = descriptor.color;
            spawned.bullet_type = descriptor.bullet_type;
            spawned.transform_sound = descriptor.transform_sound;
            spawned.offscreen_cull_delay_frames = 0;
            spawned.collision_size = Float3::new(collision_y, collision_y, 0.0);
            spawned.vm = AnmVm::default();
            spawned.vm.initialize();
            anm.initialize_vm_ref(&mut spawned.vm, bullet_anm, script_base + descriptor.color as i32);
            spawned.draw_bucket_index = bucket;

            if descriptor.transform_flags & PHOTO_BULLET_TRANSFORM_SPAWN_FAST != 0 {
                spawned.vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_SPAWN_FAST;
                spawned.state = PHOTO_BULLET_STATE_SPAWN_TRANSITION;
                spawned.position = spawned.position.sub(spawned.velocity.scale(PHOTO_BULLET_SPAWN_REWIND_FRAMES));
            } else if descriptor.transform_flags & PHOTO_BULLET_TRANSFORM_SPAWN_NORMAL != 0 {
                spawned.vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_SPAWN_NORMAL;
                spawned.state = PHOTO_BULLET_STATE_SPAWN_TRANSITION;
                spawned.position = spawned.position.sub(spawned.velocity.scale(PHOTO_BULLET_SPAWN_REWIND_FRAMES));
            } else if descriptor.transform_flags & PHOTO_BULLET_TRANSFORM_SPAWN_SLOW != 0 {
                spawned.vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_SPAWN_SLOW;
                spawned.state = PHOTO_BULLET_STATE_SPAWN_TRANSITION;
                spawned.position = spawned.position.sub(spawned.velocity.scale(PHOTO_BULLET_SPAWN_REWIND_FRAMES));
            } else {
                spawned.vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_ACTIVATE;
            }
            spawned.transforms = descriptor.transforms;
            spawned.active_transform_flags = 0;
            spawned.transform_index = descriptor.transform_start_index;
            spawned.advance_transform_program(anm, bullet_anm, sound, &mut pending_children);
            anm.execute_standalone_vm(&mut spawned.vm);
        }
        for child in pending_children {
            self.spawn_bullet_pattern(&child, anm, sound, player, task);
        }
        Ok(())
    }

    /// `PhotoBulletManager::CapturePhotoTargets` (0x407820): returns the
    /// indices of bullets inside the capture rectangle.
    pub fn capture_photo_targets(
        &mut self,
        position: Float3,
        size: Float3,
        sound: &mut SoundQueue,
        task: &PhotoTask,
    ) -> Vec<usize> {
        self.capture_position = position;
        self.capture_size = size;
        let half = size.scale(0.5);
        let cap_min = position.sub(half);
        let cap_max = position.add(half);
        let mut out = Vec::new();
        for (i, bullet) in self.bullets.iter().enumerate() {
            if bullet.state == PHOTO_BULLET_STATE_INACTIVE
                || bullet.state == PHOTO_BULLET_STATE_DESPAWN_TRANSITION
                || bullet.capture_disabled
            {
                continue;
            }
            let lower = bullet.position.sub(bullet.collision_size.scale(0.5));
            let upper = bullet.position.add(bullet.collision_size.scale(0.5));
            if upper.x < cap_min.x || lower.x > cap_max.x || upper.y < cap_min.y || lower.y > cap_max.y
            {
                continue;
            }
            out.push(i);
        }
        if !task.photo_sound_suppressed {
            sound.queue_effect(0x0f, 0); // SOUND_PHOTO_CAPTURE_TRANSITION
        }
        out
    }

    /// `PhotoBulletManager::ClearCapturedBullets` (0x407C90). Returns item
    /// spawn positions/colors for the captured rectangle.
    pub fn clear_captured_bullets(
        &mut self,
        anm: &mut AnmManager,
        bullet_anm: LoadedId,
    ) -> Vec<(Float3, u32)> {
        let half = self.capture_size.scale(0.5);
        let lower_bound = self.capture_position.sub(half);
        let upper_bound = self.capture_position.add(half);
        let mut items = Vec::new();
        for bullet in &mut self.bullets {
            if bullet.state == PHOTO_BULLET_STATE_INACTIVE
                || bullet.state == PHOTO_BULLET_STATE_DESPAWN_TRANSITION
                || bullet.capture_disabled
            {
                continue;
            }
            let bl = bullet.position.sub(bullet.collision_size.scale(0.5));
            let bu = bullet.position.add(bullet.collision_size.scale(0.5));
            if bu.x < lower_bound.x || bl.x > upper_bound.x || bu.y < lower_bound.y || bl.y > upper_bound.y
            {
                continue;
            }
            let pos = bullet.position;
            let color = bullet.color;
            let width = bullet.vm.loaded_sprite.map_or(0.0, |s| s.width);
            bullet.deactivate();
            let effect_id = anm.create_vm_at_world(
                bullet_anm,
                BULLET_ANM_SCRIPT_PROJECTILE_REMOVAL_PARTICLE,
                pos,
                0,
            );
            let effect_color = if width <= PHOTO_BULLET_WIDTH_SMALL {
                PHOTO_BULLET_COLORS_16.get(color.max(0) as usize).copied().unwrap_or(0xffff_ffff)
            } else if width <= PHOTO_BULLET_WIDTH_MEDIUM {
                PHOTO_BULLET_COLORS_8.get(color.max(0) as usize).copied().unwrap_or(0xffff_ffff)
            } else {
                PHOTO_BULLET_COLORS_4.get(color.max(0) as usize).copied().unwrap_or(0xffff_ffff)
            };
            if let Some(vm) = anm.get_vm_mut(effect_id) {
                vm.primary_color = crate::core::types::Color::from_argb(effect_color);
            }
            items.push((pos, effect_color));
        }
        items
    }

    pub fn despawn_all_bullets(&mut self) {
        for bullet in &mut self.bullets {
            if bullet.state != PHOTO_BULLET_STATE_INACTIVE
                && bullet.state != PHOTO_BULLET_STATE_DESPAWN_TRANSITION
            {
                bullet.begin_despawn();
            }
        }
    }

    /// `PhotoBulletManager::CountNearbyTargets` (0x408220).
    pub fn count_nearby_targets(&self, position: Float3, radius: f32) -> i32 {
        let radius_sq = radius * radius;
        let mut score = 0i32;
        for bullet in &self.bullets {
            if bullet.state == PHOTO_BULLET_STATE_INACTIVE
                || bullet.state == PHOTO_BULLET_STATE_DESPAWN_TRANSITION
            {
                continue;
            }
            let half = bullet.collision_size.scale(0.5);
            let nearby_min = bullet.position.sub(half);
            let inner_max = Float3::new(
                nearby_min.x,
                nearby_min.y + bullet.collision_size.y,
                nearby_min.z,
            );
            let nearby_max = bullet.position.add(half);
            let lower_inner = Float3::new(
                nearby_max.x,
                nearby_max.y - bullet.collision_size.y,
                nearby_max.z,
            );
            let dist_sq = |p: Float3| (position.x - p.x).powi(2) + (position.y - p.y).powi(2);
            if dist_sq(nearby_min) > radius_sq
                && dist_sq(inner_max) > radius_sq
                && dist_sq(nearby_max) > radius_sq
                && dist_sq(lower_inner) > radius_sq
            {
                continue;
            }
            if let Some(sprite) = bullet.vm.loaded_sprite {
                let w = sprite.width;
                if w <= PHOTO_BULLET_WIDTH_TINY || w <= PHOTO_BULLET_WIDTH_SMALL {
                    score += 1;
                } else if w <= PHOTO_BULLET_WIDTH_MEDIUM {
                    score += PHOTO_NEARBY_MEDIUM_BULLET_COUNT;
                } else if w <= PHOTO_BULLET_WIDTH_LARGE {
                    score += PHOTO_NEARBY_LARGE_BULLET_COUNT;
                }
            }
        }
        score
    }

    /// `PhotoBulletManager::Update` (0x405120).
    pub fn update(
        &mut self,
        anm: &mut AnmManager,
        sound: &mut SoundQueue,
        player: &mut PhotoPlayer,
        task: &PhotoTask,
    ) {
        for b in &mut self.draw_buckets {
            b.clear();
        }
        self.active_bullet_count = 0;
        let Some(bullet_anm) = self.bullet_anm else {
            return;
        };
        let cap = self.bullets.len();
        for i in 0..cap {
            if self.bullets[i].state == PHOTO_BULLET_STATE_INACTIVE {
                continue;
            }
            if task.captured_photo_active || task.photo_transition_active {
                let bucket = self.bullets[i].draw_bucket_index.max(0) as usize;
                self.draw_buckets[bucket.min(PHOTO_BULLET_DRAW_BUCKET_COUNT - 1)].push(i);
                self.active_bullet_count += 1;
                self.bullets[i].state_timer.tick();
                continue;
            }
            let mut collision_hit = false;
            let mut pending_children: Vec<PhotoBulletSpawnDescriptor> = Vec::new();
            {
                let bullet = &mut self.bullets[i];
                if bullet.state == PHOTO_BULLET_STATE_SPAWN_TRANSITION {
                    let speed = anm_game_speed();
                    bullet.position.x += bullet.velocity.x * speed / 2.0;
                    bullet.position.y += bullet.velocity.y * speed / 2.0;
                    bullet.position.z += bullet.velocity.z * speed / 2.0;
                    if bullet.vm.int_var[0] != 0 {
                        bullet.state = PHOTO_BULLET_STATE_ACTIVE;
                    }
                }
                if bullet.state == PHOTO_BULLET_STATE_ACTIVE {
                    bullet.advance_transform_program(anm, bullet_anm, sound, &mut pending_children);
                    let speed = anm_game_speed();
                    let flags = bullet.active_transform_flags;
                    if flags != 0 {
                        if flags & PHOTO_BULLET_TRANSFORM_DECELERATE != 0 {
                            bullet.update_deceleration();
                        }
                        if flags & PHOTO_BULLET_TRANSFORM_ACCELERATE_VECTOR != 0 {
                            bullet.update_vector_acceleration();
                        }
                        if flags & PHOTO_BULLET_TRANSFORM_ACCELERATE_POLAR != 0 {
                            bullet.update_polar_acceleration();
                        }
                        if flags & PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE != 0 {
                            bullet.update_relative_direction_change(sound);
                        }
                        if flags & PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE != 0 {
                            bullet.update_absolute_direction_change(sound);
                        }
                        if flags & PHOTO_BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED != 0 {
                            bullet.update_aimed_direction_change(player, sound);
                        }
                        if flags & (PHOTO_BULLET_TRANSFORM_BOUNCE_ALL_EDGES
                            | PHOTO_BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM)
                            != 0
                        {
                            bullet.update_boundary_bounce(sound);
                        }
                        if flags & PHOTO_BULLET_TRANSFORM_WRAP_X != 0 {
                            bullet.update_horizontal_wrap();
                        }
                        if flags & PHOTO_BULLET_TRANSFORM_WRAP_Y != 0 {
                            bullet.update_vertical_wrap();
                        }
                        if flags & PHOTO_BULLET_TRANSFORM_WAIT != 0 {
                            let st = &mut bullet.transform_states[PHOTO_BULLET_SLOT_WAIT];
                            if st.timer.current <= 0 {
                                bullet.active_transform_flags ^= PHOTO_BULLET_TRANSFORM_WAIT;
                            } else {
                                st.timer.decrement(1);
                            }
                        }
                    }
                    bullet.position.x += bullet.velocity.x * speed;
                    bullet.position.y += bullet.velocity.y * speed;
                    bullet.position.z += bullet.velocity.z * speed;
                    if bullet.collidable {
                        let bpos = bullet.position;
                        let bsize = bullet.collision_size;
                        if player.check_bullet_collision(bpos, bsize, anm, bullet_anm, sound, task) {
                            bullet.state = PHOTO_BULLET_STATE_DESPAWN_TRANSITION;
                            bullet.vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_DESPAWN;
                            collision_hit = true;
                        }
                    }
                }
                if bullet.state == PHOTO_BULLET_STATE_DESPAWN_TRANSITION && !collision_hit {
                    let speed = anm_game_speed();
                    bullet.position.x += bullet.velocity.x * speed / 2.0;
                    bullet.position.y += bullet.velocity.y * speed / 2.0;
                    bullet.position.z += bullet.velocity.z * speed / 2.0;
                }
            }
            for child in pending_children {
                self.spawn_bullet_pattern(&child, anm, sound, player, task);
            }
            let (outside, width, height) = {
                let bullet = &self.bullets[i];
                if let Some(s) = bullet.vm.loaded_sprite {
                    (
                        bullet.is_outside_playfield(s.width, s.height),
                        s.width,
                        s.height,
                    )
                } else {
                    (false, 0.0, 0.0)
                }
            };
            let _ = (width, height);
            if outside {
                self.bullets[i].deactivate();
                continue;
            }
            let script_result = anm.execute_standalone_vm(&mut self.bullets[i].vm);
            if script_result != 0 {
                self.bullets[i].deactivate();
                continue;
            }
            let bucket = self.bullets[i].draw_bucket_index.max(0) as usize;
            self.draw_buckets[bucket.min(PHOTO_BULLET_DRAW_BUCKET_COUNT - 1)].push(i);
            self.active_bullet_count += 1;
            self.bullets[i].state_timer.tick();
        }
    }

    pub fn draw(&self, anm: &mut AnmManager, rec: &mut Recorder) {
        for bucket in &self.draw_buckets {
            for &idx in bucket {
                let Some(bullet) = self.bullets.get(idx) else {
                    continue;
                };
                let mut vm = bullet.vm.clone();
                vm.position = photo_to_screen(bullet.position);
                if vm.flags & (1 << 27) != 0 {
                    let rotation_z = fmath::add_normalize_angle(bullet.angle, fmath::PI / 2.0);
                    vm.rotation.z = rotation_z;
                    vm.flags |= 1 << 2; // F_UPDATE_ROTATION
                }
                anm.draw_external_vm(&mut vm, rec);
                let _ = bullet.offscreen_cull_delay_frames;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::anm::AnmFile;
    use crate::out::drawlist::Recorder;

    fn tiny_bullet_anm() -> Vec<u8> {
        // Build an ANM with one embedded texture/sprite and 2 scripts:
        // script 0: sprite 0; stop/end. script 1: end.
        let mut b = vec![0u8; 0x220];
        b[0..4].copy_from_slice(&1u32.to_le_bytes());
        b[4..8].copy_from_slice(&2u32.to_le_bytes());
        b[0x0c..0x10].copy_from_slice(&8u32.to_le_bytes());
        b[0x10..0x14].copy_from_slice(&8u32.to_le_bytes());
        b[0x14..0x18].copy_from_slice(&1u32.to_le_bytes());
        b[0x1c..0x20].copy_from_slice(&0x180u32.to_le_bytes());
        b[0x28..0x2c].copy_from_slice(&4u32.to_le_bytes());
        b[0x30..0x34].copy_from_slice(&0x100u32.to_le_bytes());
        b[0x34] = 1;
        let spr = 0x40;
        b[spr..spr + 4].copy_from_slice(&0u32.to_le_bytes());
        b[spr + 4..spr + 8].copy_from_slice(&0.0f32.to_le_bytes());
        b[spr + 8..spr + 12].copy_from_slice(&0.0f32.to_le_bytes());
        b[spr + 12..spr + 16].copy_from_slice(&8.0f32.to_le_bytes());
        b[spr + 16..spr + 20].copy_from_slice(&8.0f32.to_le_bytes());
        let st = 0x44;
        b[st..st + 4].copy_from_slice(&1u32.to_le_bytes());
        b[st + 4..st + 8].copy_from_slice(&0x60u32.to_le_bytes());
        b[st + 8..st + 12].copy_from_slice(&2u32.to_le_bytes());
        b[st + 12..st + 16].copy_from_slice(&0x70u32.to_le_bytes());
        // script 0 at 0x60: opcode 3 sprite size 12 time 0 arg 0; then end
        b[0x60..0x62].copy_from_slice(&3i16.to_le_bytes());
        b[0x62..0x64].copy_from_slice(&12u16.to_le_bytes());
        b[0x64..0x66].copy_from_slice(&0i16.to_le_bytes());
        b[0x68..0x6c].copy_from_slice(&0u32.to_le_bytes());
        b[0x6c..0x6e].copy_from_slice(&(-1i16).to_le_bytes());
        // script 1 at 0x70: end
        b[0x70..0x72].copy_from_slice(&(-1i16).to_le_bytes());
        // THTX at 0x100
        b[0x100..0x104].copy_from_slice(b"THTX");
        b[0x106..0x108].copy_from_slice(&1u16.to_le_bytes());
        b[0x108..0x10a].copy_from_slice(&8u16.to_le_bytes());
        b[0x10a..0x10c].copy_from_slice(&8u16.to_le_bytes());
        let _ = AnmFile::parse(b.clone()).expect("anm");
        b
    }

    #[test]
    fn spawn_stores_bullet_and_capture_returns_it() {
        let raw = tiny_bullet_anm();
        let mut rec = Recorder::new();
        let mut anm = AnmManager::new();
        let loaded = anm
            .load_anm(&mut rec, 6, "bullet.anm", raw, |_| None)
            .expect("load");
        let mut mgr = PhotoBulletManager::new();
        mgr.initialize(loaded);
        let mut sound = SoundQueue::new();
        let player = PhotoPlayer::new();
        let task = PhotoTask::new();
        let mut desc = PhotoBulletSpawnDescriptor {
            bullet_type: 2,
            count1: 1,
            count2: 1,
            speed1: 1.0,
            aim_mode: PHOTO_BULLET_AIM_FAN,
            transform_sound: -1,
            ..Default::default()
        };
        desc.position = Float3::new(10.0, 20.0, 0.0);
        desc.transform_flags = 0;
        // Script base for type 2 is 32; our tiny anm only has numeric indexes,
        // so this checks the pool allocation path independently.
        let _ = mgr.spawn_bullet_pattern(&desc, &mut anm, &mut sound, &player, &task);
        assert!(mgr.bullets.iter().any(|b| b.bullet_type == 2));
        let captured = mgr.capture_photo_targets(Float3::new(10.0, 20.0, 0.0), Float3::new(64.0, 64.0, 0.0), &mut sound, &task);
        assert_eq!(captured.len(), 1);
    }

    #[test]
    fn transform_program_stops_after_one_activation() {
        use crate::core::sound::SoundQueue;

        let mut bullet = PhotoBullet::default();
        bullet.transform_flags = PHOTO_BULLET_TRANSFORM_DECELERATE
            | PHOTO_BULLET_TRANSFORM_PLAY_SOUND;
        let mut first = PhotoBulletTransformRecord::default();
        first.kind = PHOTO_BULLET_TRANSFORM_DECELERATE;
        first.allow_while_active = 1;
        let mut second = PhotoBulletTransformRecord::default();
        second.kind = PHOTO_BULLET_TRANSFORM_PLAY_SOUND;
        second.allow_while_active = 1;
        second.payload.set_i2(0x24);
        bullet.transforms[0] = first;
        bullet.transforms[1] = second;
        let mut anm = crate::core::anm::AnmManager::new();
        let mut sound = SoundQueue::new();
        let mut children = Vec::new();
        bullet.advance_transform_program(&mut anm, 0, &mut sound, &mut children);
        assert_eq!(bullet.transform_index, 1);
        assert_ne!(
            bullet.active_transform_flags & PHOTO_BULLET_TRANSFORM_DECELERATE,
            0
        );
        assert_eq!(sound.pending_effects[0], -1);

        let mut despawning = PhotoBullet::default();
        despawning.transform_flags = PHOTO_BULLET_TRANSFORM_DESPAWN
            | PHOTO_BULLET_TRANSFORM_SET_OWNER_TAG;
        let mut despawn = PhotoBulletTransformRecord::default();
        despawn.kind = PHOTO_BULLET_TRANSFORM_DESPAWN;
        let mut owner = PhotoBulletTransformRecord::default();
        owner.kind = PHOTO_BULLET_TRANSFORM_SET_OWNER_TAG;
        owner.payload.set_i2(77);
        despawning.transforms[0] = despawn;
        despawning.transforms[1] = owner;
        despawning.advance_transform_program(&mut anm, 0, &mut sound, &mut children);
        assert_eq!(despawning.state, PHOTO_BULLET_STATE_DESPAWN_TRANSITION);
        assert_eq!(despawning.transform_index, 1);
        assert_eq!(despawning.owner_tag, 0);
    }
}
