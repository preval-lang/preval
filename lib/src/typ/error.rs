use crate::{error::Span, typ::Type};

#[derive(Debug, Clone, PartialEq)]
pub enum TypeError {
	UnknownVariable(String),
	UnknownField(String),
	UnknownType(String),
	PrivateMember(String),
	IncompatibleTypes { expected: Type, got: Type },
	NotAStruct(Type),
	NotAnArray(Type),
	NotAFunction(Type),
	NotANumber(Type),
	NumericLiteralOutOfRange(Type),
	IncorrectArgumentCount { expected: usize, got: usize },
	IncorrectFieldCount { expected: usize, got: usize },
	DuplicateName(String),
	NotAParent,
}

#[derive(Debug, Clone)]
pub struct InfoTypeError {
	pub span: Span,
	pub error: TypeError,
}
