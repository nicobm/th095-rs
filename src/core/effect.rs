//! `PhotoEffect.cpp`: enemy photo lasers (`PhotoStraightLaser`,
//! `PhotoRotatingLaser`) and their manager.

use crate::core::anm::{AnmManager, AnmVm, LoadedId};
use crate::core::bullet::PHOTO_BULLET_SCRIPT_BASES;
use crate::core::fmath;
use crate::core::player::{PhotoPlayer, photo_to_screen, rotate};
use crate::core::sound::SoundQueue;
use crate::core::task::PhotoTask;
use crate::core::timer::{Timer, anm_game_speed};
use crate::core::types::Float3;
use crate::out::drawlist::Recorder;

pub const PHOTO_EFFECT_SPAWN_STRAIGHT_LASER: i32 = 0;
pub const PHOTO_EFFECT_SPAWN_ROTATING_LASER: i32 = 1;
pub const PHOTO_EFFECT_CAPACITY: i32 = 256;
pub const PHOTO_EFFECT_DELETION_DELAY: u8 = 2;
pub const PHOTO_LASER_DEFAULT_SPEED: f32 = 8.0;
pub const PHOTO_LASER_SAMPLE_SPACING: f32 = 12.0;
pub const PHOTO_LASER_SAMPLE_HALF_SPACING: f32 = 6.0;
pub const PHOTO_LASER_NEARBY_TARGET_COUNT: i32 = 2;
pub const PHOTO_LASER_MAXIMUM_SAMPLES: usize = 256;
pub const PHOTO_LASER_MINIMUM_HIT_LENGTH: f32 = 16.0;
pub const PHOTO_LASER_MINIMUM_HIT_WIDTH: f32 = 3.0;
pub const PHOTO_LASER_HIT_START: f32 = 8.0;
pub const PHOTO_LASER_WIDE_BEAM_WIDTH: f32 = 32.0;
pub const PHOTO_LASER_WIDE_HIT_MARGIN: f32 = 16.0;
pub const PHOTO_LASER_HIT_LENGTH_MARGIN: f32 = 16.0;
pub const PHOTO_LASER_HIT_CLEAR_SIZE: f32 = 32.0;
pub const PHOTO_LASER_DETACHED_OFFSET: f32 = 0.01;
pub const PHOTO_LASER_STARTUP_WIDTH: f32 = 2.0;
pub const BULLET_ANM_SCRIPT_LASER_TAIL_BASE: i32 = 0xc2;
pub const BULLET_ANM_SCRIPT_PROJECTILE_REMOVAL_PARTICLE: i32 = 0x126;
pub const PHOTO_BULLET_ANM_INTERRUPT_ACTIVATE: i16 = 2;

pub const PHOTO_EFFECT_COLORS: [u32; 16] = [
    0xff80_8080, 0xffff_0000, 0xffff_0000, 0xff80_0080, 0xff80_0080, 0xff00_00ff,
    0xff00_00ff, 0xff00_8080, 0xff00_8080, 0xff00_ff00, 0xff00_ff00, 0xff00_ff00,
    0xff80_8000, 0xff80_8000, 0xff80_8000, 0xff80_8080,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhotoStraightLaserSpawnArgs {
    pub position: Float3,
    pub angle: f32,
    pub maximum_length: f32,
    pub initial_length: f32,
    pub terminal_distance: f32,
    pub width: f32,
    pub speed: f32,
    pub laser_type: i16,
    pub color: i16,
}

impl Default for PhotoStraightLaserSpawnArgs {
    fn default() -> Self {
        Self {
            position: Float3::ZERO,
            angle: 0.0,
            maximum_length: 0.0,
            initial_length: 0.0,
            terminal_distance: 0.0,
            width: 0.0,
            speed: 0.0,
            laser_type: 0,
            color: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhotoRotatingLaserSpawnArgs {
    pub position: Float3,
    pub velocity: Float3,
    pub angle: f32,
    pub angular_velocity: f32,
    pub maximum_length: f32,
    pub initial_length: f32,
    pub maximum_width: f32,
    pub speed: f32,
    pub startup_duration: i32,
    pub growth_duration: i32,
    pub sustain_duration: i32,
    pub fade_duration: i32,
    pub laser_type: i16,
    pub color: i16,
    pub flags: u32,
}

impl Default for PhotoRotatingLaserSpawnArgs {
    fn default() -> Self {
        Self {
            position: Float3::ZERO,
            velocity: Float3::ZERO,
            angle: 0.0,
            angular_velocity: 0.0,
            maximum_length: 0.0,
            initial_length: 0.0,
            maximum_width: 0.0,
            speed: PHOTO_LASER_DEFAULT_SPEED,
            startup_duration: 0,
            growth_duration: 0,
            sustain_duration: 0,
            fade_duration: 0,
            laser_type: 0,
            color: 0,
            flags: 0,
        }
    }
}

pub const EFFECT_STATE_UNINITIALIZED: i32 = 0;
pub const EFFECT_STATE_RETIRED: i32 = 1;
pub const EFFECT_STATE_ACTIVE: i32 = 2;
pub const EFFECT_STATE_STARTUP: i32 = 3;
pub const EFFECT_STATE_GROWING: i32 = 4;
pub const EFFECT_STATE_FADING: i32 = 5;

#[derive(Clone, Debug)]
pub struct Laser {
    pub kind: i32, // 0 straight, 1 rotating
    pub state: i32,
    pub timer: Timer,
    pub position: Float3,
    pub velocity: Float3,
    pub angle: f32,
    pub length: f32,
    pub width: f32,
    pub speed: f32,
    pub tail_offset: f32,
    pub deletion_counter: u8,
    pub id: u32,
    pub straight: PhotoStraightLaserSpawnArgs,
    pub rotating: PhotoRotatingLaserSpawnArgs,
    pub body_vm: AnmVm,
    pub tail_vm: AnmVm,
}

#[derive(Clone, Debug, Default)]
pub struct PhotoEffectCollectionResult {
    pub item_spawns: Vec<(Float3, u32)>,
    pub count: i32,
}

impl Laser {
    fn script_base(laser_type: i16) -> i32 {
        PHOTO_BULLET_SCRIPT_BASES
            .get(laser_type.max(0) as usize)
            .copied()
            .unwrap_or(0)
    }

    fn setup_vms(
        &mut self,
        anm: &mut AnmManager,
        bullet_anm: LoadedId,
        body_script: i32,
        tail_script: i32,
    ) {
        self.body_vm = AnmVm::default();
        self.body_vm.initialize();
        anm.initialize_vm_ref(&mut self.body_vm, bullet_anm, body_script);
        self.body_vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_ACTIVATE;
        anm.execute_standalone_vm(&mut self.body_vm);
        self.body_vm.flags = (self.body_vm.flags & !(3 << 4)) | (1 << 4);
        self.body_vm.set_render_mode(1);
        // alignmentX = CENTER (0), alignmentY = END (2).
        self.body_vm.flags &= !(3 << 18);
        self.body_vm.flags = (self.body_vm.flags & !(3 << 20)) | (2 << 20);

        self.tail_vm = AnmVm::default();
        self.tail_vm.initialize();
        anm.initialize_vm_ref(&mut self.tail_vm, bullet_anm, tail_script);
        self.tail_vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_ACTIVATE;
        anm.execute_standalone_vm(&mut self.tail_vm);
        self.tail_vm.flags = (self.tail_vm.flags & !(3 << 4)) | (1 << 4);
        self.tail_vm.set_render_mode(1);
        // The tail keeps the default center alignment.
        self.tail_vm.flags &= !(3 << 18);
        self.tail_vm.flags &= !(3 << 20);
    }

    pub fn new_straight(args: &PhotoStraightLaserSpawnArgs, id: u32, anm: &mut AnmManager, bullet_anm: LoadedId) -> Self {
        let mut laser = Self {
            kind: 0,
            state: EFFECT_STATE_ACTIVE,
            timer: Timer::new(),
            position: args.position,
            velocity: Float3::ZERO,
            angle: args.angle,
            length: args.initial_length,
            width: args.width,
            speed: args.speed,
            tail_offset: if args.initial_length > 0.0 {
                PHOTO_LASER_DETACHED_OFFSET
            } else {
                0.0
            },
            deletion_counter: 0,
            id,
            straight: *args,
            rotating: PhotoRotatingLaserSpawnArgs::default(),
            body_vm: AnmVm::default(),
            tail_vm: AnmVm::default(),
        };
        laser.velocity.from_angle_magnitude(laser.angle, laser.speed);
        let body_script = Self::script_base(args.laser_type) + args.color as i32;
        let tail_script = BULLET_ANM_SCRIPT_LASER_TAIL_BASE + args.color as i32;
        laser.setup_vms(anm, bullet_anm, body_script, tail_script);
        laser
    }

    pub fn new_rotating(args: &PhotoRotatingLaserSpawnArgs, id: u32, anm: &mut AnmManager, bullet_anm: LoadedId) -> Self {
        let mut laser = Self {
            kind: 1,
            state: EFFECT_STATE_STARTUP,
            timer: Timer::new(),
            position: args.position,
            velocity: Float3::ZERO,
            angle: args.angle,
            length: args.initial_length,
            width: PHOTO_LASER_STARTUP_WIDTH,
            speed: args.speed,
            tail_offset: 0.0,
            deletion_counter: 0,
            id,
            straight: PhotoStraightLaserSpawnArgs::default(),
            rotating: *args,
            body_vm: AnmVm::default(),
            tail_vm: AnmVm::default(),
        };
        laser.rotating.speed = args.speed;
        let body_script = Self::script_base(args.laser_type) + args.color as i32;
        let tail_script = BULLET_ANM_SCRIPT_LASER_TAIL_BASE + args.color as i32;
        laser.setup_vms(anm, bullet_anm, body_script, tail_script);
        laser
    }

    fn is_outside(pos: Float3, width: f32, height: f32) -> bool {
        width + pos.x <= -192.0
            || pos.x - width >= 192.0
            || height + pos.y <= 0.0
            || pos.y - height >= 448.0
    }

    fn endpoint_outside(pos: Float3, width: f32, height: f32) -> bool {
        pos.x + width <= -192.0
            || pos.x - width >= 192.0
            || pos.y + height <= 0.0
            || pos.y - height >= 448.0
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        anm: &mut AnmManager,
        bullet_anm: LoadedId,
        player: &mut PhotoPlayer,
        sound: &mut SoundQueue,
        task: &PhotoTask,
        item_spawns: &mut Vec<(Float3, u32)>,
        new_effects: &mut Vec<Laser>,
    ) -> bool {
        if self.kind == 0 {
            if self.length < self.straight.maximum_length {
                self.length += anm_game_speed() * self.speed;
                if self.length > self.straight.maximum_length {
                    self.length = self.straight.maximum_length;
                }
            } else {
                self.tail_offset += anm_game_speed() * self.speed;
                self.position = self.position.add(self.velocity.scale(anm_game_speed()));
                if self.straight.terminal_distance > 0.0
                    && self.straight.terminal_distance < self.tail_offset + self.length
                {
                    self.length = self.straight.terminal_distance - self.tail_offset;
                    self.straight.maximum_length = self.length;
                    if self.length <= 0.0 {
                        return true;
                    }
                }
            }
            let mut endpoint = Float3::ZERO;
            endpoint.from_angle_magnitude(self.angle, self.length);
            endpoint = endpoint.add(self.position);
            if Self::is_outside(self.position, self.width, self.width)
                && Self::endpoint_outside(endpoint, self.width, self.width)
            {
                return true;
            }
            if self.length > PHOTO_LASER_MINIMUM_HIT_LENGTH && self.width > PHOTO_LASER_MINIMUM_HIT_WIDTH {
                let mut collision_origin = Float3::ZERO;
                collision_origin.from_angle_magnitude(self.angle, PHOTO_LASER_HIT_START);
                collision_origin = collision_origin.add(self.position);
                let hit_width = if self.width < PHOTO_LASER_WIDE_BEAM_WIDTH {
                    self.width * 0.5
                } else {
                    self.width - PHOTO_LASER_WIDE_HIT_MARGIN
                };
                let hit = player.calc_laser_hitbox(
                    collision_origin,
                    self.angle,
                    hit_width,
                    self.length - PHOTO_LASER_HIT_LENGTH_MARGIN,
                );
                if hit {
                    player.die(anm, bullet_anm, sound, task);
                    let pos = player.player_position;
                    self.check_collision(
                        pos,
                        Float3::new(PHOTO_LASER_HIT_CLEAR_SIZE, PHOTO_LASER_HIT_CLEAR_SIZE, 0.0),
                        0,
                        anm,
                        bullet_anm,
                        item_spawns,
                        new_effects,
                    );
                }
            }
            let body_width = self.body_vm.loaded_sprite.map_or(1.0, |s| s.width.max(1.0));
            let body_height = self.body_vm.loaded_sprite.map_or(1.0, |s| s.height.max(1.0));
            self.body_vm.scale_x = self.width / body_width;
            self.body_vm.scale_y = self.length / body_height;
            anm.execute_standalone_vm(&mut self.body_vm);
            if self.tail_offset == 0.0 {
                anm.execute_standalone_vm(&mut self.tail_vm);
            }
            false
        } else {
            if self.length < self.rotating.maximum_length {
                self.length += anm_game_speed() * self.speed;
                if self.length > self.rotating.maximum_length {
                    self.length = self.rotating.maximum_length;
                }
            }
            self.angle = fmath::add_normalize_angle(
                self.angle,
                anm_game_speed() * self.rotating.angular_velocity,
            );
            // followPhotoTarget is handled by caller updating position when
            // needed; here we apply velocity.
            self.position = self.position.add(self.rotating.velocity.scale(anm_game_speed()));
            // The reference switch falls through GROWING -> ACTIVE and
            // ACTIVE -> FADING when a phase ends on this frame.
            let mut run_fading = false;
            match self.state {
                EFFECT_STATE_STARTUP => {
                    if self.timer.current >= self.rotating.startup_duration {
                        self.timer.initialize();
                        self.state = EFFECT_STATE_GROWING;
                    }
                }
                EFFECT_STATE_GROWING => {
                    if self.timer.current >= self.rotating.growth_duration {
                        self.timer.initialize();
                        self.state = EFFECT_STATE_ACTIVE;
                        self.width = self.rotating.maximum_width;
                        if self.timer.current >= self.rotating.sustain_duration {
                            self.timer.initialize();
                            self.state = EFFECT_STATE_FADING;
                            run_fading = true;
                        }
                    } else {
                        self.width = self.timer.current as f32 * self.rotating.maximum_width
                            / self.rotating.growth_duration as f32;
                    }
                }
                EFFECT_STATE_ACTIVE => {
                    if self.timer.current >= self.rotating.sustain_duration {
                        self.timer.initialize();
                        self.state = EFFECT_STATE_FADING;
                        run_fading = true;
                    }
                }
                EFFECT_STATE_FADING => run_fading = true,
                _ => {}
            }
            if run_fading {
                if self.timer.current >= self.rotating.fade_duration {
                    return true;
                }
                self.width = if self.rotating.fade_duration > 0 {
                    self.rotating.maximum_width
                        - self.timer.current as f32 * self.rotating.maximum_width
                            / self.rotating.fade_duration as f32
                } else {
                    0.0
                };
            }
            if (self.state == EFFECT_STATE_GROWING || self.state == EFFECT_STATE_ACTIVE)
                && self.length > PHOTO_LASER_MINIMUM_HIT_LENGTH
            {
                let mut collision_origin = Float3::ZERO;
                collision_origin.from_angle_magnitude(self.angle, PHOTO_LASER_HIT_START);
                collision_origin = collision_origin.add(self.position);
                let hit_width = if self.width < PHOTO_LASER_WIDE_BEAM_WIDTH {
                    self.width * 0.5
                } else {
                    self.width - PHOTO_LASER_WIDE_HIT_MARGIN
                };
                let hit = player.calc_laser_hitbox(
                    collision_origin,
                    self.angle,
                    hit_width,
                    self.length - PHOTO_LASER_HIT_LENGTH_MARGIN,
                );
                if hit {
                    player.die(anm, bullet_anm, sound, task);
                    let pos = player.player_position;
                    self.check_collision(
                        pos,
                        Float3::new(PHOTO_LASER_HIT_CLEAR_SIZE, PHOTO_LASER_HIT_CLEAR_SIZE, 0.0),
                        0,
                        anm,
                        bullet_anm,
                        item_spawns,
                        new_effects,
                    );
                }
            }
            let body_width = self.body_vm.loaded_sprite.map_or(1.0, |s| s.width.max(1.0));
            let body_height = self.body_vm.loaded_sprite.map_or(1.0, |s| s.height.max(1.0));
            self.body_vm.scale_x = self.width / body_width;
            self.body_vm.scale_y = self.length / body_height;
            anm.execute_standalone_vm(&mut self.body_vm);
            if self.tail_offset == 0.0 {
                anm.execute_standalone_vm(&mut self.tail_vm);
            }
            false
        }
    }

    pub fn draw(&self, anm: &mut AnmManager, rec: &mut Recorder) {
        if self.state == EFFECT_STATE_RETIRED {
            return;
        }
        let mut body = self.body_vm.clone();
        body.position = photo_to_screen(self.position);
        body.rotation.z = fmath::add_normalize_angle(self.angle, fmath::PI / 2.0);
        anm.draw_external_vm(&mut body, rec);
        if self.tail_offset == 0.0 {
            let mut tail = self.tail_vm.clone();
            tail.position = photo_to_screen(self.position);
            anm.draw_external_vm(&mut tail, rec);
        }
    }

    fn spawn_particle(
        anm: &mut AnmManager,
        bullet_anm: LoadedId,
        position: Float3,
        color_index: i16,
    ) -> u32 {
        let id = anm.create_vm_at_world(bullet_anm, BULLET_ANM_SCRIPT_PROJECTILE_REMOVAL_PARTICLE, position, 0);
        let color = PHOTO_EFFECT_COLORS.get(color_index.max(0) as usize).copied().unwrap_or(0xffff_ffff);
        if let Some(vm) = anm.get_vm_mut(id) {
            vm.primary_color = crate::core::types::Color::from_argb(color);
        }
        id
    }

    pub fn despawn_with_particles(
        &mut self,
        anm: &mut AnmManager,
        bullet_anm: LoadedId,
    ) -> i32 {
        let mut count = 0;
        let mut distance = PHOTO_LASER_SAMPLE_HALF_SPACING;
        let mut step = Float3::ZERO;
        step.from_angle_magnitude(self.angle, PHOTO_LASER_SAMPLE_HALF_SPACING);
        let mut position = self.position.add(step);
        step = step.scale(2.0);
        let color_idx = if self.kind == 0 { self.straight.color } else { self.rotating.color };
        while distance + PHOTO_LASER_SAMPLE_HALF_SPACING < self.length {
            count += 1;
            Self::spawn_particle(anm, bullet_anm, position, color_idx);
            position = position.add(step);
            distance += PHOTO_LASER_SAMPLE_SPACING;
        }
        self.state = EFFECT_STATE_RETIRED;
        count
    }

    fn sample_count_lasers(
        position: Float3,
        size: Float3,
        laser_origin: Float3,
        angle: f32,
        length: f32,
    ) -> i32 {
        let mut count = 0;
        let half = size.scale(0.5);
        let min = position.sub(half);
        let max = position.add(half);
        let mut step = Float3::ZERO;
        step.from_angle_magnitude(angle, PHOTO_LASER_SAMPLE_HALF_SPACING);
        let mut sample = laser_origin.add(step);
        step = step.scale(2.0);
        let mut distance = PHOTO_LASER_SAMPLE_HALF_SPACING;
        while distance + PHOTO_LASER_SAMPLE_HALF_SPACING < length {
            if sample.x >= min.x
                && sample.x <= max.x
                && sample.y >= min.y
                && sample.y <= max.y
            {
                count += 1;
            }
            sample = sample.add(step);
            distance += PHOTO_LASER_SAMPLE_SPACING;
        }
        count
    }

    pub fn count_photo_targets(&self, position: Float3, size: Float3, _capture: i32) -> i32 {
        Self::sample_count_lasers(position, size, self.position, self.angle, self.length)
    }

    pub fn count_nearby_targets(&self, position: Float3, radius: f32) -> i32 {
        let mut local_offset = Float3::ZERO;
        let nearby_difference = position.sub(self.position);
        rotate(&mut local_offset, nearby_difference, -self.angle);
        let mut nearby_delta = local_offset;
        nearby_delta.x = local_offset.x - radius;
        nearby_delta.y = local_offset.y - radius;
        local_offset.x += radius;
        local_offset.y += radius;
        if nearby_delta.x > self.length
            || self.width / 2.0 < nearby_delta.y
            || local_offset.x < 0.0
            || local_offset.y < -self.width / 2.0
        {
            return 0;
        }
        PHOTO_LASER_NEARBY_TARGET_COUNT
    }

    /// Sample collision and optionally spawn particles/straight fragments.
    #[allow(clippy::too_many_arguments)]
    pub fn check_collision(
        &mut self,
        position: Float3,
        size: Float3,
        capture: i32,
        anm: &mut AnmManager,
        bullet_anm: LoadedId,
        item_spawns: &mut Vec<(Float3, u32)>,
        new_effects: &mut Vec<Laser>,
    ) -> i32 {
        let mut hits = [false; PHOTO_LASER_MAXIMUM_SAMPLES];
        let mut sample_count = 0usize;
        let mut collision_count = 0i32;
        let half = size.scale(0.5);
        let min = position.sub(half);
        let max = position.add(half);
        let mut step = Float3::ZERO;
        step.from_angle_magnitude(self.angle, PHOTO_LASER_SAMPLE_HALF_SPACING);
        let mut sample = self.position.add(step);
        step = step.scale(2.0);
        let mut distance = PHOTO_LASER_SAMPLE_HALF_SPACING;
        let original_origin = self.position;
        let color_idx = if self.kind == 0 { self.straight.color } else { self.rotating.color };
        while distance + PHOTO_LASER_SAMPLE_HALF_SPACING < self.length
            && sample_count < PHOTO_LASER_MAXIMUM_SAMPLES
        {
            if sample.x >= min.x && sample.x <= max.x && sample.y >= min.y && sample.y <= max.y {
                hits[sample_count] = true;
                collision_count += 1;
                let _ = Self::spawn_particle(anm, bullet_anm, sample, color_idx);
                if capture != 0 {
                    item_spawns.push((
                        sample,
                        PHOTO_EFFECT_COLORS.get(color_idx.max(0) as usize).copied().unwrap_or(0xffff_ffff),
                    ));
                }
            }
            sample = sample.add(step);
            distance += PHOTO_LASER_SAMPLE_SPACING;
            sample_count += 1;
        }
        if collision_count == 0 {
            return 0;
        }
        if self.kind == 0 {
            if collision_count >= sample_count as i32 {
                self.deletion_counter = 1;
                return collision_count;
            }
            let mut sample_idx = 0usize;
            let mut run_len: usize;
            while sample_idx < sample_count && hits[sample_idx] {
                sample_idx += 1;
            }
            if sample_idx != 0 {
                self.position = self.position.add(step.scale(sample_idx as f32));
                self.length -= sample_idx as f32 * PHOTO_LASER_SAMPLE_SPACING;
                self.straight.maximum_length = self.length;
                self.tail_offset = sample_idx as f32 * PHOTO_LASER_SAMPLE_SPACING;
            }
            run_len = 0;
            while sample_idx < sample_count && !hits[sample_idx] {
                sample_idx += 1;
                run_len += 1;
            }
            if sample_idx < sample_count {
                self.straight.maximum_length -= self.length - run_len as f32 * PHOTO_LASER_SAMPLE_SPACING;
                self.length = run_len as f32 * PHOTO_LASER_SAMPLE_SPACING;
                while sample_idx < sample_count {
                    while sample_idx < sample_count && hits[sample_idx] {
                        sample_idx += 1;
                    }
                    if sample_idx >= sample_count {
                        break;
                    }
                    let begin = sample_idx;
                    run_len = 0;
                    while sample_idx < sample_count && !hits[sample_idx] {
                        sample_idx += 1;
                        run_len += 1;
                    }
                    let mut args = self.straight;
                    args.initial_length = run_len as f32 * PHOTO_LASER_SAMPLE_SPACING;
                    args.maximum_length = args.initial_length;
                    args.position = original_origin.add(step.scale(begin as f32));
                    new_effects.push(Laser::new_straight(&args, 0, anm, bullet_anm));
                }
            }
        } else {
            let mut sample_idx = 0usize;
            let mut run_len: usize;
            while sample_idx < sample_count && hits[sample_idx] {
                sample_idx += 1;
            }
            if sample_idx != 0 {
                self.length = 0.0;
            } else {
                run_len = 0;
                while sample_idx < sample_count && !hits[sample_idx] {
                    sample_idx += 1;
                    run_len += 1;
                }
                if sample_idx < sample_count {
                    self.length = run_len as f32 * PHOTO_LASER_SAMPLE_SPACING;
                }
            }
            while sample_idx < sample_count {
                while sample_idx < sample_count && hits[sample_idx] {
                    sample_idx += 1;
                }
                if sample_idx >= sample_count {
                    break;
                }
                let begin = sample_idx;
                run_len = 0;
                while sample_idx < sample_count && !hits[sample_idx] {
                    sample_idx += 1;
                    run_len += 1;
                }
                let mut args = PhotoStraightLaserSpawnArgs::default();
                args.initial_length = run_len as f32 * PHOTO_LASER_SAMPLE_SPACING;
                args.maximum_length = args.initial_length;
                args.position = original_origin.add(step.scale(begin as f32));
                args.speed = PHOTO_LASER_DEFAULT_SPEED;
                args.angle = self.angle;
                args.width = self.width;
                args.laser_type = self.rotating.laser_type;
                args.color = self.rotating.color;
                args.terminal_distance =
                    self.rotating.maximum_length - begin as f32 * PHOTO_LASER_SAMPLE_SPACING;
                new_effects.push(Laser::new_straight(&args, 0, anm, bullet_anm));
            }
        }
        collision_count
    }
}

#[derive(Clone, Debug, Default)]
pub struct PhotoEffectManager {
    pub effects: Vec<Laser>,
    pub last_issued_id: u32,
    pub anm: Option<LoadedId>,
    pub collision_position: Float3,
    pub collision_size: Float3,
}

impl PhotoEffectManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn initialize(&mut self, bullet_anm: LoadedId) {
        self.anm = Some(bullet_anm);
    }

    pub fn spawn_straight(&mut self, args: &PhotoStraightLaserSpawnArgs, anm: &mut AnmManager) -> u32 {
        if self.effects.len() >= PHOTO_EFFECT_CAPACITY as usize {
            return 0;
        }
        let Some(bullet_anm) = self.anm else {
            return 0;
        };
        self.last_issued_id = self.last_issued_id.wrapping_add(1);
        if self.last_issued_id == 0 {
            self.last_issued_id = 1;
        }
        let laser = Laser::new_straight(args, self.last_issued_id, anm, bullet_anm);
        self.effects.push(laser);
        self.last_issued_id
    }

    pub fn spawn_rotating(&mut self, args: &PhotoRotatingLaserSpawnArgs, anm: &mut AnmManager) -> u32 {
        if self.effects.len() >= PHOTO_EFFECT_CAPACITY as usize {
            return 0;
        }
        let Some(bullet_anm) = self.anm else {
            return 0;
        };
        self.last_issued_id = self.last_issued_id.wrapping_add(1);
        if self.last_issued_id == 0 {
            self.last_issued_id = 1;
        }
        let laser = Laser::new_rotating(args, self.last_issued_id, anm, bullet_anm);
        self.effects.push(laser);
        self.last_issued_id
    }

    pub fn update(
        &mut self,
        anm: &mut AnmManager,
        bullet_anm: LoadedId,
        player: &mut PhotoPlayer,
        sound: &mut SoundQueue,
        task: &PhotoTask,
    ) {
        let mut new_effects: Vec<Laser> = Vec::new();
        let mut item_spawns: Vec<(Float3, u32)> = Vec::new();
        let mut i = 0;
        while i < self.effects.len() {
            if self.effects[i].deletion_counter != 0 {
                self.effects[i].deletion_counter += 1;
                if self.effects[i].deletion_counter >= PHOTO_EFFECT_DELETION_DELAY {
                    self.effects.remove(i);
                    continue;
                }
            }
            if self.effects[i].state == EFFECT_STATE_RETIRED
                || self.effects[i].update(
                    anm,
                    bullet_anm,
                    player,
                    sound,
                    task,
                    &mut item_spawns,
                    &mut new_effects,
                )
            {
                self.effects.remove(i);
                continue;
            }
            self.effects[i].timer.tick();
            i += 1;
        }
        self.append_new_effects(new_effects);
    }

    fn append_new_effects(&mut self, new_effects: Vec<Laser>) {
        for mut effect in new_effects {
            if self.effects.len() >= PHOTO_EFFECT_CAPACITY as usize {
                break;
            }
            self.last_issued_id = self.last_issued_id.wrapping_add(1);
            if self.last_issued_id == 0 {
                self.last_issued_id = 1;
            }
            effect.id = self.last_issued_id;
            self.effects.push(effect);
        }
    }

    pub fn draw(&self, anm: &mut AnmManager, rec: &mut Recorder) {
        for e in &self.effects {
            e.draw(anm, rec);
        }
    }

    pub fn count_photo_targets(&mut self, position: Float3, size: Float3, capture: i32) -> PhotoEffectCollectionResult {
        self.collision_position = position;
        self.collision_size = size;
        let mut count = 0;
        let mut item_spawns = Vec::new();
        for e in &self.effects {
            if e.state != EFFECT_STATE_RETIRED {
                count += e.count_photo_targets(position, size, capture);
                let _ = &mut item_spawns;
            }
        }
        PhotoEffectCollectionResult {
            item_spawns,
            count,
        }
    }

    pub fn count_nearby_targets(&self, position: Float3, radius: f32) -> i32 {
        let mut count = 0;
        for e in &self.effects {
            if e.state != EFFECT_STATE_RETIRED {
                count += e.count_nearby_targets(position, radius);
            }
        }
        count
    }

    pub fn check_collision_stored(
        &mut self,
        anm: &mut AnmManager,
        bullet_anm: LoadedId,
    ) -> PhotoEffectCollectionResult {
        let mut count = 0;
        let mut item_spawns = Vec::new();
        let mut new_effects = Vec::new();
        let pos = self.collision_position;
        let size = self.collision_size;
        let mut i = 0;
        while i < self.effects.len() {
            if self.effects[i].state != EFFECT_STATE_RETIRED {
                let old_len = self.effects.len();
                count += self.effects[i].check_collision(
                    pos,
                    size,
                    1,
                    anm,
                    bullet_anm,
                    &mut item_spawns,
                    &mut new_effects,
                );
                if self.effects.len() != old_len {
                    // check_collision never pushes into self.effects directly.
                }
            }
            i += 1;
        }
        self.append_new_effects(new_effects);
        PhotoEffectCollectionResult {
            item_spawns,
            count,
        }
    }

    pub fn despawn_all_lasers(&mut self, anm: &mut AnmManager, bullet_anm: LoadedId) {
        for e in &mut self.effects {
            if e.state != EFFECT_STATE_RETIRED {
                e.despawn_with_particles(anm, bullet_anm);
            }
        }
    }

    pub fn follow_photo_target(&mut self, target: Option<Float3>) {
        for e in &mut self.effects {
            if e.kind == 1 && (e.rotating.flags & 1) != 0 {
                if let Some(pos) = target {
                    e.position = pos;
                }
            }
        }
    }
}

pub fn effect_color(index: i16) -> u32 {
    PHOTO_EFFECT_COLORS
        .get(index.max(0) as usize)
        .copied()
        .unwrap_or(0xffff_ffff)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_photo_target_only_moves_following_rotating_lasers() {
        let mut mgr = PhotoEffectManager::new();
        let mut following = Laser {
            kind: 1,
            state: EFFECT_STATE_ACTIVE,
            timer: Timer::new(),
            position: Float3::new(1.0, 2.0, 0.0),
            velocity: Float3::ZERO,
            angle: 0.0,
            length: 10.0,
            width: 2.0,
            speed: 0.0,
            tail_offset: 0.0,
            deletion_counter: 0,
            id: 1,
            straight: PhotoStraightLaserSpawnArgs::default(),
            rotating: PhotoRotatingLaserSpawnArgs {
                flags: 1,
                ..Default::default()
            },
            body_vm: AnmVm::default(),
            tail_vm: AnmVm::default(),
        };
        let mut fixed = following.clone();
        fixed.id = 2;
        fixed.rotating.flags = 0;
        fixed.position = Float3::new(9.0, 9.0, 0.0);
        mgr.effects.push(following.clone());
        mgr.effects.push(fixed.clone());
        mgr.follow_photo_target(Some(Float3::new(-20.0, 30.0, 0.0)));
        assert_eq!(mgr.effects[0].position, Float3::new(-20.0, 30.0, 0.0));
        assert_eq!(mgr.effects[1].position, Float3::new(9.0, 9.0, 0.0));
        mgr.follow_photo_target(None);
        assert_eq!(mgr.effects[0].position, Float3::new(-20.0, 30.0, 0.0));
        // Keep the clone alive for future fixture edits.
        following.position = mgr.effects[0].position;
        assert_eq!(following.position, mgr.effects[0].position);
    }
}
