use std::collections::HashMap;

use crate::parser::module::Module;

use super::{TypeId, TypeStore, inference::InferenceContext};

mod inference;
mod instantiate;

pub use instantiate::type_id;

#[derive(Debug, Clone)]
pub struct Instantiator<'a> {
	pub global_namespace: Module<'a>,
	pub type_store: TypeStore,
	inference: InferenceContext,
	pub subtype_members: HashMap<TypeId, Module<'a>>,
	current_module_path: Vec<String>,
	current_namespace: Option<TypeId>,
	ins_builtins: bool,
}
