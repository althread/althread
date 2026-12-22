import type { ExecutionController } from "@hooks/useExecution";
import { createMemo, For } from "solid-js";
import { followCursor } from "./StepList";

/** What the program printed, with the step that printed each line. */
export default function Console(props: { exec: ExecutionController }) {
	const exec = props.exec;
	let container: HTMLDivElement | undefined;
	followCursor(exec, () => container);

	const lines = createMemo(() =>
		exec
			.steps()
			.flatMap((step, i) => step.output.map((text) => ({ text, step: i + 1 }))),
	);

	return (
		<div class="console-output" ref={container}>
			<For each={lines()}>
				{(line) => (
					<div
						class="console-line"
						classList={{
							"current-step": exec.cursor() === line.step,
							"future-step": exec.cursor() < line.step,
						}}
					>
						<button
							type="button"
							class="console-step"
							title={`Go to step ${line.step}`}
							aria-label={`Go to step ${line.step}`}
							onClick={() => exec.selectStep(line.step)}
						>
							{line.step}
						</button>
						<pre>{line.text}</pre>
					</div>
				)}
			</For>
		</div>
	);
}
