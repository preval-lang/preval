use crate::ir::Block;
use crate::ir::Operation;
use crate::ir::Statement;
use crate::tokeniser::Literal;
use crate::typ::{ConcreteType, Instantiator, IntegerSize, Type, TypeId, type_id};
use crate::value::{Value, primitive::F16};

pub fn literal(
	lit: Literal,
	typ: TypeId,
	function: &mut Vec<Block>,
	block: &mut usize,
	store: Option<usize>,
	ins: &mut Instantiator,
) {
	if let Some(store) = store {
		function[*block].statements.push(Statement {
			store: Some(store),
			operation: Operation::LoadLiteral(match lit {
				// TODO: Add method on Literal for this
				Literal::Bool(b) => Value::new(b, typ),
				Literal::String(b) => Value::new(b, typ),
				Literal::Usize(b) => integer_literal(b, typ, ins),
				Literal::Float(b) => float_literal(b, typ, ins),
			}),
		});
	}
}

fn float_literal(value: f64, typ: TypeId, ins: &mut Instantiator) -> Value {
	match ins.type_of(typ) {
		Type::Concrete(ConcreteType::Float { size: 16 }) => {
			Value::new(F16::from_f32(value as f32), typ)
		}
		Type::Concrete(ConcreteType::Float { size: 32 }) => Value::new(value as f32, typ),
		Type::Concrete(ConcreteType::Float { size: 64 }) => Value::new(value, typ),
		_ => panic!("unsupported floating-point literal type"),
	}
}

fn integer_literal(value: usize, typ: TypeId, ins: &mut Instantiator) -> Value {
	match ins.type_of(typ) {
		Type::Concrete(ConcreteType::Integer { size, signed }) => match (size, signed) {
			(IntegerSize::Size, true) => Value::new(
				isize::try_from(value).expect("type checker validates integer literal range"),
				typ,
			),
			(IntegerSize::Size, false) => Value::new(value, typ),
			(IntegerSize::Number(8), true) => Value::new(
				i8::try_from(value).expect("type checker validates integer literal range"),
				typ,
			),
			(IntegerSize::Number(16), true) => Value::new(
				i16::try_from(value).expect("type checker validates integer literal range"),
				typ,
			),
			(IntegerSize::Number(32), true) => Value::new(
				i32::try_from(value).expect("type checker validates integer literal range"),
				typ,
			),
			(IntegerSize::Number(64), true) => Value::new(
				i64::try_from(value).expect("type checker validates integer literal range"),
				typ,
			),
			(IntegerSize::Number(8), false) => Value::new(
				u8::try_from(value).expect("type checker validates integer literal range"),
				typ,
			),
			(IntegerSize::Number(16), false) => Value::new(
				u16::try_from(value).expect("type checker validates integer literal range"),
				typ,
			),
			(IntegerSize::Number(32), false) => Value::new(
				u32::try_from(value).expect("type checker validates integer literal range"),
				typ,
			),
			(IntegerSize::Number(64), false) => Value::new(
				u64::try_from(value).expect("type checker validates integer literal range"),
				typ,
			),
			_ => panic!("unsupported integer literal type"),
		},
		Type::Concrete(ConcreteType::Float { size: 16 }) => {
			Value::new(F16::from_f32(value as f32), typ)
		}
		Type::Concrete(ConcreteType::Float { size: 32 }) => Value::new(value as f32, typ),
		Type::Concrete(ConcreteType::Float { size: 64 }) => Value::new(value as f64, typ),
		_ if typ == type_id::usize => Value::new(value, typ),
		_ => panic!("unsupported numeric literal type"),
	}
}
