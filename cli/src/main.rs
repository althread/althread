use std::{
    collections::{HashMap, HashSet},
    env::var,
    error::Error,
    fs::{self, remove_dir_all},
    io::{stdin, stdout, Read, Write},
    path::{Path, PathBuf},
    process::exit,
};

mod args;
mod git;
mod package;
mod resolver;
use args::{
    AddCommand, CheckCommand, CliArguments, Command, CompileCommand, InitCommand, InstallCommand,
    RandomSearchCommand, RemoveCommand, RunCommand, UpdateCommand,
};
use clap::Parser;
use owo_colors::{OwoColorize, Style};

use althread::{ast::Ast, checker, module_resolver::StandardFileSystem, parser};

use crate::package::{DependencySpec, Package};

fn main() {
    let cli_args = CliArguments::parse();
    let enable_debug = cli_args.debug > 0
        || matches!(&cli_args.command, Command::Check(cmd) if cmd.debug)
        || matches!(&cli_args.command, Command::Run(cmd) if cmd.debug);

    if enable_debug && var("RUST_LOG").is_err() {
        std::env::set_var("RUST_LOG", "debug");
    }
    env_logger::init();

    match &cli_args.command {
        Command::Compile(command) => compile_command(&command.clone()),
        Command::Run(command) => run_command(&command.clone()),
        Command::RandomSearch(command) => random_search_command(&command.clone()),
        Command::Check(command) => check_command(&command.clone()),
        Command::Init(command) => init_command(&command.clone()),
        Command::Add(command) => add_command(&command.clone()),
        Command::Remove(command) => remove_command(&command.clone()),
        Command::Update(command) => update_command(&command.clone()),
        Command::Install(command) => install_command(&command.clone()),
    }
}

pub fn compile_command(cli_args: &CompileCommand) {
    // Read file
    let (source, path) = match cli_args.common.input.clone() {
        args::Input::Stdin => {
            let mut buf = Vec::new();
            let _ = std::io::stdin().read_to_end(&mut buf);
            (
                String::from_utf8(buf).expect("Could not read stdin"),
                PathBuf::from("./stdin.alt"),
            )
        }
        args::Input::Path(path) => (
            fs::read_to_string(&path).expect("Could not read file"),
            path,
        ),
    };

    let mut input_map = HashMap::new();
    input_map.insert(path.to_string_lossy().to_string(), source.clone());

    let ast = parse_with_options(&source, &path.to_string_lossy(), &input_map);

    println!("{}", &ast);

    let compiled_project = ast
        .compile(&path, StandardFileSystem, &mut input_map)
        .unwrap_or_else(|e| {
            e.report(&input_map);
            exit(1);
        });

    println!("{}", compiled_project);
}

pub fn check_command(cli_args: &CheckCommand) {
    use althread::{
        checker::{
            ltl::{automaton::BuchiAutomaton, compiled::CompiledLtlExpression, debug},
            CheckOptions, Property, PropertyKind, PropertyStatus, Verdict,
        },
        vm::deadlock_message,
    };
    const CHECK_ERROR: i32 = 3;

    fn read_error(error: &dyn Error) -> ! {
        eprintln!("Could not read checker input: {error}");
        exit(CHECK_ERROR);
    }
    fn describe(property: &Property) -> String {
        let block = match property.kind {
            PropertyKind::DeadlockFreedom => "",
            PropertyKind::Invariant => "always ",
            PropertyKind::Ltl => "check ",
        };
        let line = property
            .pos
            .as_ref()
            .map(|pos| format!(" (line {})", pos.line()))
            .unwrap_or_default();
        format!("{block}{}{line}", property.text())
    }
    let (source, path) = match cli_args.common.input.clone() {
        args::Input::Stdin => {
            let mut source = String::new();
            stdin()
                .read_to_string(&mut source)
                .unwrap_or_else(|e| read_error(&e));
            (source, PathBuf::from("./stdin.alt"))
        }
        args::Input::Path(path) => (
            fs::read_to_string(&path).unwrap_or_else(|e| read_error(&e)),
            path,
        ),
    };

    let mut input_map = HashMap::from([(path.to_string_lossy().into_owned(), source.clone())]);
    let ast = parser::parse_ast(&source, &path.to_string_lossy()).unwrap_or_else(|e| {
        e.report(&input_map);
        exit(CHECK_ERROR);
    });
    let compiled_project = ast
        .compile(&path, StandardFileSystem, &mut input_map)
        .unwrap_or_else(|e| {
            e.report(&input_map);
            exit(CHECK_ERROR);
        });

    // LTL Debug output
    let show_all = cli_args.show_all;

    if !compiled_project.compiled_ltl_formulas.is_empty() {
        // Show negated formulas if requested
        if show_all || cli_args.show_negated {
            println!(
                "{}",
                debug::generate_negated_formulas_report(&compiled_project.compiled_ltl_formulas)
            );
        }

        // Build and show automatons if requested
        if show_all || cli_args.show_automaton || cli_args.show_automaton_text {
            let automatons: Vec<BuchiAutomaton> = compiled_project
                .compiled_ltl_formulas
                .iter()
                .map(|formula| match formula {
                    CompiledLtlExpression::ForLoop { body, .. }
                    | CompiledLtlExpression::Exists { body, .. } => {
                        BuchiAutomaton::new(body.as_ref().clone())
                    }
                    _ => BuchiAutomaton::new(formula.clone()),
                })
                .collect();

            if show_all || cli_args.show_automaton_text {
                println!(
                    "{}",
                    debug::generate_automaton_report(
                        &compiled_project.compiled_ltl_formulas,
                        &automatons,
                    )
                );
            }

            if show_all || cli_args.show_automaton {
                for (i, automaton) in automatons.iter().enumerate() {
                    println!("--- DOT for Automaton #{} ---", i + 1);
                    println!("{}", debug::automaton_to_dot(automaton, i));
                }
            }
        }
    }

    let options = CheckOptions {
        max_states: Some(cli_args.max_states as usize),
        deadlocks: !cli_args.allow_deadlock,
        on_progress: None,
    };
    let checked = checker::check(&compiled_project, options).unwrap_or_else(|e| {
        e.report(&input_map);
        exit(CHECK_ERROR);
    });

    if show_all || cli_args.show_state_graph {
        println!("=== State Graph Summary ===");
        println!("Total states: {}", checked.graph.nodes.len());
        println!("Exhaustive: {}", checked.graph.exhaustive);
    }

    let status = match checked.verdict {
        Verdict::Verified => {
            println!("✓ Verified");
            0
        }
        Verdict::Inconclusive => {
            println!(
                "Verification inconclusive: state limit ({}) reached.",
                cli_args.max_states
            );
            4
        }
        Verdict::Violated {
            property,
            path,
            cycle_start,
        } => {
            let property = &checked.properties[property];
            println!("✗ Property violated: {}", describe(property));
            if !checked.graph.exhaustive {
                if checked.graph.nodes.len() >= cli_args.max_states as usize {
                    println!(
                        "Counterexample found within the state limit ({}).",
                        cli_args.max_states
                    );
                } else {
                    println!("Stopped exploration upon finding a counterexample.");
                }
            }
            for (index, link) in path.iter().enumerate() {
                if cycle_start == Some(index) {
                    println!("-- start of repeating counterexample cycle --");
                }
                println!(
                    "{}",
                    format!("-- {}#{} --", link.name, link.pid).style(if link.pid == 0 {
                        MAIN_STYLE
                    } else {
                        PROCESS_PALETTE[(link.pid.saturating_sub(1)) % PROCESS_PALETTE.len()]
                    })
                );
                for line_num in &link.lines {
                    if let Some(line) = source.lines().nth(line_num.saturating_sub(1)) {
                        println!("{:4} | {}", line_num, line);
                    }
                }
            }
            println!("Violation path: {} steps", path.len());
            if let (PropertyKind::DeadlockFreedom, Some(last)) = (property.kind, path.last()) {
                match checked.graph.vm(last.to).unfinished_processes() {
                    Ok(blocked) => println!("Deadlock: {}", deadlock_message(&blocked)),
                    Err(e) => e.report(&input_map),
                }
                println!("If these processes are meant to wait forever, use --allow-deadlock.");
            }
            1
        }
    };

    println!("\nProperties:");
    if checked.properties.is_empty() {
        println!("  none (deadlocks are allowed, and the program has no `always` or `check`)");
    }
    for property in &checked.properties {
        let (mark, note) = match property.status {
            PropertyStatus::Holds => ("✓", ""),
            PropertyStatus::Violated => ("✗", ""),
            PropertyStatus::Unknown => ("?", " - no conclusion"),
        };
        println!("  {mark} {}{note}", describe(property));
    }

    println!("\nVerification Statistics:");
    println!("  States explored: {}", checked.graph.nodes.len());
    let max_depth = checked
        .graph
        .nodes
        .iter()
        .map(|n| n.level)
        .max()
        .unwrap_or(0);
    println!("  Maximum depth:  {}", max_depth);

    if status != 0 {
        exit(status);
    }
}

const MAIN_STYLE: Style = Style::new().red().on_bright_black();
const PROCESS_PALETTE: [Style; 6] = [
    Style::new().green(),
    Style::new().yellow(),
    Style::new().blue(),
    Style::new().magenta(),
    Style::new().cyan(),
    Style::new().red(),
];

fn print_state(vm: &althread::vm::VM) {
    println!("global: {:?}", vm.globals);
    for ((pid, channel), messages) in vm.channels.state().iter() {
        println!("channel {pid},{channel}");
        for message in messages {
            println!("  * {message}");
        }
    }
    for program in &vm.running_programs {
        let (memory, instruction_pointer, _) = program.current_state();
        let values: Vec<String> = memory.iter().map(ToString::to_string).collect();
        println!(
            "{} ({instruction_pointer}): {:?}",
            program.id,
            values.join(", ")
        );
    }
}

pub fn run_interactive(
    source: String,
    input_map: HashMap<String, String>,
    compiled_project: althread::compiler::CompiledProject,
) {
    let mut vm = althread::vm::VM::new(&compiled_project);

    vm.start(0);

    loop {
        let next_states = vm.next().unwrap_or_else(|e| {
            e.report(&input_map);
            exit(1);
        });
        if next_states.is_empty() {
            if vm.has_unfinished_process() {
                vm.deadlock_error().report(&input_map);
                exit(1);
            }
            println!("No next state");
            return;
        }

        for (idx, (info, nvm)) in next_states.iter().enumerate() {
            let (insts, actions) = (&info.instructions, &info.actions);
            println!("======= VM next ({}) =======", idx);
            let preview_line: String = if let Some(first) = insts.first() {
                if let Some(pos) = first.pos.as_ref() {
                    let line_num = pos.line();
                    if line_num > 0 {
                        source
                            .lines()
                            .nth(line_num - 1)
                            .unwrap_or_default()
                            .to_string()
                    } else {
                        "?".to_string()
                    }
                } else {
                    "?".to_string()
                }
            } else {
                // Delivery steps are schedulable transitions with no executed instruction.
                let mut preview = None;
                for action in actions {
                    if let althread::vm::GlobalAction::Deliver(delivery_info) = action {
                        preview = Some(format!(
                            "deliver {} -> {}",
                            delivery_info.channel_name, delivery_info.message
                        ));
                        break;
                    }
                }
                preview.unwrap_or_else(|| "<no instruction>".to_string())
            };
            println!("{}:{}:{}", info.prog_name, info.prog_id, preview_line);

            print_state(nvm);
        }
        //read an integer from the user
        let mut selected: i32 = -1;
        while selected < 0 || selected >= next_states.len() as i32 {
            println!("Enter an integer between 0 and {}:", next_states.len() - 1);
            let mut input = String::new();
            let bytes_read = stdin().read_line(&mut input).unwrap();
            if bytes_read == 0 {
                println!("EOF on stdin, exiting interactive mode");
                return;
            }
            if let Ok(v) = input.trim().parse() {
                selected = v;
            } else {
                selected = -1;
                continue;
            }
        }
        let (info, nvm) = &next_states[selected as usize];

        for action in &info.actions {
            if let althread::vm::GlobalAction::Print(msg) = action {
                println!("{}", msg);
            }
        }

        vm = nvm.clone();
    }
}

pub fn run_command(cli_args: &RunCommand) {
    // Read file
    let (source, path) = match cli_args.common.input.clone() {
        args::Input::Stdin => {
            let mut buf = Vec::new();
            let _ = std::io::stdin().read_to_end(&mut buf);
            (
                String::from_utf8(buf).expect("Could not read stdin"),
                PathBuf::from("./stdin.alt"),
            )
        }
        args::Input::Path(path) => (
            fs::read_to_string(&path).expect("Could not read file"),
            path,
        ),
    };

    let mut input_map = HashMap::new();
    input_map.insert(path.to_string_lossy().to_string(), source.clone());

    let ast = parse_with_options(&source, &path.to_string_lossy(), &input_map);

    let compiled_project = ast
        .compile(&path, StandardFileSystem, &mut input_map)
        .unwrap_or_else(|e| {
            e.report(&input_map);
            exit(1);
        });

    if cli_args.interactive {
        run_interactive(source, input_map, compiled_project);
        return;
    }

    let mut vm_execution: Vec<althread::vm::VM> = Vec::new();
    // The states contain `Rc`s, but are never modified once they are in the set.
    #[allow(clippy::mutable_key_type)]
    let mut vm_set: HashSet<althread::vm::VM> = HashSet::new();
    let mut vm = althread::vm::VM::new(&compiled_project);

    vm.start(cli_args.seed.unwrap_or(fastrand::u64(0..(1 << 63))));
    let mut step_count = 0;
    while step_count < cli_args.max_steps {
        if vm.is_finished() {
            break;
        }
        step_count += 1;
        let info = vm.next_random().unwrap_or_else(|err| {
            err.report(&input_map);
            exit(1);
        });

        for action in &info.actions {
            if let althread::vm::GlobalAction::Print(msg) = action {
                println!("{}", msg);
            }
        }

        if cli_args.verbose || cli_args.debug {
            let mut prev_line = 0;
            for inst in &info.instructions {
                let line_num = inst
                    .pos
                    .as_ref()
                    .map_or(0, althread::error::SourceSpan::line);
                if line_num != 0 && prev_line != line_num {
                    println!(
                        "#{}:{} {}",
                        info.prog_id,
                        line_num,
                        source.lines().nth(line_num - 1).unwrap_or_default().style(
                            if info.prog_id == 0 {
                                MAIN_STYLE
                            } else {
                                PROCESS_PALETTE[(info.prog_id - 1) % PROCESS_PALETTE.len()]
                            }
                        )
                    );
                    prev_line = line_num;
                }
                if cli_args.verbose {
                    println!("\t\t\t#{}:{}", info.prog_id, inst);
                }
            }
            match vm.running_programs.get(info.prog_id) {
                Some(p) => match p.current_instruction() {
                    Ok(i) => println!("{}_{}: stopped at {}", info.prog_name, info.prog_id, i),
                    _ => println!("{}_{}: stopped at ?", info.prog_name, info.prog_id),
                },
                None => println!("{}_{}: prog not found", info.prog_name, info.prog_id),
            }
        }
        if let Err(err) = info.invariant_error {
            err.report(&input_map);
            exit(1);
        }

        if cli_args.verbose {
            vm_execution.push(vm.clone());
        }
        if !vm_set.insert(vm.clone()) {
            println!("===== Loop detected =====");
            break;
        }
    }

    if !vm.is_finished() && step_count >= cli_args.max_steps {
        println!(
            "{}",
            format!(
                "Error: Maximum number of steps ({}) reached. The program might be in an infinite loop. Use --max-steps to increase the limit.",
                cli_args.max_steps
            )
            .red()
        );
    }

    if cli_args.verbose {
        for v in &vm_execution {
            println!("======= VM step =======");
            print_state(v);
        }
    }
}

pub fn random_search_command(cli_args: &RandomSearchCommand) {
    // Read file
    let (source, path) = match cli_args.common.input.clone() {
        args::Input::Stdin => {
            let mut buf = Vec::new();
            let _ = std::io::stdin().read_to_end(&mut buf);
            (
                String::from_utf8(buf).expect("Could not read stdin"),
                PathBuf::from("./stdin.alt"),
            )
        }
        args::Input::Path(path) => (
            fs::read_to_string(&path).expect("Could not read file"),
            path,
        ),
    };

    let mut input_map = HashMap::new();
    input_map.insert(path.to_string_lossy().to_string(), source.clone());

    let ast = parse_with_options(&source, &path.to_string_lossy(), &input_map);

    let compiled_project = ast
        .compile(&path, StandardFileSystem, &mut input_map)
        .unwrap_or_else(|e| {
            e.report(&input_map);
            exit(1);
        });

    for s in 0..cli_args.max_seeds {
        println!("Seed: {}/{}", s, cli_args.max_seeds);
        let mut vm = althread::vm::VM::new(&compiled_project);
        vm.start(s);
        for _ in 0..cli_args.max_steps {
            if vm.is_finished() {
                break;
            }
            let info = vm.next_random().unwrap_or_else(|err| {
                println!("Error with seed {}:", s);
                err.report(&input_map);
                exit(1);
            });

            for action in &info.actions {
                if let althread::vm::GlobalAction::Print(msg) = action {
                    println!("{}", msg);
                }
            }

            if let Err(error) = info.invariant_error {
                println!("Error with seed {}:", s);
                error.report(&input_map);
                exit(1);
            }
        }
    }
}

// Package management command implementations
pub fn init_command(cli_args: &InitCommand) {
    use std::path::Path;

    let alt_toml_path = Path::new("alt.toml");

    // Check if alt.toml already exists
    if alt_toml_path.exists() && !cli_args.force {
        eprintln!("Error: alt.toml already exists. Use --force to overwrite.");
        std::process::exit(1);
    }

    // Determine package name
    let package_name = cli_args.name.clone().unwrap_or_else(|| {
        std::env::current_dir()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| "althread-project".to_string())
    });

    // Create package info
    let mut package = package::Package::new(package_name.clone(), cli_args.version.clone());

    if let Some(description) = &cli_args.description {
        package.package.description = Some(description.clone());
    }

    if let Some(author) = &cli_args.author {
        package.package.authors = Some(vec![author.clone()]);
    }

    // Save package to alt.toml
    if let Err(e) = package.save_to_path(alt_toml_path) {
        eprintln!("Error creating alt.toml: {}", e);
        std::process::exit(1);
    }

    println!("✓ Created alt.toml for package '{}'", package_name);
    println!("  Version: {}", cli_args.version);
    if let Some(desc) = &cli_args.description {
        println!("  Description: {}", desc);
    }
    if let Some(author) = &cli_args.author {
        println!("  Author: {}", author);
    }
}

fn parse_with_options(source: &str, file_path: &str, input_map: &HashMap<String, String>) -> Ast {
    parser::parse_ast(source, file_path).unwrap_or_else(|e| {
        e.report(input_map);
        exit(1);
    })
}

pub fn add_command(cli_args: &AddCommand) {
    use std::path::Path;

    let alt_toml_path = Path::new("alt.toml");

    // Parse dependency first
    let dep_info = match package::DependencyInfo::parse(&cli_args.dependency) {
        Ok(info) => info,
        Err(e) => {
            eprintln!("Error parsing dependency '{}': {}", cli_args.dependency, e);
            std::process::exit(1);
        }
    };

    // For local dependencies, just give guidance
    if dep_info.is_local {
        println!(
            "Local dependency '{}' doesn't need to be added to alt.toml",
            dep_info.url
        );
        println!("Just use: import {{ {}; }} in your code", dep_info.url);
        return;
    }

    // For remote dependencies, ensure alt.toml exists
    let mut package = if alt_toml_path.exists() {
        match package::Package::load_from_path(alt_toml_path) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Error reading alt.toml: {}", e);
                std::process::exit(1);
            }
        }
    } else {
        // Create a new package if alt.toml doesn't exist
        println!("No alt.toml found. Creating one...");
        let package_name = std::env::current_dir()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| "althread-project".to_string());
        package::Package::new(package_name, "0.1.0".to_string())
    };

    println!(
        "Adding remote dependency: {} ({})",
        dep_info.name, dep_info.url
    );

    // Add dependency - use the full URL as the key
    let dep_spec = if dep_info.version == "latest" {
        package::DependencySpec::Simple("*".to_string())
    } else {
        package::DependencySpec::Simple(dep_info.version.clone())
    };

    if cli_args.dev {
        package.add_dev_dependency(dep_info.url.clone(), dep_spec); // Use URL as key
    } else {
        package.add_dependency(dep_info.url.clone(), dep_spec); // Use URL as key
    }

    // Save updated package
    if let Err(e) = package.save_to_path(alt_toml_path) {
        eprintln!("Error saving alt.toml: {}", e);
        std::process::exit(1);
    }

    println!(
        "✓ Added {} to {} dependencies",
        dep_info.url,
        if cli_args.dev { "dev" } else { "runtime" }
    );
    println!("  Run 'althread install' to fetch the dependency");
}

pub fn remove_command(cli_args: &RemoveCommand) {
    println!("Removing dependency: {}", cli_args.dependency);

    let alt_toml_path = Path::new("alt.toml");

    if !alt_toml_path.exists() {
        eprintln!("Error: No alt.toml found in current directory.");
        exit(1);
    }

    let mut package = match package::Package::load_from_path(alt_toml_path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Error reading alt.toml: {}", e);
            exit(1);
        }
    };

    let removed = package.remove_dependency(&cli_args.dependency);

    if !removed {
        eprintln!(
            "Error: Dependency '{}' not found in alt.toml.",
            cli_args.dependency
        );
        exit(1);
    }

    if let Err(e) = package.save_to_path(alt_toml_path) {
        eprintln!("Error saving alt.toml : {}", e);
        exit(1);
    }

    println!("✓ Removed dependency: {}", cli_args.dependency);

    if should_clean_cache() {
        if let Err(e) = clean_dependency_cache(&cli_args.dependency) {
            eprintln!("Warning: Failed to clean cache: {}", e);
        } else {
            println!("✓ Cleaned up cached files");
        }
    }
}

pub fn update_command(cli_args: &UpdateCommand) {
    let alt_toml_path = Path::new("alt.toml");

    if !alt_toml_path.exists() {
        eprintln!("Error: No alt.toml found in current directory.");
        exit(1);
    }

    let mut package = match Package::load_from_path(alt_toml_path) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Error reading alt.toml: {}", e);
            exit(1);
        }
    };

    let dependencies_to_update = if let Some(specific_dep) = &cli_args.dependency {
        // Update only the specified dependency
        vec![specific_dep.clone()]
    } else {
        // Update all dependencies
        let mut all_deps = package.dependencies.keys().cloned().collect::<Vec<_>>();
        all_deps.extend(package.dev_dependencies.keys().cloned());
        all_deps
    };

    if dependencies_to_update.is_empty() {
        println!("No dependencies to update.");
        return;
    }

    println!("Updating {} dependencies...", dependencies_to_update.len());

    let mut updated_count = 0;

    for dep_name in dependencies_to_update {
        match update_single_dependency(&mut package, &dep_name) {
            Ok(updated) => {
                if updated {
                    updated_count += 1;
                    println!("✓ Updated {}", dep_name);
                } else {
                    println!("- {} already up to date", dep_name);
                }
            }
            Err(e) => {
                eprintln!("✗ Failed to update {}: {}", dep_name, e);
            }
        }
    }

    if updated_count > 0 {
        // Save the updated package
        if let Err(e) = package.save_to_path(alt_toml_path) {
            eprintln!("Error saving alt.toml: {}", e);
            exit(1);
        }

        println!("✓ Updated {} dependencies in alt.toml", updated_count);
        println!(" Run 'althread install' to fetch the updated dependencies");
    } else {
        println!("All dependencies are already up to date.");
    }
}

pub fn install_command(cli_args: &InstallCommand) {
    let alt_toml_path = Path::new("alt.toml");

    if !alt_toml_path.exists() {
        eprintln!(
            "Error: No alt.toml found. Run 'althread init' or 'althread add <dependency>' first."
        );
        exit(1);
    }

    let mut package = load_package_or_exit(alt_toml_path);

    println!(
        "Installing dependencies for package '{}'...",
        package.package.name
    );

    // Check if there are any dependencies to install
    let dep_count = package.dependencies.len() + package.dev_dependencies.len();
    if dep_count == 0 {
        println!("No dependencies to install.");
        return;
    }

    // Use the resolver to handle both resolution and installation in a single pass
    let mut resolver = resolver::DependencyResolver::new();
    match resolver.resolve_and_install_dependencies(&package, cli_args.force) {
        Ok((resolved_deps, version_changes)) => {
            // Update package versions if needed
            if !version_changes.is_empty() {
                update_package_versions(&mut package, &version_changes);
                save_package_or_exit(&package, alt_toml_path);
                println!("✓ Updated alt.toml with actual versions");
            }

            // Display results
            println!(
                "✓ Successfully installed {} dependencies:",
                resolved_deps.len()
            );
            for resolved in &resolved_deps {
                println!("  - {}@{}", resolved.name, resolved.version);
            }

            if !resolved_deps.is_empty() {
                println!("✓ Dependency resolution successful");
                println!(
                    "  Resolved {} total dependencies (including transitive)",
                    resolved_deps.len()
                );

                // Show resolved dependencies
                for resolved in &resolved_deps {
                    println!("  {} @ {}", resolved.name, resolved.version);
                }
            }
        }
        Err(e) => {
            eprintln!("Error during dependency resolution and installation: {}", e);
            exit(1);
        }
    }
}

// Helper functions to reduce repetitive code
fn load_package_or_exit(alt_toml_path: &Path) -> Package {
    match Package::load_from_path(alt_toml_path) {
        Ok(package) => package,
        Err(e) => {
            eprintln!("Error reading alt.toml: {}", e);
            exit(1);
        }
    }
}

fn save_package_or_exit(package: &Package, alt_toml_path: &Path) {
    if let Err(e) = package.save_to_path(alt_toml_path) {
        eprintln!("Error saving alt.toml: {}", e);
        exit(1);
    }
}

fn update_package_versions(package: &mut Package, version_changes: &[(String, String, String)]) {
    println!("Updating alt.toml with actual versions used...");

    for (dep_url, original_version, actual_version) in version_changes {
        println!("  {}: {} -> {}", dep_url, original_version, actual_version);

        let new_spec = if package.dependencies.contains_key(dep_url) {
            match package.dependencies.get(dep_url).unwrap() {
                DependencySpec::Simple(_) => DependencySpec::Simple(actual_version.clone()),
                DependencySpec::Detailed {
                    features, optional, ..
                } => DependencySpec::Detailed {
                    version: actual_version.clone(),
                    features: features.clone(),
                    optional: *optional,
                },
            }
        } else {
            match package.dev_dependencies.get(dep_url).unwrap() {
                DependencySpec::Simple(_) => DependencySpec::Simple(actual_version.clone()),
                DependencySpec::Detailed {
                    features, optional, ..
                } => DependencySpec::Detailed {
                    version: actual_version.clone(),
                    features: features.clone(),
                    optional: *optional,
                },
            }
        };

        if package.dependencies.contains_key(dep_url) {
            package.dependencies.insert(dep_url.clone(), new_spec);
        } else {
            package.dev_dependencies.insert(dep_url.clone(), new_spec);
        }
    }
}

fn should_clean_cache() -> bool {
    print!("Remove cached files for this dependency? (y/N): ");
    stdout().flush().unwrap();

    let mut input = String::new();
    stdin().read_line(&mut input).unwrap();

    let input = input.trim().to_lowercase();
    input == "y" || input == "yes"
}

fn clean_dependency_cache(dependency: &str) -> Result<(), Box<dyn Error>> {
    let home_dir = var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let cache_dir = PathBuf::from(home_dir).join(".althread/cache");

    // if the dependency is a URL like "github.com/user/repo"
    let sanitized_url = dependency.replace("://", "/");
    let dep_cache_dir = cache_dir.join(&sanitized_url);

    if dep_cache_dir.exists() {
        remove_dir_all(&dep_cache_dir)?;
        println!("✓ Removed cache directory: {}", dep_cache_dir.display());
    } else {
        println!("  No cache found for dependency: {}", dependency);
    }

    Ok(())
}

fn update_single_dependency(package: &mut Package, dep_name: &str) -> Result<bool, Box<dyn Error>> {
    println!("Checking {} for updates...", dep_name);

    // Check if the dependency is present
    let current_spec = package
        .dependencies
        .get(dep_name)
        .or_else(|| package.dev_dependencies.get(dep_name));

    let current_spec = match current_spec {
        Some(spec) => spec,
        None => {
            return Err(format!("Dependency '{}' not found in alt.toml", dep_name).into());
        }
    };

    let current_version = match current_spec {
        DependencySpec::Simple(v) => v,
        DependencySpec::Detailed { version, .. } => version,
    };

    println!("  Current version: {}", current_version);

    let latest_version = match resolver::VersionResolver::get_latest_version_from_repo(dep_name) {
        Ok(version) => {
            println!("  Latest version: {}", version);
            version
        }
        Err(e) => {
            println!("  Warning: Could not check the latest version: {}", e);
            return Ok(false);
        }
    };

    let needs_update = should_update_dependency(current_version, &latest_version);

    if needs_update {
        println!(
            "  Update available: {} -> {}",
            current_version, latest_version
        );

        let new_spec = match current_spec {
            DependencySpec::Simple(_) => DependencySpec::Simple(latest_version),
            DependencySpec::Detailed {
                features, optional, ..
            } => DependencySpec::Detailed {
                version: latest_version,
                features: features.clone(),
                optional: *optional,
            },
        };

        if package.dependencies.contains_key(dep_name) {
            package.dependencies.insert(dep_name.to_string(), new_spec);
        } else {
            package
                .dev_dependencies
                .insert(dep_name.to_string(), new_spec);
        }

        Ok(true)
    } else {
        println!("  No update needed");
        Ok(false)
    }
}

fn should_update_dependency(current: &str, latest: &str) -> bool {
    // If both are the same, no update needed
    if current == latest {
        return false;
    }

    // If current is * or 'latest', and latest is also 'latest', no update needed
    if (current == "*" || current == "latest") && latest == "latest" {
        return false;
    }

    // If current is * or 'latest', and we have a specific version (tag or commit), update
    if (current == "*" || current == "latest") && latest != "latest" {
        return true;
    }

    // Check if we're dealing with commit hashes (8 character hex strings)
    let current_is_commit = is_commit_hash(current);
    let latest_is_commit = is_commit_hash(latest);

    // If both are commit hashes, they're different commits, so update
    if current_is_commit && latest_is_commit {
        return true;
    }

    // If current is a commit hash and latest is a tag, update to the tag
    if current_is_commit && !latest_is_commit {
        return true;
    }

    // If current is a tag and latest is a commit hash, update to the commit
    if !current_is_commit && latest_is_commit {
        return true;
    }

    // If we have specific semantic versions, compare them
    if let (Ok(current_ver), Ok(latest_ver)) = (
        resolver::VersionResolver::parse_version_tag(current),
        resolver::VersionResolver::parse_version_tag(latest),
    ) {
        return latest_ver > current_ver;
    }

    // If we can't parse versions, but they're different, consider it an update
    current != latest
}

fn is_commit_hash(s: &str) -> bool {
    // A commit hash is typically 8 characters (short hash) or 40 characters (full hash)
    // and contains only hexadecimal characters
    (s.len() == 8 || s.len() == 40) && s.chars().all(|c| c.is_ascii_hexdigit())
}
