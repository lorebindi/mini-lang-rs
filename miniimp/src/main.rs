use std::process::{Command, ExitCode};
use std::{env, fs};
use std::path::{Path, PathBuf};
use miniimp::{parser};
use miniimp::optimizations::{optimization_pipeline_with_mode, BlockMode};
use miniimp::cf_graph::CfGraph;
use miniimp::eval::eval_stmt;
use miniimp::enviroment::Environment;
use miniimp::codegen::generate_llvm;

const USAGE: &str = "usage: miniimp <run|compile> <file> <input> \
[--blocks <minimal|maximal>]";
const WRAPPER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/wrapper.c");
const OUTPUT_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/build");

/// The action to perform on the input program.
enum Action {
    Run {input: i64}, // Interpret the program with 'eval'.
    Compile, // Compile the program to a binary with LLVM, then execute it.
}

/// Command-line options parsed from the user's arguments.
struct Options {
    action: Action,
    path: PathBuf,
    blocks: BlockMode,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let [action, path, rest @ ..] = args else {
        return Err(USAGE.to_string());
    };

    let (action, flags) = match (action.as_str(), rest) {
        ("run", [input, flags @ ..]) => {
            let input = input
                .parse()
                .map_err(|_| format!("the input value '{input}' is not a valid integer"))?;
            (Action::Run { input }, flags)
        }
        ("compile", flags) => (Action::Compile, flags),
        _ => return Err(USAGE.to_string()),
    };

    let mut blocks = BlockMode::Maximal;

    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        match (flag.as_str(), flags.next().map(String::as_str)) {
            ("--blocks", Some("minimal")) => blocks = BlockMode::Minimal,
            ("--blocks", Some("maximal")) => blocks = BlockMode::Maximal,
            _ => return Err(USAGE.to_string()),
        }
    }

    Ok(Options {
        action,
        path: PathBuf::from(path),
        blocks,
    })
}

/// Runs an external command, failing if it does not succeed.
fn execute(command: &mut Command) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|err| format!("cannot run {command:?}: {err}"))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?} failed: {status}"))
    }
}

/// Compiles the LLVM IR to an object file and links it with the wrapper.
fn build(ir: &Path, source: &Path) -> Result<(), String> {
    let object = source.with_extension("o");
    let binary = source.with_extension("out");

    execute(
        Command::new("clang")
            .arg("-Wno-override-module")
            .arg("-c")
            .arg(ir)
            .arg("-o")
            .arg(&object),
    )?;
    execute(
        Command::new("clang")
            // The wrapper uses int64_t without including its header.
            .args(["-include", "stdint.h"])
            .arg(WRAPPER)
            .arg(&object)
            .arg("-o")
            .arg(&binary),
    )
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let options = parse_args(&args)?;
    let path = &options.path;

    let source = fs::read_to_string(path)
        .map_err(|err| format!("cannot read '{}': {err}", path.display()))?;

    let prog = parser::parse_program(source.trim()).ok_or("the program can't be parsed")?;

    // Check for undefined variables and optimize (needed by both actions).
    let cfg = CfGraph::from_ast_minimal(&prog.body);
    let optimized = optimization_pipeline_with_mode(&prog, &cfg, options.blocks)
        .map_err(|err| format!("compile error: {err}"))?;

    match options.action {
        Action::Run { input } => {
            let mut environment = Environment::new();
            environment.update(prog.input, input);
            eval_stmt(&prog.body, &mut environment);
            println!("{}", environment.lookup(&prog.output));
        }
        Action::Compile => {
            let name = path.file_name().ok_or("invalid source file name")?;
            fs::create_dir_all(OUTPUT_DIR)
                .map_err(|err| format!("cannot create '{OUTPUT_DIR}': {err}"))?;
            // e.g. examples/primes.miniimp -> <crate dir>/primes
            let output = Path::new(OUTPUT_DIR).join(name);

            let ir = output.with_extension("ll");
            generate_llvm(&prog, &optimized, None, &ir).map_err(|err| err.to_string())?;
            build(&ir, &output)?;
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
