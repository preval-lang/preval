mod operation;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{
	ir::{Block, Callable, Function, Operation, Partial, Statement, Terminal},
	typ::{ConcreteType, Implementation, Type, TypeId},
	value::Value,
	vm::operation::{
		access, arithmetic, call, create_closure, guard_phi, index, initialize_array,
		initialize_struct, is, load_local, phi,
	},
};

#[repr(C)]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum RunResult {
	Concrete(Value),
	Partial(Partial),
	Residualise, // Native functions only! Because all preval functions can be partially evaluated even if there are no known arguments
}

#[cfg(test)]
mod tests {
	use std::collections::HashMap;

	use crate::{
		ir::{Block, Callable, Operation, Statement, Terminal},
		passes::remove_unused::{Usage, remove_unused},
		typ::type_id,
		value::{Value, primitive::IO},
	};

	use super::{RunResult, evaluate};

	#[test]
	#[should_panic(expected = "Use of poisoned var 0")]
	fn unknown_guard_still_checks_poison_in_its_residual_body() {
		let blocks = vec![
			Block {
				statements: Vec::new(),
				terminal: Terminal::Guard {
					dependency: 1,
					body: 1,
					continuation: 2,
				},
			},
			Block {
				statements: vec![Statement {
					store: None,
					operation: Operation::Call {
						function: Callable::Var(3),
						args: vec![0],
					},
				}],
				terminal: Terminal::Jump(2),
			},
			Block {
				statements: vec![Statement {
					store: Some(2),
					operation: Operation::LoadLiteral(Value::new(
						crate::value::primitive::EmptyTuple,
						type_id::empty_tuple,
					)),
				}],
				terminal: Terminal::Return(2),
			},
		];
		let mut vars = HashMap::from([(0, Some(Value::new(IO, type_id::IO))), (1, None)]);
		let RunResult::Partial(partial) =
			evaluate(&mut Vec::new(), blocks, &mut vars, 0, Vec::new())
		else {
			panic!("an unknown guard must leave a residual body");
		};

		remove_unused(
			&partial.blocks,
			partial.start_block,
			HashMap::from([(0, Usage::Value)]),
		);
	}
}

pub fn evaluate(
	module: &mut Vec<Type>,
	blocks: Vec<Block>,
	vars: &mut HashMap<usize, Option<Value>>,
	start_block: usize,
	generics: Vec<TypeId>,
) -> RunResult {
	evaluate_with_captures(module, blocks, vars, start_block, generics, Vec::new())
}

pub fn evaluate_with_captures(
	module: &mut Vec<Type>,
	mut blocks: Vec<Block>,
	vars: &mut HashMap<usize, Option<Value>>,
	start_block: usize,
	mut generics: Vec<TypeId>,
	mut captures: Vec<Value>,
) -> RunResult {
	let mut last_block_num = start_block;
	let mut block_num = start_block;
	let mut residualised_guard = false;

	loop {
		let mut out: Vec<Statement> = Vec::new();

		let old_vars: Vec<_> = vars.keys().cloned().collect();

		for stmt in blocks[block_num].statements.clone() {
			match stmt {
				Statement {
					store,
					operation: Operation::Is { value, typ },
				} => is(value, typ, module, vars, &mut out, store),
				Statement {
					store,
					operation: Operation::GuardPhi { block, var },
				} => guard_phi(block, var, store, last_block_num, &mut out, vars),
				Statement {
					store,
					operation: Operation::Call { function, args },
				} => call(function, args, store, &mut out, module, vars),
				Statement {
					store,
					operation: Operation::LoadFunction(type_id),
				} => {
					let typ = module.get(type_id.index());
					if let Some(typ) = typ {
						if let Some(store) = store {
							vars.insert(
								store,
								Some(match typ {
									Type::Concrete(ConcreteType::Function(_, _, imp)) => {
										match imp.clone() {
											Implementation::Native(imp) => {
												Value::new(imp.clone(), type_id)
											}
											Implementation::Normal(imp) => Value::new(
												Function {
													ir: imp.clone(),
													exported: false,
													generics: generics.clone(),
													captures: Vec::new(),
												},
												type_id,
											),
										}
									}
									_ => todo!(),
								}),
							);
						}
					}
				}
				Statement {
					store,
					operation:
						Operation::CreateClosure {
							function_type,
							captures: capture_slots,
						},
				} => create_closure(
					function_type,
					capture_slots,
					store,
					&mut out,
					module,
					vars,
					&generics,
				),
				Statement {
					store,
					operation: Operation::LoadLiteral(value),
				} => {
					if let Some(store) = store {
						vars.insert(store, Some(value.clone()));
					}
				}
				Statement {
					store,
					operation: Operation::LoadLocal { src },
				} => {
					load_local(src, store, &mut out, vars);
				}
				Statement {
					store,
					operation: Operation::Index(left, right),
				} => {
					index(left, right, store, &mut out, vars);
				}
				Statement {
					store,
					operation:
						Operation::Arithmetic {
							operator,
							left,
							right,
						},
				} => {
					arithmetic(operator, left, right, store, &mut out, vars);
				}
				Statement {
					store,
					operation: Operation::Phi { block_to_var },
				} => {
					phi(block_to_var, store, last_block_num, &mut out, vars);
				}
				Statement {
					store,
					operation: Operation::InitializeArray(typ, elements),
				} => {
					initialize_array(typ, elements, store, &mut out, vars);
				}
				Statement {
					store,
					operation: Operation::InitializeStruct(name, fields),
				} => {
					initialize_struct(name, fields, store, &mut out, vars);
				}
				Statement {
					store,
					operation: Operation::Access(left, right),
				} => {
					access(left, right, store, &mut out, vars);
				}
			}
		}

		let new_vars: Vec<_> = vars.keys().filter(|k| !old_vars.contains(k)).collect();

		let residualise = out.len() != 0;

		for var_num in new_vars {
			if let Some(Some(var)) = vars.get(var_num) {
				if var.is_fully_known() {
					out.insert(
						0,
						Statement {
							store: Some(*var_num),
							operation: Operation::LoadLiteral(var.clone()),
						},
					);
				}
			}
		}

		match blocks[block_num].terminal.clone() {
			Terminal::Guard {
				dependency,
				body,
				continuation,
			} => match vars.get(&dependency) {
				Some(Some(_)) => {
					blocks[block_num] = Block {
						statements: out,
						terminal: Terminal::Jump(body),
					};
					last_block_num = block_num;
					block_num = body;
				}
				Some(None) => {
					blocks[block_num] = Block {
						statements: out,
						terminal: Terminal::Jump(body),
					};
					residualised_guard = true;
					last_block_num = block_num;
					block_num = continuation;
				}
				None => panic!("undefined variable in guard"),
			},
			Terminal::TailCall { function, args } => {
				let mut callable_var = None;
				let ir: Option<Partial> = match function {
					Callable::Var(var) => {
						callable_var = Some(var);
						if let Some(value) = vars.get(&var) {
							if let Some(value) = value {
								if let Some(result) = value.data.as_any().downcast_ref::<Function>()
								{
									let captures = result.captures.clone();
									Some(Partial {
										blocks: result.ir.clone(),
										start_block: 0,
										generics: result.generics.clone(),
										captures,
									})
								} else {
									match value
										.clone()
										.data
										.call(module, args.iter().map(|idx| &vars[idx]).collect())
									{
										RunResult::Concrete(return_value) => {
											if residualise {
												out.push(Statement {
													store: { Some(90000) },
													operation: Operation::LoadLiteral(return_value),
												});
												blocks[block_num] = Block {
													statements: out,
													terminal: Terminal::Return(90000),
												};
												return RunResult::Partial(Partial {
													blocks,
													start_block,
													generics: vec![],
													captures: captures.clone(),
												});
											} else {
												return RunResult::Concrete(return_value);
											}
										}
										RunResult::Partial(p) => Some(p),
										RunResult::Residualise => None,
									}
								}
							} else {
								None
							}
						} else {
							panic!("Undefined variable in tail call")
						}
					}
					Callable::Partial(partial) => Some(partial),
				};
				let new = if let Some(ir) = ir {
					ir
				} else {
					blocks[block_num] = Block {
						statements: out,
						terminal: Terminal::TailCall {
							function: Callable::Var(callable_var.unwrap()),
							args,
						},
					};

					return RunResult::Partial(Partial {
						blocks,
						start_block,
						generics: generics.to_vec(),
						captures: captures.clone(),
					});
				};

				let mut new_vars = HashMap::new();
				for (idx, capture) in new.captures.iter().enumerate() {
					new_vars.insert(idx, Some(capture.clone()));
				}

				for (idx, arg) in args.iter().enumerate() {
					new_vars.insert(
						new.captures.len() + idx,
						vars.get(&arg).expect("Defined variable").clone(),
					);
				}

				*vars = new_vars;

				if residualise {
					match evaluate_with_captures(
						module,
						new.blocks,
						vars,
						new.start_block,
						new.generics,
						new.captures,
					) {
						RunResult::Concrete(val) => {
							out.push(Statement {
								store: {
									println!("todo: use next var {}:{}", file!(), line!());
									Some(90000)
								},
								operation: Operation::LoadLiteral(val),
							});
							blocks[block_num] = Block {
								statements: out,
								terminal: Terminal::Return(90000),
							};
							return RunResult::Partial(Partial {
								blocks,
								start_block,
								generics: generics.to_vec(),
								captures: captures.clone(),
							});
						}
						RunResult::Partial(p) => {
							blocks[block_num] = Block {
								statements: out,
								terminal: Terminal::TailCall {
									function: Callable::Partial(p),
									args,
								},
							};
						}
						RunResult::Residualise => {
							blocks[block_num].statements = out;
							return RunResult::Partial(Partial {
								blocks,
								start_block,
								generics: generics.to_vec(),
								captures: captures.clone(),
							});
						}
					}

					return RunResult::Partial(Partial {
						blocks,
						start_block,
						generics: generics.to_vec(),
						captures: captures.clone(),
					});
				} else {
					blocks = new.blocks;
					last_block_num = block_num;
					block_num = new.start_block;
					generics = new.generics;
					captures = new.captures;
				}

				continue;
			}
			Terminal::CondJump { cond, then, els } => match vars.get(&cond) {
				Some(Some(value)) => {
					if let Some(cond_bool) = value.data.as_any().downcast_ref::<bool>() {
						let next_block = if *cond_bool { then } else { els };

						blocks[block_num] = Block {
							statements: out,
							terminal: Terminal::Jump(next_block),
						};
						last_block_num = block_num;
						block_num = next_block;
					} else {
						panic!("Non-bool condition")
					}
				}
				Some(None) => {
					blocks[block_num] = Block {
						statements: out,
						terminal: Terminal::Branch {
							cond: cond,
							then: evaluate_with_captures(
								module,
								blocks.clone(),
								vars,
								then,
								generics.clone(),
								captures.clone(),
							),
							els: evaluate_with_captures(
								module,
								blocks.clone(),
								vars,
								els,
								generics.clone(),
								captures.clone(),
							),
						},
					};
					return RunResult::Partial(Partial {
						blocks,
						start_block,
						generics,
						captures: captures.clone(),
					});
				}
				None => panic!("Undefined variable in condition"),
			},
			Terminal::Branch { cond, then, els } => match vars.get(&cond) {
				Some(Some(value)) => {
					if let Some(cond_bool) = value.data.as_any().downcast_ref::<bool>() {
						if *cond_bool {
							return then.clone();
						} else {
							return els.clone();
						}
					} else {
						panic!("Non-bool condition")
					}
				}
				Some(None) => {
					blocks[block_num] = Block {
						statements: out,
						terminal: Terminal::Branch {
							cond: cond,
							then: then.clone(),
							els: els.clone(),
						},
					};
					return RunResult::Partial(Partial {
						blocks,
						start_block,
						generics: generics.to_vec(),
						captures: captures.clone(),
					});
				}
				None => panic!("Undefined variable in condition"),
			},
			Terminal::Jump(dest) => {
				blocks[block_num] = Block {
					statements: out,
					terminal: Terminal::Jump(dest),
				};
				last_block_num = block_num;
				block_num = dest;
			}
			Terminal::Return(var) => {
				blocks[block_num] = Block {
					statements: out,
					terminal: Terminal::Return(var),
				};
				if !residualise {
					match vars.get(&var) {
						Some(Some(var)) if !residualised_guard => {
							return RunResult::Concrete(var.clone());
						}
						Some(Some(_)) | Some(None) => {
							return RunResult::Partial(Partial {
								blocks,
								start_block,
								generics: generics.to_vec(),
								captures: captures.clone(),
							});
						}
						None => panic!("Undefined variable in return"),
					}
				}

				return RunResult::Partial(Partial {
					blocks,
					start_block,
					generics: generics.to_vec(),
					captures: captures.clone(),
				});
			}
		}
	}
}
