use std::collections::HashMap;
use std::fmt::Debug;

use crate::error::Span;
use crate::parser::typ::{InfoTypeExpr, parse_type};
use crate::parser::utility::read_punctuated;
use crate::tokeniser::Literal;
use crate::tokeniser::{InfoToken, Keyword, Token};
use crate::typ::TypeExpr;

#[derive(PartialEq, Debug, Clone, Copy)]
pub enum InfixOp {
	Plus,
	Minus,
	Multiply,
	Divide,
	Equal,
}

impl InfixOp {
	pub fn function(&self) -> &'static str {
		match self {
			Self::Plus => "plus",
			Self::Minus => "minus",
			Self::Multiply => "multiply",
			Self::Divide => "divide",
			Self::Equal => "equal",
		}
	}
}

#[derive(Debug, Clone)]
pub enum InfoExprKind {
	Index(Box<InfoExpr>, Box<InfoExpr>),
	Arithmetic(InfixOp, Box<InfoExpr>, Box<InfoExpr>),
	Array(Vec<ArrayElement<InfoExpr>>),
	Name(InfoTypeExpr),
	Literal(Literal),
	Call(Box<InfoExpr>, Vec<InfoExpr>),
	Return(Option<Box<InfoExpr>>),
	Block(Vec<InfoExpr>, bool),
	Let(String, Option<InfoTypeExpr>, Box<InfoExpr>),
	If {
		cond: Box<InfoExpr>,
		then: Box<InfoExpr>,
		els: Option<Box<InfoExpr>>,
	},
	InitializeStruct(InfoTypeExpr, HashMap<String, InfoExpr>),
	Access(Box<InfoExpr>, String),
	Guard {
		dependency: Box<InfoExpr>,
		body: Box<InfoExpr>,
	},
	Is {
		name: String,
		typ: InfoTypeExpr,
	},
	MethodAccess(Box<InfoExpr>, String, Vec<Option<InfoTypeExpr>>),
	Function(
		Vec<(String, Option<InfoTypeExpr>)>,
		Option<InfoTypeExpr>,
		Box<InfoExpr>,
	),
}

#[derive(Debug, Clone)]
pub enum ArrayElement<T> {
	Value(T),
	Spread(T),
}

#[derive(Debug, Clone)]
pub struct InfoExpr {
	pub idx: Span,
	pub expr: InfoExprKind,
}

pub struct InfoParseError {
	pub span: Span,
	pub error: ParseError,
}

#[derive(Debug)]
pub enum ParseError {
	ExpectedName,
	ExpectedExpression(Vec<InfoToken>),
	ExpectedString(InfoToken),
	ExpectedTopLevel,
	ExpectedFunctionSignature(InfoToken),
	ExpectedSemicolon(InfoToken),
	ExpectedAssign,
	DuplicateName,
	TypeUndefined(Vec<InfoToken>),
	UnclosedAngleBrackets,
}

pub fn parse_expression(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<InfoExpr, InfoParseError> {
	if let Some(expr) = try_parse_parens(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_fn(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_block(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_let(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_return(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_if(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_guard(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_infix_op(tokens, generics, &[InfixOp::Equal])? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_infix_op(tokens, generics, &[InfixOp::Plus, InfixOp::Minus])? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_infix_op(tokens, generics, &[InfixOp::Multiply, InfixOp::Divide])?
	{
		return Ok(expr);
	}

	if let Some(expr) = try_parse_array(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_index(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_call(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_dot(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_method_access(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_is(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_struct(tokens, generics)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_literal(tokens)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_boolean(tokens)? {
		return Ok(expr);
	}

	if let Some(expr) = try_parse_name(tokens, generics)? {
		return Ok(expr);
	}

	todo!("expected expression error span should be passed to parse_expression")
}

fn try_parse_fn(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	let mut i = 0;
	if tokens[i].token != Token::Keyword(Keyword::Fn) {
		return Ok(None);
	}
	i += 1;

	let args_parens = if let Token::Parens(contents) = &tokens[i].token {
		contents
	} else {
		todo!("Error: no parens after fn keyword in expression")
	};

	let mut args = Vec::new();

	for arg in read_punctuated(&args_parens, Token::Comma)? {
		match arg.as_slice() {
			[
				InfoToken {
					span: _,
					token: Token::Name(name),
				},
			] => {
				args.push((name.clone(), None));
			}

			[
				InfoToken {
					token: Token::Name(name),
					span: _,
				},
				InfoToken {
					token: Token::Colon,
					span: _,
				},
				typ @ ..,
			] => {
				args.push((name.clone(), Some(parse_type(typ, generics)?)));
			}

			_ => todo!("Error: no name in argument list"),
		}
	}

	i += 1;

	let return_type = if let Token::Colon = tokens[i].token {
		i += 1;
		let return_type_start = i;
		while !matches!(tokens[i].token, Token::Arrow | Token::Braces(_)) {
			i += 1;
		}
		let return_type_end = i;
		Some(&tokens[return_type_start..return_type_end])
	} else {
		None
	};

	let return_type = if let Some(result) = return_type.map(|tokens| parse_type(tokens, generics)) {
		Some(result?)
	} else {
		None
	};

	let body = match &tokens[i].token {
		Token::Braces(_) => &tokens[i..i + 1],
		Token::Arrow => &tokens[i + 1..],
		_ => unreachable!(),
	};

	let body = parse_expression(body, generics)?;

	return Ok(Some(InfoExpr {
		idx: tokens[0].span.clone(),
		expr: InfoExprKind::Function(args, return_type, Box::new(body)),
	}));
}

fn try_parse_method_access(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	let (index, _) = if let Some(a) = tokens
		.iter()
		.enumerate()
		.find(|(_, tk)| tk.token == Token::Colon)
	{
		a
	} else {
		return Ok(None);
	};

	let left = parse_expression(&tokens[0..index], generics)?;
	let (name, params) = if let Some(InfoExpr {
		idx: _,
		expr:
			InfoExprKind::Name(InfoTypeExpr {
				expr: TypeExpr::Name(name, params),
				idx: _,
			}),
	}) = try_parse_name(&tokens[index + 1..], generics)?
	{
		(name, params)
	} else {
		return Err(InfoParseError {
			span: tokens[index].span.clone(),
			error: ParseError::ExpectedName,
		});
	};

	return Ok(Some(InfoExpr {
		idx: left.idx.clone(),
		expr: InfoExprKind::MethodAccess(Box::new(left), name, params),
	}));
}

fn try_parse_infix_op(
	tokens: &[InfoToken],
	generics: &[String],
	ops: &[InfixOp],
) -> Result<Option<InfoExpr>, InfoParseError> {
	let Some((op_index, op)) = tokens
		.iter()
		.enumerate()
		.rfind(|(_, token)| ops.iter().any(|op| token.token == Token::InfixOp(*op)))
	else {
		return Ok(None);
	};
	let Token::InfixOp(op) = op.token else {
		unreachable!()
	};

	let left = parse_expression(&tokens[0..op_index], generics)?;
	let right = parse_expression(&tokens[op_index + 1..], generics)?;

	Ok(Some(InfoExpr {
		idx: tokens[op_index].span.clone(),
		expr: InfoExprKind::Arithmetic(op, Box::new(left), Box::new(right)),
	}))
}

fn try_parse_let(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let Some(InfoToken {
		token: Token::Keyword(Keyword::Let),
		span: let_idx,
	}) = tokens.get(0)
	{
		if let Some(InfoToken {
			token: Token::Name(name),
			span: _,
		}) = tokens.get(1)
		{
			let (annotation, assignment_idx) = match tokens.get(2).map(|token| &token.token) {
				Some(Token::Assignment) => (None, 2),
				Some(Token::Colon) => {
					let Some(assignment_idx) = tokens[3..]
						.iter()
						.position(|token| token.token == Token::Assignment)
						.map(|idx| idx + 3)
					else {
						return Err(InfoParseError {
							span: let_idx.clone(),
							error: ParseError::ExpectedAssign,
						});
					};
					(
						Some(parse_type(&tokens[3..assignment_idx], generics)?),
						assignment_idx,
					)
				}
				_ => {
					return Err(InfoParseError {
						span: let_idx.clone(),
						error: ParseError::ExpectedAssign,
					});
				}
			};
			return Ok(Some(InfoExpr {
				expr: InfoExprKind::Let(
					name.clone(),
					annotation,
					Box::new(parse_expression(&tokens[assignment_idx + 1..], generics)?),
				),
				idx: let_idx.clone(),
			}));
		} else {
			return Err(InfoParseError {
				span: let_idx.clone(),
				error: ParseError::ExpectedName,
			});
		}
	}
	Ok(None)
}

fn try_parse_array(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	let [
		InfoToken {
			token: Token::Index(contents),
			span,
		},
	] = tokens
	else {
		return Ok(None);
	};

	let mut elements = Vec::new();
	for element_tokens in read_punctuated(contents, Token::Comma)? {
		let element = if matches!(
			element_tokens.as_slice(),
			[
				InfoToken {
					token: Token::Dot,
					..
				},
				InfoToken {
					token: Token::Dot,
					..
				},
				InfoToken {
					token: Token::Dot,
					..
				},
				..
			]
		) {
			ArrayElement::Spread(parse_expression(&element_tokens[3..], generics)?)
		} else {
			ArrayElement::Value(parse_expression(&element_tokens, generics)?)
		};
		elements.push(element);
	}

	Ok(Some(InfoExpr {
		expr: InfoExprKind::Array(elements),
		idx: span.clone(),
	}))
}

fn try_parse_guard(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		InfoToken {
			token: Token::Keyword(Keyword::Guard),
			span: guard_idx,
		},
		InfoToken {
			token: Token::Parens(dependency),
			span: _,
		},
		rest @ ..,
	] = tokens
	{
		return Ok(Some(InfoExpr {
			idx: guard_idx.clone(),
			expr: InfoExprKind::Guard {
				dependency: Box::new(parse_expression(dependency, generics)?),
				body: Box::new(parse_expression(rest, generics)?),
			},
		}));
	}
	Ok(None)
}

fn try_parse_is(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		InfoToken {
			token: Token::Name(name),
			span: _,
		},
		InfoToken {
			token: Token::Keyword(Keyword::Is),
			span: is_idx,
		},
		type_expr @ ..,
	] = tokens
	{
		return Ok(Some(InfoExpr {
			idx: is_idx.clone(),
			expr: InfoExprKind::Is {
				name: name.clone(),
				typ: parse_type(type_expr, generics)?,
			},
		}));
	}
	Ok(None)
}

fn try_parse_if(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		InfoToken {
			token: Token::Keyword(Keyword::If),
			span: if_idx,
		},
		condition @ ..,
		then_block @ InfoToken {
			token: Token::Braces(_),
			span: _,
		},
		InfoToken {
			token: Token::Keyword(Keyword::Else),
			span: _,
		},
		else_block @ InfoToken {
			token: Token::Braces(_),
			span: _,
		},
	] = tokens
	{
		return Ok(Some(InfoExpr {
			expr: InfoExprKind::If {
				cond: Box::new(parse_expression(condition, generics)?),
				then: Box::new(parse_expression(&[then_block.clone()], generics)?),
				els: Some(Box::new(parse_expression(&[else_block.clone()], generics)?)),
			},
			idx: if_idx.clone(),
		}));
	}
	Ok(None)
}

fn try_parse_struct(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		type_tokens @ ..,
		InfoToken {
			token: Token::Braces(contents),
			span: _brace_idx,
		},
	] = tokens
	{
		let mut fields = HashMap::new();
		for name_colon_value in read_punctuated(contents, Token::Comma)? {
			let (name, value) = match &name_colon_value[..] {
				[
					InfoToken {
						token: Token::Name(name),
						span: _name_idx,
					},
					InfoToken {
						token: Token::Colon,
						span: _colon_idx,
					},
					value @ ..,
				] => (name, value),
				[
					InfoToken {
						token: Token::Name(name),
						span: _name_idx,
					},
				] => (name, &name_colon_value[..]),
				_ => continue,
			};
			let value = parse_expression(value, generics)?;
			fields.insert(name.clone(), value);
		}

		let type_expr = parse_type(type_tokens, &generics)?;

		Ok(Some(InfoExpr {
			expr: InfoExprKind::InitializeStruct(type_expr, fields),
			idx: type_tokens[0].span.clone(),
		}))
	} else {
		Ok(None)
	}
}

fn try_parse_return(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		InfoToken {
			token: Token::Keyword(Keyword::Return),
			span: idx,
		},
		return_tokens @ ..,
	] = tokens
	{
		return Ok(Some(InfoExpr {
			expr: InfoExprKind::Return({
				if return_tokens.is_empty() {
					None
				} else {
					Some(Box::new(parse_expression(return_tokens, generics)?))
				}
			}),
			idx: idx.clone(),
		}));
	}
	Ok(None)
}

fn try_parse_index(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		left @ ..,
		InfoToken {
			span: idx,
			token: Token::Index(index),
		},
	] = tokens
	{
		return Ok(Some(InfoExpr {
			expr: InfoExprKind::Index(
				Box::new(parse_expression(left, generics)?),
				Box::new(parse_expression(index, generics)?),
			),
			idx: idx.clone(),
		}));
	}
	Ok(None)
}

fn try_parse_parens(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		InfoToken {
			token: Token::Parens(contents),
			span: _,
		},
	] = tokens
	{
		return Ok(Some(parse_expression(contents, generics)?));
	}
	Ok(None)
}

fn try_parse_dot(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		left @ ..,
		InfoToken {
			token: Token::Dot,
			span: idx,
		},
		InfoToken {
			token: Token::Name(name),
			span: _name_idx,
		},
	] = tokens
	{
		return Ok(Some(InfoExpr {
			expr: InfoExprKind::Access(Box::new(parse_expression(left, generics)?), name.clone()),
			idx: idx.clone(),
		}));
	}

	Ok(None)
}

fn try_parse_call(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		left @ ..,
		InfoToken {
			token: Token::Parens(contents),
			span: idx,
		},
	] = tokens
	{
		return Ok(Some(InfoExpr {
			expr: InfoExprKind::Call(Box::new(parse_expression(left, generics)?), {
				let mut out = Vec::new();
				for tokens in read_punctuated(contents, Token::Comma)? {
					out.push(parse_expression(&tokens, generics)?);
				}
				out
			}),
			idx: idx.clone(),
		}));
	}
	Ok(None)
}

fn try_parse_block(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		InfoToken {
			token: Token::Braces(contents),
			span: idx,
		},
	] = tokens
	{
		let mut out = Vec::new();
		let returns = if let Some(token) = contents.last() {
			if let Token::Semicolon = token.token {
				false
			} else {
				true
			}
		} else {
			false
		};

		if !contents.is_empty() {
			for tokens in read_punctuated(contents, Token::Semicolon)? {
				out.push(parse_expression(&tokens, generics)?);
			}
		}
		return Ok(Some(InfoExpr {
			expr: InfoExprKind::Block(out, returns),
			idx: idx.clone(),
		}));
	}
	Ok(None)
}

fn try_parse_name(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoExpr>, InfoParseError> {
	Ok(Some(InfoExpr {
		idx: tokens[0].span.clone(),
		expr: InfoExprKind::Name(parse_type(tokens, generics)?),
	}))
}

fn try_parse_literal(tokens: &[InfoToken]) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		InfoToken {
			token: Token::Literal(value),
			span: idx,
		},
	] = tokens
	{
		return Ok(Some(InfoExpr {
			expr: InfoExprKind::Literal(value.clone()),
			idx: idx.clone(),
		}));
	}
	Ok(None)
}

fn try_parse_boolean(tokens: &[InfoToken]) -> Result<Option<InfoExpr>, InfoParseError> {
	if let [
		InfoToken {
			token: Token::Keyword(Keyword::Bool(value)),
			span: idx,
		},
	] = tokens
	{
		return Ok(Some(InfoExpr {
			expr: InfoExprKind::Literal(Literal::Bool(*value)),
			idx: idx.clone(),
		}));
	}
	Ok(None)
}
