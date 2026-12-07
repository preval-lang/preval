use std::{borrow::Cow, collections::HashMap, fs::read_dir, path::PathBuf};

use preval_lib::{
	error::Span,
	ir::Partial,
	parser::{
		module::{Module, declaration_pass, implementation_pass},
		typ::InfoTypeExpr,
	},
	passes::remove_unused::{Usage, remove_unused},
	tokeniser::{get_line_and_column, tokenise},
	typ::{ConcreteType, Implementation, Instantiator, Template, Type, TypeExpr, type_id},
	value::{Value, primitive::IO},
	vm::{RunResult, evaluate, evaluate_with_captures},
};
use ron::ser::PrettyConfig;

fn add_dir(path: PathBuf, module: &mut Module, path_strings: Vec<String>) {
	for entry in read_dir(path).unwrap() {
		let entry = entry.unwrap();
		if entry.file_type().unwrap().is_dir() {
			let mut new_path_strings = path_strings.clone();
			new_path_strings.push(entry.file_name().into_string().unwrap());
			let mut child = Module {
				path: new_path_strings.clone(),
				templates: HashMap::new(),
			};
			add_dir(entry.path(), &mut child, new_path_strings);
			if let Some(_) = module.templates.insert(
				entry.file_name().into_string().unwrap(),
				Template {
					parameters: 0,
					is_public: true,
					expr: InfoTypeExpr {
						expr: TypeExpr::Module(child),
						idx: Span {
							file: "asldjlasjd".to_owned(),
							index: 0,
						},
					},
				},
			) {
				panic!("duplicate modules {path_strings:?}");
			}
		} else if entry.file_type().unwrap().is_file() {
			if entry.path().extension().unwrap() == "pv" {
				let contents = std::fs::read_to_string(entry.path()).unwrap();

				let tokens = match tokenise(
					&contents,
					0,
					Cow::Owned(entry.path().to_str().unwrap().to_owned()),
				) {
					Ok(tokens) => tokens,
					Err(error) => {
						let (line, column) =
							get_line_and_column(&contents, error.idx.index).unwrap();
						panic!(
							"{:?} at {:}:{line}:{column}",
							error.error,
							entry.path().to_str().unwrap()
						);
					}
				};

				match declaration_pass(&tokens, module) {
					Ok(_) => {}
					Err(error) => {
						let (line, column) =
							get_line_and_column(&contents, error.span.index).unwrap();
						panic!(
							"{:?} at {:}:{line}:{column}",
							error.data,
							entry.path().to_str().unwrap()
						);
					}
				};
			}
		}
	}
}

fn compile(project_path: Vec<PathBuf>) -> (RunResult, Vec<Type>) {
	let mut ins = Instantiator::new();

	for path in project_path {
		add_dir(path, &mut ins.global_namespace, vec![]);
	}

	match implementation_pass(&mut ins, None) {
		Ok(tokens) => tokens,
		Err(error) => {
			let (line, column) = get_line_and_column(
				&std::fs::read_to_string(&error.span.file).unwrap(),
				error.span.index,
			)
			.unwrap();
			panic!("{:?} at {:}:{line}:{column}", error.data, error.span.file);
		}
	};

	let main_type_id = ins
		.instantiate(
			&InfoTypeExpr {
				expr: TypeExpr::Name("main".to_string(), vec![]),
				idx: Span {
					file: file!().to_string(),
					index: 0,
				},
			},
			&vec![],
		)
		.unwrap();

	let mut types = ins.into_types();

	let eval = if let Type::Concrete(ConcreteType::Function(_, _, Implementation::Normal(imp))) =
		types[main_type_id.index()].clone()
	{
		let cio = Some(Value::new(IO, type_id::IO));
		let mut args = HashMap::from([(0, cio), (1, None)]);
		evaluate(&mut types, imp.clone(), &mut args, 0, vec![])
	} else {
		panic!("No main function")
	};

	let mut poisoned_vars = HashMap::new();
	poisoned_vars.insert(0, Usage::Value);

	let optimized = match eval {
		RunResult::Residualise => unreachable!(),
		RunResult::Concrete(c) => RunResult::Concrete(c),
		RunResult::Partial(p) => RunResult::Partial(Partial {
			blocks: remove_unused(&p.blocks, p.start_block, poisoned_vars),
			start_block: p.start_block,
			generics: p.generics,
			captures: p.captures,
		}),
	};

	(optimized, types)
}

fn run(main: RunResult, mut types: Vec<Type>) -> RunResult {
	let mut vars: HashMap<usize, Option<Value>> = HashMap::new();

	vars.insert(0, Some(Value::new(IO {}, type_id::IO)));
	vars.insert(1, Some(Value::new(IO {}, type_id::IO)));

	run_entire_program(&mut types, main, &mut vars)
}

fn main() {
	let mut args = std::env::args();

	args.next();

	match args.next().as_ref().map(|f| f.as_str()) {
		Some("compile") => {
			let mut project_paths = Vec::new();
			for path in args {
				project_paths.push(PathBuf::from(&path));
			}

			let vec = ron::ser::to_string_pretty(&compile(project_paths), PrettyConfig::default())
				.unwrap();
			std::fs::write("out.pvc", vec).unwrap();
		}
		Some("run") => {
			let bin = std::fs::read_to_string(args.next().unwrap()).unwrap();
			let (main, types): (RunResult, Vec<Type>) = ron::from_str(&bin).unwrap();
			match run(main, types) {
				RunResult::Concrete(_) => {}
				RunResult::Partial(_) => panic!("Program did not fully evaluate"),
				RunResult::Residualise => panic!("Program returned Residualise"),
			}
		}
		_ => {
			eprintln!("Subcommands:\n\tcompile [...module paths]\n\trun [.pvc file]")
		}
	}
}

fn run_entire_program(
	module: &mut Vec<Type>,
	eval: RunResult,
	vars: &mut HashMap<usize, Option<Value>>,
) -> RunResult {
	match eval {
		RunResult::Concrete(value) => RunResult::Concrete(value),
		RunResult::Partial(p) => evaluate_with_captures(
			module,
			p.blocks,
			vars,
			p.start_block,
			p.generics,
			p.captures,
		),
		RunResult::Residualise => panic!(),
	}
}
