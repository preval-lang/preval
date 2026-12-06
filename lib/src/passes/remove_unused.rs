use std::collections::{HashMap, HashSet};

use crate::{
	ir::{ArrayElement, Block, Callable, Operation, Partial, Statement, Terminal},
	value::{Value, array::Array, structure::Struct},
	vm::RunResult,
};

#[derive(Clone, Debug)]
pub enum Usage {
	Value,
	Fields(HashMap<String, Usage>),
	Elements(Vec<Option<Usage>>),
}

pub fn remove_unused(
	blocks: &Vec<Block>,
	start_block: usize,
	mut poison_vars: HashMap<usize, Usage>,
) -> Vec<Block> {
	let mut used_vars = HashSet::new();
	let mut used_blocks = HashSet::new();
	let mut known_indices: HashMap<usize, usize> = HashMap::new();
	let mut array_lengths: HashMap<usize, usize> = HashMap::new();

	let mut block_queue = Vec::new();
	block_queue.push(start_block);

	loop {
		let block = if let Some(block) = block_queue.pop() {
			block
		} else {
			break;
		};

		used_blocks.insert(block);

		for stmt in &blocks[block].statements {
			match stmt {
				Statement {
					store,
					operation: Operation::LoadLocal { src },
				} => {
					// we don't have to think about unused variables making others used because the partial evaluator will already remove them
					if let Some(store) = store {
						if let Some(poison) = poison_vars.get(src) {
							poison_vars.insert(*store, poison.clone());
						}
						if let Some(value) = known_indices.get(src) {
							known_indices.insert(*store, *value);
						}
						if let Some(length) = array_lengths.get(src) {
							array_lengths.insert(*store, *length);
						}
						used_vars.insert(*src);
					}
				}
				Statement {
					store,
					operation: Operation::GuardPhi { block: _, var },
				} => {
					// we don't have to think about unused variables making others used because the partial evaluator will already remove them
					if let Some(store) = store {
						if let Some(poison) = poison_vars.get(var) {
							poison_vars.insert(*store, poison.clone());
						}
						if let Some(value) = known_indices.get(var) {
							known_indices.insert(*store, *value);
						}
						if let Some(length) = array_lengths.get(var) {
							array_lengths.insert(*store, *length);
						}
						used_vars.insert(*var);
					}
				}
				Statement {
					store,
					operation: Operation::Is { value, typ: _ },
				} => {
					if let Some(store) = store {
						if let Some(poison) = poison_vars.get(value) {
							poison_vars.insert(*store, poison.clone());
						}
						if let Some(value) = known_indices.get(value) {
							known_indices.insert(*store, *value);
						}
						if let Some(length) = array_lengths.get(value) {
							array_lengths.insert(*store, *length);
						}
						used_vars.insert(*value);
					}
				}
				Statement {
					operation: Operation::LoadFunction(_),
					..
				} => {}
				Statement {
					operation: Operation::CreateClosure { captures, .. },
					..
				} => used_vars.extend(captures.iter().copied()),
				Statement {
					store,
					operation: Operation::InitializeStruct(_, fields),
				} => {
					if let Some(store) = store {
						let mut pf = HashMap::new();
						for field_name in fields.keys() {
							if poison_vars.contains_key(&fields[field_name]) {
								pf.insert(
									field_name.clone(),
									poison_vars[&fields[field_name]].clone(),
								);
							} else {
								used_vars.insert(fields[field_name]);
							}
						}
						poison_vars.insert(*store, Usage::Fields(pf));
					}
				}
				Statement {
					store,
					operation: Operation::InitializeArray(_, elements),
				} => {
					if let Some(store) = store {
						let mut poison_elements: Vec<Option<Usage>> = Vec::new();
						let mut has_poison = false;
						let mut unknown_shape = false;
						let mut opaque_poison = false;
						let mut length = 0;
						for element in elements {
							match element {
								ArrayElement::Value(var) => {
									if let Some(poison) = poison_vars.get(var) {
										poison_elements.push(Some(poison.clone()));
										has_poison = true;
									} else {
										poison_elements.push(None);
										used_vars.insert(*var);
									}
									length += 1;
								}
								ArrayElement::Spread(var) => {
									if let Some(Usage::Elements(elements)) = poison_vars.get(var) {
										length += elements.len();
										has_poison |= elements.iter().any(Option::is_some);
										poison_elements.extend(elements.iter().cloned());
									} else {
										match poison_vars.get(var) {
											Some(Usage::Value) => {
												opaque_poison = true;
												has_poison = true;
											}
											Some(Usage::Fields(_)) => {
												opaque_poison = true;
												has_poison = true;
											}
											_ => {}
										}
										if let Some(source_length) = array_lengths.get(var) {
											length += source_length;
											poison_elements.extend(
												std::iter::repeat(None).take(*source_length),
											);
										} else {
											unknown_shape = true;
										}
									}
									used_vars.insert(*var);
								}
							}
						}
						if unknown_shape && has_poison {
							poison_vars.insert(*store, Usage::Value);
						} else if opaque_poison {
							poison_vars.insert(*store, Usage::Value);
						} else if has_poison {
							poison_vars.insert(*store, Usage::Elements(poison_elements));
						}
						if unknown_shape {
							array_lengths.remove(store);
						} else {
							array_lengths.insert(*store, length);
						}
					}
				}
				Statement {
					operation: Operation::Call { function, args },
					..
				} => {
					for arg_var in args {
						used_vars.insert(*arg_var);
					}
					match function {
						Callable::Var(v) => {
							used_vars.insert(*v);
						}
						_ => {}
					}
				}
				Statement {
					operation: Operation::Arithmetic { left, right, .. },
					..
				} => {
					used_vars.insert(*left);
					used_vars.insert(*right);
				}
				Statement {
					store,
					operation: Operation::Index(left, right),
				} => {
					used_vars.insert(*left);
					used_vars.insert(*right);
					if let Some(store) = store {
						match poison_vars.get(left) {
							None => {}
							Some(Usage::Value) => {
								panic!("Use of poisoned var as left of index")
							}
							Some(Usage::Fields(_)) => {
								panic!("Use of struct poison as left of index")
							}
							Some(Usage::Elements(elements)) => {
								if let Some(index) = known_indices.get(right) {
									if let Some(poison) =
										elements.get(*index).and_then(|element| element.as_ref())
									{
										poison_vars.insert(*store, poison.clone());
									}
								} else if elements.iter().any(Option::is_some) {
									poison_vars.insert(*store, Usage::Value);
								}
							}
						}
					}
				}
				Statement {
					store,
					operation: Operation::Access(left, right),
				} => {
					if let Some(store) = store {
						used_vars.insert(*left);
						match poison_vars.get(left) {
							None => {}
							Some(Usage::Value) => panic!("Use of poisoned var as left of access"),
							Some(Usage::Fields(poisoned_fields)) => {
								if poisoned_fields.contains_key(right) {
									poison_vars.insert(*store, poisoned_fields[right].clone());
								}
							}
							Some(Usage::Elements(_)) => {
								panic!("Use of array poison as left of access")
							}
						}
					}
				}
				Statement {
					store,
					operation: Operation::LoadLiteral(v),
				} => {
					if let Some(store) = store {
						fn get_poison(v: &Value) -> Option<Usage> {
							if v.data.should_poison() {
								Some(Usage::Value)
							} else if let Some(struc) = v.data.as_any().downcast_ref::<Struct>() {
								let mut poison_fields = HashMap::new();
								for (field_name, value) in &struc.fields {
									if let Some(value) = value {
										let poison = get_poison(value);
										if let Some(poison) = poison {
											poison_fields.insert(field_name.clone(), poison);
										}
									} else {
										panic!(
											"all values in literal residualised struct should be known"
										)
									}
								}
								Some(Usage::Fields(poison_fields))
							} else if let Some(array) = v.data.as_any().downcast_ref::<Array>() {
								let mut poison_elements = Vec::with_capacity(array.elements.len());
								for value in &array.elements {
									let Some(value) = value else {
										panic!(
											"all values in literal residualised array should be known"
										)
									};
									poison_elements.push(get_poison(value));
								}
								Some(Usage::Elements(poison_elements))
							} else {
								None
							}
						}
						let poison = get_poison(v);
						if let Some(poison) = poison {
							poison_vars.insert(*store, poison);
						}
						if let Some(value) = v.data.as_any().downcast_ref::<usize>() {
							known_indices.insert(*store, *value);
						}
						if let Some(array) = v.data.as_any().downcast_ref::<Array>() {
							array_lengths.insert(*store, array.elements.len());
						}
					}
				}
				Statement {
					store,
					operation: Operation::Phi { block_to_var },
				} => {
					if let Some(store) = store {
						let mut known_index = None;
						let mut known_length = None;
						let mut all_indices_known = true;
						let mut all_lengths_known = true;
						for (_, var) in block_to_var {
							used_vars.insert(*var);
							if let Some(poison) = poison_vars.get(var) {
								poison_vars.insert(*store, poison.clone());
							}
							if let Some(value) = known_indices.get(var) {
								if known_index.is_some_and(|known| known != *value) {
									all_indices_known = false;
								}
								known_index = Some(*value);
							} else {
								all_indices_known = false;
							}
							if let Some(length) = array_lengths.get(var) {
								if known_length.is_some_and(|known| known != *length) {
									all_lengths_known = false;
								}
								known_length = Some(*length);
							} else {
								all_lengths_known = false;
							}
						}
						if all_indices_known {
							if let Some(value) = known_index {
								known_indices.insert(*store, value);
							}
						}
						if all_lengths_known {
							if let Some(length) = known_length {
								array_lengths.insert(*store, length);
							}
						}
					}
				}
			}
		}

		match &blocks[block].terminal {
			Terminal::Branch {
				cond,
				then: _,
				els: _,
			} => {
				used_vars.insert(*cond);
				// we will remove unused variables from the then and els branches when we're constructing the new block list
			}
			Terminal::Guard {
				dependency: _,
				body: _,
				continuation: _,
			} => {
				panic!("Guard block should not reach this stage!")
			}
			Terminal::Jump(new_block) => {
				block_queue.push(*new_block);
			}
			Terminal::Return(var) => {
				used_vars.insert(*var);
				break;
			}
			Terminal::CondJump { cond, then, els } => {
				used_vars.insert(*cond);
				block_queue.push(*then);
				block_queue.push(*els);
			}
			Terminal::TailCall { function, args } => {
				match function {
					Callable::Var(var) => {
						used_vars.insert(*var);
					}
					_ => {}
				}
				for arg in args {
					used_vars.insert(*arg);
				}
			}
		}
	}

	let mut out = Vec::new();

	for (var, poison) in &poison_vars {
		match poison {
			Usage::Value => {
				if used_vars.contains(var) {
					panic!("Use of poisoned var {var}")
				}
			}
			Usage::Fields(_) | Usage::Elements(_) => {}
		}
	}

	for (block_num, block) in blocks.iter().enumerate() {
		if !used_blocks.contains(&block_num) {
			out.push(Block {
				statements: Vec::new(),
				terminal: Terminal::Jump(99999),
			});
		} else {
			let mut new_block = Block {
				statements: Vec::new(),
				terminal: match &block.terminal {
					Terminal::Branch { cond, then, els } => Terminal::Branch {
						cond: *cond,
						then: match then {
							RunResult::Concrete(v) => RunResult::Concrete(v.clone()),
							RunResult::Partial(p) => RunResult::Partial(Partial {
								blocks: remove_unused(blocks, p.start_block, poison_vars.clone()),
								start_block: p.start_block,
								generics: p.generics.clone(),
								captures: p.captures.clone(),
							}),
							RunResult::Residualise => RunResult::Residualise,
						},
						els: match els {
							RunResult::Concrete(v) => RunResult::Concrete(v.clone()),
							RunResult::Partial(p) => RunResult::Partial(Partial {
								blocks: remove_unused(blocks, p.start_block, poison_vars.clone()),
								start_block: p.start_block,
								generics: p.generics.clone(),
								captures: p.captures.clone(),
							}),
							RunResult::Residualise => RunResult::Residualise,
						},
					},
					other => other.clone(),
				},
			};

			for statement in &block.statements {
				match statement {
					Statement {
						store: Some(_),
						operation: Operation::LoadLiteral(_),
					} => {
						// if used_vars.contains(var) {
						new_block.statements.push(statement.clone());
						// }
					}
					Statement {
						store: Some(_),
						operation: Operation::InitializeStruct(_, _),
					} => {
						// if used_vars.contains(var) {
						new_block.statements.push(statement.clone());
						// }
					}
					Statement {
						store,
						operation: Operation::Call { function, args },
					} => {
						let mut poisoned_args = HashMap::new();
						for (arg_idx, arg_var) in args.iter().enumerate() {
							if let Some(poison) = poison_vars.get(arg_var) {
								poisoned_args.insert(arg_idx, poison.clone());
							}
						}
						new_block.statements.push(Statement {
							store: store.clone(),
							operation: Operation::Call {
								function: match function {
									Callable::Var(v) => Callable::Var(*v),
									Callable::Partial(Partial {
										blocks,
										start_block,
										generics,
										captures,
									}) => Callable::Partial(Partial {
										start_block: *start_block,
										blocks: remove_unused(blocks, *start_block, poisoned_args),
										generics: generics.clone(),
										captures: captures.clone(),
									}),
								},
								args: args.clone(),
							},
						});
					}
					_ => {
						new_block.statements.push(statement.clone());
					}
				}
			}

			out.push(new_block);
		}
	}

	out
}

#[cfg(test)]
mod tests {
	use super::{Usage, remove_unused};
	use crate::{
		ir::{Block, Operation, Statement, Terminal},
		typ::type_id,
		value::Value,
	};
	use std::collections::HashMap;

	#[test]
	fn indexing_a_known_unpoisoned_array_element_does_not_inherit_other_elements_poison() {
		let blocks = vec![Block {
			statements: vec![
				Statement {
					store: Some(1),
					operation: Operation::LoadLiteral(Value::new(1usize, type_id::usize)),
				},
				Statement {
					store: Some(2),
					operation: Operation::Index(0, 1),
				},
			],
			terminal: Terminal::Return(2),
		}];
		let poison = HashMap::from([(0, Usage::Elements(vec![Some(Usage::Value), None]))]);

		remove_unused(&blocks, 0, poison);
	}

	#[test]
	#[should_panic(expected = "Use of poisoned var 2")]
	fn indexing_a_poisoned_array_element_propagates_its_poison() {
		let blocks = vec![Block {
			statements: vec![
				Statement {
					store: Some(1),
					operation: Operation::LoadLiteral(Value::new(0usize, type_id::usize)),
				},
				Statement {
					store: Some(2),
					operation: Operation::Index(0, 1),
				},
			],
			terminal: Terminal::Return(2),
		}];
		let poison = HashMap::from([(0, Usage::Elements(vec![Some(Usage::Value), None]))]);

		remove_unused(&blocks, 0, poison);
	}

	#[test]
	#[should_panic(expected = "Use of poisoned var 2")]
	fn indexing_with_an_unknown_index_conservatively_propagates_array_poison() {
		let blocks = vec![Block {
			statements: vec![Statement {
				store: Some(2),
				operation: Operation::Index(0, 1),
			}],
			terminal: Terminal::Return(2),
		}];
		let poison = HashMap::from([(0, Usage::Elements(vec![Some(Usage::Value), None]))]);

		remove_unused(&blocks, 0, poison);
	}
}
