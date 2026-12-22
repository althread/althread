//! The interpreter and the model checker for the online editor.

use std::{collections::HashMap, path::Path};

use althread::{
    checker::Progress, compiler::CompiledProject, error::AlthreadError,
    module_resolver::VirtualFileSystem,
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

mod check;
mod convert;
mod run;
mod steps;
mod types;

#[cfg(test)]
mod tests;

/// Convert to plain JavaScript objects (no `Map`).
fn to_js<T: Serialize>(value: &T) -> JsValue {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .expect("the values of the editor are serializable")
}

fn error_to_js(error: AlthreadError) -> JsValue {
    to_js(&convert::runtime_error(&error))
}

fn parse_files(files: JsValue) -> Result<HashMap<String, String>, JsValue> {
    serde_wasm_bindgen::from_value(files)
        .map_err(|e| JsValue::from_str(&format!("Failed to parse virtual filesystem: {e}")))
}

/// Compile the program and list its files: the main one and the imported ones.
fn compile_files(
    source: &str,
    file_path: &str,
    files: HashMap<String, String>,
) -> Result<(CompiledProject, Vec<String>), AlthreadError> {
    let mut sources = HashMap::from([(file_path.to_string(), source.to_string())]);
    let project = althread::parser::parse_ast(source, file_path)?.compile(
        Path::new(file_path),
        VirtualFileSystem::new(files),
        &mut sources,
    )?;
    let mut paths: Vec<String> = sources.into_keys().collect();
    paths.sort_unstable();
    Ok((project, paths))
}

#[wasm_bindgen]
pub fn initialize() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub fn compile(source: &str, file_path: &str, files: JsValue) -> Result<String, JsValue> {
    let (project, _) =
        compile_files(source, file_path, parse_files(files)?).map_err(error_to_js)?;
    Ok(project.to_string())
}

/// Execute one random interleaving.
#[wasm_bindgen(unchecked_return_type = "RunResult")]
pub fn run(
    source: &str,
    file_path: &str,
    files: JsValue,
    max_steps: usize,
) -> Result<JsValue, JsValue> {
    let files = parse_files(files)?;
    let seed = fastrand::u64(0..(1 << 32));
    compile_files(source, file_path, files)
        .and_then(|program| run::run(program, seed, max_steps))
        .map(|result| to_js(&result))
        .map_err(error_to_js)
}

/// The result of a model checking, with the explored graph.
#[wasm_bindgen]
pub struct CheckSession(check::Check);

#[wasm_bindgen]
impl CheckSession {
    /// Explore the reachable states. `on_progress` receives the number of states
    /// found, the number of states left to explore and the depth.
    #[wasm_bindgen(constructor)]
    pub fn new(
        source: &str,
        file_path: &str,
        files: JsValue,
        max_states: Option<usize>,
        deadlocks: bool,
        #[wasm_bindgen(
            unchecked_param_type = "(states: number, pending: number, depth: number) => void"
        )]
        on_progress: &js_sys::Function,
    ) -> Result<CheckSession, JsValue> {
        let files = parse_files(files)?;
        let mut report = |progress: Progress| {
            // An error in the callback must not stop the exploration.
            let _ = on_progress.call3(
                &JsValue::NULL,
                &JsValue::from(progress.states),
                &JsValue::from(progress.pending),
                &JsValue::from(progress.depth),
            );
        };
        compile_files(source, file_path, files)
            .and_then(|program| {
                check::Check::new(program, max_states, deadlocks, Some(&mut report))
            })
            .map(CheckSession)
            .map_err(error_to_js)
    }

    #[wasm_bindgen(unchecked_return_type = "CheckResult")]
    pub fn result(&self) -> Result<JsValue, JsValue> {
        self.0
            .result()
            .map(|result| to_js(&result))
            .map_err(error_to_js)
    }

    /// Describe some states of the graph, that were not part of the result.
    #[wasm_bindgen(unchecked_return_type = "GraphNode[]")]
    pub fn states(&self, states: Vec<usize>) -> Result<JsValue, JsValue> {
        self.0
            .states(&states)
            .map(|nodes| to_js(&nodes))
            .map_err(error_to_js)
    }
}

/// An execution where the user chooses each step.
#[wasm_bindgen]
pub struct StepSession(steps::StepByStep);

#[wasm_bindgen]
impl StepSession {
    #[wasm_bindgen(constructor)]
    pub fn new(source: &str, file_path: &str, files: JsValue) -> Result<StepSession, JsValue> {
        compile_files(source, file_path, parse_files(files)?)
            .map(|program| StepSession(steps::StepByStep::new(program)))
            .map_err(error_to_js)
    }

    #[wasm_bindgen(unchecked_return_type = "StepSessionStart")]
    pub fn start(&self) -> Result<JsValue, JsValue> {
        self.0
            .start()
            .map(|start| to_js(&start))
            .map_err(error_to_js)
    }

    /// Execute one of the choices of the last status.
    #[wasm_bindgen(unchecked_return_type = "StepSessionUpdate")]
    pub fn step(&mut self, choice: usize) -> Result<JsValue, JsValue> {
        match self.0.step(choice) {
            Ok(Some(update)) => Ok(to_js(&update)),
            Ok(None) => Err(JsValue::from_str(&format!("There is no choice {choice}"))),
            Err(error) => Err(error_to_js(error)),
        }
    }

    /// Go back to the state after the first `steps` steps.
    #[wasm_bindgen(unchecked_return_type = "StepStatus")]
    pub fn rewind(&mut self, steps: usize) -> Result<JsValue, JsValue> {
        self.0
            .rewind(steps)
            .map(|status| to_js(&status))
            .map_err(error_to_js)
    }
}
