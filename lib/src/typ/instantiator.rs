use std::collections::HashMap;

use crate::parser::module::Module;

use super::{TypeId, TypeStore, inference::InferenceContext};

mod inference;
mod instantiate;

pub use instantiate::type_id;

#[derive(Debug, Clone)]
pub struct Instantiator {
	pub global_namespace: Module,
	pub type_store: TypeStore,
	inference: InferenceContext,
	pub subtype_members: HashMap<TypeId, Module>,
	current_module_path: Vec<String>,
	current_namespace: Option<TypeId>,
	active_functions: HashMap<(Vec<String>, Option<TypeId>, String, Vec<Option<TypeId>>), TypeId>,
	defer_function_bodies: bool,
	deferred_function_generics: HashMap<TypeId, Vec<TypeId>>,
	current_self_type: Option<TypeId>,
	current_self_type_name: Option<String>,
	ins_builtins: bool,
}
