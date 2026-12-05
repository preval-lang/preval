use std::{borrow::Cow, collections::HashMap};

use crate::{
	error::Span,
	parser::{
		module::{declaration_pass, implementation_pass},
		typ::InfoTypeExpr,
	},
	tokeniser::tokenise,
	typ::{ConcreteType, Implementation, Instantiator, Type, TypeExpr},
	value::Value,
	vm::{RunResult, evaluate},
};

fn evaluate_main(source: &str, args: HashMap<usize, Option<Value>>) -> RunResult {
	let file = Cow::Borrowed("array-test");
	let tokens = tokenise(source, 0, file.clone()).unwrap();
	let mut ins = Instantiator::new();
	declaration_pass(&tokens, &mut ins.global_namespace).unwrap();
	implementation_pass(&mut ins, None).unwrap();

	let main = ins
		.instantiate(
			&InfoTypeExpr {
				expr: TypeExpr::Name("main".to_string(), Vec::new()),
				idx: Span {
					file: file.to_string(),
					index: 0,
				},
			},
			&[],
		)
		.unwrap();
	let mut types = ins.into_types();
	let mut args = args;
	let Type::Concrete(ConcreteType::Function(_, _, Implementation::Normal(blocks))) =
		types[main.index()].clone()
	else {
		panic!("main should compile to a normal function");
	};

	evaluate(&mut types, blocks, &mut args, 0, Vec::new())
}

#[test]
fn annotated_array_literal_and_spread_can_be_indexed() {
	let result = evaluate_main(
		"fn main(): usize { let a: usize[] = [1, 2, 3]; let b = [...a, 4]; b[3] }",
		HashMap::new(),
	);

	let RunResult::Concrete(value) = result else {
		panic!("fully known array operations should evaluate concretely");
	};
	assert_eq!(value.data.as_any().downcast_ref::<usize>(), Some(&4),);
}

#[test]
fn arrays_and_spread_support_non_usize_elements() {
	let result = evaluate_main(
		"fn main(): String { let a: String[] = [\"first\", \"second\"]; let b = [...a, \"third\"]; b[2] }",
		HashMap::new(),
	);

	let RunResult::Concrete(value) = result else {
		panic!("fully known string array operations should evaluate concretely");
	};
	assert_eq!(
		value
			.data
			.as_any()
			.downcast_ref::<String>()
			.map(String::as_str),
		Some("third"),
	);
}

#[test]
fn unknown_spread_residualizes_the_array_and_index() {
	let result = evaluate_main(
		"fn main(a: usize[]): usize { let b = [...a, 4]; b[0] }",
		HashMap::from([(0, None)]),
	);

	assert!(matches!(result, RunResult::Partial(_)));
}

#[test]
fn indexing_a_known_element_of_a_partially_known_array_stays_known() {
	let result = evaluate_main(
		"fn main(value: usize): usize { let a: usize[] = [1, value, 3]; a[0] }",
		HashMap::from([(0, None)]),
	);

	let RunResult::Partial(partial) = result else {
		panic!("array initialization with an unknown element should residualize");
	};
	assert!(partial.blocks.iter().any(|block| {
		block.statements.iter().any(|statement| {
			matches!(
				&statement.operation,
				crate::ir::Operation::InitializeArray(_, _)
			)
		})
	}));
	assert!(partial.blocks.iter().any(|block| {
		let crate::ir::Terminal::Return(returned) = &block.terminal else {
			return false;
		};
		block.statements.iter().any(|statement| {
			statement.store == Some(*returned)
				&& matches!(
					&statement.operation,
					crate::ir::Operation::LoadLiteral(value)
						if value.data.as_any().downcast_ref::<usize>() == Some(&1)
				)
		})
	}));
}

#[test]
fn nested_partially_known_arrays_keep_the_index_operation_for_residualization() {
	let result = evaluate_main(
		"fn main(value: usize): usize { let a: usize[][] = [[1, value], [3]]; a[0][0] }",
		HashMap::from([(0, None)]),
	);

	let RunResult::Partial(partial) = result else {
		panic!("nested partially known arrays should residualize");
	};
	assert!(partial.blocks.iter().any(|block| {
		block
			.statements
			.iter()
			.any(|statement| matches!(&statement.operation, crate::ir::Operation::Index(_, _)))
	}));
}
