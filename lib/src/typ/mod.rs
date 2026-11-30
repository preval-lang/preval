use std::collections::{HashMap, HashSet};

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
	pub private_fields: HashSet<String>,
	pub module_path: Vec<String>,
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
		fields: HashMap<String, TypeId>,
		visibility: StructVisibility,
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
pub enum TypeExpr<'a> {
	Union(Box<InfoTypeExpr<'a>>, Box<InfoTypeExpr<'a>>),
	Name(String, Vec<Option<InfoTypeExpr<'a>>>),
	Subtype(
		Option<Box<InfoTypeExpr<'a>>>,
		String,
		Vec<Option<InfoTypeExpr<'a>>>,
	),
	Parameter(usize),
	Struct(HashMap<String, StructField<'a>>),
	Array(Box<InfoTypeExpr<'a>>),
	Tuple(Vec<InfoTypeExpr<'a>>),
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
		Vec<InfoTypeExpr<'a>>,
		Box<InfoTypeExpr<'a>>,
		GenericImplementation<'a>,
		Vec<String>,
	),

	Module(Module<'a>),
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum Implementation {
	Native(NativeFunction),
	Normal(Vec<Block>),
}

#[derive(Debug, Clone)]
pub enum GenericImplementation<'a> {
	Native(NativeFunction),
	Normal(Box<crate::parser::expression::InfoExpr<'a>>),
}

#[derive(Debug, Clone)]
pub struct Template<'a> {
	pub parameters: usize,
	pub expr: InfoTypeExpr<'a>,
	pub is_public: bool,
}

#[derive(Debug, Clone)]
pub struct StructField<'a> {
	pub typ: InfoTypeExpr<'a>,
	pub is_public: bool,
}
