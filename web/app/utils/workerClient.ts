import type {
	CheckOptions,
	Program,
	Progress,
	RequestMessage,
	Requests,
	RequestType,
	ResponseMessage,
} from "../workers/protocol";

/** The request was stopped by `cancel`. */
export class Cancelled extends Error {
	constructor() {
		super("Cancelled");
		this.name = "Cancelled";
	}
}

const CRASH_MESSAGE =
	"The interpreter stopped unexpectedly, probably because it ran out of memory. A lower state limit may help.";

interface PendingRequest {
	resolve: (result: any) => void;
	reject: (error: unknown) => void;
	onProgress?: (progress: Progress) => void;
}

/** Executes the programs in a worker, so that the page stays responsive. */
class AlthreadWorkerClient {
	private worker: Worker | null = null;
	private nextId = 0;
	private pending = new Map<number, PendingRequest>();

	/** Start the worker, if it is not running, to load the interpreter early. */
	start(): Worker {
		if (this.worker) return this.worker;
		const worker = new Worker(
			new URL("../workers/althread.worker.ts", import.meta.url),
			{ type: "module" },
		);
		worker.onmessage = (event: MessageEvent<ResponseMessage>) =>
			this.receive(event.data);
		worker.onerror = (event) =>
			this.stop(new Error(event.message || CRASH_MESSAGE));
		worker.onmessageerror = () => this.stop(new Error(CRASH_MESSAGE));
		this.worker = worker;
		return worker;
	}

	/**
	 * Stop everything that is running. The last check and the step-by-step
	 * execution are lost.
	 */
	cancel() {
		this.stop(new Cancelled());
		this.start();
	}

	private stop(error: Error) {
		this.worker?.terminate();
		this.worker = null;
		const pending = [...this.pending.values()];
		this.pending.clear();
		for (const request of pending) request.reject(error);
	}

	private receive(message: ResponseMessage) {
		const request = this.pending.get(message.id);
		if (!request) return;
		if ("progress" in message) {
			request.onProgress?.(message.progress);
			return;
		}
		if ("error" in message && message.crashed) {
			console.error("Althread worker crashed:", message.error);
			this.stop(new Error(CRASH_MESSAGE));
			return;
		}
		this.pending.delete(message.id);
		if ("error" in message) request.reject(message.error);
		else request.resolve(message.result);
	}

	private request<K extends RequestType>(
		type: K,
		params: Requests[K]["params"],
		onProgress?: (progress: Progress) => void,
	): Promise<Requests[K]["result"]> {
		const id = this.nextId++;
		return new Promise((resolve, reject) => {
			this.pending.set(id, { resolve, reject, onProgress });
			const message: RequestMessage<K> = { id, type, params };
			this.start().postMessage(message);
		});
	}

	run(program: Program, maxSteps: number) {
		return this.request("run", { program, maxSteps });
	}

	check(
		program: Program,
		options: CheckOptions,
		onProgress: (progress: Progress) => void,
	) {
		return this.request("check", { program, options }, onProgress);
	}

	/** Describe some states of the graph of the last check. */
	states(states: number[]) {
		return this.request("states", { states });
	}

	startSteps(program: Program) {
		return this.request("startSteps", { program });
	}

	step(choice: number) {
		return this.request("step", { choice });
	}

	rewind(steps: number) {
		return this.request("rewind", { steps });
	}
}

export const workerClient = new AlthreadWorkerClient();
