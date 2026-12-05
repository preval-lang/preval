use crate::{
	ir::{Block, Callable, Operation, Statement, Terminal},
	typ::TypeId,
};

pub(crate) fn union_method_dispatch(
	left_type: TypeId,
	left_method: TypeId,
	right_method: TypeId,
	argument_count: usize,
) -> Vec<Block> {
	let condition = argument_count;
	let left_function = argument_count + 1;
	let left_result = argument_count + 2;
	let right_function = argument_count + 3;
	let right_result = argument_count + 4;
	let args: Vec<usize> = (0..argument_count).collect();

	vec![
		Block {
			statements: vec![Statement {
				store: Some(condition),
				operation: Operation::Is {
					value: 0,
					typ: left_type,
				},
			}],
			terminal: Terminal::CondJump {
				cond: condition,
				then: 1,
				els: 2,
			},
		},
		Block {
			statements: vec![
				Statement {
					store: Some(left_function),
					operation: Operation::LoadFunction(left_method),
				},
				Statement {
					store: Some(left_result),
					operation: Operation::Call {
						function: Callable::Var(left_function),
						args: args.clone(),
					},
				},
			],
			terminal: Terminal::Return(left_result),
		},
		Block {
			statements: vec![
				Statement {
					store: Some(right_function),
					operation: Operation::LoadFunction(right_method),
				},
				Statement {
					store: Some(right_result),
					operation: Operation::Call {
						function: Callable::Var(right_function),
						args,
					},
				},
			],
			terminal: Terminal::Return(right_result),
		},
	]
}
