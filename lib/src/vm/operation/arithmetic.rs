use crate::{
	ir::{ArithmeticOperator, Operation, Statement},
	typ::type_id,
	value::Value,
};

pub fn arithmetic(
	operator: ArithmeticOperator,
	left_index: usize,
	right_index: usize,
	store: Option<usize>,
	out: &mut Vec<Statement>,
	vars: &mut std::collections::HashMap<usize, Option<Value>>,
) {
	let left = vars
		.get(&left_index)
		.expect("Undefined variable in left of arithmetic");
	let right = vars
		.get(&right_index)
		.expect("Undefined variable in right of arithmetic");

	match (left, right) {
		(Some(left), Some(right)) => {
			let value = calculate(operator, left, right);
			if let Some(store) = store {
				vars.insert(store, Some(value));
			}
		}
		_ => {
			if let Some(store) = store {
				vars.insert(store, None);
			}
			out.push(Statement {
				store,
				operation: Operation::Arithmetic {
					operator,
					left: left_index,
					right: right_index,
				},
			});
		}
	}
}

fn calculate(operator: ArithmeticOperator, left: &Value, right: &Value) -> Value {
	if left.typ != right.typ {
		panic!("Operation operands have different types");
	}
	if operator == ArithmeticOperator::Equal {
		return Value::new(left == right, type_id::bool);
	}
	let typ = left.typ;

	macro_rules! calculate_as {
		($typ:ty) => {
			if let (Some(left), Some(right)) = (
				left.data.as_any().downcast_ref::<$typ>(),
				right.data.as_any().downcast_ref::<$typ>(),
			) {
				let value = match operator {
					ArithmeticOperator::Add => *left + *right,
					ArithmeticOperator::Subtract => *left - *right,
					ArithmeticOperator::Multiply => *left * *right,
					ArithmeticOperator::Divide => *left / *right,
					ArithmeticOperator::Equal => unreachable!("equality is handled above"),
				};
				return Value::new(value, typ);
			}
		};
	}

	calculate_as!(i8);
	calculate_as!(i16);
	calculate_as!(i32);
	calculate_as!(i64);
	calculate_as!(isize);
	calculate_as!(u8);
	calculate_as!(u16);
	calculate_as!(u32);
	calculate_as!(u64);
	calculate_as!(usize);
	calculate_as!(crate::value::primitive::F16);
	calculate_as!(f32);
	calculate_as!(f64);

	panic!("Arithmetic operation received a non-numeric runtime value");
}
