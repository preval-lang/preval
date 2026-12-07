mod access;
mod array;
mod block;
mod call;
mod closure;
mod conditional;
mod global;
mod guard;
mod index;
mod initialize_struct;
mod is;
mod literal;
mod local;
mod returns;
mod to_ir;
mod union_dispatch;
mod variable_declaration;

pub use to_ir::*;
pub(crate) use union_dispatch::union_method_dispatch;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub enum ArrayElement {
	Value(usize),
	Spread(usize),
}

use std::{collections::HashMap, fmt::Debug};

use serde::{Deserialize, Serialize};

use crate::{
	typ::{Type, TypeId},
	value::{PrevalValue, Value, runtime_type::TypeDeserializer},
	vm::{RunResult, evaluate_with_captures},
};

#[derive(Debug, Serialize, Deserialize)]
pub struct StructDescriptor {
	pub fields: HashMap<String, TypeId>,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Function {
	pub ir: Vec<Block>,
	pub exported: bool,
	pub generics: Vec<TypeId>,
	#[serde(default)]
	pub captures: Vec<Value>,
}

impl PrevalValue for Function {
	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::Function
	}

	fn vcall(&mut self, module: &mut Vec<Type>, args: Vec<&Option<Value>>) -> RunResult {
		let mut args_map = HashMap::new();
		for (i, capture) in self.captures.iter().enumerate() {
			args_map.insert(i, Some(capture.clone()));
		}
		for (i, arg) in args.iter().enumerate() {
			args_map.insert(self.captures.len() + i, (**arg).clone());
		}
		evaluate_with_captures(
			module,
			self.ir.clone(),
			&mut args_map,
			0,
			self.generics.clone(),
			self.captures.clone(),
		)
	}
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Partial {
	pub blocks: Vec<Block>,
	pub start_block: usize,
	pub generics: Vec<TypeId>,
	#[serde(default)]
	pub captures: Vec<Value>,
}
impl PrevalValue for Partial {
	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::Partial
	}

	fn vcall(&mut self, module: &mut Vec<Type>, args: Vec<&Option<Value>>) -> RunResult {
		let mut args_map: HashMap<usize, Option<Value>> = HashMap::new();
		for (i, capture) in self.captures.iter().enumerate() {
			args_map.insert(i, Some(capture.clone()));
		}
		for (i, arg) in args.iter().enumerate() {
			args_map.insert(self.captures.len() + i, (**arg).clone());
		}
		evaluate_with_captures(
			module,
			self.blocks.clone(),
			&mut args_map,
			self.start_block,
			self.generics.clone(),
			self.captures.clone(),
		)
	}
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Statement {
	pub store: Option<usize>,
	pub operation: Operation,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum ArithmeticOperator {
	Add,
	Subtract,
	Multiply,
	Divide,
	Equal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Operation {
	Call {
		function: Callable,
		args: Vec<usize>,
	},
	LoadLiteral(Value),
	LoadLocal {
		src: usize,
	},
	Phi {
		block_to_var: HashMap<usize, usize>,
	},
	GuardPhi {
		block: usize,
		var: usize,
	},
	Index(usize, usize),
	Arithmetic {
		operator: ArithmeticOperator,
		left: usize,
		right: usize,
	},
	Access(usize, String),
	InitializeArray(TypeId, Vec<ArrayElement>),
	InitializeStruct(TypeId, HashMap<String, usize>),
	LoadFunction(TypeId),
	CreateClosure {
		function_type: TypeId,
		captures: Vec<usize>,
	},
	Is {
		value: usize,
		typ: TypeId,
	},
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Callable {
	Var(usize),
	Partial(Partial),
}

#[derive(Debug)]
pub enum Declaration {
	Variable(usize),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Terminal {
	Return(usize),
	Jump(usize),
	CondJump {
		cond: usize,
		then: usize,
		els: usize,
	},
	Branch {
		cond: usize,
		then: RunResult,
		els: RunResult,
	},
	Guard {
		dependency: usize,
		body: usize,
		continuation: usize,
	},
	TailCall {
		function: Callable,
		args: Vec<usize>,
	},
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Block {
	pub statements: Vec<Statement>,
	pub terminal: Terminal,
}
