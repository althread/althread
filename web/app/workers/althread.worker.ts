import init, {
	CheckSession,
	initialize,
	run,
	StepSession,
} from "../../pkg/althread_web";
import type {
	Progress,
	RequestMessage,
	Requests,
	RequestType,
	ResponseMessage,
} from "./protocol";

const PROGRESS_INTERVAL_MS = 100;

const ready = init().then(initialize);

/** The last check, kept to describe its states on demand. */
let check: CheckSession | null = null;
let steps: StepSession | null = null;

const freeSessions = () => {
	check?.free();
	check = null;
	steps?.free();
	steps = null;
};

const current = <T>(session: T | null): T => {
	if (!session) throw new Error("This execution is not available anymore");
	return session;
};

type Handlers = {
	[K in RequestType]: (
		params: Requests[K]["params"],
		onProgress: (progress: Progress) => void,
	) => Requests[K]["result"];
};

const handlers: Handlers = {
	run: ({ program, maxSteps }) => {
		freeSessions();
		return run(program.source, program.filePath, program.files, maxSteps);
	},
	check: ({ program, options }, onProgress) => {
		freeSessions();
		let lastReport = performance.now();
		check = new CheckSession(
			program.source,
			program.filePath,
			program.files,
			options.maxStates,
			options.deadlocks,
			(states, pending, depth) => {
				const now = performance.now();
				if (now - lastReport < PROGRESS_INTERVAL_MS) return;
				lastReport = now;
				onProgress({ states, pending, depth });
			},
		);
		return check.result();
	},
	states: ({ states }) => current(check).states(Uint32Array.from(states)),
	startSteps: ({ program }) => {
		freeSessions();
		steps = new StepSession(program.source, program.filePath, program.files);
		return steps.start();
	},
	step: ({ choice }) => current(steps).step(choice),
	rewind: ({ steps: count }) => current(steps).rewind(count),
};

const send = (message: ResponseMessage) => self.postMessage(message);

const handle = <K extends RequestType>(message: RequestMessage<K>) =>
	handlers[message.type](message.params, (progress) =>
		send({ id: message.id, progress }),
	);

self.onmessage = async (event: MessageEvent<RequestMessage>) => {
	const { id } = event.data;
	try {
		await ready;
		send({ id, result: handle(event.data) });
	} catch (error) {
		// The interpreter reports its errors as plain objects or strings. After a
		// WebAssembly trap, its memory may be inconsistent.
		send({
			id,
			error: error instanceof Error ? error.message : error,
			crashed: error instanceof WebAssembly.RuntimeError,
		});
	}
};
