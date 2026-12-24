//! `Background.cpp`: 3D stage backdrops, stage script camera, photo masks
//! and photo-area blend (`Background`, `Background.hpp`, `StageData`).

use crate::core::anm::{AnmManager, AnmVm, LoadedId};
use crate::core::camera::{StageCamera, StageFog, look_at_lh, perspective_fov_lh};
use crate::core::fmath;
use crate::core::task::PhotoTask;
use crate::core::timer::{Timer, anm_game_speed, set_anm_game_speed};
use crate::core::types::{Float2, Float3};
use crate::formats::std::{Primitive, StageData};
use crate::out::drawlist::Recorder;

pub const BACKGROUND_STAGE_VM_COUNT: usize = 8;
pub const BACKGROUND_TIMER_SLOT_COUNT: usize = 4;
pub const BACKGROUND_PHOTO_AREA_VM_COUNT: usize = 3;
pub const BACKGROUND_SPELL_FADE_FRAMES: i32 = 60;

pub const BACKGROUND_NEAR_PLANE: f32 = 30.0;
pub const BACKGROUND_FAR_PLANE: f32 = 1800.0;
pub const BACKGROUND_START_CAMERA_Z: f32 = -600.0;
pub const BACKGROUND_START_LOOK_AT_Y: f32 = 300.0;
pub const BACKGROUND_START_LOOK_AT_Z: f32 = 600.0;
pub const BACKGROUND_CULLING_DISTANCE: f32 = 2100.0;
pub const BACKGROUND_CULL_NEAR_DEPTH: f32 = 80.0;
pub const BACKGROUND_CULL_FAR_DEPTH: f32 = 1280.0;
pub const BACKGROUND_PHOTO_AREA_MIX_COLOR: u32 = 0xff40_4040;

pub const BACKGROUND_SWAY_PERIOD_FRAMES: i32 = 480;
pub const BACKGROUND_ORBIT_PERIOD_FRAMES: i32 = 2048;
pub const BACKGROUND_ROLL_PERIOD_FRAMES: i32 = 4800;
pub const BACKGROUND_SWAY_DISTANCE: f32 = 40.0;
pub const BACKGROUND_WIDE_SWAY_DISTANCE: f32 = 70.0;
pub const BACKGROUND_ORBIT_RADIUS: f32 = 30.0;
pub const BACKGROUND_SWAY_TILT: f32 = 0.1;

pub const BACKGROUND_UPDATE_VMS_FLAG: u8 = 1;
pub const BACKGROUND_PASSED_DRAW_CULL_FLAG: u8 = 2;

const PHOTO_ANM_SCRIPT_MASK_DARK_PLATE: i32 = 0x25;
const PHOTO_ANM_SCRIPT_MASK_SCROLL_GRAIN: i32 = 0x26;
const PHOTO_ANM_SCRIPT_MASK_MIRRORED_GRAIN: i32 = 0x27;
const SPELL_BACKGROUND_ANM_SCRIPT_BASE: i32 = 0;
const SPELL_BACKGROUND_ANM_SCRIPT_OVERLAY: i32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BackgroundPhotoBlend {
    pub near_distance: f32,
    pub far_distance: f32,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectInstr {
    script_index: i16,
    position: Float3,
    size_override: Float2,
    vm_index: usize,
}

#[derive(Clone, Debug)]
pub struct RuntimeObject {
    mode: i8,
    flags: u8,
    position: Float3,
    size: Float3,
    instructions: Vec<ObjectInstr>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuntimeInstance {
    object_index: i16,
    position: [f32; 3],
}

#[derive(Clone, Debug)]
struct ScriptInstrView {
    time: i32,
    opcode: i16,
    size: i16,
    args: [u32; 11],
}

fn parse_script_instr(script: &[u8], off: usize) -> Option<ScriptInstrView> {
    if off + 8 > script.len() {
        return None;
    }
    let time = i32::from_le_bytes(script[off..off + 4].try_into().ok()?);
    let opcode = i16::from_le_bytes([script[off + 4], script[off + 5]]);
    let size = i16::from_le_bytes([script[off + 6], script[off + 7]]);
    let mut args = [0u32; 11];
    for (i, arg) in args.iter_mut().enumerate() {
        let p = off + 8 + i * 4;
        if p + 4 <= script.len() {
            *arg = u32::from_le_bytes(script[p..p + 4].try_into().ok()?);
        }
    }
    Some(ScriptInstrView {
        time,
        opcode,
        size,
        args,
    })
}

fn arg_i32(v: &ScriptInstrView, index: usize) -> i32 {
    v.args.get(index).copied().unwrap_or(0) as i32
}

fn arg_f32(v: &ScriptInstrView, index: usize) -> f32 {
    f32::from_bits(v.args.get(index).copied().unwrap_or(0))
}

fn vec3_from_args(v: &ScriptInstrView, base: usize) -> Float3 {
    Float3::new(
        arg_f32(v, base),
        arg_f32(v, base + 1),
        arg_f32(v, base + 2),
    )
}

fn cubic_hermite(start: f32, end: f32, start_tangent: f32, end_tangent: f32, t: f32) -> f32 {
    let start_weight = (t - 1.0) * (t - 1.0) * (2.0 * t + 1.0);
    let end_factor = t * t * (3.0 - 2.0 * t);
    let start_tangent_weight = (1.0 - t) * (1.0 - t) * t;
    let end_tangent_weight = (t - 1.0) * t * t;
    start_weight * start
        + end_factor * end
        + start_tangent_weight * start_tangent
        + end_tangent_weight * end_tangent
}

#[derive(Clone, Debug)]
pub struct Background {
    pub objects: Vec<RuntimeObject>,
    pub instances: Vec<RuntimeInstance>,
    pub script: Vec<u8>,
    instr_offset: usize,
    stage_script_timer: Timer,
    interp_current: [Timer; BACKGROUND_TIMER_SLOT_COUNT],
    interp_end: [i32; BACKGROUND_TIMER_SLOT_COUNT],
    interp_modes: [u16; BACKGROUND_TIMER_SLOT_COUNT],
    camera_look_at_final: Float3,
    camera_look_at_initial: Float3,
    camera_look_at_tangent_final: Float3,
    camera_look_at_tangent_initial: Float3,
    camera_position_final: Float3,
    camera_position_initial: Float3,
    camera_position_tangent_final: Float3,
    camera_position_tangent_initial: Float3,
    camera_motion_mode: u8,
    pub anm: Option<LoadedId>,
    pub photo_anm: Option<LoadedId>,
    object_vms: Vec<AnmVm>,
    pub stage_vms: Vec<AnmVm>,
    pub culling_distance_sq: f32,
    pub spell_background_frame_counter: i32,
    pub photo_area_active: i32,
    pub photo_area_position: Float3,
    pub photo_area_size: Float3,
    pub photo_area_vms: Vec<AnmVm>,
    pub spell_background_base_vm: u32,
    pub spell_background_overlay_vm: u32,
    pub photo_blend_current: BackgroundPhotoBlend,
    pub photo_blend_initial: BackgroundPhotoBlend,
    pub photo_blend_final: BackgroundPhotoBlend,

    // Live playfield viewport camera state (was Supervisor viewport config).
    pub camera_position: Float3,
    pub camera_position_offset: Float3,
    pub camera_look_at_offset: Float3,
    pub camera_up: Float3,
    pub field_of_view: f32,
    pub camera_forward: Float3,
    pub clear_color: u32,
    pub photo_color: u32,
    pub camera: StageCamera,

}

impl Background {
    pub fn publish_camera(&self, bundle: &mut AnmManager, fog_enabled: bool) {
        let mut cam = self.camera;
        cam.position = self.camera_position.add(self.camera_position_offset);
        cam.direction = self.camera_look_at_offset;
        bundle.install_stage_camera(cam);
        bundle.photo_blend = crate::core::anm::AnmPhotoBlend {
            near_distance: self.photo_blend_current.near_distance,
            far_distance: self.photo_blend_current.far_distance,
            blue: (self.photo_blend_current.color & 0xff) as f32,
            green: ((self.photo_blend_current.color >> 8) & 0xff) as f32,
            red: ((self.photo_blend_current.color >> 16) & 0xff) as f32,
            unknown14: ((self.photo_blend_current.color >> 24) & 0xff) as f32,
            far_color: crate::core::types::Color::from_argb(self.photo_blend_current.color),
        };
        bundle.background_camera_position = cam.position;
        bundle.fog_enabled = fog_enabled;
    }

    /// `Background::Update` (0x402680).
    pub fn update(&mut self, bundle: &mut AnmManager, task: &PhotoTask) {
        if task.capture_active
            || task.gameplay_load_active
            || task.captured_photo_active
            || task.photo_transition_active
        {
            return;
        }
        self.begin_frame_camera();
        self.camera_forward = if self.camera_look_at_offset.length() > 0.0 {
            self.camera_look_at_offset.scale(1.0 / self.camera_look_at_offset.length())
        } else {
            Float3::ZERO
        };
        self.update_stage_object_vms(bundle);
        self.run_stage_script(bundle);
        for vm in &mut self.stage_vms {
            bundle.execute_standalone_vm(vm);
        }
        if self.photo_area_active != 0 {
            let saved = anm_game_speed();
            set_anm_game_speed(1.0);
            for vm in &mut self.photo_area_vms {
                bundle.execute_standalone_vm(vm);
            }
            set_anm_game_speed(saved);
        }
        self.photo_area_active = 0;
        self.photo_color = 0;
    }

    /// `Background::DrawHighPrio` (0x402750).
    pub fn draw_high_prio(
        &mut self,
        bundle: &mut AnmManager,
        rec: &mut Recorder,
        task: &PhotoTask,
    ) {
        if task.gameplay_load_active {
            return;
        }
        self.publish_camera(bundle, false);
        if (self.photo_color >> 24) != 0 {
            bundle.set_mix_color_from_u32(self.photo_color);
        }
        if self.spell_background_frame_counter < BACKGROUND_SPELL_FADE_FRAMES {
            if self.stage_vms[0].loaded_sprite.is_some() {
                self.publish_camera(bundle, false);
                for vm in &mut self.stage_vms {
                    if vm.loaded_sprite.is_some() {
                        bundle.draw_external_vm(vm, rec);
                    }
                }
            }
            for mode in 0..4 {
                self.render_objects(mode, bundle, rec);
            }
            if self.spell_background_frame_counter != 0 {
                self.spell_background_frame_counter += 1;
            }
        }
        self.publish_camera(bundle, false);
        bundle.set_mix_color_default();
        if self.photo_area_active != 0 {
            bundle.set_mix_color_from_u32(BACKGROUND_PHOTO_AREA_MIX_COLOR);
        }
    }

    fn is_culled(&self, object: &RuntimeObject, instance_position: Float3) -> bool {
        let half = object.size.scale(0.5);
        let object_pos = object.position.add(instance_position);
        let center = object_pos.add(half);
        let camera_position = self.camera_position.add(self.camera_position_offset);
        let relative = center.sub(camera_position);
        if relative.length_squared() > self.culling_distance_sq {
            return true;
        }
        let distance = relative.x * self.camera_forward.x
            + relative.y * self.camera_forward.y
            + relative.z * self.camera_forward.z;
        let radius = object.size.length() * 0.5 + BACKGROUND_CULL_FAR_DEPTH;
        distance > radius || distance < BACKGROUND_CULL_NEAR_DEPTH
    }

    /// `Background::RenderObjects` (0x402A80): draw each placed stage
    /// object instance whose object mode matches, once per instance.
    pub fn render_objects(&mut self, mode: i32, bundle: &mut AnmManager, rec: &mut Recorder) {
        self.publish_camera(bundle, false);
        let instances = self.instances.clone();
        for instance in &instances {
            if instance.object_index < 0 {
                break;
            }
            let obj_i = instance.object_index as usize;
            let Some(object) = self.objects.get(obj_i) else {
                continue;
            };
            if object.mode != mode as i8 {
                continue;
            }
            let inst_pos = Float3::new(
                instance.position[0],
                instance.position[1],
                instance.position[2],
            );
            if self.is_culled(object, inst_pos) {
                continue;
            }
            self.objects[obj_i].flags |= BACKGROUND_PASSED_DRAW_CULL_FLAG;
            let instruction_count = self.objects[obj_i].instructions.len();
            for instr_idx in 0..instruction_count {
                let (vm_index, position, size_override) = {
                    let instr = &self.objects[obj_i].instructions[instr_idx];
                    (instr.vm_index, instr.position, instr.size_override)
                };
                if let Some(vm) = self.object_vms.get_mut(vm_index) {
                    if vm.render_mode() >= 4 {
                        vm.position_offset = Float3::new(
                            position.x + instance.position[0],
                            position.y + instance.position[1],
                            position.z + instance.position[2],
                        );
                        if size_override.x != 0.0
                            && let Some(sprite) = vm.loaded_sprite
                        {
                            vm.scale_x = size_override.x / sprite.width.max(1.0);
                        }
                        if size_override.y != 0.0
                            && let Some(sprite) = vm.loaded_sprite
                        {
                            vm.scale_y = size_override.y / sprite.height.max(1.0);
                        }
                    }
                    bundle.fog_enabled = vm.render_mode() == 8;
                    bundle.draw_external_vm(vm, rec);
                }
            }
        }
    }

    /// `Background::DrawLowPrio` (0x402990).
    pub fn draw_low_prio(
        &mut self,
        bundle: &mut AnmManager,
        rec: &mut Recorder,
        task: &PhotoTask,
    ) {
        if task.gameplay_load_active {
            return;
        }
        if self.photo_area_active != 0 {
            let _ = rec;
            bundle.set_mix_color_default();
            for vm in &mut self.photo_area_vms {
                bundle.draw_external_vm(vm, rec);
            }
        }
    }

    pub fn new(photo_anm: Option<LoadedId>) -> Self {
        let mut stage_vms = Vec::with_capacity(BACKGROUND_STAGE_VM_COUNT);
        for _ in 0..BACKGROUND_STAGE_VM_COUNT {
            stage_vms.push(AnmVm::default());
        }
        let mut photo_area_vms = Vec::with_capacity(BACKGROUND_PHOTO_AREA_VM_COUNT);
        for _ in 0..BACKGROUND_PHOTO_AREA_VM_COUNT {
            let mut vm = AnmVm::default();
            vm.initialize();
            photo_area_vms.push(vm);
        }
        Self {
            objects: Vec::new(),
            instances: Vec::new(),
            script: Vec::new(),
            instr_offset: 0,
            stage_script_timer: Timer::new(),
            interp_current: [Timer::new(); BACKGROUND_TIMER_SLOT_COUNT],
            interp_end: [0; BACKGROUND_TIMER_SLOT_COUNT],
            interp_modes: [0; BACKGROUND_TIMER_SLOT_COUNT],
            camera_look_at_final: Float3::ZERO,
            camera_look_at_initial: Float3::ZERO,
            camera_look_at_tangent_final: Float3::ZERO,
            camera_look_at_tangent_initial: Float3::ZERO,
            camera_position_final: Float3::ZERO,
            camera_position_initial: Float3::ZERO,
            camera_position_tangent_final: Float3::ZERO,
            camera_position_tangent_initial: Float3::ZERO,
            camera_motion_mode: 0,
            anm: None,
            photo_anm,
            object_vms: Vec::new(),
            stage_vms,
            culling_distance_sq: BACKGROUND_CULLING_DISTANCE * BACKGROUND_CULLING_DISTANCE,
            spell_background_frame_counter: 0,
            photo_area_active: 0,
            photo_area_position: Float3::ZERO,
            photo_area_size: Float3::ZERO,
            photo_area_vms,
            spell_background_base_vm: 0,
            spell_background_overlay_vm: 0,
            photo_blend_current: BackgroundPhotoBlend::default(),
            photo_blend_initial: BackgroundPhotoBlend::default(),
            photo_blend_final: BackgroundPhotoBlend::default(),
            camera_position: Float3::new(0.0, 0.0, BACKGROUND_START_CAMERA_Z),
            camera_position_offset: Float3::ZERO,
            camera_look_at_offset: Float3::new(
                0.0,
                BACKGROUND_START_LOOK_AT_Y,
                BACKGROUND_START_LOOK_AT_Z,
            ),
            camera_up: Float3::new(0.0, 1.0, 0.0),
            field_of_view: std::f32::consts::FRAC_PI_6,
            camera_forward: Float3::ZERO,
            clear_color: 0,
            photo_color: 0,
            camera: StageCamera::default(),
        }
    }

    /// `Background::Initialize` stage load + default camera.
    pub fn load_stage(
        &mut self,
        stage: &StageData,
        bundle: &mut AnmManager,
        rec: &mut Recorder,
        resolve: &mut impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<(), String> {
        self.camera_position = Float3::new(0.0, 0.0, BACKGROUND_START_CAMERA_Z);
        self.camera_look_at_offset =
            Float3::new(0.0, BACKGROUND_START_LOOK_AT_Y, BACKGROUND_START_LOOK_AT_Z);
        self.camera_up = Float3::new(0.0, 1.0, 0.0);
        self.camera_position_offset = Float3::ZERO;
        self.culling_distance_sq = BACKGROUND_CULLING_DISTANCE * BACKGROUND_CULLING_DISTANCE;

        let anm_path = stage.header.anm_path.clone();
        let raw = resolve(&anm_path);
        let path_base = anm_path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&anm_path)
            .to_owned();
        let loaded = bundle
            .preload_anm(rec, 4, &path_base, raw, |name| resolve(name))
            .map_err(|e| format!("background anm {anm_path}: {e}"))?;
        let loaded = loaded.ok_or_else(|| format!("background anm {anm_path} missing"))?;
        self.anm = Some(loaded);

        self.objects.clear();
        self.object_vms.clear();
        let mut vm_index = 0usize;
        for obj in &stage.objects {
            let mut instructions = Vec::new();
            for prim in &obj.primitives {
                let hdr = prim.header();
                let (position, size_override) = match prim {
                    Primitive::Quad {
                        position,
                        width,
                        height,
                        ..
                    } => (
                        Float3::new(position.x, position.y, position.z),
                        Float2::new(*width, *height),
                    ),
                    Primitive::Other { .. } => (Float3::new(0.0, 0.0, 0.0), Float2::new(0.0, 0.0)),
                };
                let mut vm = AnmVm::default();
                vm.initialize();
                bundle.initialize_vm_ref(&mut vm, loaded, hdr.unknown_004 as i32);
                self.object_vms.push(vm);
                instructions.push(ObjectInstr {
                    script_index: hdr.unknown_004,
                    position,
                    size_override,
                    vm_index,
                });
                vm_index += 1;
            }
            self.objects.push(RuntimeObject {
                mode: obj.layer as i8,
                flags: BACKGROUND_UPDATE_VMS_FLAG,
                position: Float3::new(obj.position.x, obj.position.y, obj.position.z),
                size: Float3::new(obj.extent.x, obj.extent.y, obj.extent.z),
                instructions,
            });
        }
        self.instances = stage
            .instances
            .iter()
            .map(|i| RuntimeInstance {
                object_index: i.object_index,
                position: [i.position.x, i.position.y, i.position.z],
            })
            .collect();
        self.script = stage.script_slice().to_vec();
        self.instr_offset = 0;
        self.stage_script_timer.initialize();
        self.camera_forward = Float3::ZERO;
        self.update_camera();
        Ok(())
    }

    pub fn update_camera(&mut self) {
        let eye = self.camera_position.add(self.camera_position_offset);
        let at = self.camera_position.add(self.camera_look_at_offset);
        let aspect = 384.0 / 448.0;
        self.camera.position = eye;
        self.camera.direction = self.camera_look_at_offset;
        self.camera.up = self.camera_up;
        self.camera.normalized_direction = if self.camera_look_at_offset.length() > 0.0 {
            self.camera_look_at_offset.scale(1.0 / self.camera_look_at_offset.length())
        } else {
            Float3::ZERO
        };
        self.camera.value_048 = self.field_of_view;
        self.camera.viewport = crate::out::drawlist::Rect::PLAYFIELD;
        self.camera.view_matrix = look_at_lh(eye, at, self.camera_up);
        self.camera.projection_matrix = perspective_fov_lh(
            self.field_of_view,
            aspect,
            BACKGROUND_NEAR_PLANE,
            BACKGROUND_FAR_PLANE,
        );
        let cross = [
            self.camera_look_at_offset.y * self.camera_up.z
                - self.camera_look_at_offset.z * self.camera_up.y,
            self.camera_look_at_offset.z * self.camera_up.x
                - self.camera_look_at_offset.x * self.camera_up.z,
            self.camera_look_at_offset.x * self.camera_up.y
                - self.camera_look_at_offset.y * self.camera_up.x,
        ];
        let len = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
        self.camera.camera_right = if len != 0.0 {
            Float3::new(cross[0] / len, cross[1] / len, cross[2] / len)
        } else {
            Float3::ZERO
        };
        self.camera.fog = StageFog::new(
            self.photo_blend_current.near_distance,
            self.photo_blend_current.far_distance,
            ((self.photo_blend_current.color) & 0xff) as f32,
            ((self.photo_blend_current.color >> 8) & 0xff) as f32,
            ((self.photo_blend_current.color >> 16) & 0xff) as f32,
            ((self.photo_blend_current.color >> 24) & 0xff) as f32,
        );
    }

    fn init_timer(timer: &mut Timer) {
        timer.current = 0;
        timer.subframe = 0.0;
        timer.previous = -999_999;
    }

    /// `Background::RunStageScript` (0x403440).
    pub fn run_stage_script(&mut self, bundle: &mut AnmManager) {
        let script = self.script.clone();
        let mut guard = 0usize;
        loop {
            guard += 1;
            if guard > 100_000 {
                break;
            }
            let Some(instr) = parse_script_instr(&script, self.instr_offset) else {
                break;
            };
            if instr.time > self.stage_script_timer.current {
                break;
            }
            match instr.opcode {
                0 => break, // HALT -> interpolate
                1 => {
                    // JUMP
                    let timer = arg_i32(&instr, 1);
                    self.stage_script_timer.set_current(timer);
                    let off = arg_i32(&instr, 0);
                    self.instr_offset = if off >= 0 { off as usize } else { 0 };
                    continue;
                }
                2 => {
                    self.camera_position = vec3_from_args(&instr, 0);
                }
                3 => {
                    Self::init_timer(&mut self.interp_current[0]);
                    self.interp_end[0] = arg_i32(&instr, 0);
                    self.interp_modes[0] = arg_i32(&instr, 1) as u16;
                    self.camera_position_initial = self.camera_position;
                    self.camera_position_final = vec3_from_args(&instr, 2);
                }
                4 => {
                    self.camera_look_at_offset = vec3_from_args(&instr, 0);
                }
                5 => {
                    Self::init_timer(&mut self.interp_current[1]);
                    self.interp_end[1] = arg_i32(&instr, 0);
                    self.interp_modes[1] = arg_i32(&instr, 1) as u16;
                    self.camera_look_at_initial = self.camera_look_at_offset;
                    self.camera_look_at_final = vec3_from_args(&instr, 2);
                }
                6 => {
                    self.camera_up = vec3_from_args(&instr, 0);
                }
                7 => {
                    self.field_of_view = arg_f32(&instr, 0);
                }
                8 => {
                    self.photo_blend_current = BackgroundPhotoBlend {
                        color: arg_i32(&instr, 0) as u32,
                        near_distance: arg_f32(&instr, 1),
                        far_distance: arg_f32(&instr, 2),
                    };
                    self.photo_blend_final = self.photo_blend_current;
                    self.clear_color = self.photo_blend_current.color;
                }
                9 => {
                    Self::init_timer(&mut self.interp_current[2]);
                    self.interp_end[2] = arg_i32(&instr, 0);
                    self.interp_modes[2] = arg_i32(&instr, 1) as u16;
                    self.photo_blend_initial = self.photo_blend_current;
                    self.photo_blend_final = BackgroundPhotoBlend {
                        color: arg_i32(&instr, 2) as u32,
                        near_distance: arg_f32(&instr, 3),
                        far_distance: arg_f32(&instr, 4),
                    };
                }
                10 => {
                    Self::init_timer(&mut self.interp_current[0]);
                    self.interp_end[0] = arg_i32(&instr, 0);
                    self.interp_modes[0] = (arg_i32(&instr, 1) as u16) | 0x0800;
                    self.camera_position_initial = self.camera_position;
                    self.camera_position_tangent_initial = vec3_from_args(&instr, 2);
                    self.camera_position_final = vec3_from_args(&instr, 5);
                    self.camera_position_tangent_final = vec3_from_args(&instr, 8);
                }
                11 => {
                    Self::init_timer(&mut self.interp_current[1]);
                    self.interp_end[1] = arg_i32(&instr, 0);
                    self.interp_modes[1] = (arg_i32(&instr, 1) as u16) | 0x0800;
                    self.camera_look_at_initial = self.camera_look_at_offset;
                    self.camera_look_at_tangent_initial = vec3_from_args(&instr, 2);
                    self.camera_look_at_final = vec3_from_args(&instr, 5);
                    self.camera_look_at_tangent_final = vec3_from_args(&instr, 8);
                }
                12 => {
                    self.camera_motion_mode = (arg_i32(&instr, 0) & 0xff) as u8;
                }
                13 => {
                    self.clear_color = arg_i32(&instr, 0) as u32;
                }
                14 => {
                    let vm_idx = arg_i32(&instr, 0);
                    let script_idx = arg_i32(&instr, 1);
                    if (0..BACKGROUND_STAGE_VM_COUNT as i32).contains(&vm_idx) {
                        if script_idx >= 0 {
                            if let Some(loaded) = self.anm {
                                bundle.initialize_vm_ref(
                                    &mut self.stage_vms[vm_idx as usize],
                                    loaded,
                                    script_idx,
                                );
                            }
                        } else {
                            self.stage_vms[vm_idx as usize]
                                .set_flag(crate::core::anm::F_VISIBLE, false);
                        }
                    }
                }
                _ => {}
            }
            self.instr_offset = self.instr_offset.wrapping_add(instr.size as usize);
        }

        // Apply interpolation slots.
        for slot in 0..BACKGROUND_TIMER_SLOT_COUNT {
            if self.interp_end[slot] > 0 {
                self.interp_current[slot].tick();
                let mut t = if self.interp_current[slot].current >= self.interp_end[slot] {
                    self.interp_end[slot] = 0;
                    1.0
                } else {
                    self.interp_current[slot].current as f32 / self.interp_end[slot] as f32
                };
                match self.interp_modes[slot] & 0xff {
                    1 => t = t * t,
                    2 => t = t * t * t,
                    3 => {
                        t = t * t;
                        t = t * t;
                    }
                    4 => {
                        t = 1.0 - t;
                        t = t * t;
                        t = 1.0 - t;
                    }
                    5 => {
                        t = 1.0 - t;
                        t = t * t * t;
                        t = 1.0 - t;
                    }
                    6 => {
                        t = 1.0 - t;
                        t = t * t * t * t;
                        t = 1.0 - t;
                    }
                    _ => {}
                }
                let path = (self.interp_modes[slot] >> 8) & 0xff;
                if path == 0 {
                    match slot {
                        0 => {
                            self.camera_position = self
                                .camera_position_final
                                .sub(self.camera_position_initial)
                                .scale(t)
                                .add(self.camera_position_initial);
                        }
                        1 => {
                            self.camera_look_at_offset = self
                                .camera_look_at_final
                                .sub(self.camera_look_at_initial)
                                .scale(t)
                                .add(self.camera_look_at_initial);
                        }
                        2 => {
                            let a = self.photo_blend_initial;
                            let b = self.photo_blend_final;
                            let lerp_u8 = |x: u8, y: u8| -> u8 {
                                ((y as f32 - x as f32) * t + x as f32) as u8
                            };
                            let ca = a.color.to_le_bytes();
                            let cb = b.color.to_le_bytes();
                            let color = u32::from_le_bytes([
                                lerp_u8(ca[0], cb[0]),
                                lerp_u8(ca[1], cb[1]),
                                lerp_u8(ca[2], cb[2]),
                                lerp_u8(ca[3], cb[3]),
                            ]);
                            self.photo_blend_current = BackgroundPhotoBlend {
                                near_distance: (b.near_distance - a.near_distance) * t
                                    + a.near_distance,
                                far_distance: (b.far_distance - a.far_distance) * t
                                    + a.far_distance,
                                color,
                            };
                            self.clear_color = self.photo_blend_current.color;
                        }
                        _ => {}
                    }
                } else {
                    match slot {
                        0 => {
                            self.camera_position = Float3::new(
                                cubic_hermite(
                                    self.camera_position_initial.x,
                                    self.camera_position_final.x,
                                    self.camera_position_tangent_initial.x,
                                    self.camera_position_tangent_final.x,
                                    t,
                                ),
                                cubic_hermite(
                                    self.camera_position_initial.y,
                                    self.camera_position_final.y,
                                    self.camera_position_tangent_initial.y,
                                    self.camera_position_tangent_final.y,
                                    t,
                                ),
                                cubic_hermite(
                                    self.camera_position_initial.z,
                                    self.camera_position_final.z,
                                    self.camera_position_tangent_initial.z,
                                    self.camera_position_tangent_final.z,
                                    t,
                                ),
                            );
                        }
                        1 => {
                            self.camera_look_at_offset = Float3::new(
                                cubic_hermite(
                                    self.camera_look_at_initial.x,
                                    self.camera_look_at_final.x,
                                    self.camera_look_at_tangent_initial.x,
                                    self.camera_look_at_tangent_final.x,
                                    t,
                                ),
                                cubic_hermite(
                                    self.camera_look_at_initial.y,
                                    self.camera_look_at_final.y,
                                    self.camera_look_at_tangent_initial.y,
                                    self.camera_look_at_tangent_final.y,
                                    t,
                                ),
                                cubic_hermite(
                                    self.camera_look_at_initial.z,
                                    self.camera_look_at_final.z,
                                    self.camera_look_at_tangent_initial.z,
                                    self.camera_look_at_tangent_final.z,
                                    t,
                                ),
                            );
                        }
                        _ => {}
                    }
                }
            }
        }

        // Periodic camera motions.
        match self.camera_motion_mode {
            1 => {
                let angle = self.interp_current[3].current as f32 * std::f32::consts::TAU
                    / BACKGROUND_SWAY_PERIOD_FRAMES as f32
                    - fmath::PI;
                self.camera_position_offset.x = fmath::sin_f(angle) * BACKGROUND_SWAY_DISTANCE;
                self.interp_current[3].tick();
                if self.interp_current[3].current >= BACKGROUND_SWAY_PERIOD_FRAMES {
                    Self::init_timer(&mut self.interp_current[3]);
                }
            }
            2 => {
                let angle = self.interp_current[3].current as f32 * std::f32::consts::TAU
                    / BACKGROUND_SWAY_PERIOD_FRAMES as f32
                    - fmath::PI;
                self.camera_position_offset.x = fmath::sin_f(angle) * BACKGROUND_WIDE_SWAY_DISTANCE;
                self.camera_up.x = -fmath::sin_f(angle) * BACKGROUND_SWAY_TILT;
                self.interp_current[3].tick();
                if self.interp_current[3].current >= BACKGROUND_SWAY_PERIOD_FRAMES {
                    Self::init_timer(&mut self.interp_current[3]);
                }
            }
            3 => {
                let angle = self.interp_current[3].current as f32 * std::f32::consts::TAU
                    / BACKGROUND_ORBIT_PERIOD_FRAMES as f32
                    - fmath::PI;
                self.camera_position_offset.x = fmath::sin_f(angle) * BACKGROUND_ORBIT_RADIUS;
                self.camera_position_offset.z = fmath::cos_f(angle) * BACKGROUND_ORBIT_RADIUS;
                self.camera_up.x = -fmath::sin_f(angle) * BACKGROUND_SWAY_TILT;
                self.interp_current[3].tick();
                if self.interp_current[3].current >= BACKGROUND_ORBIT_PERIOD_FRAMES {
                    Self::init_timer(&mut self.interp_current[3]);
                }
            }
            4 => {
                let angle = self.interp_current[3].current as f32 * std::f32::consts::TAU
                    / BACKGROUND_ROLL_PERIOD_FRAMES as f32
                    - fmath::PI;
                self.camera_up.x = fmath::sin_f(angle);
                self.camera_up.z = fmath::cos_f(angle);
                self.interp_current[3].tick();
                if self.interp_current[3].current >= BACKGROUND_ROLL_PERIOD_FRAMES {
                    Self::init_timer(&mut self.interp_current[3]);
                }
            }
            _ => {}
        }
        self.stage_script_timer.tick();
        self.update_camera();
    }

    pub fn begin_frame_camera(&mut self) {
        self.camera_forward = if self.camera_look_at_offset.length() > 0.0 {
            self.camera_look_at_offset.scale(1.0 / self.camera_look_at_offset.length())
        } else {
            Float3::ZERO
        };
        self.update_camera();
    }

    pub fn set_photo_area(&mut self, position: Float3, size: Float3, anm_mgr: &mut AnmManager) {
        self.photo_area_active = 1;
        self.photo_area_position = position;
        self.photo_area_size = size;
        if self.photo_area_vms[0].loaded_sprite.is_none() {
            if let Some(photo_anm) = self.photo_anm {
                for (i, script) in [
                    PHOTO_ANM_SCRIPT_MASK_DARK_PLATE,
                    PHOTO_ANM_SCRIPT_MASK_SCROLL_GRAIN,
                    PHOTO_ANM_SCRIPT_MASK_MIRRORED_GRAIN,
                ]
                .into_iter()
                .enumerate()
                {
                    anm_mgr.initialize_vm_ref(
                        &mut self.photo_area_vms[i],
                        photo_anm,
                        script,
                    );
                }
            }
        }
    }

    pub fn start_spell_background(
        &mut self,
        anm_mgr: &mut AnmManager,
        enemy_anm: Option<LoadedId>,
        rec: &mut Recorder,
    ) {
        self.spell_background_frame_counter = 1;
        let Some(enemy_anm) = enemy_anm else {
            return;
        };
        self.spell_background_base_vm = anm_mgr.create_vm_at_world(
            enemy_anm,
            SPELL_BACKGROUND_ANM_SCRIPT_BASE,
            Float3::ZERO,
            0,
        );
        self.spell_background_overlay_vm = anm_mgr.create_vm_at_world(
            enemy_anm,
            SPELL_BACKGROUND_ANM_SCRIPT_OVERLAY,
            Float3::ZERO,
            0,
        );
        let _ = rec;
    }

    pub fn stop_spell_background(&mut self, anm_mgr: &mut AnmManager) {
        self.spell_background_frame_counter = 0;
        anm_mgr.mark_for_deletion(self.spell_background_base_vm);
        anm_mgr.mark_for_deletion(self.spell_background_overlay_vm);
    }

    pub fn update_stage_object_vms(&mut self, anm_mgr: &mut AnmManager) {
        let mut vm_cursor = 0usize;
        for object in &mut self.objects {
            let count = object.instructions.len();
            if object.flags & BACKGROUND_UPDATE_VMS_FLAG != 0 {
                let mut active = 0usize;
                for i in 0..count {
                    let vm_idx = vm_cursor + i;
                    if let Some(vm) = self.object_vms.get_mut(vm_idx) {
                        anm_mgr.execute_standalone_vm(vm);
                        if vm.current_instruction.is_some() {
                            active += 1;
                        }
                    }
                }
                if active == 0 {
                    object.flags &= !BACKGROUND_UPDATE_VMS_FLAG;
                }
            }
            vm_cursor += count;
        }
    }

    pub fn apply_photo_area_vms(
        &mut self,
        anm_mgr: &mut AnmManager,
        task: &PhotoTask,
        _rec: &mut Recorder,
    ) {
        // Photo-stage draws mask vms separately; keep their scripts ticking.
        let _ = (anm_mgr, task);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_hermite_interpolates_endpoints_and_smooth_midpoint() {
        assert_eq!(cubic_hermite(0.0, 1.0, 0.0, 0.0, 0.0), 0.0);
        assert_eq!(cubic_hermite(0.0, 1.0, 0.0, 0.0, 1.0), 1.0);
        assert!((cubic_hermite(0.0, 1.0, 0.0, 0.0, 0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn default_background_camera_uses_reference_geometry() {
        let bg = Background::new(None);
        assert_eq!(bg.camera_position, Float3::new(0.0, 0.0, BACKGROUND_START_CAMERA_Z));
        assert_eq!(bg.camera_look_at_offset.y, BACKGROUND_START_LOOK_AT_Y);
        assert_eq!(bg.camera_look_at_offset.z, BACKGROUND_START_LOOK_AT_Z);
        assert_eq!(bg.field_of_view, std::f32::consts::FRAC_PI_6);
    }
}

