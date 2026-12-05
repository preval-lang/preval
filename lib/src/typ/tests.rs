use std::collections::HashMap;

use super::{
	ConcreteStructField, ConcreteType, Implementation, Instantiator, StructVisibility, Type,
	TypeId, TypeStore, inference::InferenceContext,
};
use crate::value::native::NativeFunction;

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
fn structural_unification_reaches_nested_types() {
	let mut types = TypeStore::default();
	let mut inference = InferenceContext::default();
	let boolean = types.add(Type::Concrete(ConcreteType::Bool));
	let tuple_variable = inference.fresh_var(&mut types);
	let actual_tuple = types.add(Type::Concrete(ConcreteType::Tuple(vec![tuple_variable])));
	let expected_tuple = types.add(Type::Concrete(ConcreteType::Tuple(vec![boolean])));

	assert!(inference.unify(actual_tuple, expected_tuple, &types));
	assert_eq!(inference.resolve(tuple_variable, &types), boolean);

	let struct_variable = inference.fresh_var(&mut types);
	let actual_struct = types.add(Type::Concrete(ConcreteType::Struct {
		fields: HashMap::from([(
			"value".to_string(),
			ConcreteStructField {
				typ: struct_variable,
				is_public: true,
			},
		)]),
		visibility: StructVisibility {
			module_path: Vec::new(),
		},
		methods: HashMap::new(),
	}));
	let expected_struct = types.add(Type::Concrete(ConcreteType::Struct {
		fields: HashMap::from([(
			"value".to_string(),
			ConcreteStructField {
				typ: boolean,
				is_public: true,
			},
		)]),
		visibility: StructVisibility {
			module_path: Vec::new(),
		},
		methods: HashMap::new(),
	}));

	assert!(inference.unify(actual_struct, expected_struct, &types));
	assert_eq!(inference.resolve(struct_variable, &types), boolean);
}

#[test]
fn struct_visibility_survives_serialization() {
	let typ = Type::Concrete(ConcreteType::Struct {
		fields: HashMap::from([(
			"secret".to_string(),
			ConcreteStructField {
				typ: TypeId::from_index(1),
				is_public: false,
			},
		)]),
		visibility: StructVisibility {
			module_path: vec!["parent".to_string()],
		},
		methods: HashMap::new(),
	});

	let serialized = ron::to_string(&typ).unwrap();
	let deserialized: Type = ron::from_str(&serialized).unwrap();

	assert_eq!(deserialized, typ);
}

#[test]
fn function_unification_checks_signature_and_implementation() {
	let mut types = TypeStore::default();
	let mut inference = InferenceContext::default();
	let boolean = types.add(Type::Concrete(ConcreteType::Bool));
	let variable = inference.fresh_var(&mut types);
	let implementation = Implementation::Native(NativeFunction {
		lib_name: "lib".to_string(),
		func_name: "function".to_string(),
	});

	let actual = types.add(Type::Concrete(ConcreteType::Function(
		vec![variable],
		variable,
		implementation.clone(),
	)));
	let expected = types.add(Type::Concrete(ConcreteType::Function(
		vec![boolean],
		boolean,
		implementation.clone(),
	)));

	assert!(inference.unify(actual, expected, &types));
	assert_eq!(inference.resolve(variable, &types), boolean);

	let different_implementation = types.add(Type::Concrete(ConcreteType::Function(
		vec![boolean],
		boolean,
		Implementation::Native(NativeFunction {
			lib_name: "lib".to_string(),
			func_name: "other".to_string(),
		}),
	)));
	assert!(!inference.unify(expected, different_implementation, &types));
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

#[test]
fn coercion_matches_a_member_of_the_expected_union() {
	let mut instantiator = Instantiator::new();
	let boolean = instantiator
		.type_store
		.add(Type::Concrete(ConcreteType::Bool));
	let string = instantiator
		.type_store
		.add(Type::Concrete(ConcreteType::String));
	let expected = instantiator.type_store.add(Type::Union(boolean, string));

	assert!(instantiator.coerce(string, expected).is_ok());
}

#[test]
fn coercion_requires_every_actual_union_member_to_fit() {
	let mut instantiator = Instantiator::new();
	let boolean = instantiator
		.type_store
		.add(Type::Concrete(ConcreteType::Bool));
	let string = instantiator
		.type_store
		.add(Type::Concrete(ConcreteType::String));
	let actual = instantiator.type_store.add(Type::Union(boolean, string));
	let expected = instantiator.type_store.add(Type::Union(string, boolean));

	assert!(instantiator.coerce(actual, expected).is_ok());
	assert!(instantiator.coerce(actual, boolean).is_err());
}

#[test]
fn union_coercion_backtracks_across_actual_members() {
	let mut instantiator = Instantiator::new();
	let boolean = instantiator
		.type_store
		.add(Type::Concrete(ConcreteType::Bool));
	let string = instantiator
		.type_store
		.add(Type::Concrete(ConcreteType::String));
	let actual = instantiator.type_store.add(Type::Union(boolean, string));
	let inferred_member = instantiator.unification_var();
	let expected = instantiator
		.type_store
		.add(Type::Union(inferred_member, boolean));

	assert!(instantiator.coerce(actual, expected).is_ok());
	assert_eq!(
		instantiator.type_of(inferred_member),
		Type::Concrete(ConcreteType::String)
	);
}
