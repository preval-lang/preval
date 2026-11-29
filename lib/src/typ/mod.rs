use std::{borrow::Cow, collections::HashMap};

mod error;
pub use error::*;
use serde::{Deserialize, Serialize};

use crate::{
	error::Span,
	ir::{Block, IRContext, Terminal, to_ir},
	parser::{expression::InfoExpr, module::Module, typ::InfoTypeExpr},
	passes::type_check_expr::{Scope, infer_expr_type},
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
pub enum ConcreteType {
	Integer { size: IntegerSize, signed: bool },
	Float { size: usize },
	Bool,
	String,
	Struct(HashMap<String, TypeId>),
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
	Struct(HashMap<String, InfoTypeExpr<'a>>),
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

	Trait(Trait<'a>),
}

#[derive(Debug, Clone)]
pub enum TraitMemberExpr<'a> {
	Function {
		generics: Vec<String>,
		args: Vec<InfoTypeExpr<'a>>,
		returns: InfoTypeExpr<'a>,
	},
	AssociatedType,
}

#[derive(Debug, Clone)]
pub struct Trait<'a> {
	pub members: HashMap<String, TraitMemberExpr<'a>>,
	pub impls: HashMap<String, TraitImplExpr<'a>>,
}

#[derive(Debug, Clone)]
pub struct TraitImplExpr<'a> {
	pub on: InfoTypeExpr<'a>,
	pub members: HashMap<String, InfoTypeExpr<'a>>,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum Implementation {
	Native(NativeFunction),
	Normal(Vec<Block>),
}

#[derive(Debug, Clone)]
pub enum GenericImplementation<'a> {
	Native(NativeFunction),
	Normal(Box<InfoExpr<'a>>),
}

#[derive(Debug, Clone)]
pub struct Template<'a> {
	pub parameters: usize,
	pub expr: InfoTypeExpr<'a>,
}

#[derive(Debug, Clone)]
pub struct Instantiator<'a> {
	pub global_namespace: Module<'a>,
	pub type_store: TypeStore,
	inference: InferenceContext,
	pub subtype_members: HashMap<TypeId, Module<'a>>,
	ins_builtins: bool,
}

#[derive(Debug, Default, Clone)]
pub struct TypeStore {
	types: Vec<Type>,
}

impl TypeStore {
	pub fn add(&mut self, typ: Type) -> TypeId {
		if let Some((id, _)) = self
			.types
			.iter()
			.enumerate()
			.find(|(_, old_typ)| typ == **old_typ)
		{
			TypeId::from_index(id)
		} else {
			self.types.push(typ);
			TypeId::from_index(self.types.len() - 1)
		}
	}

	pub fn get(&self, id: TypeId) -> Option<&Type> {
		self.types.get(id.index())
	}

	pub fn type_of(&self, id: TypeId) -> Type {
		self.get(id)
			.cloned()
			.expect("internal type index should always be valid")
	}

	fn into_types(self) -> Vec<Type> {
		self.types
	}
}

#[derive(Debug, Default, Clone)]
struct InferenceContext {
	next_type_var: usize,
	bindings: HashMap<TypeVarId, TypeId>,
}

impl InferenceContext {
	fn fresh_var(&mut self, types: &mut TypeStore) -> TypeId {
		let var = TypeVarId(self.next_type_var);
		self.next_type_var += 1;
		types.add(Type::UnificationVar(var))
	}

	fn resolve(&mut self, id: TypeId, types: &TypeStore) -> TypeId {
		let mut current = id;
		let mut path = Vec::new();
		loop {
			let Some(Type::UnificationVar(var)) = types.get(current) else {
				break;
			};
			let Some(next) = self.bindings.get(var).copied() else {
				break;
			};
			path.push(*var);
			current = next;
		}
		for var in path {
			self.bindings.insert(var, current);
		}
		current
	}

	fn resolve_type_store(&mut self, types: &mut TypeStore) {
		let resolved_types = (0..types.types.len())
			.map(|index| {
				let id = TypeId::from_index(index);
				let resolved = self.resolve(id, types);
				(id, types.type_of(resolved))
			})
			.collect::<Vec<_>>();

		for (id, typ) in resolved_types {
			types.types[id.index()] = typ;
		}
	}

	fn unify(&mut self, actual: TypeId, expected: TypeId, types: &TypeStore) -> bool {
		let mut attempt = self.clone();
		if attempt.unify_inner(actual, expected, types) {
			*self = attempt;
			true
		} else {
			false
		}
	}

	fn unify_inner(&mut self, actual: TypeId, expected: TypeId, types: &TypeStore) -> bool {
		let actual = self.resolve(actual, types);
		let expected = self.resolve(expected, types);
		let actual_type = types.type_of(actual);
		let expected_type = types.type_of(expected);

		match (&actual_type, &expected_type) {
			(_, Type::UnificationVar(var)) => self.bind(*var, actual, types),
			(Type::UnificationVar(var), _) => self.bind(*var, expected, types),
			(_, Type::Union(left, right)) => {
				self.try_unify(actual, *left, types) || self.try_unify(actual, *right, types)
			}
			(Type::Union(left, right), _) => {
				self.try_unify(*left, expected, types) || self.try_unify(*right, expected, types)
			}
			_ => actual_type == expected_type,
		}
	}

	fn try_unify(&mut self, actual: TypeId, expected: TypeId, types: &TypeStore) -> bool {
		let mut attempt = self.clone();
		if attempt.unify_inner(actual, expected, types) {
			*self = attempt;
			true
		} else {
			false
		}
	}

	fn bind(&mut self, var: TypeVarId, target: TypeId, types: &TypeStore) -> bool {
		let target = self.resolve(target, types);
		if matches!(types.get(target), Some(Type::UnificationVar(other)) if *other == var) {
			return true;
		}
		if self.occurs(var, target, types, &mut Vec::new()) {
			return false;
		}
		self.bindings.insert(var, target);
		true
	}

	fn occurs(
		&mut self,
		var: TypeVarId,
		id: TypeId,
		types: &TypeStore,
		visited: &mut Vec<TypeId>,
	) -> bool {
		let id = self.resolve(id, types);
		if visited.contains(&id) {
			return false;
		}
		visited.push(id);

		match types.type_of(id) {
			Type::UnificationVar(other) => var == other,
			Type::Union(left, right) => {
				self.occurs(var, left, types, visited) || self.occurs(var, right, types, visited)
			}
			Type::Concrete(ConcreteType::Struct(fields)) => fields
				.into_values()
				.any(|field| self.occurs(var, field, types, visited)),
			Type::Concrete(ConcreteType::Function(args, ret, _)) => {
				args.into_iter()
					.any(|arg| self.occurs(var, arg, types, visited))
					|| self.occurs(var, ret, types, visited)
			}
			Type::Concrete(ConcreteType::Tuple(elements)) => elements
				.into_iter()
				.any(|element| self.occurs(var, element, types, visited)),
			_ => false,
		}
	}
}

macro_rules! type_ids {
    ($($name:ident => $expr:expr),* $(,)?) => {
        pub mod type_id {
            type_ids!(@consts [] ; $($name => $expr),*);
        }

        const TYPES: &[TypeExpr] = &[
            $($expr),*
        ];

        const TYPE_NAMES: &[&str] = &[
            $(stringify!($name)),*
        ];
    };

    (@consts [$($seen:ident),*] ; $head:ident => $expr:expr $(, $tail:ident => $tail_expr:expr)*) => {
        #[allow(non_upper_case_globals)]
        #[allow(dead_code)]
        pub const $head: super::TypeId =
            super::TypeId::from_index(type_ids!(@count $($seen),*));
        type_ids!(@consts [$($seen,)* $head] ; $($tail => $tail_expr),*);
    };

    (@consts [$($seen:ident),*] ;) => {};

    (@count) => { 0 };
    (@count $($idents:ident),*) => {
        <[()]>::len(&[$(type_ids!(@replace $idents)),*])
    };

    (@replace $_t:ident) => { () };
}

type_ids! {
	usize => TypeExpr::Integer { size: IntegerSize::Size, signed: false },
	bool => TypeExpr::Bool,
	empty_tuple => TypeExpr::Tuple(vec![]),
	String => TypeExpr::String,
	IO => TypeExpr::IO,
}

impl<'a> Instantiator<'a> {
	pub fn new() -> Self {
		let mut global_namespace = Module {
			methods: HashMap::new(),
			path: Vec::new(),
			templates: HashMap::new(),
			impls: Vec::new(),
		};

		for (name, typ) in TYPE_NAMES.iter().zip(TYPES) {
			global_namespace.templates.insert(
				name.to_string(),
				Template {
					parameters: 0,
					expr: InfoTypeExpr {
						expr: typ.clone(),
						idx: Span {
							file: Cow::Borrowed(file!().into()),
							index: 0,
						},
					},
				},
			);
		}

		let this = Instantiator {
			global_namespace,
			type_store: TypeStore::default(),
			inference: InferenceContext::default(),
			ins_builtins: false,
			subtype_members: HashMap::new(),
		};

		this
	}

	pub fn instantiate_name(
		&mut self,
		n: &String,
		params: &Vec<Option<InfoTypeExpr<'a>>>,
		span: &Span<'a>,
		generics: &[TypeId],
		namespace: Option<TypeId>,
	) -> Result<TypeId, InfoTypeError<'a>> {
		let namespace = if let Some(namespace) = namespace {
			match self.subtype_members.get(&namespace) {
				Some(namespace) => namespace,
				None => {
					return Err(InfoTypeError {
						span: span.clone(),
						error: TypeError::NotAParent,
					});
				}
			}
		} else {
			&self.global_namespace
		};

		let methods = namespace.methods.get(n).cloned();
		let path = namespace.path.clone();

		let template = match namespace.templates.get(n) {
			Some(temp) => temp.clone(),
			None => {
				return Err(InfoTypeError {
					span: span.clone(),
					error: TypeError::UnknownType(n.clone()),
				});
			}
		};

		if params.len() > template.parameters {
			return Err(InfoTypeError {
				span: span.clone(),
				error: TypeError::IncorrectArgumentCount {
					expected: template.parameters,
					got: params.len(),
				},
			});
		}

		let mut template_params = Vec::new();

		for param in params {
			template_params.push(if let Some(param) = param {
				self.instantiate(param, generics)?
			} else {
				self.unification_var()
			});
		}

		while template_params.len() < template.parameters {
			template_params.push(self.unification_var());
		}

		let tid = self.instantiate(&template.expr, &template_params)?;

		if let Some(methods) = methods {
			if !self.subtype_members.contains_key(&tid) {
				self.subtype_members.insert(
					tid,
					Module {
						templates: HashMap::new(),
						methods: HashMap::new(),
						impls: Vec::new(),
						path,
					},
				);
			}
			let subtype_members = self.subtype_members.get_mut(&tid).unwrap();
			for (name, template) in methods {
				subtype_members.templates.insert(name, template);
			}
		}

		Ok(tid)
	}

	pub fn unification_var(&mut self) -> TypeId {
		self.inference.fresh_var(&mut self.type_store)
	}

	pub fn instantiate(
		&mut self,
		expr: &InfoTypeExpr<'a>,
		generics: &[TypeId],
	) -> Result<TypeId, InfoTypeError<'a>> {
		if !self.ins_builtins {
			for name in TYPE_NAMES {
				self.ins_builtins = true;
				self.instantiate(
					&InfoTypeExpr {
						expr: TypeExpr::Name(name.to_string(), vec![]),
						idx: Span {
							file: Cow::Borrowed(file!().into()),
							index: 0,
						},
					},
					&vec![],
				)
				.unwrap();
			}
		}

		let type_ = match &expr.expr {
			TypeExpr::Trait(_) => {
				todo!("traits")
			}
			TypeExpr::Module(module) => {
				let typ = self
					.type_store
					.add(Type::Concrete(ConcreteType::Module(module.path.clone())));
				self.subtype_members.insert(typ, module.clone());
				typ
			}
			TypeExpr::Subtype(parent, child_name, child_generics) => match parent {
				None => {
					self.instantiate_name(child_name, child_generics, &expr.idx, generics, None)?
				}
				Some(t) => {
					let typ = self.instantiate(t, generics)?;
					self.instantiate_name(child_name, child_generics, &t.idx, generics, Some(typ))?
				}
			},
			TypeExpr::Parameter(i) => generics[*i],
			TypeExpr::Name(n, params) => {
				self.instantiate_name(n, params, &expr.idx, generics, None)?
			}
			TypeExpr::Union(a, b) => {
				let a = self.instantiate(a.as_ref(), generics)?;
				let b = self.instantiate(&b, generics)?;
				self.type_store.add(Type::Union(a, b))
			}
			TypeExpr::Struct(fields) => {
				let mut ins_fields = HashMap::new();

				for field in fields {
					ins_fields.insert(field.0.clone(), self.instantiate(field.1, generics)?);
				}
				self.type_store
					.add(Type::Concrete(ConcreteType::Struct(ins_fields)))
			}
			TypeExpr::Bool => self.type_store.add(Type::Concrete(ConcreteType::Bool)),
			TypeExpr::String => self.type_store.add(Type::Concrete(ConcreteType::String)),
			TypeExpr::IO => self.type_store.add(Type::Concrete(ConcreteType::IO)),
			TypeExpr::Integer { size, signed } => {
				self.type_store.add(Type::Concrete(ConcreteType::Integer {
					size: *size,
					signed: *signed,
				}))
			}
			TypeExpr::Float { size } => self
				.type_store
				.add(Type::Concrete(ConcreteType::Float { size: *size })),
			TypeExpr::Tuple(elems) => {
				let mut ins_elems = Vec::new();

				for elem in elems {
					ins_elems.push(self.instantiate(elem, generics)?);
				}
				self.type_store
					.add(Type::Concrete(ConcreteType::Tuple(ins_elems)))
			}
			TypeExpr::Function(args, ret_e, imp, arg_names) => {
				let mut ins_args = Vec::new();

				let mut scope = Scope::new();

				for (arg, name) in args.iter().zip(arg_names) {
					let t = self.instantiate(arg, generics)?;
					ins_args.push(t);
					scope.insert(name.clone(), t);
				}
				let ret = self.instantiate(ret_e, generics)?;

				let imp = match imp {
					GenericImplementation::Native(native) => Implementation::Native(native.clone()),
					GenericImplementation::Normal(body) => {
						Implementation::Normal(self.lower_function_body(
							body, &mut scope, ret, &ret_e.idx, arg_names, generics,
						)?)
					}
				};

				self.type_store
					.add(Type::Concrete(ConcreteType::Function(ins_args, ret, imp)))
			}
		};

		Ok(type_)
	}

	/// Looks up and clones the `Type` at `index`. Every type id handed out by
	/// this instantiator is expected to stay valid for its lifetime. Bound
	/// inference variables are resolved before returning the stored type.
	pub fn type_of(&mut self, index: TypeId) -> Type {
		let resolved = self.inference.resolve(index, &self.type_store);
		self.type_store.type_of(resolved)
	}

	pub fn into_types(mut self) -> Vec<Type> {
		self.inference.resolve_type_store(&mut self.type_store);
		self.type_store.into_types()
	}

	/// Returns the field map if `idx` names a struct type, otherwise the
	/// mismatched `Type` so the caller can build a `NotAStruct` error.
	pub fn expect_struct(&mut self, idx: TypeId) -> Result<HashMap<String, TypeId>, Type> {
		match self.type_of(idx) {
			Type::Concrete(ConcreteType::Struct(fields)) => Ok(fields),
			other => Err(other),
		}
	}

	/// Returns the (argument types, return type) if `idx` names a function
	/// type, otherwise the mismatched `Type` so the caller can build a
	/// `NotAFunction` error.
	pub fn expect_function(&mut self, idx: TypeId) -> Result<(Vec<TypeId>, TypeId), Type> {
		match self.type_of(idx) {
			Type::Concrete(ConcreteType::Function(args, ret, _imp)) => Ok((args, ret)),
			other => Err(other),
		}
	}

	/// Unifies an actual type with an expected type, reporting a mismatch
	/// instead of combining a compatibility predicate with hidden mutation.
	pub fn unify(&mut self, actual: TypeId, expected: TypeId) -> Result<(), TypeError> {
		if self.inference.unify(actual, expected, &self.type_store) {
			Ok(())
		} else {
			let expected = self.type_of(expected);
			let got = self.type_of(actual);
			Err(TypeError::IncompatibleTypes { expected, got })
		}
	}

	/// Accepts a diverging expression where a value is expected without
	/// constraining the expected type to `Never`.
	pub fn coerce(&mut self, actual: TypeId, expected: TypeId) -> Result<(), TypeError> {
		if matches!(self.type_of(actual), Type::Never) {
			Ok(())
		} else {
			self.unify(actual, expected)
		}
	}

	/// Computes the common type of two branches that may produce values.
	pub fn join(&mut self, left: TypeId, right: TypeId) -> TypeId {
		let left = self.inference.resolve(left, &self.type_store);
		let right = self.inference.resolve(right, &self.type_store);
		let left_type = self.type_store.type_of(left);
		let right_type = self.type_store.type_of(right);

		match (&left_type, &right_type) {
			(Type::Never, Type::Never) => return left,
			(Type::Never, _) => return right,
			(_, Type::Never) => return left,
			_ if left_type == right_type => return left,
			(Type::UnificationVar(_), _) | (_, Type::UnificationVar(_)) => {
				if self.unify(left, right).is_ok() {
					return self.inference.resolve(left, &self.type_store);
				}
			}
			_ => {}
		}

		let mut members = Vec::new();
		self.collect_union_members(left, &mut members);
		self.collect_union_members(right, &mut members);
		members.sort_unstable_by_key(|member| member.index());

		let mut members = members.into_iter();
		let mut joined = members
			.next()
			.expect("branch join must have at least one non-Never type");
		for member in members {
			joined = self.type_store.add(Type::Union(joined, member));
		}
		joined
	}

	fn collect_union_members(&mut self, typ: TypeId, members: &mut Vec<TypeId>) {
		let typ = self.inference.resolve(typ, &self.type_store);
		match self.type_store.type_of(typ) {
			Type::Never => {}
			Type::Union(left, right) => {
				self.collect_union_members(left, members);
				self.collect_union_members(right, members);
			}
			_ if !members.contains(&typ) => members.push(typ),
			_ => {}
		}
	}

	/// Type-checks a function body against its declared return type and
	/// lowers it to IR blocks. Kept separate from `instantiate` so that
	/// turning a `TypeExpr::Function` into a `ConcreteType::Function` (a
	/// type-level operation) stays distinct from type-checking and
	/// compiling its body (an expression/IR-level operation).
	pub fn lower_function_body<'b>(
		&mut self,
		body: &InfoExpr<'a>,
		scope: &mut Scope,
		ret: TypeId,
		ret_span: &Span<'a>,
		arg_names: &[String],
		generics: &[TypeId],
	) -> Result<Vec<Block>, InfoTypeError<'a>> {
		let body_type = infer_expr_type(body.clone(), self, scope, ret, generics)?;

		if let Err(error) = self.coerce(body_type.typ, ret) {
			return Err(InfoTypeError {
				span: ret_span.clone(),
				error,
			});
		}

		let mut last_var = arg_names.len();
		let last_var2 = last_var;
		let mut locals = HashMap::new();
		let mut ir = vec![Block {
			terminal: Terminal::Return(last_var),
			statements: Vec::new(),
		}];
		for (idx, arg) in arg_names.iter().enumerate() {
			locals.insert(arg.clone(), idx);
		}

		let mut context = IRContext {
			blocks: &mut ir,
			generics,
			ins: self,
			locals: &mut locals,
			next_var: &mut last_var,
		};

		let mut block = 0;
		to_ir(&mut block, body_type, Some(last_var2), true, &mut context);

		Ok(ir)
	}
}

#[cfg(test)]
mod tests {
	use super::{ConcreteType, InferenceContext, Instantiator, Type, TypeStore};

	#[test]
	fn unifying_an_actual_variable_does_not_replace_the_expected_type() {
		let mut types = TypeStore::default();
		let mut inference = InferenceContext::default();
		let actual = inference.fresh_var(&mut types);
		let expected = types.add(Type::Concrete(ConcreteType::Bool));

		assert!(inference.unify(actual, expected, &types));

		assert_eq!(inference.resolve(actual, &types), expected);
		assert_eq!(types.type_of(expected), Type::Concrete(ConcreteType::Bool));
	}

	#[test]
	fn unification_keeps_bindings_out_of_the_type_store() {
		let mut types = TypeStore::default();
		let mut inference = InferenceContext::default();
		let actual = types.add(Type::Concrete(ConcreteType::Bool));
		let expected = inference.fresh_var(&mut types);

		assert!(inference.unify(actual, expected, &types));

		assert_eq!(inference.resolve(expected, &types), actual);
		assert!(matches!(types.get(expected), Some(Type::UnificationVar(_))));
	}

	#[test]
	fn resolving_the_type_store_materializes_inferred_types() {
		let mut types = TypeStore::default();
		let mut inference = InferenceContext::default();
		let actual = types.add(Type::Concrete(ConcreteType::Bool));
		let inferred = inference.fresh_var(&mut types);

		assert!(inference.unify(actual, inferred, &types));
		inference.resolve_type_store(&mut types);

		assert_eq!(types.type_of(inferred), Type::Concrete(ConcreteType::Bool));
	}

	#[test]
	fn unification_can_match_a_later_union_alternative() {
		let mut types = TypeStore::default();
		let mut inference = InferenceContext::default();
		let actual = types.add(Type::Concrete(ConcreteType::String));
		let bool_type = types.add(Type::Concrete(ConcreteType::Bool));
		let expected = types.add(Type::Union(bool_type, actual));

		assert!(inference.unify(actual, expected, &types));
	}

	#[test]
	fn unification_rejects_recursive_type_bindings() {
		let mut types = TypeStore::default();
		let mut inference = InferenceContext::default();
		let var = inference.fresh_var(&mut types);
		let recursive = types.add(Type::Concrete(ConcreteType::Tuple(vec![var])));

		assert!(!inference.unify(var, recursive, &types));
		assert!(matches!(
			types.get(inference.resolve(var, &types)),
			Some(Type::UnificationVar(_))
		));
	}

	#[test]
	fn never_joins_with_a_value_type_independently_of_branch_order() {
		let mut instantiator = Instantiator::new();
		let never = instantiator.type_store.add(Type::Never);
		let bool_type = instantiator
			.type_store
			.add(Type::Concrete(ConcreteType::Bool));

		assert_eq!(instantiator.join(never, bool_type), bool_type);
		assert_eq!(instantiator.join(bool_type, never), bool_type);
		assert_eq!(instantiator.join(never, never), never);
	}

	#[test]
	fn coercing_never_does_not_constrain_the_expected_type() {
		let mut instantiator = Instantiator::new();
		let never = instantiator.type_store.add(Type::Never);
		let expected = instantiator.unification_var();

		assert!(instantiator.coerce(never, expected).is_ok());
		assert!(matches!(
			instantiator.type_of(expected),
			Type::UnificationVar(_)
		));
	}

	#[test]
	fn joining_incompatible_branch_types_creates_a_union() {
		let mut instantiator = Instantiator::new();
		let bool_type = instantiator
			.type_store
			.add(Type::Concrete(ConcreteType::Bool));
		let string_type = instantiator
			.type_store
			.add(Type::Concrete(ConcreteType::String));

		let joined = instantiator.join(bool_type, string_type);
		assert!(matches!(instantiator.type_of(joined), Type::Union(_, _)));
		assert_eq!(instantiator.join(string_type, bool_type), joined);

		assert_eq!(
			instantiator.join(joined, bool_type),
			instantiator.join(bool_type, joined)
		);
	}
}
