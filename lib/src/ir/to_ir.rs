use std::collections::HashMap;

use crate::{
	ir::{
		Block, Operation, Statement, access::access, array::array, closure::closure, guard::guard,
		initialize_struct::initialize_struct, is::is, local::local,
	},
	passes::type_check_expr::{BindingId, TypedExpr, TypedExprKind},
	typ::{Instantiator, TypeId},
};

use crate::ir::{
	block::compile_block, call::call, conditional::conditional, global::global, index::index,
	literal::literal, returns::returns, variable_declaration::variable_declaration,
};

pub struct IRContext<'a> {
	pub generics: &'a [TypeId],
	pub ins: &'a mut Instantiator,
	pub blocks: &'a mut Vec<Block>,
	pub locals: &'a mut HashMap<BindingId, usize>,
	pub next_var: &'a mut usize,
}

impl<'a> IRContext<'a> {
	pub fn var(&mut self) -> usize {
		*self.next_var += 1;
		*self.next_var
	}
}

pub fn to_ir(
	block: &mut usize,
	expr: TypedExpr,
	store: Option<usize>,
	tail: bool,
	context: &mut IRContext<'_>,
) {
	let typ = expr.typ;
	match expr.expr {
		TypedExprKind::Literal(lit) => literal(lit, typ, context.blocks, block, store, context.ins),
		TypedExprKind::Access(left, right) => access(left, right, block, store, context),
		TypedExprKind::Let(binding, value_expr) => {
			variable_declaration(binding, value_expr, block, store, context)
		}
		TypedExprKind::Block(statements, returns) => {
			compile_block(statements, returns, block, store, tail, context)
		}
		TypedExprKind::InitializeStruct(name, fields) => {
			initialize_struct(name, fields, block, store, context)
		}
		TypedExprKind::Array(elements) => {
			array(expr.typ, elements, block, store, context);
		}
		TypedExprKind::Return(value_expr) => returns(value_expr, block, context),
		TypedExprKind::Call(callee, args) => call(callee, args, block, store, tail, context),
		TypedExprKind::Name(name) => global(name, block, store, context),
		TypedExprKind::Closure(captures) => closure(expr.typ, captures, block, store, context),
		TypedExprKind::If { cond, then, els } => {
			conditional(cond, then, els, block, store, tail, context)
		}
		TypedExprKind::Guard { dependency, body } => {
			guard(dependency, body, block, store, tail, context)
		}
		TypedExprKind::Index(left, right) => index(left, right, block, store, context),
		TypedExprKind::Arithmetic {
			operator,
			left,
			right,
		} => {
			let left_var = context.var();
			to_ir(block, *left, Some(left_var), false, context);
			let right_var = context.var();
			to_ir(block, *right, Some(right_var), false, context);
			context.blocks[*block].statements.push(Statement {
				store,
				operation: Operation::Arithmetic {
					operator,
					left: left_var,
					right: right_var,
				},
			});
		}
		TypedExprKind::Is { binding, typ } => is(binding, typ, block, store, context),
		TypedExprKind::Local(binding) => local(binding, block, store, context),
	}
}
