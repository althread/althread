/**
 * Execution controller.
 *
 * Owns the result of "Run", "Check" and "Step", so that the components only have
 * to render it. The three actions give a trace: an initial state and steps. The
 * cursor selects one of its states, and every view shows the execution at the
 * cursor.
 */

import { type FormattedError, formatAlthreadError } from "@utils/error";
import {
	contentVersion,
	loadFileContent,
	loadSetting,
	STORAGE_KEYS,
	saveSetting,
} from "@utils/storage";
import { Cancelled, workerClient } from "@utils/workerClient";
import { batch, createEffect, createMemo, createSignal, on } from "solid-js";
import type {
	BlockedProcess,
	CheckedProperty,
	CheckResult,
	GraphNode,
	MessageFlowEvent,
	RunResult,
	RuntimeErrorInfo,
	SourceLine,
	StepStatus,
	TraceStep,
	VMState,
} from "../types/vm-state";
import type { CheckOptions, Program, Progress } from "../workers/protocol";

export const MAX_RUN_STEPS = 1_000;
export const DEFAULT_MAX_STATES = 100_000;
/** Above, the graph may not fit in the memory of a browser tab. */
export const LARGEST_MAX_STATES = 1_000_000;

export type ExecutionAction = "run" | "check" | "step";
export type ResultTab =
	| "step"
	| "console"
	| "execution"
	| "messages"
	| "states";

export type StatusTone = "neutral" | "busy" | "success" | "warning" | "error";

export interface ExecutionStatus {
	tone: StatusTone;
	icon: string;
	title: string;
	detail?: string;
}

/** The state shown by the inspector. */
export interface InspectedState {
	title: string;
	subtitle?: string;
	state: VMState;
}

/** The files a result was computed from. */
interface Origin {
	filePath: string;
	sources: Record<string, string>;
}

interface ExecutionDeps {
	/** Returns the program of the active file, or null if it is not executable. */
	getProgram: () => Program | null;
}

const plural = (n: number, word: string) =>
	`${n.toLocaleString()} ${word}${n === 1 ? "" : "s"}`;

const describeTime = (ms: number) =>
	ms < 1000
		? `${Math.max(1, Math.round(ms))} ms`
		: `${(ms / 1000).toFixed(1)} s`;

/** The files of a program, with their content when it was executed. */
const originOf = (program: Program, files: string[]): Origin => ({
	filePath: program.filePath,
	sources: Object.fromEntries(
		[program.filePath, ...files].map((path) => [
			path,
			path === program.filePath ? program.source : (program.files[path] ?? ""),
		]),
	),
});

const verifiedTitle = (properties: CheckedProperty[]) => {
	if (properties.length === 0) return "Every state was explored";
	if (properties.every(({ kind }) => kind === "deadlock")) return "No deadlock";
	return "All the properties hold";
};

const violationTitle = (property: CheckedProperty | undefined) => {
	switch (property?.kind) {
		case "deadlock":
			return "Deadlock found";
		case "invariant":
			return "Invariant violated";
		default:
			return "Property violated";
	}
};

export function createExecutionController(deps: ExecutionDeps) {
	// ---- What was executed -------------------------------------------------

	/** The action whose result is displayed. */
	const [mode, setMode] = createSignal<ExecutionAction | null>(null);
	const [busy, setBusy] = createSignal<ExecutionAction | null>(null);
	const [progress, setProgress] = createSignal<Progress | null>(null);
	const [finalStatus, setFinalStatus] = createSignal<ExecutionStatus | null>(
		null,
	);
	const [origin, setOrigin] = createSignal<Origin | null>(null);
	const [error, setError] = createSignal<FormattedError | null>(null);
	const [activeTab, setActiveTab] = createSignal<ResultTab>("console");

	const [checkOptions, storeCheckOptions] = createSignal<CheckOptions>(
		loadSetting(STORAGE_KEYS.CHECK_OPTIONS, {
			maxStates: DEFAULT_MAX_STATES,
			deadlocks: true,
		}),
	);
	const setCheckOptions = (options: Partial<CheckOptions>) => {
		const next = { ...checkOptions(), ...options };
		storeCheckOptions(next);
		saveSetting(STORAGE_KEYS.CHECK_OPTIONS, next);
	};

	/** The files of the result that changed since. */
	const changedFiles = createMemo(
		() => {
			contentVersion();
			return Object.entries(origin()?.sources ?? {})
				.filter(([path, source]) => loadFileContent(path) !== source)
				.map(([path]) => path);
		},
		[] as string[],
		// This is computed each time a key is pressed in the editor.
		{ equals: (a, b) => a.join("\n") === b.join("\n") },
	);

	// ---- The trace ---------------------------------------------------------

	const [initial, setInitial] = createSignal<VMState | null>(null);
	const [steps, setSteps] = createSignal<TraceStep[]>([]);
	/** The number of steps executed in the displayed state. */
	const [cursor, setCursor] = createSignal(0);
	const [blocked, setBlocked] = createSignal<BlockedProcess[]>([]);

	const messages = createMemo<MessageFlowEvent[]>(() =>
		steps().flatMap((step) => step.messages),
	);
	const currentStep = (): TraceStep | undefined => steps()[cursor() - 1];

	/** The program of each process of the trace, by process identifier. */
	const processNames = createMemo(() => {
		const names = new Map<number, string>();
		// The last state is not enough: `exit()` removes the processes.
		for (const state of [initial(), ...steps().map((step) => step.state)])
			for (const process of state?.locals ?? [])
				names.set(process.pid, process.name);
		return names;
	});

	// ---- The state graph ---------------------------------------------------

	const [checked, setChecked] = createSignal<CheckResult | null>(null);
	/** The states of the graph that are displayed. */
	const [graphNodes, setGraphNodes] = createSignal<GraphNode[]>([]);
	/** A state picked in the graph, that is not on the counterexample. */
	const [pickedState, setPickedState] = createSignal<number | null>(null);

	/** The state of the graph that is inspected. */
	const selectedState = createMemo(() => {
		const result = checked();
		if (!result) return null;
		return pickedState() ?? result.path[cursor()] ?? null;
	});

	const nodesById = createMemo(
		() => new Map(graphNodes().map((node) => [node.id, node])),
	);

	/** The successors of a state that are not displayed. */
	const hiddenSuccessors = (state: number): number[] => {
		const nodes = nodesById();
		const successors = nodes.get(state)?.successors ?? [];
		return [...new Set(successors.map((successor) => successor.to))].filter(
			(successor) => !nodes.has(successor),
		);
	};

	/** Display more states of the graph. */
	const showStates = async (states: number[]) => {
		const result = checked();
		const missing = states.filter((state) => !nodesById().has(state));
		if (!result || missing.length === 0) return;
		try {
			const nodes = await workerClient.states(missing);
			if (checked() !== result) return;
			const known = nodesById();
			setGraphNodes([
				...graphNodes(),
				...nodes.filter((node) => !known.has(node.id)),
			]);
		} catch (e) {
			if (!(e instanceof Cancelled))
				console.error("Cannot display more states:", e);
		}
	};

	// The counterexample of a large graph can be longer than what is displayed.
	createEffect(
		on(selectedState, (state) => {
			if (state !== null) showStates([state]);
		}),
	);

	const inspected = createMemo<InspectedState | null>(() => {
		const picked = pickedState();
		if (picked !== null) {
			const node = nodesById().get(picked);
			return node
				? {
						title: `State ${node.id}`,
						subtitle: `depth ${node.level}`,
						state: node.state,
					}
				: null;
		}
		const state = currentStep()?.state ?? initial();
		if (!state) return null;
		return cursor() === 0
			? { title: "Initial state", state }
			: { title: `After step ${cursor()}`, state };
	});

	// ---- Step-by-step execution --------------------------------------------

	const [stepStatus, setStepStatus] = createSignal<StepStatus | null>(null);
	/** True while the worker executes or undoes a step. */
	let stepPending = false;

	// ---- Status ------------------------------------------------------------

	const status = createMemo<ExecutionStatus | null>(() => {
		switch (busy()) {
			case "run":
				return { tone: "busy", icon: "loading", title: "Running…" };
			case "step":
				return { tone: "busy", icon: "loading", title: "Starting…" };
			case "check": {
				const current = progress();
				return {
					tone: "busy",
					icon: "loading",
					title: "Exploring the reachable states…",
					detail: current
						? `${plural(current.states, "state")} found, ${current.pending.toLocaleString()} left to explore · depth ${current.depth}`
						: `Up to ${plural(checkOptions().maxStates, "state")}.`,
				};
			}
			default:
				return finalStatus();
		}
	});

	// ---- Transitions -------------------------------------------------------

	const clear = () =>
		batch(() => {
			setMode(null);
			setProgress(null);
			setFinalStatus(null);
			setOrigin(null);
			setError(null);
			setInitial(null);
			setSteps([]);
			setCursor(0);
			setBlocked([]);
			setChecked(null);
			setGraphNodes([]);
			setPickedState(null);
			setStepStatus(null);
		});

	const reset = () => {
		clear();
		setActiveTab("console");
	};

	const showError = (e: unknown, program: Program) => {
		const info = e as Partial<RuntimeErrorInfo> | undefined;
		const path = info?.pos?.file_path || program.filePath;
		const source =
			path === program.filePath ? program.source : program.files[path];
		setError(formatAlthreadError(e, source));
	};

	/**
	 * Execute an action of the worker on the active file, then display its
	 * result. Any error is displayed too.
	 */
	const perform = async <T>(
		action: ExecutionAction,
		request: (program: Program) => Promise<T>,
		onResult: (result: T, program: Program, time: number) => void,
	) => {
		const program = deps.getProgram();
		if (!program || busy()) return;
		batch(() => {
			clear();
			setMode(action);
			setBusy(action);
			setOrigin(originOf(program, []));
			if (action === "check") setActiveTab("states");
		});
		const start = performance.now();
		try {
			const result = await request(program);
			batch(() => {
				setBusy(null);
				onResult(result, program, performance.now() - start);
			});
		} catch (e) {
			batch(() => {
				setBusy(null);
				if (e instanceof Cancelled) {
					clear();
					setFinalStatus({
						tone: "neutral",
						icon: "circle-slash",
						title: "Stopped",
					});
					return;
				}
				console.error("Execution error:", e);
				showError(e, program);
				setFinalStatus({
					tone: "error",
					icon: "error",
					title: "The program cannot be executed",
				});
			});
		}
	};

	/** Stop the action that is running. */
	const cancel = () => {
		if (busy()) workerClient.cancel();
	};

	// ---- Run ---------------------------------------------------------------

	const showRun = (result: RunResult, program: Program) => {
		const count = result.trace.steps.length;
		setOrigin(originOf(program, result.files));
		setInitial(result.trace.initial);
		setSteps(result.trace.steps);
		setCursor(count);
		setBlocked(result.blocked);
		setActiveTab("console");
		switch (result.outcome) {
			case "finished":
				setFinalStatus({
					tone: "success",
					icon: "pass",
					title: "Program finished",
					detail: `${plural(count, "step")} executed, in one random order. “Check” tries every order.`,
				});
				break;
			case "deadlock":
				setFinalStatus({
					tone: "warning",
					icon: "debug-pause",
					title: "Deadlock",
					detail: `Every remaining process is blocked after ${plural(count, "step")}.`,
				});
				break;
			case "step_limit":
				setFinalStatus({
					tone: "warning",
					icon: "watch",
					title: "Step limit reached",
					detail: `Stopped after ${plural(count, "step")}. The program may not terminate.`,
				});
				break;
			case "error":
				showError(result.error, program);
				setFinalStatus({
					tone: "error",
					icon: "error",
					title:
						result.error?.error_type === "InvariantError"
							? "Invariant violated"
							: "Runtime error",
					detail: `After ${plural(count, "step")}.`,
				});
		}
	};

	const run = () =>
		perform(
			"run",
			(program) => workerClient.run(program, MAX_RUN_STEPS),
			showRun,
		);

	// ---- Check -------------------------------------------------------------

	const showCheck = (result: CheckResult, program: Program, time: number) => {
		setOrigin(originOf(program, result.files));
		setChecked(result);
		setGraphNodes(result.nodes);
		setBlocked(result.blocked);
		if (result.trace) {
			setInitial(result.trace.initial);
			setSteps(result.trace.steps);
			// Show where the problem happens. The timeline leads to it.
			setCursor(result.trace.steps.length);
		} else {
			setPickedState(result.nodes[0]?.id ?? null);
		}
		const explored = `${plural(result.state_count, "state")} explored in ${describeTime(time)}`;
		switch (result.verdict) {
			case "verified":
				setFinalStatus({
					tone: "success",
					icon: "pass",
					title: verifiedTitle(result.properties),
					detail: `In every execution · ${explored}.`,
				});
				break;
			case "violated":
				setFinalStatus({
					tone: "error",
					icon: "error",
					title: violationTitle(
						result.properties[result.violated_property ?? -1],
					),
					detail: `Counterexample of ${plural(steps().length, "step")} · ${explored}.`,
				});
				break;
			case "inconclusive":
				setFinalStatus({
					tone: "warning",
					icon: "warning",
					title: "Inconclusive",
					detail: `No violation in the first ${plural(result.state_count, "state")}, but there are more. Explored in ${describeTime(time)}.`,
				});
		}
	};

	const check = (options: Partial<CheckOptions> = {}) => {
		if (busy()) return;
		setCheckOptions(options);
		return perform(
			"check",
			(program) => workerClient.check(program, checkOptions(), setProgress),
			showCheck,
		);
	};

	// ---- Step by step ------------------------------------------------------

	const showStepStatus = (next: StepStatus, program: Program) => {
		const count = steps().length;
		setStepStatus(next);
		setBlocked(next.blocked);
		setCursor(count);
		setPickedState(null);
		setError(null);
		if (next.error) {
			showError(next.error, program);
			setFinalStatus({
				tone: "error",
				icon: "error",
				title:
					next.error.error_type === "InvariantError"
						? "Invariant violated"
						: "Runtime error",
				detail: `After ${plural(count, "step")}.`,
			});
		} else if (next.blocked.length > 0) {
			setFinalStatus({
				tone: "warning",
				icon: "debug-pause",
				title: "Deadlock",
				detail: `Every remaining process is blocked after ${plural(count, "step")}.`,
			});
		} else if (next.choices.length === 0) {
			setFinalStatus({
				tone: "success",
				icon: "pass",
				title: "Program finished",
				detail: `${plural(count, "step")} executed.`,
			});
		} else {
			setFinalStatus({
				tone: "neutral",
				icon: "debug-step-over",
				title: "Step-by-step execution",
				detail: `${plural(next.choices.length, "possible next step")}.`,
			});
		}
	};

	let stepProgram: Program | null = null;

	const startSteps = () =>
		perform(
			"step",
			(program) => workerClient.startSteps(program),
			(start, program) => {
				stepProgram = program;
				setOrigin(originOf(program, start.files));
				setInitial(start.initial);
				setActiveTab("step");
				showStepStatus(start.status, program);
			},
		);

	/** Send a request of the step-by-step execution, one at a time. */
	const updateSteps = async (request: () => Promise<void>) => {
		if (mode() !== "step" || busy() || stepPending) return;
		stepPending = true;
		try {
			await request();
		} catch (e) {
			if (e instanceof Cancelled || !stepProgram) return;
			console.error("Step error:", e);
			showError(e, stepProgram);
		} finally {
			stepPending = false;
		}
	};

	/** Execute one of the choices of the last state. */
	const executeStep = (choice: number) =>
		updateSteps(async () => {
			const program = stepProgram;
			const update = await workerClient.step(choice);
			if (mode() !== "step" || !program || program !== stepProgram) return;
			batch(() => {
				setSteps([...steps(), update.step]);
				showStepStatus(update.status, program);
			});
		});

	/** Go back to the state after `count` steps, to continue from there. */
	const rewindSteps = (count: number) =>
		updateSteps(async () => {
			if (count < 0 || count >= steps().length) return;
			const program = stepProgram;
			const next = await workerClient.rewind(count);
			if (mode() !== "step" || !program || program !== stepProgram) return;
			batch(() => {
				setSteps(steps().slice(0, count));
				showStepStatus(next, program);
			});
		});

	// ---- Navigation --------------------------------------------------------

	/** Show the execution after `count` steps. */
	const selectStep = (count: number) => {
		if (!initial()) return;
		batch(() => {
			setPickedState(null);
			setCursor(Math.max(0, Math.min(count, steps().length)));
		});
	};

	/** Show a state of the graph. On the counterexample, the cursor moves to it. */
	const selectState = (state: number | null) => {
		if (state === null || state === selectedState()) return;
		const path = checked()?.path ?? [];
		const index = path.indexOf(state);
		if (index >= 0) selectStep(index);
		else setPickedState(state);
	};

	// ---- Source code -------------------------------------------------------

	const sourceText = ({ file, line }: SourceLine): string =>
		origin()?.sources[file]?.split("\n")[line - 1]?.trim() ?? "";

	return {
		// result
		mode,
		busy,
		progress,
		status,
		error,
		origin,
		changedFiles,
		activeTab,
		setActiveTab,
		// options
		checkOptions,
		setCheckOptions,
		// trace
		hasTrace: () => initial() !== null,
		steps,
		cursor,
		currentStep,
		messages,
		processNames,
		blocked,
		inspected,
		// graph
		checked,
		graphNodes,
		selectedState,
		pickedState,
		hiddenSuccessors,
		showStates,
		// step by step
		stepStatus,
		// source code
		sourceText,
		// actions
		run,
		check,
		cancel,
		reset,
		startSteps,
		executeStep,
		rewindSteps,
		selectStep,
		selectState,
	};
}

export type ExecutionController = ReturnType<typeof createExecutionController>;
