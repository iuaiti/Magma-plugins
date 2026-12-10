use crate::compile::Compiler;
use crate::compile::ir::IrId;
use crate::definition::{Axis, Rounding, Unary};
use crate::sampler::{MapOp, Node, NodeId, ZipOp};

pub fn unary_node(unary: Unary, input: NodeId) -> Node {
    match unary {
        Unary::Abs => Node::Abs(input),
        Unary::Square => Node::Square(input),
        Unary::Cube => Node::Cube(input),
        Unary::HalfNegative => Node::LeakyRelu(input, 0.5),
        Unary::QuarterNegative => Node::LeakyRelu(input, 0.25),
        Unary::Negate => Node::Negate(input),
        Unary::Squeeze => Node::Squeeze(input),
        Unary::Sqrt => Node::Map(input, MapOp::Sqrt),
        Unary::Reciprocal => Node::Map(input, MapOp::Reciprocal),
        Unary::Log => Node::Map(input, MapOp::Log),
        Unary::Sign => Node::Map(input, MapOp::Sign),
    }
}

impl Compiler<'_> {
    pub(super) fn lower_round(&mut self, rounding: Rounding, input: IrId, multiple: IrId) -> NodeId {
        let input_node = self.lower(input);
        if self.constant(multiple) == Some(1.0) {
            return self.program.push(Node::Map(input_node, MapOp::Round(rounding)));
        }
        let multiple = self.lower(multiple);
        self.program.push(Node::Zip(input_node, multiple, ZipOp::Round(rounding)))
    }

    pub(super) fn lower_pow(&mut self, base: IrId, exponent: IrId) -> NodeId {
        let base_node = self.lower(base);
        let exponent_node = self.lower(exponent);
        if let Some(value) = self.constant(base) {
            return self.program.push(Node::Map(exponent_node, MapOp::PowBase(f64::from(value))));
        }
        let Some(value) = self.constant(exponent) else {
            return self.program.push(Node::Zip(base_node, exponent_node, ZipOp::Pow));
        };
        let special = match value.abs() {
            0.5 => self.program.push(Node::Map(base_node, MapOp::Sqrt)),
            1.0 => base_node,
            2.0 => self.program.push(Node::Square(base_node)),
            3.0 => self.program.push(Node::Cube(base_node)),
            _ => return self.program.push(Node::Map(base_node, MapOp::PowExponent(f64::from(value)))),
        };
        if value >= 0.0 { special } else { self.program.push(Node::Map(special, MapOp::Reciprocal)) }
    }

    pub(super) fn lower_domain_warp(&mut self, input: IrId, offsets: [IrId; 3]) -> NodeId {
        let flat = self.arena.axes(input) & Axis::Y.bit() == 0;
        let input_node = self.lower(input);
        if let [Some(x), Some(y), Some(z)] = offsets.map(|offset| self.constant(offset)) {
            return self.program.push(Node::WarpConst { input: input_node, offset: [x as i32, y as i32, z as i32] });
        }
        let offset_x = self.lower(offsets[0]);
        let offset_z = self.lower(offsets[2]);
        if flat {
            return self.program.push(Node::WarpXz { input: input_node, offset_x, offset_z });
        }
        let offset_y = self.lower(offsets[1]);
        self.program.push(Node::Warp { input: input_node, offsets: [offset_x, offset_y, offset_z] })
    }
}
