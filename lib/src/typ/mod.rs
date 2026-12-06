use std::collections::HashMap;

mod error;
mod inference;
mod instantiator;
mod type_store;

#[cfg(test)]
mod tests;

pub use error::*;
pub use instantiator::{Instantiator, type_id};
use serde::{Deserialize, Serialize};
pub use type_store::TypeStore;

use crate::{
	ir::Block,
	parser::{module::Module, typ::InfoTypeExpr},
	value::native::NativeFunction,
};

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TypeId(usize);

impl TypeId {
	pub const fn from_index(index: usize) -> Self {
		Self(index)
	}

	pub const fn index(self) -> usize {
		self.0
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TypeVarId(usize);

#[derive(Debug, Clone, Copy, PartialEq, Hash, Serialize, Deserialize)]
pub enum IntegerSize {
	Size,
	Number(usize),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StructVisibility {
	pub module_path: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConcreteStructField {
	pub typ: TypeId,
	pub is_public: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructMethod {
	pub typ: TypeId,
	pub receiver_type: TypeId,
	pub declaration_namespace: Option<TypeId>,
	pub owner_name: Option<String>,
	pub outer_generics: Vec<TypeId>,
	pub parameters: usize,
	pub is_public: bool,
	#[serde(skip)]
	pub expr: Option<InfoTypeExpr>,
	pub source_id: String,
}

impl PartialEq for StructMethod {
	fn eq(&self, other: &Self) -> bool {
		self.typ == other.typ
			&& self.receiver_type == other.receiver_type
			&& self.declaration_namespace == other.declaration_namespace
			&& self.owner_name == other.owner_name
			&& self.outer_generics == other.outer_generics
			&& self.parameters == other.parameters
			&& self.is_public == other.is_public
			&& self.source_id == other.source_id
	}
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ConcreteType {
	Integer {
		size: IntegerSize,
		signed: bool,
	},
	Float {
		size: usize,
	},
	Bool,
	String,
	Struct {
		fields: HashMap<String, ConcreteStructField>,
		visibility: StructVisibility,
		methods: HashMap<String, StructMethod>,
	},
	Array(TypeId),
	Function(Vec<TypeId>, TypeId, Implementation),
	Tuple(Vec<TypeId>),
	IO,
	Module(Vec<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Type {
	Concrete(ConcreteType),
	Union(TypeId, TypeId),
	Never,
	Placeholder(usize),
	UnificationVar(TypeVarId),
}

#[derive(Debug, Clone)]
pub enum TypeExpr {
	Union(Box<InfoTypeExpr>, Box<InfoTypeExpr>),
	Name(String, Vec<Option<InfoTypeExpr>>),
	Subtype(Option<Box<InfoTypeExpr>>, String, Vec<Option<InfoTypeExpr>>),
	Parameter(usize),
	Struct(HashMap<String, StructField>, HashMap<String, Template>),
	Array(Box<InfoTypeExpr>),
	SelfType,
	Tuple(Vec<InfoTypeExpr>),
	Integer {
		size: IntegerSize,
		signed: bool,
	},
	Float {
		size: usize,
	},
	Bool,
	String,
	IO,

	Function(
		Vec<InfoTypeExpr>,
		Box<InfoTypeExpr>,
		GenericImplementation,
		Vec<String>,
	),
	FunctionType(Vec<InfoTypeExpr>, Box<InfoTypeExpr>),

	Module(Module),
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum Implementation {
	Native(NativeFunction),
	Normal(Vec<Block>),
}

#[derive(Debug, Clone)]
pub enum GenericImplementation {
	Native(NativeFunction),
	Normal(Box<crate::parser::expression::InfoExpr>),
}

#[derive(Debug, Clone)]
pub struct Template {
	pub parameters: usize,
	pub expr: InfoTypeExpr,
	pub is_public: bool,
}

#[derive(Debug, Clone)]
pub struct StructField {
	pub typ: InfoTypeExpr,
	pub is_public: bool,
}
