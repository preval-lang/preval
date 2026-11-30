use serde::{Deserialize, Serialize};

use crate::value::{PrevalValue, Value, runtime_type::TypeDeserializer};

#[derive(PartialEq, Debug, Clone, Serialize, Deserialize)]
pub struct Array {
	pub elements: Vec<Option<Value>>,
}

impl PrevalValue for Array {
	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::Array
	}

	fn vindex(&mut self, value: &Value) -> Option<Value> {
		let index = value.data.as_any().downcast_ref::<usize>()?;
		self.elements.get(*index).cloned().flatten()
	}
}

#[cfg(test)]
mod tests {
	use super::Array;
	use crate::{
		typ::TypeId,
		value::{Value, array::Array as RuntimeArray},
	};

	#[test]
	fn partially_known_arrays_round_trip_through_serde() {
		let value = Value::new(
			Array {
				elements: vec![Some(Value::new(1usize, TypeId::from_index(0))), None],
			},
			TypeId::from_index(1),
		);
		let serialized = ron::to_string(&value).unwrap();
		let deserialized: Value = ron::from_str(&serialized).unwrap();

		assert_eq!(
			deserialized.data.as_any().downcast_ref::<RuntimeArray>(),
			value.data.as_any().downcast_ref::<RuntimeArray>(),
		);
	}
}
