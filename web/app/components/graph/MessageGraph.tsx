import { useGraphMaximizeHotkeys } from "@hooks/useGraphMaximizeHotkeys";
import {
	createEffect,
	createMemo,
	createSignal,
	on,
	onCleanup,
	onMount,
	Show,
} from "solid-js";
import type { DataSet } from "vis-data";
import vis from "vis-network/dist/vis-network.esm";
import type { MessageFlowEvent } from "../../types/vm-state";
import { exportMessagesToCSV } from "./exportToCSV";
import GraphToolbar from "./GraphToolbar";
import { downloadImage, revealNode } from "./visHelpers";
import type { GraphTheme } from "./visOptions";

interface MessageGraphProps {
	events: MessageFlowEvent[];
	/** The program of each process, by process identifier. */
	processNames: Map<number, string>;
	/** The number of steps executed in the displayed state. */
	cursor: number;
	/** Show the execution after a number of steps. */
	onSelectStep: (step: number) => void;
	theme: GraphTheme;
}

const palettes = {
	light: {
		line: "#7f6e5b",
		event: "#6c5949",
		current: "#0f6bbd",
		future: "#d8cdbd",
		message: "#d6791e",
	},
	dark: {
		line: "#a0a0a0",
		event: "#cccccc",
		current: "#3b9dff",
		future: "#4a4a4a",
		message: "#df9034",
	},
} satisfies Record<GraphTheme, unknown>;

/** Vertical distance between the lines of two processes. */
const PROCESS_SPACING = 110;
const EVENT_SPACING = 50;
const LINE_START = -50;

const eventId = (index: number) => `event-${index}`;
const processOf = (event: MessageFlowEvent) =>
	event.kind === "send" ? event.sender : (event.receiver ?? event.sender);

/** Pairs each reception with the event that sent the message. */
const matchMessages = (events: MessageFlowEvent[]) => {
	const sent = new Map<string, number>();
	const messages: { from: number; to: number }[] = [];
	events.forEach((event, i) => {
		// The sender numbers its messages.
		const key = `${event.sender}/${event.number}`;
		if (event.kind === "send") sent.set(key, i);
		else {
			const from = sent.get(key);
			if (from !== undefined) messages.push({ from, to: i });
		}
	});
	return messages;
};

/**
 * Message sequence diagram: one horizontal line per process, one dot per event
 * and an arrow from each send to its reception. The events after the cursor are
 * dimmed, and clicking an event moves the cursor to it.
 */
export default function MessageGraph(props: MessageGraphProps) {
	let container!: HTMLDivElement;
	let network: vis.Network | null = null;
	let nodes!: DataSet<any>;
	let edges!: DataSet<any>;
	const [maximized, setMaximized] = createSignal(false);
	const [selected, setSelected] = createSignal<number | null>(null);
	useGraphMaximizeHotkeys(setMaximized);

	const colors = () => palettes[props.theme];
	const messages = createMemo(() => matchMessages(props.events));

	const eventColor = (event: MessageFlowEvent) => {
		if (event.step === props.cursor) return colors().current;
		return event.step > props.cursor ? colors().future : colors().event;
	};

	const eventStyles = () =>
		props.events.map((event, i) => ({
			id: eventId(i),
			color: eventColor(event),
			size: event.step === props.cursor ? 8 : 5,
		}));

	const messageStyles = () =>
		messages().map(({ from, to }) => {
			const isFuture = props.events[to].step > props.cursor;
			return {
				id: `message-${from}`,
				color: isFuture ? colors().future : colors().message,
				font: { color: isFuture ? colors().future : colors().line },
			};
		});

	/** Draw everything. The styles depend on the cursor, and are updated after. */
	const draw = (net: vis.Network) => {
		const rows = [...props.processNames.keys()].sort((a, b) => a - b);
		const y = (pid: number) => rows.indexOf(pid) * PROCESS_SPACING;
		const lineEnd = Math.max(
			400,
			LINE_START + (props.events.length + 2) * EVENT_SPACING,
		);
		nodes = new vis.DataSet<any>();
		edges = new vis.DataSet<any>();
		for (const pid of rows) {
			const line = { y: y(pid), shape: "dot", size: 1, color: colors().line };
			nodes.add([
				{ ...line, id: `start-${pid}`, x: LINE_START },
				{ ...line, id: `end-${pid}`, x: lineEnd },
				{
					id: `name-${pid}`,
					x: LINE_START - 60,
					y: y(pid),
					shape: "text",
					label: `${props.processNames.get(pid)}#${pid}`,
					font: { size: 16, color: colors().line },
				},
			]);
			edges.add({
				id: `line-${pid}`,
				from: `start-${pid}`,
				to: `end-${pid}`,
				color: colors().line,
				width: 1,
				chosen: false,
			});
		}
		nodes.add(
			eventStyles().map((style, i) => ({
				...style,
				x: LINE_START + (i + 1) * EVENT_SPACING,
				y: y(processOf(props.events[i])),
				shape: "dot",
				title: `Step ${props.events[i].step}`,
			})),
		);
		edges.add(
			messageStyles().map((style, i) => {
				const { from, to } = messages()[i];
				return {
					...style,
					from: eventId(from),
					to: eventId(to),
					label: props.events[to].message,
					arrows: "to",
					font: { ...style.font, size: 15, align: "top", strokeWidth: 0 },
				};
			}),
		);
		net.setData({ nodes, edges });
	};

	onMount(() => {
		const net: vis.Network = new vis.Network(
			container,
			{ nodes: [], edges: [] },
			{
				edges: { smooth: false },
				physics: false,
				nodes: { fixed: true },
				interaction: { hover: true, selectConnectedEdges: false },
			},
		);
		network = net;
		net.on("click", ({ nodes: clicked, edges: clickedEdges }) => {
			const id = String(clicked[0] ?? clickedEdges[0] ?? "");
			// An arrow designates the reception of its message.
			const message = messages().find(({ from }) => id === `message-${from}`);
			const index = id.startsWith("event-")
				? Number(id.slice("event-".length))
				: (message?.to ?? null);
			setSelected(index);
			if (index !== null) props.onSelectStep(props.events[index].step);
		});
		onCleanup(() => {
			net.destroy();
			network = null;
		});
	});

	createEffect(
		on(
			() => [props.events, props.theme] as const,
			([events], previous) => {
				if (!network) return;
				draw(network);
				// During a step-by-step execution, the events are added at the end.
				if (previous && events.length > previous[0].length) {
					revealNode(network, container, eventId(events.length - 1));
				} else if (events !== previous?.[0]) {
					network.fit({ animation: false });
				}
				setSelected(null);
			},
		),
	);

	createEffect(
		on(
			() => props.cursor,
			(cursor) => {
				if (!network) return;
				nodes.update(eventStyles());
				edges.update(messageStyles());
				const event = props.events[selected() ?? -1];
				if (event && event.step !== cursor) setSelected(null);
				const current = props.events.findIndex((e) => e.step === cursor);
				if (current >= 0) revealNode(network, container, eventId(current));
			},
			{ defer: true },
		),
	);

	const selectedEvent = () => props.events[selected() ?? -1];
	const processLabel = (pid: number | undefined) =>
		pid === undefined
			? "not connected yet"
			: `${props.processNames.get(pid) ?? "?"}#${pid}`;

	return (
		<div class="state-graph" classList={{ maximized: maximized() }}>
			<div ref={container} style={{ height: "100%" }} />
			<div class="graph-overlay">
				<Show when={selectedEvent()}>
					{(event) => (
						<div class="graph-chip" role="status">
							<i
								class={`codicon codicon-${event().kind === "send" ? "export" : "arrow-down"}`}
							/>
							<span class="graph-chip-label">
								{processLabel(event().sender)} →{" "}
								{processLabel(event().receiver)} : {event().message}
							</span>
							<span class="graph-chip-detail">
								{event().kind === "send" ? "sent on" : "received on"}{" "}
								{event().channel}, step {event().step}
							</span>
						</div>
					)}
				</Show>
			</div>
			<GraphToolbar
				onFullscreen={() => setMaximized((value) => !value)}
				onRecenter={() => network?.fit()}
				onDownload={() => downloadImage(container)}
				onDownloadCSV={() =>
					exportMessagesToCSV(props.events, props.processNames)
				}
				isFullscreen={maximized()}
			/>
		</div>
	);
}
