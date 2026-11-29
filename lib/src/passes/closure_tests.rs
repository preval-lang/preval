use std::{borrow::Cow, collections::HashMap};

use crate::{
	ir::{Block, IRContext, Operation, Terminal, to_ir},
	parser::expression::parse_expression,
	tokeniser::tokenise,
	typ::{Instantiator, type_id},
	value::Value,
	vm::{RunResult, evaluate},
};

use super::type_check_expr::{Scope, infer_expr_type};

fn compile_and_run(source: &str) -> Value {
	let tokens = tokenise(source, 0, Cow::Borrowed("closure-test")).unwrap();
	let expression = match parse_expression(&tokens, &[]) {
		Ok(expression) => expression,
		Err(_) => panic!("closure test expression failed to parse"),
	};
	let mut instantiator = Instantiator::new();
	let mut scope = Scope::new();
	let expression = infer_expr_type(
		expression,
		&mut instantiator,
		&mut scope,
		type_id::empty_tuple,
		&[],
	)
	.unwrap();

	let mut blocks = vec![Block {
		statements: Vec::new(),
		terminal: Terminal::Return(0),
	}];
	let mut locals = HashMap::new();
	let mut next_var = 0;
	let mut block = 0;
	{
		let mut context = IRContext {
			generics: &[],
			ins: &mut instantiator,
			blocks: &mut blocks,
			locals: &mut locals,
			next_var: &mut next_var,
		};
		to_ir(&mut block, expression, Some(0), true, &mut context);
	}

	let mut types = instantiator.into_types();
	let result = evaluate(&mut types, blocks, &mut HashMap::new(), 0, vec![]);
	match result {
		RunResult::Concrete(value) => value,
		other => panic!("expected concrete closure test result, got {other:?}"),
	}
}

fn assert_usize(value: Value, expected: usize) {
	assert_eq!(
		value.data.as_any().downcast_ref::<usize>().copied(),
		Some(expected)
	);
}

#[test]
fn closure_copies_a_captured_value() {
	assert_usize(
		compile_and_run("{ let value = 7; let get = fn(): usize { value }; get() }"),
		7,
	);
}

#[test]
fn closure_without_captures_still_runs() {
	assert_usize(
		compile_and_run("{ let get = fn(): usize { 13 }; get() }"),
		13,
	);
}

#[test]
fn closure_capture_is_bound_before_a_later_shadow() {
	assert_usize(
		compile_and_run("{ let value = 7; let get = fn(): usize { value }; let value = 9; get() }"),
		7,
	);
}

#[test]
fn nested_closures_forward_grandparent_captures() {
	assert_usize(
		compile_and_run(
			"{ let value = 11; let outer = fn() { fn(): usize { value } }; let inner = outer(); inner() }",
		),
		11,
	);
}

#[test]
fn closure_creation_residualizes_when_a_capture_is_unknown() {
	let tokens = tokenise("fn(): usize { value }", 0, Cow::Borrowed("closure-test")).unwrap();
	let expression = match parse_expression(&tokens, &[]) {
		Ok(expression) => expression,
		Err(_) => panic!("closure test expression failed to parse"),
	};
	let mut instantiator = Instantiator::new();
	let mut scope = Scope::new();
	let binding = scope.insert("value".to_string(), type_id::usize);
	let expression = infer_expr_type(
		expression,
		&mut instantiator,
		&mut scope,
		type_id::empty_tuple,
		&[],
	)
	.unwrap();

	let mut blocks = vec![Block {
		statements: Vec::new(),
		terminal: Terminal::Return(1),
	}];
	let mut locals = HashMap::from([(binding, 0)]);
	let mut next_var = 1;
	let mut block = 0;
	{
		let mut context = IRContext {
			generics: &[],
			ins: &mut instantiator,
			blocks: &mut blocks,
			locals: &mut locals,
			next_var: &mut next_var,
		};
		to_ir(&mut block, expression, Some(1), true, &mut context);
	}

	let mut types = instantiator.into_types();
	let mut vars = HashMap::from([(0, None)]);
	let RunResult::Partial(partial) = evaluate(&mut types, blocks, &mut vars, 0, vec![]) else {
		panic!("closure with an unknown capture should residualize");
	};
	assert!(
		partial.blocks[partial.start_block]
			.statements
			.iter()
			.any(|statement| matches!(statement.operation, Operation::CreateClosure { .. }))
	);
}
