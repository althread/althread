import createEditor, { createCodeSample } from "@components/editor/Editor";
import { marked } from "marked";
import type { Component } from "solid-js";
import {
	createEffect,
	createMemo,
	createSignal,
	For,
	onCleanup,
	onMount,
	untrack,
} from "solid-js";
import "./Tutorial.css";
import { Logo } from "@assets/images/Logo";
import Resizable from "@corvu/resizable";
import { useNavigate, useParams } from "@solidjs/router";
// Import all tutorials
import { tutorial as tutorialStep1 } from "@tutorials/TutorialStep1_Variables";
import { tutorial as tutorialStep2 } from "@tutorials/TutorialStep2_IfElse";
import { tutorial as tutorialStep3 } from "@tutorials/TutorialStep3_ForLoops";
import { tutorial as tutorialStep4 } from "@tutorials/TutorialStep4_Functions";
import { tutorial as tutorialStep5 } from "@tutorials/TutorialStep5_SharedBlocks";
import { tutorial as tutorialStep6 } from "@tutorials/TutorialStep6_Programs";
import { tutorial as tutorialStep7 } from "@tutorials/TutorialStep7_Wait";
import { tutorial as tutorialStep8 } from "@tutorials/TutorialStep8_Channels";
import { tutorial as tutorialStep9 } from "@tutorials/TutorialStep9_Imports";
import { tutorial as tutorialStep10 } from "@tutorials/TutorialStep10_WaitFirst";
import { formatAlthreadError } from "@utils/error";
import { loadEditorTheme, saveEditorTheme } from "@utils/storage";
import { Cancelled, workerClient } from "@utils/workerClient";

const MAX_STEPS = 1000;

// Helper function to create the virtual filesystem for the tutorial
const getTutorialVirtualFS = (code: string) => {
	return {
		"main.alt": code,
		"math.alt": `
      fn max(a: int, b: int) -> int {
        if a > b {
          return a;
        }
        return b;
      }
      `,
		"cool/fib.alt": `
      shared {
        let N: int = 8;
      }
      @private
      fn fibonacci_iterative(n: int, a: int, b: int) -> int {
        for i in 1..n {
          let c = a + b;
          a = b;
          b = c;
        }
        return b;
      }
      fn fibonacci_iterative_N() -> int {
        return fibonacci_iterative(N, 0, 1);      
      }
      `,
		"display.alt": `
      program Hello() {
        print("Hi there!");
      }
    `,
	};
};

export interface TutorialStep {
	name: string; // e.g., "Variables", "IfElse"
	displayName: string; // e.g., "Step 1: Variables"
	content: string; // Markdown content
	defaultCode: string;
	validate: (code: string) => { success: boolean; message: string };
}

const tutorials: Record<string, TutorialStep> = {
	TutorialStep1_Variables: tutorialStep1,
	TutorialStep2_IfElse: tutorialStep2,
	TutorialStep3_ForLoops: tutorialStep3,
	TutorialStep4_Functions: tutorialStep4,
	TutorialStep5_SharedBlocks: tutorialStep5,
	TutorialStep6_Programs: tutorialStep6,
	TutorialStep7_Wait: tutorialStep7,
	TutorialStep8_Channels: tutorialStep8,
	TutorialStep9_Imports: tutorialStep9,
	TutorialStep10_WaitFirst: tutorialStep10,
};

const tutorialOrder: string[] = [
	"TutorialStep1_Variables",
	"TutorialStep2_IfElse",
	"TutorialStep3_ForLoops",
	"TutorialStep4_Functions",
	"TutorialStep5_SharedBlocks",
	"TutorialStep6_Programs",
	"TutorialStep7_Wait",
	"TutorialStep8_Channels",
	"TutorialStep9_Imports",
	"TutorialStep10_WaitFirst",
];

const Tutorial: Component = () => {
	const params = useParams();
	const navigate = useNavigate();

	const [theme, setTheme] = createSignal<"dark" | "light">(loadEditorTheme());

	onMount(() => {
		const currentTheme = loadEditorTheme();
		setTheme(currentTheme);
		document.documentElement.dataset.theme = currentTheme;
		document.body.dataset.theme = currentTheme;
	});

	const findIndexFromParam = (param: string | undefined): number => {
		if (!param) return 0; // Default to first tutorial
		const index = tutorialOrder.findIndex(
			(key) => tutorials[key]?.name.toLowerCase() === param.toLowerCase(),
		);
		return index !== -1 ? index : 0; // Default to first if param is invalid
	};

	const [currentTutorialIndex, setCurrentTutorialIndex] = createSignal(
		findIndexFromParam(params.stepName),
	);
	const [activeTab, setActiveTab] = createSignal<"validation" | "result">(
		"validation",
	);
	const [code, setCode] = createSignal("");
	const [validationOutput, setValidationOutput] = createSignal<{
		message: string;
		success: boolean;
	} | null>(null);
	const [executionResult, setExecutionResult] = createSignal<string>("");
	const [executionError, setExecutionError] = createSignal<boolean>(false);

	const currentTutorial = createMemo(
		(): TutorialStep => tutorials[tutorialOrder[currentTutorialIndex()]],
	);

	const storageKey = (tutorial: TutorialStep) =>
		`althread_tutorial_${tutorial.name.replace(/\s+/g, "_")}`;
	const savedCode = (tutorial: TutorialStep) =>
		localStorage.getItem(storageKey(tutorial)) ?? tutorial.defaultCode;

	// Update the URL when another tutorial is selected.
	createEffect(() => {
		const { name } = currentTutorial();
		// Only navigate if the URL doesn't already match to prevent loops
		if (params.stepName?.toLowerCase() !== name.toLowerCase())
			navigate(`/tutorials/${name}`, { replace: true });
	});

	createEffect(() => {
		const currentTheme = theme();
		document.documentElement.dataset.theme = currentTheme;
		document.body.dataset.theme = currentTheme;
	});

	const toggleTheme = () => {
		setTheme((prev) => {
			const next = prev === "dark" ? "light" : "dark";
			saveEditorTheme(next);
			return next;
		});
	};

	/** The read-only code samples of the tutorial. */
	let codeSamples: ReturnType<typeof createCodeSample>[] = [];
	const destroyCodeSamples = () => {
		for (const sample of codeSamples) sample.destroy();
		codeSamples = [];
	};
	onCleanup(destroyCodeSamples);

	/** Render the text of a tutorial, then its code samples in read-only editors. */
	const renderTutorialContent = (markdownContent: string): string => {
		const codeBlockRegex = /```althread\n([\s\S]*?)\n```/g;
		let processedContent = markdownContent;
		const codeBlocks: { id: string; code: string }[] = [];

		let blockIndex = 0;
		for (const match of markdownContent.matchAll(codeBlockRegex)) {
			const blockId = `code-block-${blockIndex}`;
			const code = match[1];
			codeBlocks.push({ id: blockId, code });

			processedContent = processedContent.replace(
				match[0],
				`<div id="${blockId}" class="tutorial-code-block"></div>`,
			);
			blockIndex++;
		}

		const htmlContent = marked(processedContent) as string;

		setTimeout(() => {
			destroyCodeSamples();
			for (const { id, code } of codeBlocks) {
				const container = document.getElementById(id);
				if (container)
					codeSamples.push(createCodeSample(container, code, untrack(theme)));
			}
		}, 10);

		return htmlContent;
	};

	const editor = createEditor({
		theme: theme(),
		load: () => savedCode(currentTutorial()),
		save: (_, content) => {
			localStorage.setItem(storageKey(currentTutorial()), content);
			setCode(content);
		},
		getWorkspace: () => getTutorialVirtualFS(code()),
	});

	createEffect(() => {
		const tutorial = currentTutorial();
		setCode(savedCode(tutorial));
		editor.open({ id: tutorial.name, path: "main.alt", readOnly: false });
		// The results are those of the previous tutorial.
		setValidationOutput(null);
		setExecutionResult("");
		setExecutionError(false);
		setActiveTab("validation");
	});

	createEffect(() => {
		editor.setTheme(theme());
		for (const sample of codeSamples) sample.setTheme(theme());
	});

	const handleValidateCode = () => {
		setValidationOutput(currentTutorial().validate(code()));
		setActiveTab("validation");
	};

	const handleRunCode = async () => {
		const source = code();
		setExecutionError(false);
		try {
			const result = await workerClient.run(
				{ source, filePath: "main.alt", files: getTutorialVirtualFS(source) },
				MAX_STEPS,
			);
			const output = result.trace.steps.flatMap((step) => step.output);
			if (result.error) {
				setExecutionError(true);
				output.push("", formatAlthreadError(result.error, source).message);
			} else if (result.outcome === "deadlock") {
				output.push("", "Deadlock: every remaining process is blocked.");
			} else if (result.outcome === "step_limit") {
				output.push("", `Stopped after ${MAX_STEPS} steps.`);
			}
			setExecutionResult(output.join("\n").trim());
		} catch (e) {
			if (e instanceof Cancelled) return;
			setExecutionError(true);
			setExecutionResult(formatAlthreadError(e, source).message);
		}
		setActiveTab("result");
	};

	const handleNextTutorial = () => {
		if (currentTutorialIndex() < tutorialOrder.length - 1) {
			setCurrentTutorialIndex(currentTutorialIndex() + 1);
		} else {
			alert("Congratulations! You have completed all tutorial steps.");
		}
	};

	const handlePreviousTutorial = () => {
		if (currentTutorialIndex() > 0) {
			setCurrentTutorialIndex(currentTutorialIndex() - 1);
		}
	};

	return (
		<div class="tutorial-page-container">
			<div class="tutorial-header">
				<div class="brand">
					<Logo />
					<h3>Althread</h3>
				</div>
				<div class="tutorial-step-selector-wrapper">
					<select
						value={tutorialOrder[currentTutorialIndex()]}
						onChange={(e) => {
							const selectedStepKey = (e.currentTarget as HTMLSelectElement)
								.value;
							const newIndex = tutorialOrder.indexOf(selectedStepKey);
							if (newIndex !== -1) {
								setCurrentTutorialIndex(newIndex);
							}
						}}
					>
						<For each={tutorialOrder}>
							{(stepKey) => {
								const tutorial = tutorials[stepKey];
								return (
									<option value={stepKey}>
										{tutorial ? tutorial.displayName : `Loading: ${stepKey}`}
									</option>
								);
							}}
						</For>
					</select>
				</div>
				{/* Placeholder for right-aligned actions if needed */}
				<div class="actions-placeholder">
					<button
						type="button"
						class="vscode-button icon-only theme-toggle-button"
						aria-label="Toggle theme"
						title={`Switch to ${theme() === "dark" ? "light" : "dark"} theme`}
						onClick={toggleTheme}
					>
						<i class="codicon codicon-color-mode" />
					</button>
					<button
						type="button"
						onClick={() => {
							navigate("/");
						}}
						class="vscode-button"
					>
						<i class="codicon codicon-terminal-tmux"></i> Back to Editor
					</button>
				</div>
			</div>
			<Resizable id="tutorial-content-area">
				<Resizable.Panel
					class="explanation-pane"
					initialSize={0.4}
					minSize={0.2}
				>
					<div
						class="tutorial-content"
						innerHTML={renderTutorialContent(currentTutorial().content)}
					></div>
					<div class="navigation-buttons">
						<button
							type="button"
							class="vscode-button"
							onClick={handlePreviousTutorial}
							disabled={currentTutorialIndex() === 0}
						>
							<i class="codicon codicon-arrow-left"></i> Previous
						</button>
						<button
							type="button"
							class="vscode-button"
							onClick={handleNextTutorial}
							disabled={currentTutorialIndex() === tutorialOrder.length - 1}
						>
							Next <i class="codicon codicon-arrow-right"></i>
						</button>
					</div>
				</Resizable.Panel>
				<Resizable.Handle class="Resizable-handle" />
				<Resizable.Panel
					class="editor-output-panes"
					initialSize={0.6}
					minSize={0.2}
				>
					<div class="editor-pane-area">
						<div class="editor-toolbar">
							<h3>Editor</h3>
							<div class="action-buttons-center editor-toolbar-actions">
								<button
									type="button"
									onClick={handleValidateCode}
									class="vscode-button validate-button"
								>
									<i class="codicon codicon-check"></i> Validate
								</button>
								<button
									type="button"
									onClick={handleRunCode}
									class="vscode-button"
								>
									<i class="codicon codicon-play"></i> Run
								</button>
							</div>
						</div>
						<div
							ref={editor.ref}
							class="editor-tutorial-instance-wrapper"
						></div>
					</div>
					<div class="output-pane">
						<div class="tab">
							<button
								type="button"
								class={`tab_button ${activeTab() === "validation" ? "active" : ""}`}
								onClick={() => setActiveTab("validation")}
							>
								<h3>Validation</h3>
							</button>
							<button
								type="button"
								class={`tab_button ${activeTab() === "result" ? "active" : ""} ${executionError() ? "execution-error" : ""}`}
								onClick={() => setActiveTab("result")}
							>
								<h3>Result</h3>
							</button>
						</div>
						<div class="tab-content">
							<div class="console">
								{activeTab() === "validation" && (
									<div
										class={`validation-message ${validationOutput() ? (validationOutput()!.success ? "success" : "error") : ""}`}
									>
										{validationOutput()
											? validationOutput()!.message
											: "No validation output yet."}
									</div>
								)}
								{activeTab() === "result" && (
									<div
										class={`validation-message${executionError() ? " execution-error-box" : ""}`}
									>
										<pre>
											{executionResult()
												? executionResult()
												: "No execution output yet."}
										</pre>
									</div>
								)}
							</div>
						</div>
					</div>
				</Resizable.Panel>
			</Resizable>
		</div>
	);
};

export default Tutorial;
