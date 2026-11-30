use crate::{
	ir::{ArrayElement as IRElement, IRContext, Operation, Statement, to_ir},
	passes::type_check_expr::{ArrayElement, TypedExpr},
	typ::TypeId,
};

pub fn array(
	typ: TypeId,
	elements: Vec<ArrayElement<TypedExpr>>,
	block: &mut usize,
	store: Option<usize>,
	context: &mut IRContext<'_, '_>,
) {
	let mut values = Vec::with_capacity(elements.len());
	for element in elements {
		let (expr, spread) = match element {
			ArrayElement::Value(expr) => (expr, false),
			ArrayElement::Spread(expr) => (expr, true),
		};
		let value = context.var();
		to_ir(block, expr, Some(value), false, context);
		values.push(if spread {
			IRElement::Spread(value)
		} else {
			IRElement::Value(value)
		});
	}

	if let Some(store) = store {
		context.blocks[*block].statements.push(Statement {
			store: Some(store),
			operation: Operation::InitializeArray(typ, values),
		});
	}
}
