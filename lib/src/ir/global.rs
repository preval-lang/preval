use crate::{
	ir::{IRContext, Operation, Statement},
	typ::TypeId,
};

pub fn global<'a>(
	id: TypeId,
	block: &mut usize,
	store: Option<usize>,
	context: &mut IRContext<'_, 'a>,
) {
	if let Some(store) = store {
		context.blocks[*block].statements.push(Statement {
			store: Some(store),
			operation: Operation::LoadFunction(id),
		});
	}
}
