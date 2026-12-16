//! # Physics library
//! Everything about physics simulation
//!

use macroquad::math::Vec2;

use crate::{COLLISION_DIST, Object, VELOCITY_THRESHOLD};

/// Initialize force calculation with gravity
pub fn init_with_gravity(g: f32, objs: &mut Vec<Object>) {
    for obj in objs {
        obj.force = Vec2 {
            x: 0.,
            y: g * obj.mass,
        };
    }
}

/// Calculate and adjust new velocity and position of objects of collide.
///
/// I think using force to handle collsion is very hard because
/// it happends in a very short period of time with huge force.
/// Our frame time can't capture what happen and always misbehave.
pub fn apply_collision(objs: &mut Vec<Object>, ground_y: f32) {
    // TODO NOW: obj collide with each other

    // If hit the floor, we readjust the velocity
    for obj in objs {
        if obj.hit_floor(ground_y) {
            // if this slow, just be still bro
            if obj.vel.y.abs() <= VELOCITY_THRESHOLD {
                obj.vel.y = 0.;
            } else {
                // otherwise, take away its energy
                obj.vel.y *= -0.2;
                // readjust y-pos so that it doesn't take effect twice
                obj.escape_floor(ground_y);
            }
        }
    }
}
