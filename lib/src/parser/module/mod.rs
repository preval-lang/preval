mod expect_body;
mod expect_function_signature;
mod expect_generics;
mod expect_impl_block;
mod expect_name_and_generics;
mod expect_token;
mod expect_use;
use crate::{
	error::InfoError,
	parser::{
		expression::{InfoParseError, ParseError},
		module::expect_use::expect_use,
		typ::{InfoTypeExpr, parse_type},
	},
	tokeniser::{InfoToken, Keyword, Literal, Token},
	typ::{GenericImplementation, Instantiator, Template, Type, TypeExpr, TypeId},
	value::native::NativeFunction,
};
use expect_body::expect_body;
use expect_function_signature::{
	expect_function_signature, expect_function_signature_with_generics,
};
use expect_name_and_generics::expect_name_and_generics;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Module {
	pub templates: HashMap<String, Template>,
	pub path: Vec<String>,
}

pub fn declaration_pass(tokens: &[InfoToken], module: &mut Module) -> Result<(), InfoError> {
	let mut i = 0;

	while i < tokens.len() {
		let is_public = if tokens[i].token == Token::Keyword(Keyword::Pub) {
			i += 1;
			true
		} else {
			false
		};

		match tokens[i].token.clone() {
			Token::Keyword(Keyword::Use) => {
				let use_d = expect_use(tokens, &mut i)?;
				module.templates.insert(
					use_d.name,
					Template {
						parameters: 0,
						is_public,
						expr: use_d.typ,
					},
				);
			}
			Token::Keyword(Keyword::Fn) => {
				i += 1;
				let signature = expect_function_signature(&tokens, &mut i)?;

				let body = expect_body(&tokens, &mut i, &signature.generics)?;

				module.templates.insert(
					signature.name,
					Template {
						expr: InfoTypeExpr {
							expr: TypeExpr::Function(
								signature.arg_types,
								Box::new(signature.return_type.clone()),
								GenericImplementation::Normal(Box::new(body.clone())),
								signature.args,
							),
							idx: signature.name_idx,
						},
						parameters: signature.generics.len(),
						is_public,
					},
				);
			}
			Token::Keyword(Keyword::Struct) => {
				let idx = i;
				i += 1;
				let (name, generics) = expect_name_and_generics(tokens, &mut i)?;
				let block = if let Token::Braces(block) = &tokens[i].token {
					Ok(block)
				} else {
					Err(InfoParseError {
						span: tokens[i].span.clone(),
						error: ParseError::ExpectedExpression(tokens[i..].to_vec()),
					})
				}?;

				let mut fields = HashMap::new();
				let mut methods = HashMap::new();

				let mut member_index = 0;
				while member_index < block.len() {
					if block[member_index].token == Token::Semicolon {
						member_index += 1;
						continue;
					}

					let is_public = if block[member_index].token == Token::Keyword(Keyword::Pub) {
						member_index += 1;
						true
					} else {
						false
					};

					if block
						.get(member_index)
						.is_some_and(|token| token.token == Token::Keyword(Keyword::Fn))
					{
						let mut method_index = member_index + 1;
						let signature = expect_function_signature_with_generics(
							block,
							&mut method_index,
							&generics,
						)?;
						let all_generics = generics
							.iter()
							.cloned()
							.chain(signature.generics.iter().cloned())
							.collect::<Vec<_>>();
						let body = expect_body(block, &mut method_index, &all_generics)?;
						methods.insert(
							signature.name.clone(),
							Template {
								expr: InfoTypeExpr {
									expr: TypeExpr::Function(
										signature.arg_types,
										Box::new(signature.return_type),
										GenericImplementation::Normal(Box::new(body)),
										signature.args,
									),
									idx: signature.name_idx,
								},
								parameters: all_generics.len(),
								is_public,
							},
						);
						member_index = method_index;
						if block
							.get(member_index)
							.is_some_and(|token| token.token == Token::Semicolon)
						{
							member_index += 1;
						}
						continue;
					}

					let member_end = block[member_index..]
						.iter()
						.position(|token| token.token == Token::Semicolon)
						.map(|offset| member_index + offset)
						.unwrap_or(block.len());
					if let [
						InfoToken {
							token: Token::Name(name),
							span: _name_idx,
						},
						InfoToken {
							token: Token::Colon,
							span: _colon_idx,
						},
						typ @ ..,
					] = &block[member_index..member_end]
					{
						fields.insert(
							name.clone(),
							crate::typ::StructField {
								typ: parse_type(typ, &generics)?,
								is_public,
							},
						);
					}
					member_index = if member_end < block.len() {
						member_end + 1
					} else {
						block.len()
					};
				}
				i += 1;

				module.templates.insert(
					name.clone(),
					Template {
						expr: InfoTypeExpr {
							expr: TypeExpr::Struct(fields, methods),
							idx: tokens[idx].span.clone(),
						},
						parameters: generics.len(),
						is_public,
					},
				);
			}
			Token::Keyword(Keyword::Dylib) => {
				i += 1;
				let lib_name = if let InfoToken {
					span: _,
					token: Token::Literal(Literal::String(s)),
				} = &tokens[i]
				{
					s.clone()
				} else {
					return Err(InfoParseError {
						span: tokens[i].span.clone(),
						error: ParseError::ExpectedString(tokens[i].clone()),
					}
					.into());
				};

				i += 1;
				i += 1;

				let signature = expect_function_signature(&tokens, &mut i)?;

				if tokens[i].token != Token::Semicolon {
					return Err(InfoParseError {
						span: tokens[i].span.clone(),
						error: ParseError::ExpectedSemicolon(tokens[i].clone()),
					}
					.into());
				}
				i += 1;
				module.templates.insert(
					signature.name.clone(),
					Template {
						expr: InfoTypeExpr {
							expr: TypeExpr::Function(
								signature.arg_types,
								Box::new(signature.return_type),
								GenericImplementation::Native(NativeFunction {
									lib_name,
									func_name: signature.name,
								}),
								signature.args,
							),
							idx: signature.name_idx,
						},
						parameters: signature.generics.len(),
						is_public,
					},
				);
			}
			_tk => {
				return Err(InfoParseError {
					span: tokens[i].span.clone(),
					error: ParseError::ExpectedTopLevel,
				}
				.into());
			}
		}
	}

	Ok(())
}

fn namespace_templates<'a, 'b>(
	ins: &'b Instantiator,
	subtype: Option<TypeId>,
) -> &'b HashMap<String, Template> {
	match subtype {
		Some(subtype) => &ins.subtype_members.get(&subtype).unwrap().templates,
		None => &ins.global_namespace.templates,
	}
}

pub fn implementation_pass(
	ins: &mut Instantiator,
	subtype: Option<TypeId>,
) -> Result<(), InfoError> {
	let module_path = match subtype {
		Some(subtype) => ins
			.subtype_members
			.get(&subtype)
			.expect("subtype should refer to a registered module")
			.path
			.clone(),
		None => ins.global_namespace.path.clone(),
	};
	let names_and_params = namespace_templates(ins, subtype)
		.iter()
		.map(|(name, template)| (name.clone(), template.parameters))
		.collect::<Vec<_>>();

	for (name, params) in names_and_params {
		let generics = (0..params)
			.map(|i| ins.type_store.add(Type::Placeholder(i)))
			.collect::<Vec<_>>();

		let expr = namespace_templates(ins, subtype)
			.get(&name)
			.unwrap()
			.expr
			.clone();
		let t = ins.instantiate_in_module(&expr, &generics, &module_path, subtype)?;
		if ins.subtype_members.contains_key(&t) {
			implementation_pass(ins, Some(t))?;
		}
	}

	Ok(())
}

#[cfg(test)]
mod tests {
	use std::{borrow::Cow, collections::HashMap};

	use crate::{
		error::{Error, Span},
		tokeniser::tokenise,
		typ::{ConcreteType, Implementation, Type, TypeError},
		value::{Value, structure::Struct},
		vm::{RunResult, evaluate},
	};

	use super::{Module, TypeExpr, declaration_pass, implementation_pass};
	use crate::{
		parser::typ::InfoTypeExpr,
		typ::{Instantiator, Template},
	};

	fn parse_module(source: &str, path: Vec<String>) -> Module {
		let tokens = tokenise(source, 0, Cow::Borrowed("visibility-test")).unwrap();
		let mut module = Module {
			templates: HashMap::new(),
			path,
		};
		declaration_pass(&tokens, &mut module).unwrap();
		module
	}

	fn add_module(parent: &mut Module, name: &str, child: Module) {
		parent.templates.insert(
			name.to_string(),
			Template {
				parameters: 0,
				is_public: true,
				expr: InfoTypeExpr {
					expr: TypeExpr::Module(child),
					idx: Span {
						file: "visibility-test".to_string(),
						index: 0,
					},
				},
			},
		);
	}

	fn compile(module: Module) -> Result<(), TypeError> {
		let mut instantiator = Instantiator::new();
		instantiator
			.global_namespace
			.templates
			.extend(module.templates);
		implementation_pass(&mut instantiator, None).map_err(|error| match error.data {
			Error::TypeError(error) => error,
			Error::ParseError(_) => unreachable!(),
		})
	}

	#[test]
	fn generic_functions_can_recurse_with_function_types() {
		let module = parse_module(
			"fn main() { times(5, [], fn() {}); } \
			 fn times<T>(n: usize, out: T[], f: fn(): T): T[] { \
			     if n == 0 { out } else { times(n - 1, [...out, f()], f) } \
			 }",
			Vec::new(),
		);
		let result = compile(module);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn recursive_generic_call_with_different_arguments_uses_its_own_type() {
		let module = parse_module(
			"fn main() { recurse<usize>(1, 0); } \
			 fn recurse<T>(n: usize, value: T): usize { \
			     if n == 0 { 0 } else { recurse<String>(0, \"different type\") } \
			 }",
			Vec::new(),
		);

		let result = compile(module);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn inferred_recursive_specializations_use_argument_types() {
		let module = parse_module(
			"fn main() { a<String>(2, \"outer\"); } \
			 fn a<T>(n: usize, value: T): usize { \
			     if n == 0 { 0 } else { \
			         if n == 1 { a(0, \"text\") } else { a(1, 5) } \
			     } \
			 }",
			Vec::new(),
		);

		let result = compile(module);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn inferred_generic_specializations_support_indirect_recursion() {
		let module = parse_module(
			"fn main() { a<String>(2, \"outer\"); } \
			 fn a<T>(n: usize, value: T): usize { \
			     if n == 0 { 0 } else { b(1, 5) } \
			 } \
			 fn b<T>(n: usize, value: T): usize { \
			     if n == 0 { 0 } else { a(0, \"text\") } \
			 }",
			Vec::new(),
		);

		let result = compile(module);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn direct_recursion_can_change_multiple_inferred_generic_types() {
		let module = parse_module(
			"fn main() { rotate<String, bool>(1, \"text\", true); } \
			 fn rotate<T, U>(n: usize, first: T, second: U): usize { \
			     if n == 0 { 0 } else { rotate(0, second, first) } \
			 }",
			Vec::new(),
		);

		let result = compile(module);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn indirect_recursion_can_change_multiple_inferred_generic_types() {
		let module = parse_module(
			"fn main() { a<String, bool>(2, \"outer\", true); } \
			 fn a<T, U>(n: usize, first: T, second: U): usize { \
			     if n == 0 { 0 } else { b(1, true, \"middle\") } \
			 } \
			 fn b<T, U>(n: usize, first: T, second: U): usize { \
			     if n == 0 { 0 } else { a(0, \"text\", true) } \
			 }",
			Vec::new(),
		);

		let result = compile(module);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn inferred_generic_specializations_accept_integer_payloads() {
		let module = parse_module(
			"fn main() { a<String, bool>(2, \"outer\", true); } \
			 fn a<T, U>(n: usize, first: T, second: U): usize { \
			     if n == 0 { 0 } else { b(1, 5, \"middle\") } \
			 } \
			 fn b<T, U>(n: usize, first: T, second: U): usize { \
			     if n == 0 { 0 } else { a(0, false, 1) } \
			 }",
			Vec::new(),
		);

		let result = compile(module);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn private_items_are_accessible_from_descendant_directories() {
		let mut root = Module {
			templates: HashMap::new(),
			path: Vec::new(),
		};
		let mut parent = parse_module("fn secret(): usize { 7 }", vec!["parent".into()]);
		let child = parse_module(
			"fn caller(): usize { parent::secret() }",
			vec!["parent".into(), "child".into()],
		);
		add_module(&mut parent, "child", child);
		add_module(&mut root, "parent", parent);

		assert!(compile(root).is_ok());
	}

	#[test]
	fn private_items_are_not_accessible_from_parent_directories() {
		let mut root = parse_module("fn caller(): usize { child::secret() }", Vec::new());
		add_module(
			&mut root,
			"child",
			parse_module("fn secret(): usize { 7 }", vec!["child".into()]),
		);

		assert!(matches!(
			compile(root),
			Err(TypeError::PrivateMember(name)) if name == "secret"
		));
	}

	#[test]
	fn public_functions_are_accessible_outside_their_directory() {
		let mut root = parse_module("fn caller(): usize { child::secret() }", Vec::new());
		add_module(
			&mut root,
			"child",
			parse_module("pub fn secret(): usize { 7 }", vec!["child".into()]),
		);

		assert!(compile(root).is_ok());
	}

	#[test]
	fn struct_initializers_allow_field_shorthand() {
		let module = parse_module(
			"struct Test { a: usize } \
			 fn shorthand(a: usize): Test { Test { a } } \
			 fn explicit(a: usize): Test { Test { a: a } }",
			Vec::new(),
		);

		let result = compile(module);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn declarations_in_the_current_directory_need_no_use_import() {
		let mut module = parse_module("struct Value { field: usize }", vec!["child".into()]);
		let functions = parse_module(
			"fn get_field(value: Value): usize { value.field }",
			vec!["child".into()],
		);
		module.templates.extend(functions.templates);

		let mut root = Module {
			templates: HashMap::new(),
			path: Vec::new(),
		};
		add_module(&mut root, "child", module);

		assert!(compile(root).is_ok());
	}

	#[test]
	fn structs_can_define_methods_and_union_members_can_share_them() {
		let module = parse_module(
			"struct Left { value: usize; fn get(self): usize { self.value } } \
			 struct Right { value: usize; fn get(self): usize { self.value } } \
			 struct Holder<T> { value: T; fn get(self): T { self.value } } \
			 fn read(value: Left | Right): usize { value:get() } \
			 fn read_generic(value: Holder<usize>): usize { value:get() }",
			Vec::new(),
		);

		assert!(compile(module).is_ok());
	}

	#[test]
	fn generic_struct_methods_are_instantiated_per_access() {
		let module = parse_module(
			"struct Holder<T> { marker: T; fn identity<U>(self, value: U): U { value } } \
			 fn number(value: Holder<String>): usize { value:identity(1) } \
			 fn text(value: Holder<usize>): String { value:identity(\"text\") } \
			 fn explicit(value: Holder<bool>): usize { value:identity<usize>(1) }",
			Vec::new(),
		);

		assert!(compile(module).is_ok());
	}

	#[test]
	fn struct_methods_resolve_names_in_the_enclosing_module() {
		let mut root = Module {
			templates: HashMap::new(),
			path: Vec::new(),
		};
		let child = parse_module(
			"fn helper(): usize { 1 } \
			 struct Value { fn get(self): usize { helper() } }",
			vec!["child".into()],
		);
		add_module(&mut root, "child", child);

		let result = compile(root);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn associated_struct_methods_are_accessible_by_type() {
		let mut root = Module {
			templates: HashMap::new(),
			path: Vec::new(),
		};
		let child = parse_module(
			"pub struct Value { field: usize; pub fn create(field: usize): Value { Value { field } } }",
			vec!["child".into()],
		);
		add_module(&mut root, "child", child);
		root.templates.extend(
			parse_module(
				"fn caller(): child::Value { child::Value::create(1) }",
				Vec::new(),
			)
			.templates,
		);

		let result = compile(root);
		assert!(result.is_ok(), "{result:?}");
	}

	#[test]
	fn console_source_parses_all_struct_methods() {
		let module = parse_module(
			include_str!("../../../../project/std/io/console.pv"),
			vec!["std".into(), "io".into()],
		);
		let Some(template) = module.templates.get("Console") else {
			panic!("Console declaration was not parsed");
		};
		let TypeExpr::Struct(_, methods) = &template.expr.expr else {
			panic!("Console declaration was not parsed as a struct");
		};

		assert!(methods.contains_key("print"));
		assert!(
			methods.contains_key("new"),
			"the Console new method was not parsed"
		);
	}

	#[test]
	fn union_struct_field_access_requires_matching_fields() {
		let module = parse_module(
			"struct Left { value: usize; } \
			 struct Right { value: usize; } \
			 fn read(value: Left | Right): usize { value.value }",
			Vec::new(),
		);

		assert!(compile(module).is_ok());

		let module = parse_module(
			"struct Left { value: usize; } \
			 struct Right { other: usize; } \
			 fn read(value: Left | Right): usize { value.value }",
			Vec::new(),
		);
		assert_eq!(
			compile(module),
			Err(TypeError::UnknownField("value".into()))
		);

		let module = parse_module(
			"struct Left { value: usize; } \
			 struct Right { value: String; } \
			 fn read(value: Left | Right): usize { value.value }",
			Vec::new(),
		);
		assert!(matches!(
			compile(module),
			Err(TypeError::IncompatibleTypes { .. })
		));
	}

	#[test]
	fn union_methods_require_matching_signatures() {
		let module = parse_module(
			"struct Left { fn get(self): usize { 1 } } \
			 struct Right { fn get(self): String { \"value\" } } \
			 fn read(value: Left | Right): usize { value:get() }",
			Vec::new(),
		);

		let result = compile(module);
		assert!(
			matches!(result, Err(TypeError::IncompatibleTypes { .. })),
			"{result:?}"
		);
	}

	#[test]
	fn union_method_calls_dispatch_to_the_runtime_member() {
		let module = parse_module(
			"struct Left { fn name(self): String { \"left\" } } \
			 struct Right { fn name(self): String { \"right\" } } \
			 fn read(value: Left | Right): String { value:name() }",
			Vec::new(),
		);
		let mut instantiator = Instantiator::new();
		instantiator
			.global_namespace
			.templates
			.extend(module.templates);
		implementation_pass(&mut instantiator, None).unwrap();
		let read_type = instantiator
			.instantiate_name(
				&"read".to_string(),
				&Vec::new(),
				&Span {
					file: "union-dispatch-test".to_string(),
					index: 0,
				},
				&[],
				None,
			)
			.unwrap();
		let (arguments, _, implementation) = match instantiator.type_of(read_type) {
			Type::Concrete(ConcreteType::Function(args, ret, implementation)) => {
				(args, ret, implementation)
			}
			other => panic!("expected read to be a function, got {other:?}"),
		};
		let Type::Union(left_type, right_type) = instantiator.type_of(arguments[0]) else {
			panic!("expected read's argument to be a union");
		};
		let Implementation::Normal(ir) = implementation else {
			panic!("expected read to have normal IR");
		};
		let mut types = instantiator.into_types();

		for (member_type, expected) in [(left_type, "left"), (right_type, "right")] {
			let mut vars = HashMap::from([(
				0,
				Some(Value::new(
					Struct {
						fields: HashMap::new(),
					},
					member_type,
				)),
			)]);
			let RunResult::Concrete(value) =
				evaluate(&mut types, ir.clone(), &mut vars, 0, Vec::new())
			else {
				panic!("expected a concrete method result");
			};
			assert_eq!(
				value.data.as_any().downcast_ref::<String>().unwrap(),
				expected
			);
		}

		let mut vars = HashMap::from([(0, None)]);
		let RunResult::Partial(partial) = evaluate(&mut types, ir, &mut vars, 0, Vec::new()) else {
			panic!("expected an unknown receiver to leave residual dispatch IR");
		};
		vars.insert(
			0,
			Some(Value::new(
				Struct {
					fields: HashMap::new(),
				},
				right_type,
			)),
		);
		let RunResult::Concrete(value) = evaluate(
			&mut types,
			partial.blocks,
			&mut vars,
			partial.start_block,
			partial.generics,
		) else {
			panic!("expected residual dispatch to select the runtime member");
		};
		assert_eq!(
			value.data.as_any().downcast_ref::<String>().unwrap(),
			"right"
		);
	}

	#[test]
	fn private_structs_are_not_accessible_outside_their_directory() {
		let mut root = parse_module(
			"fn caller(): usize { child::Value { visible: 1 }.visible }",
			Vec::new(),
		);
		add_module(
			&mut root,
			"child",
			parse_module("struct Value { pub visible: usize }", vec!["child".into()]),
		);

		assert_eq!(compile(root), Err(TypeError::PrivateMember("Value".into())));
	}

	#[test]
	fn private_uses_are_not_accessible_outside_their_directory() {
		let mut root = parse_module("pub struct Value { pub field: usize }", Vec::new());
		add_module(
			&mut root,
			"child",
			parse_module("use Value;", vec!["child".into()]),
		);
		add_module(
			&mut root,
			"sibling",
			parse_module(
				"fn caller(): usize { child::Value { field: 1 }.field }",
				vec!["sibling".into()],
			),
		);

		assert_eq!(compile(root), Err(TypeError::PrivateMember("Value".into())));
	}

	#[test]
	fn public_uses_are_accessible_outside_their_directory() {
		let mut root = parse_module("pub struct Value { pub field: usize }", Vec::new());
		add_module(
			&mut root,
			"child",
			parse_module("pub use Value;", vec!["child".into()]),
		);
		add_module(
			&mut root,
			"sibling",
			parse_module(
				"fn caller(): usize { child::Value { field: 1 }.field }",
				vec!["sibling".into()],
			),
		);

		assert!(compile(root).is_ok());
	}

	#[test]
	fn private_struct_fields_are_not_accessible_outside_their_directory() {
		let mut root = parse_module("fn caller(): usize { child::make().hidden }", Vec::new());
		add_module(
			&mut root,
			"child",
			parse_module(
				"struct Value { pub visible: usize; hidden: usize } \
				 pub fn make(): child::Value { child::Value { visible: 1, hidden: 2 } }",
				vec!["child".into()],
			),
		);

		let result = compile(root);
		assert_eq!(result, Err(TypeError::PrivateMember("hidden".into())));
	}
}
