use crate::{
	ir::{IRContext, Operation, Statement},
	passes::type_check_expr::BindingId,
	typ::TypeId,
};

pub fn closure(
	function_type: TypeId,
	captures: Vec<BindingId>,
	block: &mut usize,
	store: Option<usize>,
	context: &mut IRContext<'_, '_>,
) {
	if let Some(store) = store {
		context.blocks[*block].statements.push(Statement {
			store: Some(store),
			operation: Operation::CreateClosure {
				function_type,
				captures: captures
					.iter()
					.map(|binding| context.locals[binding])
					.collect(),
			},
		});
	}
}
