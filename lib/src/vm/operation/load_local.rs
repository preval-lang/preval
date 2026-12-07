use std::collections::HashMap;

use crate::{
	ir::{Operation, Statement},
	value::Value,
};

pub fn load_local(
	src: usize,
	store: Option<usize>,
	out: &mut Vec<Statement>,
	vars: &mut HashMap<usize, Option<Value>>,
) {
	if let Some(store) = store {
		match vars.get(&src) {
			Some(Some(value)) => {
				let value = value.clone();
				let fully_known = value.is_fully_known();
				vars.insert(store, Some(value));
				if !fully_known {
					out.push(Statement {
						store: Some(store),
						operation: Operation::LoadLocal { src },
					});
				}
			}
			Some(None) => {
				vars.insert(store, None);
				out.push(Statement {
					store: Some(store),
					operation: Operation::LoadLocal { src },
				});
			}
			None => {
				panic!("Load undefined local variable {src}");
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use std::collections::HashMap;

	use crate::{
		ir::{Operation, Statement},
		typ::TypeId,
		value::{Value, array::Array},
	};

	use super::load_local;

	#[test]
	fn partially_known_local_is_preserved_in_residual_ir() {
		let value = Value::new(
			Array {
				elements: vec![None],
			},
			TypeId::from_index(1),
		);
		let mut vars = HashMap::from([(1, Some(value.clone()))]);
		let mut out = Vec::new();

		load_local(1, Some(2), &mut out, &mut vars);

		assert_eq!(vars.get(&2), Some(&Some(value)));
		assert_eq!(
			out,
			vec![Statement {
				store: Some(2),
				operation: Operation::LoadLocal { src: 1 },
			}]
		);
	}
}
