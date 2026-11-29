use std::collections::HashMap;

use crate::{
	ir::{Function, Operation, Statement},
	typ::{ConcreteType, Implementation, Type, TypeId},
	value::Value,
};

pub fn create_closure(
	function_type: TypeId,
	capture_slots: Vec<usize>,
	store: Option<usize>,
	out: &mut Vec<Statement>,
	module: &[Type],
	vars: &mut HashMap<usize, Option<Value>>,
	generics: &[TypeId],
) {
	let Some(store) = store else {
		return;
	};

	let mut captures = Vec::with_capacity(capture_slots.len());
	for slot in &capture_slots {
		match vars.get(slot) {
			Some(Some(value)) => captures.push(value.clone()),
			Some(None) => {
				vars.insert(store, None);
				out.push(Statement {
					store: Some(store),
					operation: Operation::CreateClosure {
						function_type,
						captures: capture_slots.clone(),
					},
				});
				return;
			}
			None => panic!("Undefined captured variable {slot}"),
		}
	}

	let Some(Type::Concrete(ConcreteType::Function(_, _, implementation))) =
		module.get(function_type.index())
	else {
		panic!("Closure type {function_type:?} is not a function")
	};

	let value = match implementation {
		Implementation::Normal(ir) => Value::new(
			Function {
				ir: ir.clone(),
				exported: false,
				generics: generics.to_vec(),
				captures,
			},
			function_type,
		),
		Implementation::Native(native) if captures.is_empty() => {
			Value::new(native.clone(), function_type)
		}
		Implementation::Native(_) => {
			panic!("Native functions cannot capture local variables")
		}
	};
	vars.insert(store, Some(value));
}
