import ErrorDisplay from "@components/error/ErrorDisplay";
import {
	type ExecutionController,
	LARGEST_MAX_STATES,
} from "@hooks/useExecution";
import { For, Show } from "solid-js";
import type { CheckedProperty, SourceLine } from "../../types/vm-state";
import "./Summary.css";

interface SummaryProps {
	exec: ExecutionController;
	onOpenLine: (file: string, line?: number, column?: number) => void;
	/** Execute the same action again on the current version of the file. */
	onRepeat: () => void;
}

const STATUS_ICONS: Record<CheckedProperty["status"], string> = {
	holds: "pass",
	violated: "error",
	unknown: "question",
};

const STATUS_LABELS: Record<CheckedProperty["status"], string> = {
	holds: "Holds",
	violated: "Violated",
	unknown: "Not decided: the exploration stopped before",
};

const KIND_LABELS: Record<CheckedProperty["kind"], string> = {
	deadlock: "",
	invariant: "always",
	ltl: "check",
};

/** The verdict, its explanation, and what can be done about it. */
export default function Summary(props: SummaryProps) {
	const exec = props.exec;

	const LineLink = (link: { location: SourceLine }) => (
		<button
			type="button"
			class="summary-link"
			onClick={() => props.onOpenLine(link.location.file, link.location.line)}
		>
			{link.location.file === exec.origin()?.filePath
				? ""
				: `${link.location.file}, `}
			line {link.location.line}
		</button>
	);

	const largerLimit = () => {
		const { maxStates } = exec.checkOptions();
		return exec.checked()?.verdict === "inconclusive" &&
			maxStates < LARGEST_MAX_STATES
			? Math.min(maxStates * 10, LARGEST_MAX_STATES)
			: null;
	};

	const isDeadlockViolation = () => {
		const result = exec.checked();
		return (
			result?.properties[result.violated_property ?? -1]?.kind === "deadlock"
		);
	};

	return (
		<div class="summary">
			<Show when={exec.status()}>
				{(status) => (
					<div class={`status-banner tone-${status().tone}`} role="status">
						<i
							class={`codicon codicon-${status().icon}${status().tone === "busy" ? " codicon-modifier-spin" : ""}`}
						/>
						<div class="status-text">
							<div class="status-title">
								{status().title}
								<Show when={exec.origin()}>
									{(origin) => (
										<button
											type="button"
											class="summary-link status-file"
											title={`Open ${origin().filePath}`}
											onClick={() => props.onOpenLine(origin().filePath)}
										>
											{origin().filePath}
										</button>
									)}
								</Show>
							</div>
							<Show when={status().detail}>
								<div class="status-detail">{status().detail}</div>
							</Show>
							<Show when={exec.busy() === "check" && exec.progress()}>
								{(progress) => (
									<progress
										class="status-progress"
										max={exec.checkOptions().maxStates}
										value={progress().states}
										title="Part of the state limit"
									/>
								)}
							</Show>
						</div>
						<Show when={exec.busy()}>
							<button
								type="button"
								class="status-action"
								onClick={() => exec.cancel()}
							>
								<i class="codicon codicon-debug-stop" />
								Stop
							</button>
						</Show>
						<Show when={largerLimit()}>
							{(limit) => (
								<button
									type="button"
									class="status-action"
									onClick={() => exec.check({ maxStates: limit() })}
								>
									Explore up to {limit().toLocaleString()} states
								</button>
							)}
						</Show>
						<Show when={!exec.busy()}>
							<button
								type="button"
								class="status-close"
								title="Clear the results"
								aria-label="Clear the results"
								onClick={() => exec.reset()}
							>
								<i class="codicon codicon-close" />
							</button>
						</Show>
					</div>
				)}
			</Show>

			<Show when={!exec.busy() && exec.changedFiles().length > 0}>
				<div class="summary-outdated" role="status">
					<i class="codicon codicon-history" />
					<span>
						{exec.changedFiles().join(", ")} changed since: this result may be
						outdated.
					</span>
					<button type="button" class="summary-link" onClick={props.onRepeat}>
						{exec.mode() === "check"
							? "Check again"
							: exec.mode() === "run"
								? "Run again"
								: "Start again"}
					</button>
				</div>
			</Show>

			<Show when={exec.error()}>
				{(error) => (
					<div class="summary-error">
						<ErrorDisplay error={error()} onFileClick={props.onOpenLine} />
					</div>
				)}
			</Show>

			<Show when={exec.checked()}>
				{(result) => (
					<ul class="property-list" aria-label="Properties">
						<For each={result().properties}>
							{(property) => (
								<li class={`property ${property.status}`}>
									<i
										class={`codicon codicon-${STATUS_ICONS[property.status]}`}
										role="img"
										title={STATUS_LABELS[property.status]}
										aria-label={STATUS_LABELS[property.status]}
									/>
									<Show
										when={property.kind !== "deadlock"}
										fallback={<span>No deadlock</span>}
									>
										<span class="property-kind">
											{KIND_LABELS[property.kind]}
										</span>
										<code>{property.text}</code>
									</Show>
									<Show when={property.location}>
										{(location) => <LineLink location={location()} />}
									</Show>
								</li>
							)}
						</For>
						<Show when={!exec.checkOptions().deadlocks}>
							<li class="property unknown">
								<i class="codicon codicon-circle-slash" />
								<span>Deadlocks are allowed</span>
								<button
									type="button"
									class="summary-link"
									onClick={() => exec.check({ deadlocks: true })}
								>
									Report them
								</button>
							</li>
						</Show>
						<Show
							when={result().properties.every((p) => p.kind === "deadlock")}
						>
							<li class="property unknown">
								<i class="codicon codicon-lightbulb" />
								<span>
									Add an <code>always</code> or a <code>check</code> block to
									verify your own properties.
								</span>
							</li>
						</Show>
					</ul>
				)}
			</Show>

			<Show when={exec.blocked().length > 0}>
				<ul class="blocked-list" aria-label="Blocked processes">
					<For each={exec.blocked()}>
						{(process) => (
							<li>
								<strong>
									{process.name}#{process.pid}
								</strong>{" "}
								waits
								<Show when={process.location}>
									{(location) => (
										<>
											{" "}
											at <LineLink location={location()} />
										</>
									)}
								</Show>
								<Show when={process.waiting_for.length > 0}>
									{" "}
									for {process.waiting_for.join(" or ").replaceAll("`", "")}
								</Show>
							</li>
						)}
					</For>
					<Show when={isDeadlockViolation()}>
						<li>
							<button
								type="button"
								class="summary-link"
								onClick={() => exec.check({ deadlocks: false })}
							>
								These processes may wait forever: check without reporting
								deadlocks
							</button>
						</li>
					</Show>
				</ul>
			</Show>
		</div>
	);
}
