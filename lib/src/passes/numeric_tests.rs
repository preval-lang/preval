use std::{borrow::Cow, collections::HashMap};

use crate::{
	error::Error,
	ir::{Block, Operation},
	parser::{
		module::{declaration_pass, implementation_pass},
		typ::InfoTypeExpr,
	},
	tokeniser::tokenise,
	typ::{ConcreteType, Implementation, Instantiator, Type, TypeError, TypeExpr, type_id},
	value::{Value, primitive::F16},
	vm::{RunResult, evaluate},
};

fn compile_main(source: &str) -> (Vec<Type>, Vec<Block>) {
	let tokens = tokenise(source, 0, Cow::Borrowed("numeric-test")).unwrap();
	let mut ins = Instantiator::new();
	declaration_pass(&tokens, &mut ins.global_namespace).unwrap();
	implementation_pass(&mut ins, None).unwrap_or_else(|error| panic!("{source}: {error:?}"));

	let main = ins
		.instantiate(
			&InfoTypeExpr {
				expr: TypeExpr::Name("main".to_string(), Vec::new()),
				idx: crate::error::Span {
					file: "numeric-test".to_string(),
					index: 0,
				},
			},
			&[],
		)
		.unwrap();
	let types = ins.into_types();
	let Type::Concrete(ConcreteType::Function(_, _, Implementation::Normal(blocks))) =
		types[main.index()].clone()
	else {
		panic!("main should compile to a normal function");
	};
	(types, blocks)
}

fn compile_error(source: &str) -> TypeError {
	let tokens = tokenise(source, 0, Cow::Borrowed("numeric-test")).unwrap();
	let mut ins = Instantiator::new();
	declaration_pass(&tokens, &mut ins.global_namespace).unwrap();
	match implementation_pass(&mut ins, None)
		.expect_err("the expression should fail type checking")
		.data
	{
		Error::TypeError(error) => error,
		Error::ParseError(_) => panic!("unexpected parse error"),
	}
}

fn evaluate_main(source: &str, args: HashMap<usize, Option<Value>>) -> RunResult {
	let (mut types, blocks) = compile_main(source);
	let mut args = args;
	evaluate(&mut types, blocks, &mut args, 0, Vec::new())
}

#[test]
fn all_numeric_types_compile_to_a_single_arithmetic_instruction() {
	for typ in [
		"i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f16", "f32", "f64", "isize",
	] {
		let (_, blocks) = compile_main(&format!("fn main(a: {typ}, b: {typ}): {typ} {{ a + b }}"));
		let arithmetic_count = blocks
			.iter()
			.flat_map(|block| &block.statements)
			.filter(|statement| matches!(statement.operation, Operation::Arithmetic { .. }))
			.count();
		assert_eq!(
			arithmetic_count, 1,
			"{typ} should have one arithmetic IR instruction"
		);
	}
}

#[test]
fn integer_arithmetic_operators_evaluate() {
	for (operator, expected) in [("+", 12i32), ("-", 6), ("*", 27), ("/", 3)] {
		let result = evaluate_main(
			&format!("fn main(a: i32, b: i32): i32 {{ a {operator} b }}"),
			HashMap::from([
				(0, Some(Value::new(9i32, type_id::i32))),
				(1, Some(Value::new(3i32, type_id::i32))),
			]),
		);
		let RunResult::Concrete(value) = result else {
			panic!("{operator} should evaluate to a concrete value");
		};
		assert_eq!(value.data.as_any().downcast_ref::<i32>(), Some(&expected));
	}
}

#[test]
fn floating_point_arithmetic_evaluates_with_f16_rounding() {
	let result = evaluate_main("fn main(): f32 { 1.5 + 2.25 }", HashMap::new());
	let RunResult::Concrete(value) = result else {
		panic!("f32 literals should evaluate concretely");
	};
	assert_eq!(value.data.as_any().downcast_ref::<f32>(), Some(&3.75));

	let result = evaluate_main(
		"fn main(a: f16, b: f16): f16 { a + b }",
		HashMap::from([
			(0, Some(Value::new(F16::from_f32(1.5), type_id::f16))),
			(1, Some(Value::new(F16::from_f32(2.25), type_id::f16))),
		]),
	);
	let RunResult::Concrete(value) = result else {
		panic!("f16 addition should evaluate concretely");
	};
	assert_eq!(
		value
			.data
			.as_any()
			.downcast_ref::<F16>()
			.map(|value| value.to_f32()),
		Some(3.75),
	);

	let result = evaluate_main(
		"fn main(a: f64, b: f64): f64 { a / b }",
		HashMap::from([
			(0, Some(Value::new(9.0f64, type_id::f64))),
			(1, Some(Value::new(2.0f64, type_id::f64))),
		]),
	);
	let RunResult::Concrete(value) = result else {
		panic!("f64 division should evaluate concretely");
	};
	assert_eq!(value.data.as_any().downcast_ref::<f64>(), Some(&4.5));
}

#[test]
fn arithmetic_obeys_multiplication_precedence() {
	let result = evaluate_main(
		"fn main(a: i32, b: i32, c: i32): i32 { a + b * c }",
		HashMap::from([
			(0, Some(Value::new(2i32, type_id::i32))),
			(1, Some(Value::new(3i32, type_id::i32))),
			(2, Some(Value::new(4i32, type_id::i32))),
		]),
	);
	let RunResult::Concrete(value) = result else {
		panic!("arithmetic expression should evaluate concretely");
	};
	assert_eq!(value.data.as_any().downcast_ref::<i32>(), Some(&14));
}

#[test]
fn integer_literals_adopt_the_expected_numeric_type() {
	let result = evaluate_main("fn main(): i8 { 4 + 3 }", HashMap::new());
	let RunResult::Concrete(value) = result else {
		panic!("typed integer literals should evaluate concretely");
	};
	assert_eq!(value.data.as_any().downcast_ref::<i8>(), Some(&7));

	let result = evaluate_main(
		"fn main(a: i8): i8 { a + 3 }",
		HashMap::from([(0, Some(Value::new(4i8, type_id::i8)))]),
	);
	let RunResult::Concrete(value) = result else {
		panic!("an integer literal should adopt its operand type");
	};
	assert_eq!(value.data.as_any().downcast_ref::<i8>(), Some(&7));

	assert!(matches!(
		compile_error("fn main(): i8 { 128 }"),
		TypeError::NumericLiteralOutOfRange(_)
	));
}

#[test]
fn arithmetic_rejects_mixed_numeric_types() {
	for source in [
		"fn main(a: i8, b: i16): i8 { a + b }",
		"fn main(a: f32, b: f64): f32 { a * b }",
		"fn main(a: isize, b: i64): isize { a - b }",
	] {
		assert!(matches!(
			compile_error(source),
			TypeError::IncompatibleTypes { .. }
		));
	}
}

#[test]
fn unknown_operands_preserve_the_arithmetic_instruction() {
	let result = evaluate_main(
		"fn main(a: i64, b: i64): i64 { a / b }",
		HashMap::from([(0, None), (1, None)]),
	);
	let RunResult::Partial(partial) = result else {
		panic!("unknown arithmetic inputs should residualize");
	};
	assert!(partial.blocks.iter().any(|block| {
		block.statements.iter().any(|statement| {
			matches!(
				&statement.operation,
				Operation::Arithmetic {
					operator: crate::ir::ArithmeticOperator::Divide,
					..
				}
			)
		})
	}));
}
