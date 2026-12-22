import VMStateInspector from "@components/graph/VMStateInspector";
import InteractiveChoices from "@components/interactive/InteractiveChoices";
import Resizable from "@corvu/resizable";
import type {
	ExecutionAction,
	ExecutionController,
	ResultTab,
} from "@hooks/useExecution";
import { buildStateGraph } from "@utils/graphBuilders";
import {
	createMemo,
	For,
	type JSX,
	lazy,
	Match,
	onCleanup,
	onMount,
	Show,
	Switch,
} from "solid-js";
import type { SourceLine } from "../../types/vm-state";
import Console from "./Console";
import StepList from "./StepList";
import Summary from "./Summary";
import Timeline from "./Timeline";
import "./ResultsPanel.css";

// vis-network is heavy: only load the graphs when they are displayed.
const Graph = lazy(() => import("@components/graph/Graph"));
const MessageGraph = lazy(() => import("@components/graph/MessageGraph"));

/** Where the results are displayed, relative to the editor. */
export type ResultsLayout = "right" | "bottom";

interface ResultsPanelProps {
	exec: ExecutionController;
	layout: ResultsLayout;
	theme: "dark" | "light";
	canExecute: boolean;
	/** True to suggest checking the program of the first visit. */
	suggestCheck: boolean;
	shortcuts: Partial<Record<ExecutionAction, string>>;
	onExecute: (action: ExecutionAction) => void;
	onOpenLine: (file: string, line?: number, column?: number) => void;
	/** Highlight the lines of the hovered choice. */
	onPreviewLines: (lines: SourceLine[] | null) => void;
	/** Highlight the lines of the transition clicked in the graph. */
	onEdgeLines: (lines: SourceLine[] | null) => void;
}

const TAB_LABELS: Record<ResultTab, { label: string; icon: string }> = {
	step: { label: "Next step", icon: "debug-step-over" },
	console: { label: "Console", icon: "terminal" },
	execution: { label: "Execution", icon: "list-ordered" },
	messages: { label: "Messages", icon: "send" },
	states: { label: "States", icon: "type-hierarchy-sub" },
};

const ACTIONS: {
	action: ExecutionAction;
	label: string;
	icon: string;
	description: string;
}[] = [
	{
		action: "run",
		label: "Run",
		icon: "play",
		description: "Execute the program once, in a random order.",
	},
	{
		action: "check",
		label: "Check",
		icon: "workspace-trusted",
		description:
			"Try every possible order, to find deadlocks and violated properties.",
	},
	{
		action: "step",
		label: "Step",
		icon: "debug-step-over",
		description: "Choose yourself which process executes next.",
	},
];

const isEditable = (target: EventTarget | null) =>
	target instanceof HTMLElement &&
	(["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName) ||
		target.isContentEditable);

function EmptyState(props: {
	icon: string;
	title: string;
	children?: JSX.Element;
}) {
	return (
		<div class="results-empty">
			<i class={`codicon codicon-${props.icon}`} />
			<h4>{props.title}</h4>
			<Show when={props.children}>
				<p>{props.children}</p>
			</Show>
		</div>
	);
}

export default function ResultsPanel(props: ResultsPanelProps) {
	const exec = props.exec;

	const tabs = (): ResultTab[] => {
		if (!exec.hasTrace()) return exec.checked() ? ["states"] : [];
		return [
			...(exec.mode() === "step" ? (["step"] as const) : []),
			"console",
			"execution",
			"messages",
			"states",
		];
	};

	const stateGraph = createMemo(() =>
		buildStateGraph(exec.graphNodes(), exec.checked()?.path ?? []),
	);

	// ← / → move along the timeline, unless the user is typing somewhere.
	onMount(() => {
		const onKeyDown = (event: KeyboardEvent) => {
			if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
			if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey)
				return;
			if (event.defaultPrevented || isEditable(event.target)) return;
			// The handles between the panels also use the arrow keys.
			if ((event.target as Element | null)?.closest?.("[role=separator]"))
				return;
			if (!exec.hasTrace()) return;
			event.preventDefault();
			exec.selectStep(exec.cursor() + (event.key === "ArrowRight" ? 1 : -1));
		};
		window.addEventListener("keydown", onKeyDown);
		onCleanup(() => window.removeEventListener("keydown", onKeyDown));
	});

	const Inspector = () => (
		<VMStateInspector
			inspected={exec.inspected()}
			onOpenLine={(location) => props.onOpenLine(location.file, location.line)}
		/>
	);

	const States = () => (
		<Show when={exec.checked()} fallback={<Inspector />}>
			{(result) => (
				<Resizable
					orientation={props.layout === "right" ? "vertical" : "horizontal"}
					class="states-layout"
				>
					<Resizable.Panel initialSize={0.4} minSize={0.15} class="states-pane">
						<Inspector />
					</Resizable.Panel>
					<Resizable.Handle
						class="Resizable-handle"
						aria-label="Resize the state inspector"
					/>
					<Resizable.Panel initialSize={0.6} minSize={0.15} class="states-pane">
						<Graph
							graph={stateGraph()}
							stateCount={result().state_count}
							theme={props.theme}
							selected={exec.selectedState()}
							onSelect={exec.selectState}
							onExpand={(state) =>
								exec.showStates(exec.hiddenSuccessors(state))
							}
							onEdgeSelect={(edge) =>
								props.onEdgeLines(edge?.lines.length ? edge.lines : null)
							}
						/>
					</Resizable.Panel>
				</Resizable>
			)}
		</Show>
	);

	const Welcome = () => (
		<div class="results-welcome">
			<Show when={props.suggestCheck}>
				<div class="welcome-suggestion">
					<h4>Can this program lose an increment?</h4>
					<p>
						It works in most executions, but not in all of them. Check it to see
						the steps that lead to the problem.
					</p>
					<button
						type="button"
						class="vscode-button primary"
						onClick={() => props.onExecute("check")}
					>
						<i class="codicon codicon-workspace-trusted" />
						Check this program
					</button>
				</div>
			</Show>
			<For each={ACTIONS}>
				{({ action, label, icon, description }) => (
					<button
						type="button"
						class="welcome-action"
						disabled={!props.canExecute}
						onClick={() => props.onExecute(action)}
					>
						<i class={`codicon codicon-${icon}`} />
						<span>
							<strong>{label}</strong>
							<Show when={props.shortcuts[action]}>
								<kbd>{props.shortcuts[action]}</kbd>
							</Show>
							<span class="welcome-description">{description}</span>
						</span>
					</button>
				)}
			</For>
		</div>
	);

	return (
		<div
			class="execution-content"
			classList={{ wide: props.layout === "bottom" }}
		>
			<Summary
				exec={exec}
				onOpenLine={props.onOpenLine}
				onRepeat={() => {
					const mode = exec.mode();
					if (mode) props.onExecute(mode);
				}}
			/>

			<Show when={!exec.busy() && exec.mode() === null}>
				<Welcome />
			</Show>

			<Show when={tabs().length > 0}>
				<div class="results-views">
					<Show when={exec.hasTrace()}>
						<Timeline exec={exec} onOpenLine={props.onOpenLine} />
					</Show>
					<Show when={tabs().length > 1}>
						<div class="tab" role="tablist" aria-label="Views of the execution">
							<For each={tabs()}>
								{(tab) => (
									<button
										type="button"
										role="tab"
										aria-selected={exec.activeTab() === tab}
										class="tab_button"
										classList={{ active: exec.activeTab() === tab }}
										onClick={() => exec.setActiveTab(tab)}
									>
										<i class={`codicon codicon-${TAB_LABELS[tab].icon}`} />
										<span>{TAB_LABELS[tab].label}</span>
									</button>
								)}
							</For>
						</div>
					</Show>
					<div class="tab-content">
						<Switch>
							<Match when={exec.activeTab() === "step"}>
								<InteractiveChoices
									exec={exec}
									onPreviewLines={props.onPreviewLines}
								/>
							</Match>
							<Match when={exec.activeTab() === "execution"}>
								<StepList exec={exec} />
							</Match>
							<Match when={exec.activeTab() === "messages"}>
								<Show
									when={exec.messages().length > 0}
									fallback={
										<EmptyState icon="send" title="No messages">
											The messages exchanged through channels are drawn here.
										</EmptyState>
									}
								>
									<MessageGraph
										events={exec.messages()}
										processNames={exec.processNames()}
										cursor={exec.cursor()}
										onSelectStep={exec.selectStep}
										theme={props.theme}
									/>
								</Show>
							</Match>
							<Match when={exec.activeTab() === "states"}>
								<States />
							</Match>
							<Match when={exec.activeTab() === "console"}>
								<Show
									when={exec.steps().some((step) => step.output.length > 0)}
									fallback={
										<EmptyState icon="terminal" title="No output">
											The program did not print anything.
										</EmptyState>
									}
								>
									<Console exec={exec} />
								</Show>
							</Match>
						</Switch>
					</div>
				</div>
			</Show>
		</div>
	);
}
