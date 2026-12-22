import type { InspectedState } from "@hooks/useExecution";
import {
	createEffect,
	createMemo,
	createSignal,
	createUniqueId,
	For,
	Show,
} from "solid-js";
import type { ChannelState, SourceLine, VMState } from "../../types/vm-state";
import GlobalsDisplay from "../shared/GlobalsDisplay";
import InFlightMessagesDisplay from "../shared/InFlightMessagesDisplay";
import ProcessStateCard from "../shared/ProcessStateCard";
import "../shared/Section.css";
import "./VMStateInspector.css";

interface VMStateInspectorProps {
	inspected: InspectedState | null;
	onOpenLine: (location: SourceLine) => void;
}

const signatureCache = new WeakMap<
	VMState,
	{ globals: string; messages: string }
>();

function getSignaturesFor(vm: VMState) {
	let sigs = signatureCache.get(vm);
	if (!sigs) {
		sigs = {
			globals: JSON.stringify(vm.globals),
			messages: JSON.stringify([vm.pending_deliveries, vm.waiting_send]),
		};
		signatureCache.set(vm, sigs);
	}
	return sigs;
}

export default function VMStateInspector(props: VMStateInspectorProps) {
	const processesId = `processes-${createUniqueId()}`;

	// All collapse state lives here so we can enforce "last open" guard
	const [globalsCollapsed, setGlobalsCollapsed] = createSignal(false);
	const [messagesCollapsed, setMessagesCollapsed] = createSignal(false);
	const [processesCollapsed, setProcessesCollapsed] = createSignal(false);

	const [globalsChanged, setGlobalsChanged] = createSignal(false);
	const [messagesChanged, setMessagesChanged] = createSignal(false);

	const state = createMemo(() => props.inspected?.state ?? null);

	const getChannelsForProcess = (pid: number): ChannelState[] => {
		const s = state();
		if (!s) return [];
		return s.channels.filter((ch: ChannelState) => ch.pid === pid);
	};

	// Auto-collapse sections if they are empty, but allow manual expansion.
	// We also track changes for those that are collapsed.
	let lastSeenGlobalsRaw = "";
	let lastSeenMessagesRaw = "";
	let initialized = false;
	let wasGlobalsCollapsed = false;
	let wasMessagesCollapsed = false;

	// Auto-collapse decisions effect
	createEffect(() => {
		const s = state();
		if (!s) return;

		const isGlobalsEmpty = Object.keys(s.globals).length === 0;
		const isMessagesEmpty =
			s.pending_deliveries.length === 0 && s.waiting_send.length === 0;

		// Default collapse purely on first selection. Preserve user choices afterwards.
		if (!initialized) {
			if (isGlobalsEmpty) setGlobalsCollapsed(true);
			if (isMessagesEmpty) setMessagesCollapsed(true);
		}

		initialized = true;
	});

	// Change tracking effect
	createEffect(() => {
		const s = state();
		if (!s) return;

		const currentGlobalsCollapsed = globalsCollapsed();
		const currentMessagesCollapsed = messagesCollapsed();

		const isGlobalsEmpty = Object.keys(s.globals).length === 0;
		const isMessagesEmpty =
			s.pending_deliveries.length === 0 && s.waiting_send.length === 0;

		// Globals change tracking
		if (!currentGlobalsCollapsed) {
			// Expanded: clear change indicator
			setGlobalsChanged(false);
		} else {
			// Collapsed: If just collapsed, snapshot state. Otherwise check if it changed.
			if (!wasGlobalsCollapsed) {
				lastSeenGlobalsRaw = getSignaturesFor(s).globals;
			} else if (!isGlobalsEmpty) {
				const currentGlobalsRaw = getSignaturesFor(s).globals;
				if (currentGlobalsRaw !== lastSeenGlobalsRaw) {
					setGlobalsChanged(true);
				}
			}
		}

		// Messages change tracking
		if (!currentMessagesCollapsed) {
			// Expanded: clear indicator
			setMessagesChanged(false);
		} else {
			// Collapsed: If just collapsed, snapshot state. Otherwise check if it changed.
			if (!wasMessagesCollapsed) {
				lastSeenMessagesRaw = getSignaturesFor(s).messages;
			} else if (!isMessagesEmpty) {
				const currentMessagesRaw = getSignaturesFor(s).messages;
				if (currentMessagesRaw !== lastSeenMessagesRaw) {
					setMessagesChanged(true);
				}
			}
		}

		wasGlobalsCollapsed = currentGlobalsCollapsed;
		wasMessagesCollapsed = currentMessagesCollapsed;
	});

	// Count how many sections are currently visible AND expanded
	const expandedCount = createMemo(() => {
		let count = 0;
		if (!globalsCollapsed()) count++;
		if (!messagesCollapsed()) count++;
		if (!processesCollapsed()) count++;
		return count;
	});

	// A section can collapse only if it is already collapsed (i.e. re-expanding)
	// OR if there is more than one section open right now.
	const canCollapse = () => expandedCount() > 1;

	const toggleGlobals = () => {
		if (!globalsCollapsed() && !canCollapse()) return;
		setGlobalsCollapsed((c) => !c);
	};

	const toggleMessages = () => {
		if (!messagesCollapsed() && !canCollapse()) return;
		setMessagesCollapsed((c) => !c);
	};

	const toggleProcesses = () => {
		if (!processesCollapsed() && !canCollapse()) return;
		setProcessesCollapsed((c) => !c);
	};

	return (
		<div class="vm-state-inspector">
			<div class="inspector-header">
				<div class="header-title">
					<i class="codicon codicon-debug-console"></i>
					<span>{props.inspected?.title ?? "State"}</span>
					<Show when={props.inspected?.subtitle}>
						{(subtitle) => <span class="header-subtitle">{subtitle()}</span>}
					</Show>
				</div>
			</div>

			<Show
				when={state()}
				fallback={<div class="inspector-empty-state">Loading the state…</div>}
			>
				{(vmState) => (
					<div class="inspector-sections">
						<GlobalsDisplay
							globals={vmState().globals}
							collapsed={globalsCollapsed()}
							canCollapse={canCollapse()}
							onToggle={toggleGlobals}
							hasChanged={globalsChanged()}
						/>
						<InFlightMessagesDisplay
							pendingDeliveries={vmState().pending_deliveries}
							waitingSend={vmState().waiting_send}
							collapsed={messagesCollapsed()}
							canCollapse={canCollapse()}
							onToggle={toggleMessages}
							hasChanged={messagesChanged()}
						/>

						<div
							class={`section programs-section${processesCollapsed() ? " section-collapsed" : ""}`}
						>
							<button
								type="button"
								class={`collapsible-header${!processesCollapsed() && !canCollapse() ? " header-locked" : ""}`}
								onClick={toggleProcesses}
								tabIndex={!processesCollapsed() && !canCollapse() ? -1 : 0}
								aria-expanded={!processesCollapsed()}
								aria-controls={processesId}
								title={
									!processesCollapsed() && !canCollapse()
										? "Cannot collapse — only section open"
										: processesCollapsed()
											? "Expand Processes"
											: "Collapse Processes"
								}
							>
								<i
									class={`codicon ${processesCollapsed() ? "codicon-chevron-left" : "codicon-chevron-right"} header-toggle-icon`}
								></i>
								<i class="codicon codicon-debug-all header-section-icon"></i>
								<span class="section-label">Processes</span>
								<span class="header-count">{vmState().locals.length}</span>
							</button>
							<div
								id={processesId}
								class={`section-body${processesCollapsed() ? " section-body-hidden" : ""}`}
							>
								<Show
									when={vmState().locals.length > 0}
									fallback={<div class="empty-state">No processes</div>}
								>
									<For each={vmState().locals}>
										{(prog) => (
											<ProcessStateCard
												process={prog}
												channels={getChannelsForProcess(prog.pid)}
												onOpenLine={props.onOpenLine}
											/>
										)}
									</For>
								</Show>
							</div>
						</div>
					</div>
				)}
			</Show>
		</div>
	);
}
