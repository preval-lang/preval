use crate::typ::{Type, TypeError, TypeId};

use super::Instantiator;

impl Instantiator<'_> {
	pub fn type_of(&mut self, index: TypeId) -> Type {
		let resolved = self.inference.resolve(index, &self.type_store);
		self.type_store.type_of(resolved)
	}

	pub fn into_types(mut self) -> Vec<Type> {
		self.inference.resolve_type_store(&mut self.type_store);
		self.type_store.into_types()
	}

	pub fn unify(&mut self, actual: TypeId, expected: TypeId) -> Result<(), TypeError> {
		if self.inference.unify(actual, expected, &self.type_store) {
			Ok(())
		} else {
			let expected = self.type_of(expected);
			let got = self.type_of(actual);
			Err(TypeError::IncompatibleTypes { expected, got })
		}
	}

	pub fn coerce(&mut self, actual: TypeId, expected: TypeId) -> Result<(), TypeError> {
		if self.inference.coerce(actual, expected, &self.type_store) {
			Ok(())
		} else {
			let expected = self.type_of(expected);
			let got = self.type_of(actual);
			Err(TypeError::IncompatibleTypes { expected, got })
		}
	}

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
}
