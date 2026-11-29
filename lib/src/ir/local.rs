use crate::{
	ir::{IRContext, Operation, Statement},
	passes::type_check_expr::BindingId,
};

pub fn local(
	binding: BindingId,
	block: &mut usize,
	store: Option<usize>,
	context: &mut IRContext<'_, '_>,
) {
	if let Some(store) = store {
		match context.locals[&binding] {
			v => {
				context.blocks[*block].statements.push(Statement {
					store: Some(store),
					operation: Operation::LoadLocal { src: v },
				});
			}
		}
	}
}
