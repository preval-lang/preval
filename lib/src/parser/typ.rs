use crate::{
	error::Span,
	parser::{
		expression::{InfoParseError, ParseError},
		utility::read_punctuated,
	},
	tokeniser::{InfoToken, Keyword, Token},
	typ::TypeExpr,
};

#[derive(Debug, Clone)]
pub struct InfoTypeExpr {
	pub expr: TypeExpr,
	pub idx: Span,
}

pub fn parse_type(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<InfoTypeExpr, InfoParseError> {
	let expr = if let Some(expr) = try_parse_function_type(tokens, generics)? {
		expr
	} else if let Some(expr) = try_parse_union(tokens, generics)? {
		expr
	} else if let Some(expr) = try_parse_subtype(tokens, generics)? {
		expr
	} else if let Some(expr) = try_parse_array_type(tokens, generics)? {
		expr
	} else if let Some(expr) = try_parse_generics(tokens, generics)? {
		expr
	} else if let Some(expr) = try_parse_name(tokens, generics)? {
		expr
	} else {
		return Err(InfoParseError {
			span: tokens[0].span.clone(),
			error: ParseError::ExpectedExpression(tokens.to_vec()),
		});
	};

	Ok(expr)
}

fn try_parse_function_type(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoTypeExpr>, InfoParseError> {
	let [
		InfoToken {
			token: Token::Keyword(Keyword::Fn),
			span,
		},
		InfoToken {
			token: Token::Parens(arguments),
			span: _,
		},
		rest @ ..,
	] = tokens
	else {
		return Ok(None);
	};

	let args = read_punctuated(arguments, Token::Comma)?
		.iter()
		.map(|argument| parse_type(argument, generics))
		.collect::<Result<Vec<_>, _>>()?;
	let return_type = match rest {
		[] => InfoTypeExpr {
			expr: TypeExpr::Tuple(Vec::new()),
			idx: span.clone(),
		},
		[
			InfoToken {
				token: Token::Colon,
				span: _,
			},
			return_type @ ..,
		] if !return_type.is_empty() => parse_type(return_type, generics)?,
		[
			InfoToken {
				token: Token::Colon,
				span: colon_span,
			},
			..,
		] => {
			return Err(InfoParseError {
				span: colon_span.clone(),
				error: ParseError::ExpectedExpression(Vec::new()),
			});
		}
		_ => {
			return Err(InfoParseError {
				span: rest[0].span.clone(),
				error: ParseError::ExpectedExpression(rest.to_vec()),
			});
		}
	};

	Ok(Some(InfoTypeExpr {
		expr: TypeExpr::FunctionType(args, Box::new(return_type)),
		idx: span.clone(),
	}))
}

fn try_parse_array_type(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoTypeExpr>, InfoParseError> {
	let Some(InfoToken {
		token: Token::Index(contents),
		span,
	}) = tokens.last()
	else {
		return Ok(None);
	};
	if !contents.is_empty() || tokens.len() == 1 {
		return Ok(None);
	}

	let element = parse_type(&tokens[..tokens.len() - 1], generics)?;
	Ok(Some(InfoTypeExpr {
		expr: TypeExpr::Array(Box::new(element)),
		idx: span.clone(),
	}))
}

fn try_parse_name(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoTypeExpr>, InfoParseError> {
	let (name, span) = if let Some(InfoToken {
		token: Token::Name(name),
		span,
	}) = tokens.get(0)
	{
		(name, span)
	} else {
		return Ok(None);
	};
	if let Some(generic) = generics
		.iter()
		.enumerate()
		.find_map(|i| if i.1 == name { Some(i.0) } else { None })
	{
		return Ok(Some(InfoTypeExpr {
			expr: TypeExpr::Parameter(generic),
			idx: span.clone(),
		}));
	} else {
		return Ok(Some(InfoTypeExpr {
			expr: TypeExpr::Name(name.clone(), Vec::new()),
			idx: span.clone(),
		}));
	}
}

fn try_parse_generics(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoTypeExpr>, InfoParseError> {
	let open_idx = if let Some(open_idx) = tokens.iter().position(|t| t.token == Token::LessThan) {
		open_idx
	} else {
		return Ok(None);
	};

	let mut inside = 0;
	let mut i = open_idx;
	loop {
		if let Token::LessThan = tokens[i].token {
			inside += 1;
		} else if let Token::GreaterThan = tokens[i].token {
			inside -= 1;
			if inside == 0 {
				break;
			}
			if inside < 0 {
				return Err(InfoParseError {
					span: tokens[i].span.clone(),
					error: ParseError::UnclosedAngleBrackets,
				});
			}
		}
		i += 1;
	}

	let contents = &tokens[open_idx + 1..i];

	let generics_tokens = read_punctuated(contents, Token::Comma)?;

	let mut param_exprs = Vec::new();

	let name = match parse_type(&tokens[..open_idx], generics)? {
		InfoTypeExpr {
			expr: TypeExpr::Name(name, _),
			idx: _,
		} => name,
		_ => {
			return Err(InfoParseError {
				span: tokens[0].span.clone(),
				error: ParseError::ExpectedName,
			});
		}
	};

	for generic_param_tokens in generics_tokens {
		if generic_param_tokens.len() == 1 {
			if let Token::Name(n) = &generic_param_tokens[0].token {
				if n == "_" {
					param_exprs.push(None);
					continue;
				}
			}
		}
		param_exprs.push(Some(parse_type(&generic_param_tokens, generics)?));
	}

	Ok(Some(InfoTypeExpr {
		expr: TypeExpr::Name(name, param_exprs),
		idx: tokens[open_idx].span.clone(),
	}))
}

fn try_parse_subtype(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoTypeExpr>, InfoParseError> {
	let (left, right, span) = if let Some((
		idx,
		InfoToken {
			token: Token::DoubleColon,
			span,
		},
	)) = tokens
		.iter()
		.enumerate()
		.rfind(|t| t.1.token == Token::DoubleColon)
	{
		(&tokens[0..idx], &tokens[idx + 1..], span)
	} else {
		return Ok(None);
	};

	if left.len() == 0 {
		panic!(":: with no preceding type {tokens:?}");
	}

	let left = parse_type(left, generics)?;
	let right = parse_type(right, generics)?;

	let (right_name, right_generics) = if let InfoTypeExpr {
		expr: TypeExpr::Name(name, generics),
		idx: _,
	} = right
	{
		(name, generics)
	} else {
		return Err(InfoParseError {
			span: right.idx,
			error: ParseError::ExpectedName,
		});
	};

	Ok(Some(InfoTypeExpr {
		expr: TypeExpr::Subtype(Some(Box::new(left)), right_name, right_generics),
		idx: span.clone(),
	}))
}

fn try_parse_union(
	tokens: &[InfoToken],
	generics: &[String],
) -> Result<Option<InfoTypeExpr>, InfoParseError> {
	let union_idx = if let Some(union_idx) = tokens.iter().position(|t| t.token == Token::Union) {
		union_idx
	} else {
		return Ok(None);
	};
	let left = &tokens[..union_idx];
	let right = &tokens[union_idx + 1..];

	let left_expr = parse_type(left, generics)?;
	let right_expr = parse_type(right, generics)?;

	Ok(Some(InfoTypeExpr {
		expr: TypeExpr::Union(Box::new(left_expr), Box::new(right_expr)),
		idx: tokens[union_idx].span.clone(),
	}))
}

#[cfg(test)]
mod tests {
	use std::borrow::Cow;

	use super::parse_type;
	use crate::{tokeniser::tokenise, typ::TypeExpr};

	#[test]
	fn parses_function_type_arguments_and_return_type() {
		let tokens = tokenise(
			"fn(usize, T): String",
			0,
			Cow::Borrowed("function-type-test"),
		)
		.unwrap();
		let generics = vec!["T".to_string()];
		let parsed = match parse_type(&tokens, &generics) {
			Ok(parsed) => parsed,
			Err(_) => panic!("function type should parse"),
		};
		let TypeExpr::FunctionType(arguments, return_type) = parsed.expr else {
			panic!("expected function type");
		};

		assert_eq!(arguments.len(), 2);
		assert!(matches!(
			arguments[0].expr,
			TypeExpr::Name(ref name, _) if name == "usize"
		));
		assert!(matches!(arguments[1].expr, TypeExpr::Parameter(0)));
		assert!(matches!(
			return_type.expr,
			TypeExpr::Name(ref name, _) if name == "String"
		));
	}

	#[test]
	fn function_type_without_return_type_returns_empty_tuple() {
		let tokens = tokenise("fn()", 0, Cow::Borrowed("function-type-test")).unwrap();
		let parsed = match parse_type(&tokens, &[]) {
			Ok(parsed) => parsed,
			Err(_) => panic!("function type should parse"),
		};
		let TypeExpr::FunctionType(arguments, return_type) = parsed.expr else {
			panic!("expected function type");
		};

		assert!(arguments.is_empty());
		assert!(matches!(return_type.expr, TypeExpr::Tuple(ref values) if values.is_empty()));
	}
}
