use super::{Type, TypeId};

#[derive(Debug, Default, Clone)]
pub struct TypeStore {
	pub(super) types: Vec<Type>,
}

impl TypeStore {
	pub(super) fn reserve(&mut self, typ: Type) -> TypeId {
		self.types.push(typ);
		TypeId::from_index(self.types.len() - 1)
	}

	pub(super) fn replace(&mut self, id: TypeId, typ: Type) {
		self.types[id.index()] = typ;
	}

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

	pub(super) fn into_types(self) -> Vec<Type> {
		self.types
	}
}
