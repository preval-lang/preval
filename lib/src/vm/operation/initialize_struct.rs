use crate::typ::TypeId;
use crate::value::Value;
use crate::value::structure::Struct;
use crate::vm::Statement;
use std::collections::HashMap;

pub fn initialize_struct(
	typ: TypeId,
	fields: HashMap<String, usize>,
	store: Option<usize>,
	out: &mut Vec<Statement>,
	vars: &mut HashMap<usize, Option<Value>>,
) {
	if let Some(store) = store {
		let mut output_struct: HashMap<String, Option<Value>> = HashMap::new();

		let mut residualise = false;

		for (field_name, field_value) in &fields {
			let value = vars.get(field_value).unwrap_or(&None).clone();
			if !value.as_ref().is_some_and(Value::is_fully_known) {
				residualise = true;
			}
			output_struct.insert(field_name.clone(), value);
		}

		vars.insert(
			store,
			Some(Value::new(
				Struct {
					fields: output_struct,
				},
				typ,
			)),
		);

		if residualise {
			out.push(Statement {
				store: Some(store),
				operation: crate::ir::Operation::InitializeStruct(typ, fields),
			});
		}
	}
}
