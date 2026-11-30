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
		utility::read_punctuated,
	},
	tokeniser::{InfoToken, Keyword, Literal, Token},
	typ::{GenericImplementation, Instantiator, Template, Type, TypeExpr, TypeId},
	value::native::NativeFunction,
};
use expect_body::expect_body;
use expect_function_signature::expect_function_signature;
use expect_name_and_generics::expect_name_and_generics;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Module<'a> {
	pub templates: HashMap<String, Template<'a>>,
	pub path: Vec<String>,
}

pub fn declaration_pass<'a>(
	tokens: &[InfoToken<'a>],
	module: &mut Module<'a>,
) -> Result<(), InfoError<'a>> {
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

				for field_colon_type in read_punctuated(block, Token::Comma)? {
					let (field_colon_type, is_public) =
						if field_colon_type.first().map(|token| &token.token)
							== Some(&Token::Keyword(Keyword::Pub))
						{
							(&field_colon_type[1..], true)
						} else {
							(field_colon_type.as_slice(), false)
						};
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
					] = field_colon_type
					{
						fields.insert(
							name.clone(),
							crate::typ::StructField {
								typ: parse_type(typ, &generics)?,
								is_public,
							},
						);
					}
				}
				i += 1;

				module.templates.insert(
					name.clone(),
					Template {
						expr: InfoTypeExpr {
							expr: TypeExpr::Struct(fields.clone()),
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
	ins: &'b Instantiator<'a>,
	subtype: Option<TypeId>,
) -> &'b HashMap<String, Template<'a>> {
	match subtype {
		Some(subtype) => &ins.subtype_members.get(&subtype).unwrap().templates,
		None => &ins.global_namespace.templates,
	}
}

pub fn implementation_pass<'a>(
	ins: &mut Instantiator<'a>,
	subtype: Option<TypeId>,
) -> Result<(), InfoError<'a>> {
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
		typ::TypeError,
	};

	use super::{Module, TypeExpr, declaration_pass, implementation_pass};
	use crate::{
		parser::typ::InfoTypeExpr,
		typ::{Instantiator, Template},
	};

	fn parse_module(source: &str, path: Vec<String>) -> Module<'static> {
		let tokens = tokenise(source, 0, Cow::Borrowed("visibility-test")).unwrap();
		let mut module = Module {
			templates: HashMap::new(),
			path,
		};
		declaration_pass(&tokens, &mut module).unwrap();
		module
	}

	fn add_module(parent: &mut Module<'static>, name: &str, child: Module<'static>) {
		parent.templates.insert(
			name.to_string(),
			Template {
				parameters: 0,
				is_public: true,
				expr: InfoTypeExpr {
					expr: TypeExpr::Module(child),
					idx: Span {
						file: Cow::Borrowed("visibility-test"),
						index: 0,
					},
				},
			},
		);
	}

	fn compile(module: Module<'static>) -> Result<(), TypeError> {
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

		assert!(compile(module).is_ok());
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
				"struct Value { pub visible: usize, hidden: usize } \
				 pub fn make(): child::Value { child::Value { visible: 1, hidden: 2 } }",
				vec!["child".into()],
			),
		);

		let result = compile(root);
		assert_eq!(result, Err(TypeError::PrivateMember("hidden".into())));
	}
}
