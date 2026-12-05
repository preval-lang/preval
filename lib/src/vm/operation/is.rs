use std::collections::HashMap;

use crate::{
	ir::{Operation, Statement},
	typ::{Type, TypeId},
	value::Value,
};

pub fn is(
	value: usize,
	typ: TypeId,
	module: &mut Vec<Type>,
	vars: &mut HashMap<usize, Option<Value>>,
	out: &mut Vec<Statement>,
	store: Option<usize>,
) {
	if let Some(store) = store {
		match vars.get(&value) {
			Some(Some(value)) => {
				let matches = matches_type(value.typ, typ, module);
				vars.insert(store, Some(Value::new(matches, crate::typ::type_id::bool)));
			}
			Some(None) => {
				vars.insert(store, None);
				out.push(Statement {
					store: Some(store),
					operation: Operation::Is { value, typ },
				});
			}
			None => panic!("Undefined variable {value} in type test"),
		}
	}
}

fn matches_type(actual: TypeId, expected: TypeId, module: &[Type]) -> bool {
	if actual == expected {
		return true;
	}

	match module.get(expected.index()) {
		Some(Type::Union(left, right)) => {
			matches_type(actual, *left, module) || matches_type(actual, *right, module)
		}
		_ => false,
	}
}

#[cfg(test)]
mod tests {
	use std::collections::HashMap;

	use crate::{
		ir::{Operation, Statement},
		typ::{ConcreteType, Type, TypeId},
		value::{Value, primitive::IO},
	};

	use super::is;

	#[test]
	fn known_value_type_test_matches_union_members() {
		let left = TypeId::from_index(0);
		let right = TypeId::from_index(1);
		let union = TypeId::from_index(2);
		let module = &mut vec![
			Type::Concrete(ConcreteType::Bool),
			Type::Concrete(ConcreteType::IO),
			Type::Union(left, TypeId::from_index(3)),
			Type::Union(TypeId::from_index(0), right),
		];
		let mut vars = HashMap::from([(0, Some(Value::new(IO, right)))]);
		let mut out = Vec::<Statement>::new();

		is(0, union, module, &mut vars, &mut out, Some(1));

		let result = vars[&1].as_ref().unwrap();
		assert_eq!(result.typ, crate::typ::type_id::bool);
		assert!(result.data.as_any().downcast_ref::<bool>().unwrap());
		assert!(out.is_empty());
	}

	#[test]
	fn unknown_value_type_test_is_preserved_in_ir() {
		let typ = TypeId::from_index(0);
		let mut vars = HashMap::from([(0, None)]);
		let mut out = Vec::<Statement>::new();

		is(0, typ, &mut Vec::new(), &mut vars, &mut out, Some(1));

		assert!(vars[&1].is_none());
		assert!(matches!(
			out.as_slice(),
			[Statement {
				operation: Operation::Is { value: 0, typ: actual },
				..
			}] if *actual == typ
		));
	}
}
