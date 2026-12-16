mod physics;
mod script;

use std::env;

use macroquad::{miniquad::window::quit, prelude::*};

use crate::physics::{apply_collision, init_with_gravity};

const FONT_SIZE: f32 = 25.; // normal font size
const FONT_WIDTH: f32 = 10.; // estimated font width
const TEXT_MARGIN: f32 = 5.; // margin for any text box
const TEXT_BOX_HEIGHT: f32 = FONT_SIZE + (2. * TEXT_MARGIN); // height of 1 text box

const HELP_TEXT: &str = "Press <Space> to pause/run, r to restart";

/// If 2 objects are at least this close, we will consider them to be collided
const COLLISION_DIST: f32 = 0.001;

/// If object move this slow, will consider it to be still
const VELOCITY_THRESHOLD: f32 = 0.6;

/// Entire game state
#[derive(Debug, PartialEq, Clone)]
pub struct State {
    /// time of the simulator (can be paused)
    time: f32,

    /// time passing rate of simulator compared to real life
    time_step: f32,

    /// is the simulator running
    running: bool,

    /// gravity: positive = point downward
    gravity: f32,

    /// rigid objects
    objs: Vec<Object>,
}

/// Rigid object in the game
#[derive(Debug, PartialEq, Clone)]
pub struct Object {
    id: String, // its name
    shape: Shape,
    pos: Vec2,
    mass: f32,
    vel: Vec2,   // velocity
    force: Vec2, // force done on it, will tell acc
    acc: Vec2,   // acceleration
    dim: Dim,
}

/// Object shape
#[derive(PartialEq, Debug, Clone)]
pub enum Shape {
    Box,
    Ball,
}

/// Dimension of an object,
/// - width-height for box
/// - radius for ball
#[derive(Debug, PartialEq, Clone)]
pub enum Dim {
    WH(f32, f32), // width-height
    R(f32),       // radius
}

/// Simulator state
impl State {
    pub fn new() -> Self {
        Self {
            time: 0.,
            time_step: 1.,
            running: true,
            gravity: 9.8,
            objs: Vec::new(),
        }
    }
}

impl Object {
    pub fn new(id: String, shape: Shape, x: f32, y: f32, mass: f32, dim: Dim) -> Self {
        Self {
            id,
            shape,
            mass,
            pos: Vec2::new(x, y),
            vel: Vec2::ZERO,
            acc: Vec2::ZERO,
            force: Vec2::ZERO,
            dim,
        }
    }

    /// Whether it touches other object
    /// TODO
    pub fn collide(&self, other: &Object) -> bool {
        true
    }

    /// Whether it hit the floor
    pub fn hit_floor(&self, ground_y: f32) -> bool {
        match self.dim {
            Dim::WH(_, h) => self.pos.y + h + COLLISION_DIST >= ground_y,
            Dim::R(r) => self.pos.y + r + COLLISION_DIST >= ground_y,
        }
    }

    /// Escape itself from digging into floor
    /// requires: must hit_floor
    pub fn escape_floor(&mut self, ground_y: f32) {
        debug_assert!(self.hit_floor(ground_y));
        match self.dim {
            Dim::WH(_, h) => {
                self.pos.y = ground_y - h - 1.1 * COLLISION_DIST;
            }
            Dim::R(r) => {
                self.pos.y = ground_y - r - 1.1 * COLLISION_DIST;
            }
        }
    }
}

/// Game's window config
fn window_cfg() -> Conf {
    Conf {
        window_title: "RPG".to_string(),
        window_height: 720,
        window_width: 1280,
        ..Default::default()
    }
}

/// Draw debug state at top left
fn draw_debug_text(state: &State) {
    draw_text(
        format!(
            "FPS: {} | time: {:.2} | {}",
            get_fps(),
            state.time,
            if state.running { "running" } else { "paused" }
        ),
        TEXT_MARGIN,
        FONT_SIZE + TEXT_MARGIN,
        FONT_SIZE,
        RED,
    );
}

/// Draw help text at the middle bottom
fn draw_help_text() {
    draw_text(
        HELP_TEXT,
        (screen_width() - (HELP_TEXT.len() as f32 * FONT_WIDTH)) / 2.,
        screen_height() - 2. * TEXT_MARGIN,
        FONT_SIZE,
        WHITE,
    );
}

#[macroquad::main(window_cfg)]
async fn main() {
    let args: Vec<String> = env::args().collect();
    // First argument = source file
    let init_state = if args.len() > 1 {
        match script::source(&args[1]) {
            Ok(s) => s,
            Err(e) => {
                println!("Script error: {e}",);
                quit();
                unreachable!()
            }
        }
    } else {
        State::new()
    };

    // Save init state for restart
    let mut state = init_state.clone();

    loop {
        // figuring out the state

        // user pause/run
        if is_key_pressed(KeyCode::Space) {
            state.running = !state.running;
        }
        // user restart
        if is_key_pressed(KeyCode::R) {
            state = init_state.clone();
        }

        // calculate ground position
        let ground_y = screen_height() - TEXT_BOX_HEIGHT;

        // update simulator time
        if state.running {
            let dt = state.time_step * get_frame_time();
            state.time += dt;

            // 2 choices:
            // 1) have to store
            // current a, v, and position
            // Will try to do forward Euler: when update, do:
            // - s += h * v
            // - v += h * a
            // - a = sum(force) / m
            // NOTE: there is something call semi-implicit euler that do
            // - s += h * v
            // - v += h * f(t_n, s) <- use newly computed s
            // - a += sum(force) / m
            //
            //
            // 2) just do it exact
            // we know a is constant for now
            // so s(t) = 1/2 * a * t^2
            //

            // I'll do Forward Euler
            for obj in state.objs.iter_mut() {
                obj.pos += dt * obj.vel;
                obj.vel += dt * obj.acc;
            }

            // Apply force to all objects
            init_with_gravity(state.gravity, &mut state.objs);
            apply_collision(&mut state.objs, ground_y / 100.);

            // Calculate acceleration after force computation
            for obj in state.objs.iter_mut() {
                obj.acc = obj.force / obj.mass;
                println!("acc: {}", obj.acc);
                println!("vel: {}", obj.vel);
            }
        }

        //
        // draw:
        //
        clear_background(BLACK);

        // draw objects
        // Let's say 1px = 1cm.
        for obj in state.objs.iter() {
            match obj.dim {
                Dim::WH(w, h) => {
                    draw_rectangle(
                        obj.pos.x * 100.,
                        obj.pos.y * 100.,
                        w * 100.,
                        h * 100.,
                        WHITE,
                    );
                }
                Dim::R(r) => {
                    draw_circle(obj.pos.x * 100., obj.pos.y * 100., r * 100., WHITE);
                }
            }
        }

        // Some text
        draw_debug_text(&state);
        draw_help_text();

        // draw ground
        draw_line(0., ground_y, screen_width(), ground_y, 1.25, WHITE);

        next_frame().await
    }
}
