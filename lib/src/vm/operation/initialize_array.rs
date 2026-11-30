use std::collections::HashMap;

use crate::{
	ir::{ArrayElement, Operation, Statement},
	typ::TypeId,
	value::{Value, array::Array},
};

pub fn initialize_array(
	typ: TypeId,
	elements: Vec<ArrayElement>,
	store: Option<usize>,
	out: &mut Vec<Statement>,
	vars: &mut HashMap<usize, Option<Value>>,
) {
	let Some(store) = store else {
		return;
	};

	let mut output = Vec::new();
	let mut residualise = false;
	for element in &elements {
		match element {
			ArrayElement::Value(var) => {
				let value = vars.get(var).cloned().unwrap_or(None);
				if !value.as_ref().is_some_and(Value::is_fully_known) {
					residualise = true;
				}
				output.push(value);
			}
			ArrayElement::Spread(var) => match vars.get(var).cloned().unwrap_or(None) {
				Some(value) => {
					let array = value
						.data
						.as_any()
						.downcast_ref::<Array>()
						.expect("array spread operand must be an array");
					if array
						.elements
						.iter()
						.any(|element| !element.as_ref().is_some_and(Value::is_fully_known))
					{
						residualise = true;
					}
					output.extend(array.elements.iter().cloned());
				}
				None => {
					vars.insert(store, None);
					out.push(Statement {
						store: Some(store),
						operation: Operation::InitializeArray(typ, elements),
					});
					return;
				}
			},
		}
	}

	vars.insert(store, Some(Value::new(Array { elements: output }, typ)));
	if residualise {
		out.push(Statement {
			store: Some(store),
			operation: Operation::InitializeArray(typ, elements),
		});
	}
}
