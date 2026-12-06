use serde::{Deserialize, Serialize};

use crate::ir::{Function, Partial};
use crate::value::array::Array;
use crate::value::native::NativeFunction;
use crate::value::primitive::{EmptyTuple, IO};
use crate::value::structure::Struct;
use crate::value::{PrevalValue, ValueData};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Eq)]
pub enum TypeDeserializer {
	USize,
	I8,
	I16,
	I32,
	I64,
	ISize,
	U8,
	U16,
	U32,
	U64,
	F16,
	F32,
	F64,
	Tuple(Vec<TypeDeserializer>),
	Array,
	IO,
	Bool,
	String,
	Struct,
	Function,
	Partial,
	NativeFunction,
	Poison,
}

#[derive(PartialEq, Clone, Debug, Serialize, Deserialize)]
pub struct Poison;

impl PrevalValue for Poison {
	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::Poison
	}
}

pub fn deserialize_type(typ: &TypeDeserializer, data: String) -> Box<dyn ValueData> {
	match typ {
		TypeDeserializer::Poison => Box::new(Poison),
		TypeDeserializer::NativeFunction => {
			Box::new(ron::de::from_str::<NativeFunction>(&data).unwrap())
		}
		TypeDeserializer::String => Box::new(ron::de::from_str::<String>(&data).unwrap()),
		TypeDeserializer::Tuple(_) => Box::new(ron::de::from_str::<EmptyTuple>(&data).unwrap()),
		TypeDeserializer::Array => Box::new(ron::de::from_str::<Array>(&data).unwrap()),
		TypeDeserializer::IO => Box::new(IO),
		TypeDeserializer::Bool => Box::new(ron::de::from_str::<bool>(&data).unwrap()),
		TypeDeserializer::USize => Box::new(ron::de::from_str::<usize>(&data).unwrap()),
		TypeDeserializer::I8 => Box::new(ron::de::from_str::<i8>(&data).unwrap()),
		TypeDeserializer::I16 => Box::new(ron::de::from_str::<i16>(&data).unwrap()),
		TypeDeserializer::I32 => Box::new(ron::de::from_str::<i32>(&data).unwrap()),
		TypeDeserializer::I64 => Box::new(ron::de::from_str::<i64>(&data).unwrap()),
		TypeDeserializer::ISize => Box::new(ron::de::from_str::<isize>(&data).unwrap()),
		TypeDeserializer::U8 => Box::new(ron::de::from_str::<u8>(&data).unwrap()),
		TypeDeserializer::U16 => Box::new(ron::de::from_str::<u16>(&data).unwrap()),
		TypeDeserializer::U32 => Box::new(ron::de::from_str::<u32>(&data).unwrap()),
		TypeDeserializer::U64 => Box::new(ron::de::from_str::<u64>(&data).unwrap()),
		TypeDeserializer::F16 => {
			Box::new(ron::de::from_str::<super::primitive::F16>(&data).unwrap())
		}
		TypeDeserializer::F32 => Box::new(ron::de::from_str::<f32>(&data).unwrap()),
		TypeDeserializer::F64 => Box::new(ron::de::from_str::<f64>(&data).unwrap()),
		TypeDeserializer::Struct => Box::new(ron::de::from_str::<Struct>(&data).unwrap()),
		TypeDeserializer::Function => Box::new(ron::de::from_str::<Function>(&data).unwrap()),
		TypeDeserializer::Partial => Box::new(ron::de::from_str::<Partial>(&data).unwrap()),
	}
}
