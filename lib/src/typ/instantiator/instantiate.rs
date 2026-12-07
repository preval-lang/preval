use std::collections::HashMap;

use crate::{
	error::Span,
	ir::{Block, IRContext, Terminal, to_ir, union_method_dispatch},
	parser::{module::Module, typ::InfoTypeExpr},
	passes::type_check_expr::{Scope, coerce_expression, infer_expr_type},
};

use super::super::{
	ConcreteStructField, ConcreteType, GenericImplementation, Implementation, InfoTypeError,
	IntegerSize, StructMethod, Template, Type, TypeError, TypeExpr, TypeId, TypeStore,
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
	i8 => TypeExpr::Integer { size: IntegerSize::Number(8), signed: true },
	i16 => TypeExpr::Integer { size: IntegerSize::Number(16), signed: true },
	i32 => TypeExpr::Integer { size: IntegerSize::Number(32), signed: true },
	i64 => TypeExpr::Integer { size: IntegerSize::Number(64), signed: true },
	u8 => TypeExpr::Integer { size: IntegerSize::Number(8), signed: false },
	u16 => TypeExpr::Integer { size: IntegerSize::Number(16), signed: false },
	u32 => TypeExpr::Integer { size: IntegerSize::Number(32), signed: false },
	u64 => TypeExpr::Integer { size: IntegerSize::Number(64), signed: false },
	isize => TypeExpr::Integer { size: IntegerSize::Size, signed: true },
	f16 => TypeExpr::Float { size: 16 },
	f32 => TypeExpr::Float { size: 32 },
	f64 => TypeExpr::Float { size: 64 },
	bool => TypeExpr::Bool,
	empty_tuple => TypeExpr::Tuple(vec![]),
	String => TypeExpr::String,
	IO => TypeExpr::IO,
}

impl Instantiator {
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
							file: file!().to_string(),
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
			active_functions: HashMap::new(),
			defer_function_bodies: false,
			deferred_function_generics: HashMap::new(),
			current_self_type: None,
			current_self_type_name: None,
		}
	}

	pub fn can_access_private(&self, declaration_path: &[String]) -> bool {
		self.current_module_path.starts_with(declaration_path)
	}

	pub fn instantiate_in_module(
		&mut self,
		expr: &InfoTypeExpr,
		generics: &[TypeId],
		module_path: &[String],
		namespace: Option<TypeId>,
	) -> Result<TypeId, InfoTypeError> {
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
		params: &Vec<Option<InfoTypeExpr>>,
		span: &Span,
		generics: &[TypeId],
		namespace: Option<TypeId>,
	) -> Result<TypeId, InfoTypeError> {
		if namespace.is_none() && params.is_empty() {
			if let (Some(name), Some(self_type)) =
				(&self.current_self_type_name, self.current_self_type)
			{
				if name == n {
					return Ok(self_type);
				}
			}
		}

		if let Some(namespace_id) = namespace {
			if let Type::Union(left, right) = self.type_of(namespace_id) {
				let left_method = self.instantiate_name(n, params, span, generics, Some(left))?;
				let right_method = self.instantiate_name(n, params, span, generics, Some(right))?;
				let (left_args, left_return, left_implementation) = match self.type_of(left_method)
				{
					Type::Concrete(ConcreteType::Function(args, ret, implementation)) => {
						(args, ret, implementation)
					}
					other => {
						return Err(InfoTypeError {
							span: span.clone(),
							error: TypeError::NotAFunction(other),
						});
					}
				};
				let (right_args, right_return) = match self.type_of(right_method) {
					Type::Concrete(ConcreteType::Function(args, ret, _)) => (args, ret),
					other => {
						return Err(InfoTypeError {
							span: span.clone(),
							error: TypeError::NotAFunction(other),
						});
					}
				};
				let same_signature = if left_args.len() == right_args.len() {
					let mut signature_check = self.clone();
					left_args
						.iter()
						.skip(1)
						.zip(right_args.iter().skip(1))
						.all(|(left, right)| signature_check.unify(*left, *right).is_ok())
						&& signature_check.unify(left_return, right_return).is_ok()
				} else {
					false
				};
				if !same_signature {
					return Err(InfoTypeError {
						span: span.clone(),
						error: TypeError::IncompatibleTypes {
							expected: self.type_of(left_method),
							got: self.type_of(right_method),
						},
					});
				}
				let mut args = left_args;
				if let Some(receiver) = args.first_mut() {
					*receiver = namespace_id;
				}
				let implementation = if args.is_empty() {
					left_implementation
				} else {
					Implementation::Normal(union_method_dispatch(
						left,
						left_method,
						right_method,
						args.len(),
					))
				};
				return Ok(self.type_store.add(Type::Concrete(ConcreteType::Function(
					args,
					left_return,
					implementation,
				))));
			}
			if let Type::Concrete(ConcreteType::Struct {
				methods,
				visibility,
				..
			}) = self.type_of(namespace_id)
			{
				let method = methods.get(n).ok_or_else(|| InfoTypeError {
					span: span.clone(),
					error: TypeError::UnknownType(n.clone()),
				})?;
				if !method.is_public && !self.can_access_private(&visibility.module_path) {
					return Err(InfoTypeError {
						span: span.clone(),
						error: TypeError::PrivateMember(n.clone()),
					});
				}
				let method_expr = method.expr.as_ref().ok_or_else(|| InfoTypeError {
					span: span.clone(),
					error: TypeError::UnknownType(n.clone()),
				})?;
				let method_parameter_count = method
					.parameters
					.saturating_sub(method.outer_generics.len());
				if params.len() > method_parameter_count {
					return Err(InfoTypeError {
						span: span.clone(),
						error: TypeError::IncorrectArgumentCount {
							expected: method_parameter_count,
							got: params.len(),
						},
					});
				}
				let mut method_generics = method.outer_generics.clone();
				for index in 0..method_parameter_count {
					method_generics.push(if let Some(Some(param)) = params.get(index) {
						self.instantiate(param, generics)?
					} else {
						self.unification_var()
					});
				}
				let previous_path =
					std::mem::replace(&mut self.current_module_path, visibility.module_path);
				let previous_namespace =
					std::mem::replace(&mut self.current_namespace, method.declaration_namespace);
				let previous_self_type =
					std::mem::replace(&mut self.current_self_type, Some(method.receiver_type));
				let previous_self_type_name =
					std::mem::replace(&mut self.current_self_type_name, method.owner_name.clone());
				let method_type = self.instantiate(method_expr, &method_generics);
				self.current_module_path = previous_path;
				self.current_namespace = previous_namespace;
				self.current_self_type = previous_self_type;
				self.current_self_type_name = previous_self_type_name;
				let method_type = method_type?;
				let (mut args, mut ret, implementation) = match self.type_of(method_type) {
					Type::Concrete(ConcreteType::Function(args, ret, implementation)) => {
						(args, ret, implementation)
					}
					other => {
						return Err(InfoTypeError {
							span: span.clone(),
							error: TypeError::NotAFunction(other),
						});
					}
				};
				for arg in &mut args {
					if *arg == method.receiver_type {
						*arg = namespace_id;
					}
				}
				if ret == method.receiver_type {
					ret = namespace_id;
				}
				return Ok(self.type_store.add(Type::Concrete(ConcreteType::Function(
					args,
					ret,
					implementation,
				))));
			}
		}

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
					let module = self.subtype_members.get(&namespace_id)?;
					let template = module.templates.get(n)?.clone();
					Some((Some(template), module.path.clone(), Some(namespace_id)))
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
		let mut active_params = Vec::new();

		for param in params {
			if let Some(param) = param {
				let param = self.instantiate(param, generics)?;
				active_params.push(Some(self.inference.resolve(param, &self.type_store)));
				template_params.push(param);
			} else {
				active_params.push(None);
				template_params.push(self.unification_var());
			}
		}

		while template_params.len() < template.parameters {
			active_params.push(None);
			template_params.push(self.unification_var());
		}

		let active_key = (
			declaration_path.clone(),
			declaration_namespace,
			n.clone(),
			active_params,
		);
		if !self.defer_function_bodies {
			if let Some(active_function) = self.active_functions.get(&active_key) {
				return Ok(*active_function);
			}
		}

		let previous_path =
			std::mem::replace(&mut self.current_module_path, declaration_path.clone());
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
		let previous_self_type = std::mem::replace(&mut self.current_self_type, None);
		let struct_name = matches!(&template.expr.expr, TypeExpr::Struct(..)).then(|| n.clone());
		let previous_self_type_name =
			std::mem::replace(&mut self.current_self_type_name, struct_name);
		let instantiated = (|| {
			let placeholder = if !self.defer_function_bodies
				&& let TypeExpr::Function(args, ret, GenericImplementation::Normal(_), _) =
					&template.expr.expr
			{
				let args = args
					.iter()
					.map(|arg| self.instantiate(arg, &template_params))
					.collect::<Result<Vec<_>, _>>()?;
				let ret = self.instantiate(ret, &template_params)?;
				let placeholder = self
					.type_store
					.reserve(Type::Concrete(ConcreteType::Function(
						args,
						ret,
						Implementation::Normal(Vec::new()),
					)));
				self.active_functions
					.insert(active_key.clone(), placeholder);
				Some(placeholder)
			} else {
				None
			};
			let tid = self.instantiate(&template.expr, &template_params);
			if placeholder.is_some() {
				self.active_functions.remove(&active_key);
			}
			let tid = tid?;
			if let Some(placeholder) = placeholder {
				let function_type = self.type_of(tid);
				self.type_store.replace(placeholder, function_type);
				Ok(placeholder)
			} else {
				Ok(tid)
			}
		})();
		self.current_module_path = previous_path;
		self.current_namespace = previous_namespace;
		self.current_self_type = previous_self_type;
		self.current_self_type_name = previous_self_type_name;
		let tid = instantiated?;
		if self.defer_function_bodies && matches!(template.expr.expr, TypeExpr::Function(..)) {
			self.deferred_function_generics.insert(tid, template_params);
		}

		Ok(tid)
	}

	pub fn instantiate_signature(
		&mut self,
		expr: &InfoTypeExpr,
		generics: &[TypeId],
	) -> Result<(TypeId, Vec<TypeId>), InfoTypeError> {
		let previous_types = self
			.deferred_function_generics
			.keys()
			.copied()
			.collect::<Vec<_>>();
		let previous = std::mem::replace(&mut self.defer_function_bodies, true);
		let result = self.instantiate(expr, generics);
		self.defer_function_bodies = previous;
		let generic_params = result
			.as_ref()
			.ok()
			.and_then(|typ| self.deferred_function_generics.remove(typ))
			.unwrap_or_default();
		self.deferred_function_generics
			.retain(|typ, _| previous_types.contains(typ));
		let typ = result?;
		Ok((typ, generic_params))
	}

	pub fn unification_var(&mut self) -> TypeId {
		self.inference.fresh_var(&mut self.type_store)
	}

	pub fn instantiate(
		&mut self,
		expr: &InfoTypeExpr,
		generics: &[TypeId],
	) -> Result<TypeId, InfoTypeError> {
		if !self.ins_builtins {
			for name in TYPE_NAMES {
				self.ins_builtins = true;
				self.instantiate(
					&InfoTypeExpr {
						expr: TypeExpr::Name(name.to_string(), vec![]),
						idx: Span {
							file: file!().to_string(),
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
			TypeExpr::Struct(fields, methods) => {
				let mut ins_fields = HashMap::new();

				for field in fields {
					ins_fields.insert(
						field.0.clone(),
						ConcreteStructField {
							typ: self.instantiate(&field.1.typ, generics)?,
							is_public: field.1.is_public,
						},
					);
				}
				let visibility = super::super::StructVisibility {
					module_path: self.current_module_path.clone(),
				};
				let receiver_type = self.type_store.add(Type::Concrete(ConcreteType::Struct {
					fields: ins_fields.clone(),
					visibility: visibility.clone(),
					methods: HashMap::new(),
				}));
				let declaration_namespace = self.current_namespace;
				let previous_self_type =
					std::mem::replace(&mut self.current_self_type, Some(receiver_type));
				let owner_name = self.current_self_type_name.clone();
				let method_types = methods
					.iter()
					.map(|(name, template)| {
						let mut method_generics = generics.to_vec();
						while method_generics.len() < template.parameters {
							method_generics.push(self.unification_var());
						}
						let TypeExpr::Function(args, ret, _, _) = &template.expr.expr else {
							return Err(InfoTypeError {
								span: template.expr.idx.clone(),
								error: TypeError::UnknownType(name.clone()),
							});
						};
						let args = args
							.iter()
							.map(|arg| self.instantiate(arg, &method_generics))
							.collect::<Result<Vec<_>, _>>()?;
						let ret = self.instantiate(ret, &method_generics)?;
						let typ = self.type_store.add(Type::Concrete(ConcreteType::Function(
							args,
							ret,
							Implementation::Normal(Vec::new()),
						)));
						Ok((
							name.clone(),
							StructMethod {
								typ,
								receiver_type,
								declaration_namespace,
								owner_name: owner_name.clone(),
								outer_generics: generics.to_vec(),
								parameters: template.parameters,
								is_public: template.is_public,
								expr: Some(template.expr.clone()),
								source_id: format!(
									"{}:{}",
									template.expr.idx.file, template.expr.idx.index
								),
							},
						))
					})
					.collect::<Result<HashMap<_, _>, InfoTypeError>>();
				self.current_self_type = previous_self_type;
				let method_types = method_types?;
				self.type_store.add(Type::Concrete(ConcreteType::Struct {
					fields: ins_fields,
					visibility,
					methods: method_types,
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
					GenericImplementation::Normal(_) if self.defer_function_bodies => {
						Implementation::Normal(Vec::new())
					}
					GenericImplementation::Normal(body) => {
						let mut body_type = infer_expr_type(
							body.as_ref().clone(),
							self,
							&mut scope,
							ret,
							generics,
						)?;
						if let Err(error) = coerce_expression(&mut body_type, ret, self) {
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
			TypeExpr::FunctionType(args, ret) => {
				let args = args
					.iter()
					.map(|arg| self.instantiate(arg, generics))
					.collect::<Result<Vec<_>, _>>()?;
				let ret = self.instantiate(ret, generics)?;
				self.type_store.add(Type::Concrete(ConcreteType::Function(
					args,
					ret,
					Implementation::Normal(Vec::new()),
				)))
			}
			TypeExpr::SelfType => self
				.current_self_type
				.or(self.current_namespace)
				.ok_or_else(|| InfoTypeError {
					span: expr.idx.clone(),
					error: TypeError::NotAParent,
				})?,
		};

		Ok(type_)
	}
}
