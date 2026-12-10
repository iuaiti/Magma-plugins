use calcite_math::JavaFloat;
use crate::outbox::Outbox;

use calcite_java::mth::{atan2, rad_to_deg, wrap_degrees};
use calcite_protocol::play;


use super::PlayListener;
use crate::game::{Shared, send};

const FULL_TURN: f32 = 360.0;
const RIGHT_ANGLE: f32 = 90.0;

pub fn look_rotation(from: [f64; 3], to: [f64; 3]) -> [f32; 2] {
    let [dx, dy, dz] = [0, 1, 2].map(|axis| to[axis] - from[axis]);
    let horizontal = (dx * dx + dz * dz).sqrt();
    let x_rot = wrap_degrees((-rad_to_deg(atan2(dy, horizontal))) as f32);
    let y_rot = wrap_degrees(rad_to_deg(atan2(dz, dx)) as f32 - RIGHT_ANGLE);
    [y_rot, x_rot]
}

impl PlayListener {
    pub fn aim(&self, shared: &Shared) -> super::Aim {
        super::Aim::of(self.position(), self.eye_height(shared), self.rotation())
    }

    pub fn eye_position(&self, shared: &Shared, eyes: bool) -> [f64; 3] {
        let [x, y, z] = self.position();
        if eyes { [x, y + self.eye_height(shared), z] } else { [x, y, z] }
    }

    pub fn look_at(
        &mut self,
        shared: &Shared,
        commands: &Outbox,
        from_eyes: bool,
        target: [f64; 3],
        entity: Option<(i32, bool)>,
    ) {
        let [y_rot, x_rot] = look_rotation(self.eye_position(shared, from_eyes), target);
        let body = &mut self.movement.body;
        body.rotation = [y_rot, (x_rot % FULL_TURN).java_clamp(-RIGHT_ANGLE, RIGHT_ANGLE)];
        body.head = y_rot;
        send(commands, play::player_look_at(from_eyes, target, entity));
    }
}
