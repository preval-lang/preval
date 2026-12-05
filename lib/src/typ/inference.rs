use std::collections::HashMap;

use super::type_store::TypeStore;
use super::{ConcreteType, Type, TypeId, TypeVarId};

#[derive(Debug, Default, Clone)]
pub(super) struct InferenceContext {
	next_type_var: usize,
	bindings: HashMap<TypeVarId, TypeId>,
}

impl InferenceContext {
	pub(super) fn fresh_var(&mut self, types: &mut TypeStore) -> TypeId {
		let var = TypeVarId(self.next_type_var);
		self.next_type_var += 1;
		types.add(Type::UnificationVar(var))
	}

	pub(super) fn resolve(&mut self, id: TypeId, types: &TypeStore) -> TypeId {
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

	pub(super) fn resolve_type_store(&mut self, types: &mut TypeStore) {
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

	pub(super) fn unify(&mut self, left: TypeId, right: TypeId, types: &TypeStore) -> bool {
		let mut attempt = self.clone();
		if attempt.unify_inner(left, right, types) {
			*self = attempt;
			true
		} else {
			false
		}
	}

	pub(super) fn coerce(&mut self, actual: TypeId, expected: TypeId, types: &TypeStore) -> bool {
		let mut attempt = self.clone();
		if attempt.coerce_inner(actual, expected, types) {
			*self = attempt;
			true
		} else {
			false
		}
	}

	fn unify_inner(&mut self, left: TypeId, right: TypeId, types: &TypeStore) -> bool {
		let left = self.resolve(left, types);
		let right = self.resolve(right, types);
		let left_type = types.type_of(left);
		let right_type = types.type_of(right);

		match (left_type, right_type) {
			(Type::UnificationVar(var), _) => self.bind(var, right, types),
			(_, Type::UnificationVar(var)) => self.bind(var, left, types),
			(Type::Concrete(left), Type::Concrete(right)) => {
				self.unify_concrete(left, right, types)
			}
			(Type::Union(left_a, left_b), Type::Union(right_a, right_b)) => {
				self.try_unify_pairs(&[(left_a, right_a), (left_b, right_b)], types)
					|| self.try_unify_pairs(&[(left_a, right_b), (left_b, right_a)], types)
			}
			(left, right) => left == right,
		}
	}

	fn unify_concrete(
		&mut self,
		left: ConcreteType,
		right: ConcreteType,
		types: &TypeStore,
	) -> bool {
		match (left, right) {
			(
				ConcreteType::Integer {
					size: left_size,
					signed: left_signed,
				},
				ConcreteType::Integer {
					size: right_size,
					signed: right_signed,
				},
			) => left_size == right_size && left_signed == right_signed,
			(ConcreteType::Float { size: left }, ConcreteType::Float { size: right }) => {
				left == right
			}
			(ConcreteType::Bool, ConcreteType::Bool)
			| (ConcreteType::String, ConcreteType::String)
			| (ConcreteType::IO, ConcreteType::IO) => true,
			(ConcreteType::Module(left), ConcreteType::Module(right)) => left == right,
			(
				ConcreteType::Struct {
					fields: left,
					methods: left_methods,
					..
				},
				ConcreteType::Struct {
					fields: right,
					methods: right_methods,
					..
				},
			) => {
				if left.len() != right.len() || left_methods.len() != right_methods.len() {
					return false;
				}
				let mut pairs = Vec::with_capacity(left.len());
				for (name, left_type) in left {
					let Some(right_type) = right.get(&name) else {
						return false;
					};
					if left_type.is_public != right_type.is_public {
						return false;
					}
					pairs.push((left_type.typ, right_type.typ));
				}
				for (name, left_method) in left_methods {
					let Some(right_method) = right_methods.get(&name) else {
						return false;
					};
					if left_method.is_public != right_method.is_public {
						return false;
					}
					let (left_args, left_return) = match types.type_of(left_method.typ) {
						Type::Concrete(ConcreteType::Function(args, ret, _)) => (args, ret),
						_ => return false,
					};
					let (right_args, right_return) = match types.type_of(right_method.typ) {
						Type::Concrete(ConcreteType::Function(args, ret, _)) => (args, ret),
						_ => return false,
					};
					let left_has_receiver = left_args.first() == Some(&left_method.receiver_type);
					let right_has_receiver =
						right_args.first() == Some(&right_method.receiver_type);
					if left_has_receiver != right_has_receiver
						|| left_args.len() != right_args.len()
					{
						return false;
					}
					pairs.extend(
						left_args
							.iter()
							.skip(usize::from(left_has_receiver))
							.copied()
							.zip(
								right_args
									.iter()
									.skip(usize::from(right_has_receiver))
									.copied(),
							),
					);
					let left_returns_self = left_return == left_method.receiver_type;
					let right_returns_self = right_return == right_method.receiver_type;
					if left_returns_self != right_returns_self {
						return false;
					}
					if !left_returns_self {
						pairs.push((left_return, right_return));
					}
				}
				self.try_unify_pairs(&pairs, types)
			}
			(ConcreteType::Array(left), ConcreteType::Array(right)) => {
				self.unify_inner(left, right, types)
			}
			(
				ConcreteType::Function(left_args, left_ret, left_impl),
				ConcreteType::Function(right_args, right_ret, right_impl),
			) => {
				if left_args.len() != right_args.len() || left_impl != right_impl {
					return false;
				}
				let mut pairs = left_args.into_iter().zip(right_args).collect::<Vec<_>>();
				pairs.push((left_ret, right_ret));
				self.try_unify_pairs(&pairs, types)
			}
			(ConcreteType::Tuple(left), ConcreteType::Tuple(right)) => {
				if left.len() != right.len() {
					return false;
				}
				self.try_unify_pairs(&left.into_iter().zip(right).collect::<Vec<_>>(), types)
			}
			_ => false,
		}
	}

	fn coerce_inner(&mut self, actual: TypeId, expected: TypeId, types: &TypeStore) -> bool {
		let actual = self.resolve(actual, types);
		let expected = self.resolve(expected, types);
		let actual_type = types.type_of(actual);
		let expected_type = types.type_of(expected);

		if actual_type == Type::Never {
			return true;
		}

		match (&actual_type, &expected_type) {
			(Type::UnificationVar(_), _) | (_, Type::UnificationVar(_)) => {
				self.unify_inner(actual, expected, types)
			}
			(Type::Union(left, right), _) => self.coerce_members(&[*left, *right], expected, types),
			(_, Type::Union(left, right)) => {
				self.try_coerce(actual, *left, types) || self.try_coerce(actual, *right, types)
			}
			_ => self.unify_inner(actual, expected, types),
		}
	}

	fn coerce_members(&mut self, actuals: &[TypeId], expected: TypeId, types: &TypeStore) -> bool {
		let Some((actual, remaining)) = actuals.split_first() else {
			return true;
		};
		let expected = self.resolve(expected, types);

		match types.type_of(expected) {
			Type::Union(left, right) => {
				self.try_coerce_member(*actual, remaining, left, expected, types)
					|| self.try_coerce_member(*actual, remaining, right, expected, types)
			}
			_ => {
				let mut attempt = self.clone();
				if attempt.coerce_inner(*actual, expected, types)
					&& attempt.coerce_members(remaining, expected, types)
				{
					*self = attempt;
					true
				} else {
					false
				}
			}
		}
	}

	fn try_coerce_member(
		&mut self,
		actual: TypeId,
		remaining_actuals: &[TypeId],
		expected_member: TypeId,
		expected: TypeId,
		types: &TypeStore,
	) -> bool {
		let mut attempt = self.clone();
		if attempt.coerce_inner(actual, expected_member, types)
			&& attempt.coerce_members(remaining_actuals, expected, types)
		{
			*self = attempt;
			true
		} else {
			false
		}
	}

	fn try_coerce(&mut self, actual: TypeId, expected: TypeId, types: &TypeStore) -> bool {
		let mut attempt = self.clone();
		if attempt.coerce_inner(actual, expected, types) {
			*self = attempt;
			true
		} else {
			false
		}
	}

	fn try_unify_pairs(&mut self, pairs: &[(TypeId, TypeId)], types: &TypeStore) -> bool {
		let mut attempt = self.clone();
		if pairs
			.iter()
			.all(|(left, right)| attempt.unify_inner(*left, *right, types))
		{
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
			Type::Concrete(ConcreteType::Struct { fields, .. }) => fields
				.into_values()
				.map(|field| field.typ)
				.any(|field| self.occurs(var, field, types, visited)),
			Type::Concrete(ConcreteType::Array(element)) => {
				self.occurs(var, element, types, visited)
			}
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
