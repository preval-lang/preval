use serde::{Deserialize, Serialize};

use crate::{
	parser::expression::{InfoParseError, ParseError},
	typ::{InfoTypeError, TypeError},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Span {
	pub file: String,
	pub index: usize,
}

#[derive(Debug)]
pub struct InfoError {
	pub span: Span,
	pub data: Error,
}

#[derive(Debug)]
pub enum Error {
	ParseError(ParseError),
	TypeError(TypeError),
}

impl From<InfoParseError> for InfoError {
	fn from(value: InfoParseError) -> Self {
		Self {
			data: Error::ParseError(value.error),
			span: value.span,
		}
	}
}

impl From<InfoTypeError> for InfoError {
	fn from(value: InfoTypeError) -> Self {
		Self {
			data: Error::TypeError(value.error),
			span: value.span,
		}
	}
}
