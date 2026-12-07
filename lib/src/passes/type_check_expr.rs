use std::{
	cell::Cell,
	collections::{HashMap, HashSet},
	rc::Rc,
};

use crate::{
	ir::{ArithmeticOperator, Block, IRContext, Terminal, to_ir},
	parser::{
		expression::{InfixOp, InfoExpr},
		typ::InfoTypeExpr,
	},
	tokeniser::Literal,
	typ::{
		ConcreteType, Implementation, InfoTypeError, Instantiator, IntegerSize, Type, TypeError,
		TypeExpr, TypeId,
	},
};

use crate::parser::expression::InfoExprKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BindingId(usize);

#[derive(Debug, Clone, Copy)]
struct Binding {
	id: BindingId,
	typ: TypeId,
}

#[derive(Debug, Clone)]
pub struct Scope {
	scopes: Vec<HashMap<String, Binding>>,
	next_binding: Rc<Cell<usize>>,
}

impl Scope {
	pub fn new() -> Self {
		Self {
			scopes: vec![HashMap::new()],
			next_binding: Rc::new(Cell::new(0)),
		}
	}

	pub fn sub(&self) -> Scope {
		let mut scopes = self.scopes.clone();
		scopes.push(HashMap::new());
		Self {
			scopes,
			next_binding: Rc::clone(&self.next_binding),
		}
	}

	fn get(&self, name: &str) -> Option<Binding> {
		for scope in self.scopes.iter().rev() {
			if let Some(binding) = scope.get(name) {
				return Some(*binding);
			}
		}
		None
	}

	pub fn insert(&mut self, name: String, typ: TypeId) -> BindingId {
		let id = BindingId(self.next_binding.get());
		self.next_binding.set(id.0 + 1);
		self.scopes
			.last_mut()
			.expect("scope always has a frame")
			.insert(name, Binding { id, typ });
		id
	}

	fn visible_binding_ids(&self) -> HashSet<BindingId> {
		let mut names = HashSet::new();
		let mut bindings = HashSet::new();
		for scope in self.scopes.iter().rev() {
			for (name, binding) in scope {
				if names.insert(name) {
					bindings.insert(binding.id);
				}
			}
		}
		bindings
	}

	fn refine(&mut self, id: BindingId, typ: TypeId) {
		for scope in self.scopes.iter_mut().rev() {
			if let Some(binding) = scope.values_mut().find(|binding| binding.id == id) {
				binding.typ = typ;
				return;
			}
		}
	}
}

#[derive(Debug, Clone)]
pub struct TypedExpr {
	pub typ: TypeId,
	pub expr: TypedExprKind,
}

#[derive(Debug, Clone)]
pub enum TypedExprKind {
	Index(Box<TypedExpr>, Box<TypedExpr>),
	Arithmetic {
		operator: ArithmeticOperator,
		left: Box<TypedExpr>,
		right: Box<TypedExpr>,
	},
	Array(Vec<ArrayElement<TypedExpr>>),
	Name(TypeId),
	Literal(Literal),
	Call(Box<TypedExpr>, Vec<TypedExpr>),
	Return(Option<Box<TypedExpr>>),
	Block(Vec<TypedExpr>, bool),
	Let(BindingId, Box<TypedExpr>),
	If {
		cond: Box<TypedExpr>,
		then: Box<TypedExpr>,
		els: Option<Box<TypedExpr>>,
	},
	InitializeStruct(TypeId, HashMap<String, TypedExpr>),
	Access(Box<TypedExpr>, String),
	Closure(Vec<BindingId>),
	Guard {
		dependency: Box<TypedExpr>,
		body: Box<TypedExpr>,
	},
	Is {
		binding: BindingId,
		typ: TypeId,
	},
	Local(BindingId),
}

#[derive(Debug, Clone)]
pub enum ArrayElement<T> {
	Value(T),
	Spread(T),
}

pub fn infer_expr_type(
	expr: InfoExpr,
	ins: &mut Instantiator,
	scope: &mut Scope,
	return_type: TypeId,
	generics: &[TypeId],
) -> Result<TypedExpr, InfoTypeError> {
	match expr.expr {
		InfoExprKind::Function(args, returns, body) => {
			let returns = returns
				.map(|r| ins.instantiate(&r, generics))
				.unwrap_or_else(|| Ok(ins.unification_var()))?;
			let mut arg_types = Vec::new();
			let outer_bindings = scope.visible_binding_ids();
			let mut function_scope = scope.sub();
			let mut arg_bindings = Vec::new();
			for arg in args {
				let typ = arg
					.1
					.map(|r| ins.instantiate(&r, generics))
					.unwrap_or_else(|| Ok(ins.unification_var()))?;
				arg_types.push(typ);

				arg_bindings.push(function_scope.insert(arg.0, typ));
			}

			let mut body_type = infer_expr_type(
				body.as_ref().clone(),
				ins,
				&mut function_scope,
				returns,
				generics,
			)?;
			if let Err(error) = coerce_expression(&mut body_type, returns, ins) {
				return Err(InfoTypeError {
					span: expr.idx.clone(),
					error,
				});
			}

			let mut referenced_bindings = HashSet::new();
			collect_referenced_bindings(&body_type, &mut referenced_bindings);
			let mut captures = referenced_bindings
				.into_iter()
				.filter(|binding| outer_bindings.contains(binding))
				.collect::<Vec<_>>();
			captures.sort_unstable();

			let mut locals = HashMap::new();
			for (idx, binding) in captures.iter().enumerate() {
				locals.insert(*binding, idx);
			}
			for (idx, binding) in arg_bindings.iter().enumerate() {
				locals.insert(*binding, captures.len() + idx);
			}

			let mut last_var = captures.len() + arg_bindings.len();
			let last_var2 = last_var;
			let mut ir = vec![Block {
				terminal: Terminal::Return(last_var),
				statements: Vec::new(),
			}];

			let mut context = IRContext {
				blocks: &mut ir,
				generics,
				ins,
				locals: &mut locals,
				next_var: &mut last_var,
			};

			let mut block = 0;
			to_ir(&mut block, body_type, Some(last_var2), true, &mut context);

			let typ = ins.type_store.add(Type::Concrete(ConcreteType::Function(
				arg_types,
				returns,
				Implementation::Normal(ir),
			)));

			Ok(TypedExpr {
				typ,
				expr: TypedExprKind::Closure(captures),
			})
		}
		InfoExprKind::MethodAccess(_, _, _) => {
			panic!("TODO: better error for using method as a value")
		}
		InfoExprKind::Literal(value) => Ok(TypedExpr {
			typ: ins.type_store.add(Type::Concrete(value.get_type())),
			expr: TypedExprKind::Literal(value.clone()),
		}),
		InfoExprKind::Name(name) => {
			if let InfoTypeExpr {
				expr: TypeExpr::Name(name, params),
				idx: _,
			} = &name
			{
				if params.len() == 0 {
					if let Some(binding) = scope.get(name) {
						return Ok(TypedExpr {
							typ: binding.typ,
							expr: TypedExprKind::Local(binding.id),
						});
					}
				}
			};
			let typ = ins.instantiate(&name, generics)?;
			Ok(TypedExpr {
				typ: typ.clone(),
				expr: TypedExprKind::Name(typ),
			})
		}
		InfoExprKind::Block(statements, returns) => {
			let mut scope = scope.sub();
			let mut typed_statements = Vec::new();
			for statement in statements {
				typed_statements.push(infer_expr_type(
					statement,
					ins,
					&mut scope,
					return_type,
					generics,
				)?);
			}

			let typ = if typed_statements.len() == 0 || !returns {
				ins.type_store
					.add(Type::Concrete(ConcreteType::Tuple(Vec::new())))
			} else {
				typed_statements.last().unwrap().typ
			};

			Ok(TypedExpr {
				typ,
				expr: TypedExprKind::Block(typed_statements, returns.clone()),
			})
		}
		InfoExprKind::InitializeStruct(struct_type_expr, fields) => {
			let struct_type_id = ins.instantiate(&struct_type_expr, generics)?;
			let (struct_members, module_path) = match ins.type_of(struct_type_id) {
				Type::Concrete(ConcreteType::Struct {
					fields, visibility, ..
				}) => Ok((fields, visibility.module_path)),
				other => Err(other),
			}
			.map_err(|typ| InfoTypeError {
				span: struct_type_expr.idx.clone(),
				error: TypeError::NotAStruct(typ),
			})?;

			if !ins.can_access_private(&module_path) {
				if let Some(private_field) = fields.keys().find(|field| {
					struct_members
						.get(*field)
						.is_some_and(|member| !member.is_public)
				}) {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error: TypeError::PrivateMember(private_field.clone()),
					});
				}
			}

			if fields.len() != struct_members.len() {
				return Err(InfoTypeError {
					span: expr.idx.clone(),
					error: TypeError::IncorrectFieldCount {
						expected: struct_members.len(),
						got: fields.len(),
					},
				});
			}

			let mut assignees = HashMap::new();

			for (name, field) in fields {
				let mut assignee = infer_expr_type(field, ins, scope, return_type, generics)?;

				let slot = if let Some(slot) = struct_members.get(&name) {
					slot.typ
				} else {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error: TypeError::UnknownField(name.clone()),
					});
				};
				if let Err(error) = coerce_expression(&mut assignee, slot, ins) {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error,
					});
				}
				assignees.insert(name.clone(), assignee);
			}

			Ok(TypedExpr {
				typ: struct_type_id,
				expr: TypedExprKind::InitializeStruct(struct_type_id, assignees),
			})
		}
		InfoExprKind::Array(elements) => {
			let element_type = ins.unification_var();
			let mut typed_elements = Vec::with_capacity(elements.len());
			for element in elements {
				let (mut typed, spread) = match element {
					crate::parser::expression::ArrayElement::Value(expr) => (
						infer_expr_type(expr, ins, scope, return_type, generics)?,
						false,
					),
					crate::parser::expression::ArrayElement::Spread(expr) => (
						infer_expr_type(expr, ins, scope, return_type, generics)?,
						true,
					),
				};
				let member_type = if spread {
					match ins.type_of(typed.typ) {
						Type::Concrete(ConcreteType::Array(element)) => element,
						other => {
							return Err(InfoTypeError {
								span: expr.idx.clone(),
								error: TypeError::NotAnArray(other),
							});
						}
					}
				} else {
					typed.typ
				};
				let coerce_result = if spread {
					ins.coerce(member_type, element_type)
				} else {
					coerce_expression(&mut typed, element_type, ins)
				};
				if let Err(error) = coerce_result {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error,
					});
				}
				typed_elements.push(if spread {
					ArrayElement::Spread(typed)
				} else {
					ArrayElement::Value(typed)
				});
			}
			let typ = ins
				.type_store
				.add(Type::Concrete(ConcreteType::Array(element_type)));
			Ok(TypedExpr {
				typ,
				expr: TypedExprKind::Array(typed_elements),
			})
		}
		InfoExprKind::Access(struct_expr, field_name) => {
			let struct_typed = infer_expr_type(*struct_expr, ins, scope, return_type, generics)?;
			let mut members = vec![struct_typed.typ];
			let mut field_type = None;
			while let Some(member) = members.pop() {
				match ins.type_of(member) {
					Type::Concrete(ConcreteType::Struct {
						fields, visibility, ..
					}) => {
						let member_field =
							fields.get(&field_name).ok_or_else(|| InfoTypeError {
								span: expr.idx.clone(),
								error: TypeError::UnknownField(field_name.clone()),
							})?;
						if !member_field.is_public
							&& !ins.can_access_private(&visibility.module_path)
						{
							return Err(InfoTypeError {
								span: expr.idx.clone(),
								error: TypeError::PrivateMember(field_name.clone()),
							});
						}
						let member_field_type = member_field.typ;
						if let Some(field_type) = field_type {
							if let Err(error) = ins.unify(field_type, member_field_type) {
								return Err(InfoTypeError {
									span: expr.idx.clone(),
									error,
								});
							}
						} else {
							field_type = Some(member_field_type);
						}
					}
					Type::Union(left, right) => {
						members.push(left);
						members.push(right);
					}
					other => {
						return Err(InfoTypeError {
							span: expr.idx.clone(),
							error: TypeError::NotAStruct(other),
						});
					}
				}
			}
			let typ = field_type.expect("field access requires at least one struct member");

			Ok(TypedExpr {
				typ,
				expr: TypedExprKind::Access(Box::new(struct_typed), field_name.clone()),
			})
		}
		InfoExprKind::Is {
			name,
			typ: comparison_type,
		} => {
			let Some(binding) = scope.get(&name) else {
				return Err(InfoTypeError {
					span: expr.idx.clone(),
					error: TypeError::UnknownVariable(name),
				});
			};
			Ok(TypedExpr {
				typ: ins.type_store.add(Type::Concrete(ConcreteType::Bool)),
				expr: TypedExprKind::Is {
					binding: binding.id,
					typ: ins.instantiate(&comparison_type, generics)?,
				},
			})
		}
		InfoExprKind::Call(function_expr, mut args_exprs) => {
			if let InfoExprKind::Name(name) = &function_expr.expr {
				if matches!(&name.expr, TypeExpr::Name(..) | TypeExpr::Subtype(..)) {
					let is_local = matches!(&name.expr, TypeExpr::Name(function_name, _) if scope.get(function_name).is_some());
					if !is_local {
						return infer_direct_named_call(
							name.clone(),
							args_exprs,
							ins,
							scope,
							return_type,
							generics,
						);
					}
				}
			}

			let function_expr =
				if let InfoExprKind::MethodAccess(obj, method_name, params) = function_expr.expr {
					args_exprs = {
						let mut temp = vec![*obj.clone()];
						temp.extend(args_exprs.iter().cloned());
						temp
					};
					let obj = infer_expr_type(*obj, ins, scope, return_type, generics)?;

					let method = ins.instantiate_name(
						&method_name,
						&params,
						&expr.idx,
						generics,
						Some(obj.typ),
					)?;

					TypedExpr {
						typ: method,
						expr: TypedExprKind::Name(method),
					}
				} else {
					infer_expr_type(*function_expr, ins, scope, return_type, generics)?
				};

			let (args, callee_return_type) = match ins.type_of(function_expr.typ) {
				Type::Concrete(ConcreteType::Function(args, ret, _)) => Ok((args, ret)),
				other => Err(other),
			}
			.map_err(|typ| InfoTypeError {
				span: expr.idx.clone(),
				error: TypeError::NotAFunction(typ),
			})?;

			if args_exprs.len() != args.len() {
				return Err(InfoTypeError {
					span: expr.idx.clone(),
					error: TypeError::IncorrectArgumentCount {
						expected: args.len(),
						got: args_exprs.len(),
					},
				});
			}

			let mut typed_arg_exprs = Vec::new();

			for i in 0..args.len() {
				let mut arg_expr =
					infer_expr_type(args_exprs[i].clone(), ins, scope, return_type, generics)?;
				if let Err(error) = coerce_expression(&mut arg_expr, args[i], ins) {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error,
					});
				}
				typed_arg_exprs.push(arg_expr);
			}

			Ok(TypedExpr {
				typ: callee_return_type,
				expr: TypedExprKind::Call(Box::new(function_expr), typed_arg_exprs),
			})
		}
		InfoExprKind::If { cond, then, els } => {
			let cond_typed = infer_expr_type(*cond, ins, scope, return_type, generics)?;
			let bool = ins.type_store.add(Type::Concrete(ConcreteType::Bool));
			if let Err(error) = ins.coerce(cond_typed.typ, bool) {
				return Err(InfoTypeError {
					span: expr.idx.clone(),
					error,
				});
			}
			let mut then_scope = scope.sub();
			if let TypedExprKind::Is { binding, typ } = &cond_typed.expr {
				then_scope.refine(*binding, *typ);
			}
			let then_typed = infer_expr_type(*then, ins, &mut then_scope, return_type, generics)?;
			let els_typed = if let Some(els) = els {
				Some(infer_expr_type(*els, ins, scope, return_type, generics)?)
			} else {
				None
			};
			let typ = if let Some(els_typed) = &els_typed {
				ins.join(then_typed.typ, els_typed.typ)
			} else {
				then_typed.typ
			};

			Ok(TypedExpr {
				typ,
				expr: TypedExprKind::If {
					cond: Box::new(cond_typed),
					then: Box::new(then_typed),
					els: els_typed.map(Box::new),
				},
			})
		}
		InfoExprKind::Guard { dependency, body } => {
			let dependency = infer_expr_type(*dependency, ins, scope, return_type, generics)?;
			let body = infer_expr_type(*body, ins, scope, return_type, generics)?;
			Ok(TypedExpr {
				typ: body.typ,
				expr: TypedExprKind::Guard {
					dependency: Box::new(dependency),
					body: Box::new(body),
				},
			})
		}
		InfoExprKind::Index(left, right) => {
			let left = infer_expr_type(*left, ins, scope, return_type, generics)?;
			let right = infer_expr_type(*right, ins, scope, return_type, generics)?;
			if let Err(error) = ins.coerce(right.typ, crate::typ::type_id::usize) {
				return Err(InfoTypeError {
					span: expr.idx.clone(),
					error,
				});
			}
			let element_type = match ins.type_of(left.typ) {
				Type::Concrete(ConcreteType::Array(element)) => element,
				other => {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error: TypeError::NotAnArray(other),
					});
				}
			};
			Ok(TypedExpr {
				typ: element_type,
				expr: TypedExprKind::Index(Box::new(left), Box::new(right)),
			})
		}
		InfoExprKind::Arithmetic(operator, left, right) => {
			let mut left = infer_expr_type(*left, ins, scope, return_type, generics)?;
			let mut right = infer_expr_type(*right, ins, scope, return_type, generics)?;
			let mut left_type = ins.type_of(left.typ);
			let mut right_type = ins.type_of(right.typ);

			if can_coerce_numeric_literal_to(&left, &right_type) {
				if let Err(error) = coerce_expression(&mut left, right.typ, ins) {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error,
					});
				}
				left_type = ins.type_of(left.typ);
			}
			if can_coerce_numeric_literal_to(&right, &left_type) {
				if let Err(error) = coerce_expression(&mut right, left.typ, ins) {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error,
					});
				}
				right_type = ins.type_of(right.typ);
			}

			if operator == InfixOp::Equal {
				if let Err(error) = ins.unify(left.typ, right.typ) {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error,
					});
				}
				return Ok(TypedExpr {
					typ: crate::typ::type_id::bool,
					expr: TypedExprKind::Arithmetic {
						operator: ArithmeticOperator::Equal,
						left: Box::new(left),
						right: Box::new(right),
					},
				});
			}

			let left_is_number = is_supported_number(&left_type);
			let right_is_number = is_supported_number(&right_type);

			if left_is_number || right_is_number {
				if let Err(error) = ins.unify(left.typ, right.typ) {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error,
					});
				}
				if !left_is_number || !right_is_number {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error: TypeError::NotANumber(if !left_is_number {
							left_type
						} else {
							right_type
						}),
					});
				}
				let operator = match operator {
					InfixOp::Plus => ArithmeticOperator::Add,
					InfixOp::Minus => ArithmeticOperator::Subtract,
					InfixOp::Multiply => ArithmeticOperator::Multiply,
					InfixOp::Divide => ArithmeticOperator::Divide,
					InfixOp::Equal => unreachable!("equality is handled before arithmetic"),
				};
				return Ok(TypedExpr {
					typ: left.typ,
					expr: TypedExprKind::Arithmetic {
						operator,
						left: Box::new(left),
						right: Box::new(right),
					},
				});
			}

			if matches!(operator, InfixOp::Plus | InfixOp::Minus) {
				return infer_overloaded_arithmetic(operator, left, right, expr.idx, ins, generics);
			}

			Err(InfoTypeError {
				span: expr.idx,
				error: TypeError::NotANumber(left_type),
			})
		}
		InfoExprKind::Let(name, annotation, value_expr) => {
			let annotation = annotation
				.map(|annotation| ins.instantiate(&annotation, generics))
				.transpose()?;
			let mut value_typed = infer_expr_type(*value_expr, ins, scope, return_type, generics)?;
			let typ = if let Some(annotation) = annotation {
				if let Err(error) = coerce_expression(&mut value_typed, annotation, ins) {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error,
					});
				}
				annotation
			} else {
				value_typed.typ
			};

			let binding = scope.insert(name, typ);

			Ok(TypedExpr {
				typ: ins
					.type_store
					.add(Type::Concrete(ConcreteType::Tuple(Vec::new()))),
				expr: TypedExprKind::Let(binding, Box::new(value_typed)),
			})
		}
		InfoExprKind::Return(return_expr) => {
			let has_value = return_expr.is_some();
			let (expr_type, out) = if let Some(expr) = return_expr {
				let span = expr.idx.clone();
				let mut return_expr_typed =
					infer_expr_type(*expr, ins, scope, return_type, generics)?;
				if let Err(error) = coerce_expression(&mut return_expr_typed, return_type, ins) {
					return Err(InfoTypeError { span, error });
				}
				(
					return_expr_typed.typ,
					TypedExprKind::Return(Some(Box::new(return_expr_typed))),
				)
			} else {
				(
					ins.type_store
						.add(Type::Concrete(ConcreteType::Tuple(Vec::new()))),
					TypedExprKind::Return(None),
				)
			};

			if !has_value {
				if let Err(error) = ins.coerce(expr_type, return_type) {
					return Err(InfoTypeError {
						span: expr.idx.clone(),
						error,
					});
				}
			}

			Ok(TypedExpr {
				typ: ins.type_store.add(Type::Never),
				expr: out,
			})
		}
	}
}

fn infer_direct_named_call(
	name: InfoTypeExpr,
	args_exprs: Vec<InfoExpr>,
	ins: &mut Instantiator,
	scope: &mut Scope,
	return_type: TypeId,
	generics: &[TypeId],
) -> Result<TypedExpr, InfoTypeError> {
	let (signature, generic_params) = ins.instantiate_signature(&name, generics)?;
	let (args, _) = match ins.type_of(signature) {
		Type::Concrete(ConcreteType::Function(args, ret, _)) => Ok((args, ret)),
		other => Err(other),
	}
	.map_err(|typ| InfoTypeError {
		span: name.idx.clone(),
		error: TypeError::NotAFunction(typ),
	})?;

	if args_exprs.len() != args.len() {
		return Err(InfoTypeError {
			span: name.idx.clone(),
			error: TypeError::IncorrectArgumentCount {
				expected: args.len(),
				got: args_exprs.len(),
			},
		});
	}

	let mut typed_arg_exprs = Vec::new();
	for (arg_expr, expected) in args_exprs.into_iter().zip(args) {
		let mut arg_expr = infer_expr_type(arg_expr, ins, scope, return_type, generics)?;
		if let Err(error) = coerce_expression(&mut arg_expr, expected, ins) {
			return Err(InfoTypeError {
				span: name.idx.clone(),
				error,
			});
		}
		typed_arg_exprs.push(arg_expr);
	}

	let explicit_params = generic_params
		.iter()
		.enumerate()
		.map(|(index, _)| {
			Some(InfoTypeExpr {
				expr: TypeExpr::Parameter(index),
				idx: name.idx.clone(),
			})
		})
		.collect();
	let specialization = InfoTypeExpr {
		expr: match &name.expr {
			TypeExpr::Name(function_name, _) => {
				TypeExpr::Name(function_name.clone(), explicit_params)
			}
			TypeExpr::Subtype(parent, function_name, _) => {
				TypeExpr::Subtype(parent.clone(), function_name.clone(), explicit_params)
			}
			_ => unreachable!("direct named call requires a named type expression"),
		},
		idx: name.idx.clone(),
	};
	let function_type = ins.instantiate(&specialization, &generic_params)?;
	let return_type = match ins.type_of(function_type) {
		Type::Concrete(ConcreteType::Function(_, ret, _)) => ret,
		other => {
			return Err(InfoTypeError {
				span: name.idx,
				error: TypeError::NotAFunction(other),
			});
		}
	};

	Ok(TypedExpr {
		typ: return_type,
		expr: TypedExprKind::Call(
			Box::new(TypedExpr {
				typ: function_type,
				expr: TypedExprKind::Name(function_type),
			}),
			typed_arg_exprs,
		),
	})
}

fn is_supported_number(typ: &Type) -> bool {
	match typ {
		Type::Concrete(ConcreteType::Integer { size, .. }) => match size {
			IntegerSize::Size => true,
			IntegerSize::Number(8 | 16 | 32 | 64) => true,
			IntegerSize::Number(_) => false,
		},
		Type::Concrete(ConcreteType::Float { size: 16 | 32 | 64 }) => true,
		_ => false,
	}
}

fn can_coerce_numeric_literal_to(expr: &TypedExpr, typ: &Type) -> bool {
	match &expr.expr {
		TypedExprKind::Literal(Literal::Usize(_)) => is_supported_number(typ),
		TypedExprKind::Literal(Literal::Float(_)) => {
			matches!(typ, Type::Concrete(ConcreteType::Float { .. }))
		}
		_ => false,
	}
}

pub(crate) fn coerce_expression(
	expr: &mut TypedExpr,
	expected: TypeId,
	ins: &mut Instantiator,
) -> Result<(), TypeError> {
	if let TypedExprKind::Literal(Literal::Usize(value)) = &expr.expr {
		let expected_type = ins.type_of(expected);
		if is_supported_number(&expected_type) {
			if let Type::Concrete(ConcreteType::Integer { size, signed }) = &expected_type {
				let bits = match size {
					IntegerSize::Size => usize::BITS,
					IntegerSize::Number(bits) => *bits as u32,
				};
				let max = if *signed {
					(1u128 << (bits - 1)) - 1
				} else {
					(1u128 << bits) - 1
				};
				if *value as u128 > max {
					return Err(TypeError::NumericLiteralOutOfRange(expected_type));
				}
			}
			expr.typ = expected;
			return Ok(());
		}
	}
	if let TypedExprKind::Literal(Literal::Float(_)) = &expr.expr {
		let expected_type = ins.type_of(expected);
		if matches!(expected_type, Type::Concrete(ConcreteType::Float { .. })) {
			expr.typ = expected;
			return Ok(());
		}
	}

	if let TypedExprKind::Block(statements, true) = &mut expr.expr {
		if let Some(last) = statements.last_mut() {
			coerce_expression(last, expected, ins)?;
			expr.typ = last.typ;
			return Ok(());
		}
	}

	if is_numeric_literal_expression(expr)
		&& is_supported_number(&ins.type_of(expected))
		&& let TypedExprKind::Arithmetic { left, right, .. } = &mut expr.expr
	{
		coerce_expression(left, expected, ins)?;
		coerce_expression(right, expected, ins)?;
		expr.typ = expected;
		return Ok(());
	}

	ins.coerce(expr.typ, expected)
}

fn is_numeric_literal_expression(expr: &TypedExpr) -> bool {
	match &expr.expr {
		TypedExprKind::Literal(Literal::Usize(_) | Literal::Float(_)) => true,
		TypedExprKind::Arithmetic { left, right, .. } => {
			is_numeric_literal_expression(left) && is_numeric_literal_expression(right)
		}
		_ => false,
	}
}

fn infer_overloaded_arithmetic(
	operator: InfixOp,
	left: TypedExpr,
	right: TypedExpr,
	span: crate::error::Span,
	ins: &mut Instantiator,
	generics: &[TypeId],
) -> Result<TypedExpr, InfoTypeError> {
	let method_name = operator.function().to_string();
	let method =
		ins.instantiate_name(&method_name, &Vec::new(), &span, generics, Some(left.typ))?;
	let (args, ret) = match ins.type_of(method) {
		Type::Concrete(ConcreteType::Function(args, ret, _)) => (args, ret),
		other => {
			return Err(InfoTypeError {
				span,
				error: TypeError::NotAFunction(other),
			});
		}
	};
	if args.len() != 2 {
		return Err(InfoTypeError {
			span,
			error: TypeError::IncorrectArgumentCount {
				expected: args.len(),
				got: 2,
			},
		});
	}

	for (actual, expected) in [left.typ, right.typ].into_iter().zip(args) {
		if let Err(error) = ins.coerce(actual, expected) {
			return Err(InfoTypeError { span, error });
		}
	}

	Ok(TypedExpr {
		typ: ret,
		expr: TypedExprKind::Call(
			Box::new(TypedExpr {
				typ: method,
				expr: TypedExprKind::Name(method),
			}),
			vec![left, right],
		),
	})
}

fn collect_referenced_bindings(expr: &TypedExpr, bindings: &mut HashSet<BindingId>) {
	match &expr.expr {
		TypedExprKind::Local(binding) | TypedExprKind::Is { binding, .. } => {
			bindings.insert(*binding);
		}
		TypedExprKind::Closure(captures) => bindings.extend(captures.iter().copied()),
		TypedExprKind::Index(left, right) => {
			collect_referenced_bindings(left, bindings);
			collect_referenced_bindings(right, bindings);
		}
		TypedExprKind::Arithmetic { left, right, .. } => {
			collect_referenced_bindings(left, bindings);
			collect_referenced_bindings(right, bindings);
		}
		TypedExprKind::Array(elements) => {
			for element in elements {
				match element {
					ArrayElement::Value(value) | ArrayElement::Spread(value) => {
						collect_referenced_bindings(value, bindings)
					}
				}
			}
		}
		TypedExprKind::Call(callee, args) => {
			collect_referenced_bindings(callee, bindings);
			for arg in args {
				collect_referenced_bindings(arg, bindings);
			}
		}

		TypedExprKind::Return(value) => {
			if let Some(value) = value {
				collect_referenced_bindings(value, bindings);
			}
		}
		TypedExprKind::Block(statements, _) => {
			for statement in statements {
				collect_referenced_bindings(statement, bindings);
			}
		}
		TypedExprKind::Let(_, value) => collect_referenced_bindings(value, bindings),
		TypedExprKind::If { cond, then, els } => {
			collect_referenced_bindings(cond, bindings);
			collect_referenced_bindings(then, bindings);
			if let Some(els) = els {
				collect_referenced_bindings(els, bindings);
			}
		}
		TypedExprKind::InitializeStruct(_, fields) => {
			for field in fields.values() {
				collect_referenced_bindings(field, bindings);
			}
		}
		TypedExprKind::Access(value, _) => collect_referenced_bindings(value, bindings),
		TypedExprKind::Guard { dependency, body } => {
			collect_referenced_bindings(dependency, bindings);
			collect_referenced_bindings(body, bindings);
		}
		TypedExprKind::Name(_) | TypedExprKind::Literal(_) => {}
	}
}
