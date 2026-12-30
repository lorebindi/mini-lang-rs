use std::process::ExitCode;
use std::{env, fs};
use std::rc::Rc;
use minifun::eval::{eval, Environment, Value};
use minifun::parser::parse_term;
use minifun::typing::{HmTypeChecker, Typechecker};
use minifun::typing::basic_typechecker::BasicTypechecker;

fn main() -> ExitCode {

    let args: Vec<String> = env::args().collect();

    // Parse command-line arguments.
    let Some(path) = args.get(1) else {
        eprintln!("usage: minifun <file> [--typechecker <basic|hm>]");
        return ExitCode::FAILURE;
    };

    // Extract the code as String from the file
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("cannot read '{path}': {err}");
            return ExitCode::FAILURE;
        }
    };

    // Parsing (the parser already prints its own error message)
    let Some(term) = parse_term(source.trim()) else {
        return ExitCode::FAILURE;
    };

    // Select the typechecker.
    let typechecker = match args.get(3).map(String::as_str) {
        None | Some("hm") => HmTypeChecker::new().typecheck(&term),
        Some("basic") => BasicTypechecker::new().typecheck(&term),
        Some(other) => {
            eprintln!("unknown typechecker: '{other}'");
            return ExitCode::FAILURE;
        }
    };

    // Typecheck the parsed term.
    let ty = match typechecker {
        Ok(ty) => ty,
        Err(err) => {
            eprintln!("type error: {err}");
            return ExitCode::FAILURE;
        }
    };

    println!("type: {ty}");

    // Evaluate the well-typed term.
    let env = Rc::new(Environment::new());
    let value = eval(&env, &term);

    match value {
        Value::Num(n) => println!("value: {n}"),
        Value::Bool(b) => println!("value: {b}"),
        Value::Closure(_) => println!("value: <function>"),
    }

    ExitCode::SUCCESS
}
