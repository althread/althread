import type { ExecutionController } from "@hooks/useExecution";
import { describeActor } from "@utils/graphBuilders";
import { createEffect, createSignal, For, on, Show } from "solid-js";
import type { TraceStep } from "../../types/vm-state";
import "./StepList.css";

/** Keep the element of the current step visible in its scrolling container. */
export function followCursor(
	exec: ExecutionController,
	container: () => HTMLElement | undefined,
) {
	createEffect(
		on([exec.cursor, exec.steps], () => {
			container()
				?.querySelector(".current-step")
				?.scrollIntoView({ block: "nearest" });
		}),
	);
}

/** What each step of the execution does. Selecting one moves the cursor to it. */
export default function StepList(props: { exec: ExecutionController }) {
	const exec = props.exec;
	let container: HTMLDivElement | undefined;
	const [showInstructions, setShowInstructions] = createSignal(false);
	followCursor(exec, () => container);

	const Row = (row: { index: number; step?: TraceStep }) => (
		<button
			type="button"
			class="step-row"
			classList={{
				"current-step": exec.cursor() === row.index,
				"future-step": exec.cursor() < row.index,
			}}
			aria-current={exec.cursor() === row.index ? "step" : undefined}
			onClick={() => exec.selectStep(row.index)}
		>
			<span class="step-number">{row.index}</span>
			<Show when={row.step} fallback={<span>Initial state</span>}>
				{(step) => (
					<>
						<span class="step-actor">{describeActor(step())}</span>
						<span class="step-code">
							<Show
								when={!showInstructions() && step().lines.length > 0}
								fallback={
									<For each={step().instructions}>
										{(instruction) => <code>{instruction}</code>}
									</For>
								}
							>
								<For each={step().lines}>
									{(line) => (
										<code>
											<span class="step-line">{line.line}</span>{" "}
											{exec.sourceText(line)}
										</code>
									)}
								</For>
							</Show>
						</span>
					</>
				)}
			</Show>
		</button>
	);

	return (
		<div class="step-list" ref={container}>
			<label class="step-list-option">
				<input
					type="checkbox"
					checked={showInstructions()}
					onChange={(e) => setShowInstructions(e.currentTarget.checked)}
				/>
				Show the compiled instructions
			</label>
			<Row index={0} />
			<For each={exec.steps()}>
				{(step, i) => <Row index={i() + 1} step={step} />}
			</For>
		</div>
	);
}
