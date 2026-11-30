use std::collections::HashMap;

use crate::{
	ir::{Operation, Statement},
	typ::type_id,
	value::Value,
};

pub fn access(
	left: usize,
	right: String,
	store: Option<usize>,
	out: &mut Vec<Statement>,
	vars: &mut HashMap<usize, Option<Value>>,
) {
	match vars.get_mut(&left) {
		Some(None) => {
			if let Some(store) = store {
				vars.insert(store, None);
			}
			out.push(Statement {
				store,
				operation: Operation::Access(left, right),
			});
		}
		None => panic!("Undefined variable in left of index"),
		Some(Some(left_value)) => {
			let val = Value::new(right.clone(), type_id::String);
			let value = left_value.data.index(&val);
			let is_unknown = !value.as_ref().is_some_and(Value::is_fully_known);

			if let Some(store) = store {
				vars.insert(store, value);
			}
			if is_unknown {
				out.push(Statement {
					store,
					operation: Operation::Access(left, right),
				});
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use std::collections::HashMap;

	use crate::{
		ir::Operation,
		typ::type_id,
		value::{Value, structure::Struct},
	};

	use super::access;

	#[test]
	fn access_to_an_unknown_struct_field_residualizes() {
		let structure = Value::new(
			Struct {
				fields: HashMap::from([("io".to_string(), None)]),
			},
			type_id::IO,
		);
		let mut vars = HashMap::from([(0, Some(structure))]);
		let mut out = Vec::new();

		access(0, "io".to_string(), Some(1), &mut out, &mut vars);

		assert!(matches!(vars.get(&1), Some(None)));
		assert!(matches!(
			out.as_slice(),
			[statement] if statement.operation == Operation::Access(0, "io".to_string())
		));
	}
}
