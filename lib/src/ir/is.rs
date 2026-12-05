use crate::{
	ir::{IRContext, Operation, Statement, local::local},
	passes::type_check_expr::BindingId,
	typ::TypeId,
};

pub fn is(
	binding: BindingId,
	typ: TypeId,
	block: &mut usize,
	store: Option<usize>,
	context: &mut IRContext<'_>,
) {
	let checked_var = context.var();

	local(binding, block, Some(checked_var), context);

	if let Some(store) = store {
		context.blocks[*block].statements.push(Statement {
			store: Some(store),
			operation: Operation::Is {
				value: checked_var,
				typ,
			},
		});
	}
}
