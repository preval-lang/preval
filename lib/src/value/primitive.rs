use std::ops::{Add, Div, Mul, Sub};

use serde::{Deserialize, Serialize};

use crate::value::{PrevalValue, Value, runtime_type::TypeDeserializer};

impl PrevalValue for String {
	fn vindex(&mut self, _value: &Value) -> Option<Value> {
		// match value.data.as_any().downcast_ref::<usize>() {
		//     Some(other) => Value::new(self.chars().nth(*other).unwrap().to_string()),
		//     None => panic!("Index string with non-usize"),
		// }
		todo!("Pass around type context to enable creation of values from rust")
	}

	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::String
	}
}

impl PrevalValue for usize {
	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::USize
	}
}

macro_rules! impl_numeric_value {
	($($typ:ty => $deserializer:ident),* $(,)?) => {
		$(
			impl PrevalValue for $typ {
				fn get_type(&self) -> TypeDeserializer {
					TypeDeserializer::$deserializer
				}
			}
		)*
	};
}

impl_numeric_value! {
	i8 => I8,
	i16 => I16,
	i32 => I32,
	i64 => I64,
	isize => ISize,
	u8 => U8,
	u16 => U16,
	u32 => U32,
	u64 => U64,
	f32 => F32,
	f64 => F64,
}

#[derive(PartialEq, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct F16(f32);

impl F16 {
	pub fn from_f32(value: f32) -> Self {
		Self(f16_to_f32(f32_to_f16(value)))
	}

	pub fn to_f32(self) -> f32 {
		self.0
	}
}

impl Add for F16 {
	type Output = Self;

	fn add(self, rhs: Self) -> Self::Output {
		Self::from_f32(self.to_f32() + rhs.to_f32())
	}
}

impl Sub for F16 {
	type Output = Self;

	fn sub(self, rhs: Self) -> Self::Output {
		Self::from_f32(self.to_f32() - rhs.to_f32())
	}
}

impl Mul for F16 {
	type Output = Self;

	fn mul(self, rhs: Self) -> Self::Output {
		Self::from_f32(self.to_f32() * rhs.to_f32())
	}
}

impl Div for F16 {
	type Output = Self;

	fn div(self, rhs: Self) -> Self::Output {
		Self::from_f32(self.to_f32() / rhs.to_f32())
	}
}

impl PrevalValue for F16 {
	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::F16
	}
}

fn f32_to_f16(value: f32) -> u16 {
	let bits = value.to_bits();
	let sign = ((bits >> 16) & 0x8000) as u16;
	let exponent = ((bits >> 23) & 0xff) as i32;
	let fraction = bits & 0x7fffff;

	if exponent == 0xff {
		return sign | 0x7c00 | if fraction == 0 { 0 } else { 0x0200 };
	}

	let half_exponent = exponent - 127 + 15;
	if half_exponent >= 31 {
		return sign | 0x7c00;
	}

	if half_exponent <= 0 {
		if half_exponent < -10 {
			return sign;
		}
		let mantissa = fraction | 0x800000;
		let shift = (14 - half_exponent) as u32;
		let truncated = mantissa >> shift;
		let remainder = mantissa & ((1 << shift) - 1);
		let halfway = 1 << (shift - 1);
		let rounded = truncated
			+ u32::from(remainder > halfway || (remainder == halfway && truncated & 1 != 0));
		return sign | rounded as u16;
	}

	let truncated = fraction >> 13;
	let remainder = fraction & 0x1fff;
	let rounded =
		truncated + u32::from(remainder > 0x1000 || (remainder == 0x1000 && truncated & 1 != 0));
	if rounded == 0x400 {
		let next_exponent = half_exponent + 1;
		return if next_exponent >= 31 {
			sign | 0x7c00
		} else {
			sign | ((next_exponent as u16) << 10)
		};
	}
	sign | ((half_exponent as u16) << 10) | rounded as u16
}

fn f16_to_f32(value: u16) -> f32 {
	let sign = ((value & 0x8000) as u32) << 16;
	let exponent = (value >> 10) & 0x1f;
	let fraction = (value & 0x03ff) as u32;
	let bits = match exponent {
		0 if fraction == 0 => sign,
		0 => {
			let mut fraction = fraction;
			let mut exponent = -14i32;
			while fraction & 0x400 == 0 {
				fraction <<= 1;
				exponent -= 1;
			}
			fraction &= 0x3ff;
			sign | (((exponent + 127) as u32) << 23) | (fraction << 13)
		}
		0x1f => sign | 0x7f800000 | (fraction << 13),
		_ => sign | ((exponent as u32 + 112) << 23) | (fraction << 13),
	};
	f32::from_bits(bits)
}

impl PrevalValue for bool {
	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::Bool
	}
}

#[derive(PartialEq, Debug, Clone, Serialize, Deserialize)]
pub struct IO;
impl PrevalValue for IO {
	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::IO
	}

	fn vshould_poison(&self) -> bool {
		true
	}
}

#[derive(PartialEq, Debug, Clone, Serialize, Deserialize)]
pub struct EmptyTuple;
impl PrevalValue for EmptyTuple {
	fn get_type(&self) -> TypeDeserializer {
		TypeDeserializer::Tuple(Vec::new())
	}
}
