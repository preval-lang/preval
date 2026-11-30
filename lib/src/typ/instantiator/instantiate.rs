use std::{borrow::Cow, collections::HashMap};

use crate::{
	error::Span,
	ir::{Block, IRContext, Terminal, to_ir},
	parser::{module::Module, typ::InfoTypeExpr},
	passes::type_check_expr::{Scope, infer_expr_type},
};

use super::super::{
	ConcreteType, GenericImplementation, Implementation, InfoTypeError, IntegerSize, Template,
	Type, TypeError, TypeExpr, TypeId, TypeStore,
};
use super::Instantiator;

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
			path: Vec::new(),
			templates: HashMap::new(),
		};

		for (name, typ) in TYPE_NAMES.iter().zip(TYPES) {
			global_namespace.templates.insert(
				name.to_string(),
				Template {
					parameters: 0,
					is_public: true,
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

		Instantiator {
			global_namespace,
			type_store: TypeStore::default(),
			inference: super::super::inference::InferenceContext::default(),
			ins_builtins: false,
			subtype_members: HashMap::new(),
			current_module_path: Vec::new(),
			current_namespace: None,
		}
	}

	pub fn can_access_private(&self, declaration_path: &[String]) -> bool {
		self.current_module_path.starts_with(declaration_path)
	}

	pub fn instantiate_in_module(
		&mut self,
		expr: &InfoTypeExpr<'a>,
		generics: &[TypeId],
		module_path: &[String],
		namespace: Option<TypeId>,
	) -> Result<TypeId, InfoTypeError<'a>> {
		let previous_path = std::mem::replace(&mut self.current_module_path, module_path.to_vec());
		let previous_namespace = std::mem::replace(&mut self.current_namespace, namespace);
		let result = self.instantiate(expr, generics);
		self.current_module_path = previous_path;
		self.current_namespace = previous_namespace;
		result
	}

	pub fn instantiate_name(
		&mut self,
		n: &String,
		params: &Vec<Option<InfoTypeExpr<'a>>>,
		span: &Span<'a>,
		generics: &[TypeId],
		namespace: Option<TypeId>,
	) -> Result<TypeId, InfoTypeError<'a>> {
		let (template, declaration_path, declaration_namespace) =
			if let Some(namespace_id) = namespace {
				match self.subtype_members.get(&namespace_id) {
					Some(module) => {
						let declaration_path = module.path.clone();
						let template = module.templates.get(n).cloned();
						(template, declaration_path, Some(namespace_id))
					}
					None => {
						return Err(InfoTypeError {
							span: span.clone(),
							error: TypeError::NotAParent,
						});
					}
				}
			} else {
				let local_template = self.current_namespace.and_then(|namespace_id| {
					self.subtype_members.get(&namespace_id).and_then(|module| {
						module.templates.get(n).map(|template| {
							(
								Some(template.clone()),
								module.path.clone(),
								Some(namespace_id),
							)
						})
					})
				});
				local_template.unwrap_or_else(|| {
					(
						self.global_namespace.templates.get(n).cloned(),
						self.global_namespace.path.clone(),
						None,
					)
				})
			};
		let template = template.ok_or_else(|| InfoTypeError {
			span: span.clone(),
			error: TypeError::UnknownType(n.clone()),
		})?;

		if !template.is_public && !self.can_access_private(&declaration_path) {
			return Err(InfoTypeError {
				span: span.clone(),
				error: TypeError::PrivateMember(n.clone()),
			});
		}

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

		let previous_path = std::mem::replace(&mut self.current_module_path, declaration_path);
		let expression_namespace = if matches!(
			&template.expr.expr,
			TypeExpr::Name(..) | TypeExpr::Subtype(..)
		) {
			None
		} else {
			declaration_namespace
		};
		let previous_namespace =
			std::mem::replace(&mut self.current_namespace, expression_namespace);
		let tid = self.instantiate(&template.expr, &template_params);
		self.current_module_path = previous_path;
		self.current_namespace = previous_namespace;
		let tid = tid?;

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
				let mut private_fields = std::collections::HashSet::new();

				for field in fields {
					ins_fields.insert(field.0.clone(), self.instantiate(&field.1.typ, generics)?);
					if !field.1.is_public {
						private_fields.insert(field.0.clone());
					}
				}
				self.type_store.add(Type::Concrete(ConcreteType::Struct {
					fields: ins_fields,
					visibility: super::super::StructVisibility {
						private_fields,
						module_path: self.current_module_path.clone(),
					},
				}))
			}
			TypeExpr::Array(element) => {
				let element = self.instantiate(element, generics)?;
				self.type_store
					.add(Type::Concrete(ConcreteType::Array(element)))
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
				let mut arg_bindings = Vec::new();

				for (arg, name) in args.iter().zip(arg_names) {
					let t = self.instantiate(arg, generics)?;
					ins_args.push(t);
					arg_bindings.push(scope.insert(name.clone(), t));
				}
				let ret = self.instantiate(ret_e, generics)?;

				let imp = match imp {
					GenericImplementation::Native(native) => Implementation::Native(native.clone()),
					GenericImplementation::Normal(body) => {
						let body_type = infer_expr_type(
							body.as_ref().clone(),
							self,
							&mut scope,
							ret,
							generics,
						)?;
						if let Err(error) = self.coerce(body_type.typ, ret) {
							return Err(InfoTypeError {
								span: ret_e.idx.clone(),
								error,
							});
						}

						let mut locals = HashMap::new();
						for (idx, binding) in arg_bindings.iter().enumerate() {
							locals.insert(*binding, idx);
						}

						let mut last_var = arg_bindings.len();
						let last_var2 = last_var;
						let mut ir = vec![Block {
							terminal: Terminal::Return(last_var),
							statements: Vec::new(),
						}];

						let mut context = IRContext {
							blocks: &mut ir,
							generics,
							ins: self,
							locals: &mut locals,
							next_var: &mut last_var,
						};

						let mut block = 0;
						to_ir(&mut block, body_type, Some(last_var2), true, &mut context);
						Implementation::Normal(ir)
					}
				};

				self.type_store
					.add(Type::Concrete(ConcreteType::Function(ins_args, ret, imp)))
			}
		};

		Ok(type_)
	}
}
