use std::sync::Arc;

use calcite_data::{EnvValue, EnvironmentAttributeData, Operation, SpawnSettings};
use calcite_math::{java_clamp, java_max, java_min};

use crate::timeline::lerp;

fn mul3(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] * right[0], left[1] * right[1], left[2] * right[2]]
}

fn mul4(left: [f32; 4], right: [f32; 4]) -> [f32; 4] {
    [left[0] * right[0], left[1] * right[1], left[2] * right[2], left[3] * right[3]]
}

fn multiply3(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    if left == [1.0; 3] {
        right
    } else if right == [1.0; 3] {
        left
    } else {
        mul3(left, right)
    }
}

fn multiply4(left: [f32; 4], right: [f32; 4]) -> [f32; 4] {
    if left == [1.0; 4] {
        right
    } else if right == [1.0; 4] {
        left
    } else {
        mul4(left, right)
    }
}

fn add_channel(left: f32, right: f32) -> f32 {
    java_min(left + right, 1.0)
}

fn subtract_channel(left: f32, right: f32) -> f32 {
    java_max(left - right, 0.0)
}

fn greyscale(rgb: &[f32]) -> f32 {
    rgb[0] * 0.3 + rgb[1] * 0.59 + rgb[2] * 0.11
}

fn scaled(value: f32, scale: f32) -> f32 {
    java_clamp(value * scale, 0.0, 1.0)
}

pub fn lerp3(alpha: f32, from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|index| (to[index] - from[index]) * alpha + from[index])
}

pub fn lerp4(alpha: f32, from: [f32; 4], to: [f32; 4]) -> [f32; 4] {
    [0, 1, 2, 3].map(|index| (to[index] - from[index]) * alpha + from[index])
}

fn alpha_blend_rgb(destination: [f32; 3], source: [f32; 4]) -> [f32; 3] {
    let alpha = source[3];
    if alpha == 0.0 {
        return destination;
    }
    lerp3(alpha, destination, [source[0], source[1], source[2]])
}

fn alpha_blend_channel(result_alpha: f32, source_alpha: f32, destination: f32, source: f32) -> f32 {
    (source * source_alpha + destination * (result_alpha - source_alpha)) / result_alpha
}

fn alpha_blend_argb(destination: [f32; 4], source: [f32; 4]) -> [f32; 4] {
    let source_alpha = source[3];
    if source_alpha == 1.0 {
        return source;
    }
    if source_alpha == 0.0 {
        return destination;
    }
    let alpha = source_alpha + destination[3] * (1.0 - source_alpha);
    let channel = |index: usize| alpha_blend_channel(alpha, source_alpha, destination[index], source[index]);
    [channel(0), channel(1), channel(2), alpha]
}

fn blend_rgb_to_gray(subject: [f32; 3], brightness: f32, factor: f32) -> [f32; 3] {
    let grey = scaled(greyscale(&subject), brightness);
    lerp3(factor, subject, [grey; 3])
}

fn blend_argb_to_gray(subject: [f32; 4], brightness: f32, factor: f32) -> [f32; 4] {
    let grey = scaled(greyscale(&subject), brightness);
    lerp4(factor, subject, [grey, grey, grey, subject[3]])
}

fn boolean(operation: Operation, subject: bool, argument: bool) -> bool {
    match operation {
        Operation::And => argument && subject,
        Operation::Nand => !argument || !subject,
        Operation::Or => argument || subject,
        Operation::Nor => !argument && !subject,
        Operation::Xor => argument ^ subject,
        _ => argument == subject,
    }
}

fn float(operation: Operation, subject: f32, argument: &EnvValue) -> f32 {
    match (operation, argument) {
        (Operation::AlphaBlend, EnvValue::FloatAlpha(value, alpha)) => lerp(*alpha, subject, *value),
        (Operation::Add, EnvValue::Float(value)) => subject + value,
        (Operation::Subtract, EnvValue::Float(value)) => subject - value,
        (Operation::Multiply, EnvValue::Float(value)) => subject * value,
        (Operation::Minimum, EnvValue::Float(value)) => java_min(subject, *value),
        (_, EnvValue::Float(value)) => java_max(subject, *value),
        (_, other) => panic!("{other:?} is not a float modifier argument"),
    }
}

fn integer(operation: Operation, subject: i32, argument: i32) -> i32 {
    match operation {
        Operation::Add => subject.wrapping_add(argument),
        Operation::Subtract => subject.wrapping_sub(argument),
        Operation::Multiply => subject.wrapping_mul(argument),
        Operation::Minimum => subject.min(argument),
        _ => subject.max(argument),
    }
}

fn rgb(operation: Operation, subject: [f32; 3], argument: &EnvValue) -> [f32; 3] {
    match (operation, argument) {
        (Operation::AlphaBlend, EnvValue::Argb(source)) => alpha_blend_rgb(subject, *source),
        (Operation::Add, EnvValue::Rgb(right)) => [0, 1, 2].map(|index| add_channel(subject[index], right[index])),
        (Operation::Subtract, EnvValue::Rgb(right)) => [0, 1, 2].map(|index| subtract_channel(subject[index], right[index])),
        (Operation::Multiply, EnvValue::Rgb(right)) => multiply3(subject, *right),
        (_, EnvValue::GrayBlend(brightness, factor)) => blend_rgb_to_gray(subject, *brightness, *factor),
        (_, other) => panic!("{other:?} is not an RGB modifier argument"),
    }
}

fn argb(operation: Operation, subject: [f32; 4], argument: &EnvValue) -> [f32; 4] {
    match (operation, argument) {
        (Operation::AlphaBlend, EnvValue::Argb(source)) => alpha_blend_argb(subject, *source),
        (Operation::Add, EnvValue::Rgb(right)) => [add_channel(subject[0], right[0]), add_channel(subject[1], right[1]), add_channel(subject[2], right[2]), subject[3]],
        (Operation::Subtract, EnvValue::Rgb(right)) => {
            [subtract_channel(subject[0], right[0]), subtract_channel(subject[1], right[1]), subtract_channel(subject[2], right[2]), subject[3]]
        }
        (Operation::Multiply, EnvValue::Argb(right)) => multiply4(subject, *right),
        (_, EnvValue::GrayBlend(brightness, factor)) => blend_argb_to_gray(subject, *brightness, *factor),
        (_, other) => panic!("{other:?} is not an ARGB modifier argument"),
    }
}

fn overlay(first: &Arc<SpawnSettings>, second: &Arc<SpawnSettings>, categories: usize) -> Arc<SpawnSettings> {
    if first.is_empty() {
        return second.clone();
    }
    if second.is_empty() {
        return first.clone();
    }
    let covers_categories = first.categories.iter().all(|(category, _)| second.category(*category).is_some());
    let covers_costs = first.costs.iter().all(|cost| second.cost(cost.entity_type).is_some());
    if covers_categories && covers_costs {
        return second.clone();
    }
    let categories = (0..categories)
        .filter_map(|category| second.category(category).or_else(|| first.category(category)).map(|spawners| (category, spawners.to_vec())))
        .collect();
    let mut costs = first.costs.clone();
    for cost in &second.costs {
        match costs.iter_mut().find(|known| known.entity_type == cost.entity_type) {
            Some(known) => *known = *cost,
            None => costs.push(*cost),
        }
    }
    costs.sort_by_key(|cost| cost.entity_type);
    Arc::new(SpawnSettings { categories, costs })
}

fn append(subject: &EnvValue, argument: &EnvValue) -> EnvValue {
    match (subject, argument) {
        (_, EnvValue::Particles(added)) if added.is_empty() => subject.clone(),
        (EnvValue::Particles(existing), _) if existing.is_empty() => argument.clone(),
        (EnvValue::Particles(existing), EnvValue::Particles(added)) => EnvValue::Particles(existing.iter().chain(added.iter()).cloned().collect()),
        (_, other) => panic!("{other:?} is not a list modifier argument"),
    }
}

pub fn apply(operation: Operation, subject: &EnvValue, argument: &EnvValue) -> EnvValue {
    match (operation, subject) {
        (Operation::Override, _) => argument.clone(),
        (Operation::Append, _) => append(subject, argument),
        (Operation::Overlay, EnvValue::Spawns(first)) => EnvValue::Spawns(overlay(first, argument.spawns(), calcite_data::mob_categories().len())),
        (_, EnvValue::Bool(value)) => EnvValue::Bool(boolean(operation, *value, argument.boolean())),
        (_, EnvValue::Float(value)) => EnvValue::Float(float(operation, *value, argument)),
        (_, EnvValue::Int(value)) => match argument {
            EnvValue::Int(right) => EnvValue::Int(integer(operation, *value, *right)),
            other => panic!("{other:?} is not an integer modifier argument"),
        },
        (_, EnvValue::Rgb(value)) => EnvValue::Rgb(rgb(operation, *value, argument)),
        (_, EnvValue::Argb(value)) => EnvValue::Argb(argb(operation, *value, argument)),
        (_, other) => panic!("{operation:?} doesn't modify {other:?}"),
    }
}

pub fn sanitize(data: &EnvironmentAttributeData, value: EnvValue) -> EnvValue {
    match (data.range, value) {
        (Some((min, max)), EnvValue::Float(value)) if !(value >= min && value <= max) => {
            EnvValue::Float(if value < min { min } else { java_min(value, max) })
        }
        (_, value) => value,
    }
}
