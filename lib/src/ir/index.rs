use crate::ir::{IRContext, to_ir};
use crate::ir::{Operation, Statement};
use crate::passes::type_check_expr::TypedExpr;
pub fn index(
	left: Box<TypedExpr>,
	right: Box<TypedExpr>,
	block: &mut usize,
	store: Option<usize>,
	context: &mut IRContext<'_>,
) {
	let left_var = context.var();
	to_ir(block, *left, Some(left_var), false, context);
	let right_var = context.var();
	to_ir(block, *right, Some(right_var), false, context);

	context.blocks[*block].statements.push(Statement {
		store,
		operation: Operation::Index(left_var, right_var),
	});
}
