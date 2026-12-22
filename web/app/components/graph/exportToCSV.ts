import type { StateGraph } from "@utils/graphBuilders";
import { literalText } from "@utils/literal";
import type { MessageFlowEvent } from "../../types/vm-state";

const csvCell = (value: unknown): string =>
	`"${String(value ?? "")
		.replace(/"/g, '""')
		.replace(/\n/g, " ")
		.replace(/\r/g, "")}"`;

const csv = (headers: string[], rows: unknown[][]): string =>
	[headers, ...rows.map((row) => row.map(csvCell))]
		.map((row) => row.join(","))
		.join("\n");

const download = (blob: Blob, fileName: string) => {
	const url = URL.createObjectURL(blob);
	const link = document.createElement("a");
	link.href = url;
	link.download = fileName;
	link.click();
	URL.revokeObjectURL(url);
};

/** Download several files in an archive. */
const downloadArchive = async (name: string, files: Record<string, string>) => {
	const { default: JSZip } = await import("jszip");
	const zip = new JSZip();
	for (const [fileName, content] of Object.entries(files))
		zip.file(fileName, content);
	const timestamp = new Date().toISOString().slice(0, 19).replace(/:/g, "-");
	download(
		await zip.generateAsync({ type: "blob" }),
		`${name}-${timestamp}.zip`,
	);
};

/** Download the messages of an execution, and a summary for each process. */
export const exportMessagesToCSV = (
	events: MessageFlowEvent[],
	processNames: Map<number, string>,
) =>
	downloadArchive("althread-messages", {
		"messages.csv": csv(
			[
				"Event_ID",
				"Step",
				"Event_Type",
				"Sender_PID",
				"Receiver_PID",
				"Channel",
				"Message",
				"Sequence_Number",
				"Process",
			],
			events.map((event, i) => [
				i,
				event.step,
				event.kind,
				event.sender,
				event.receiver ?? "not connected",
				event.channel,
				event.message,
				event.number,
				event.process,
			]),
		),
		"processes.csv": csv(
			["Process_ID", "Program_Name", "Send_Count", "Receive_Count"],
			[...processNames].map(([pid, name]) => [
				pid,
				name,
				events.filter((e) => e.kind === "send" && e.sender === pid).length,
				events.filter((e) => e.kind === "receive" && e.receiver === pid).length,
			]),
		),
	});

/** Download the displayed states and transitions. */
export const exportStatesToCSV = (graph: StateGraph) =>
	downloadArchive("althread-graph", {
		"states.csv": csv(
			[
				"State_ID",
				"Level",
				"Kind",
				"Process_Count",
				"Global_Variables",
				"Channels",
			],
			graph.nodes.map(({ id, level, kind, node: { state } }) => [
				id,
				level,
				kind,
				state.locals.length,
				Object.entries(state.globals)
					.map(([name, value]) => `${name} = ${literalText(value)}`)
					.join("; "),
				state.channels
					.filter((channel) => channel.values.length > 0)
					.map(
						({ name, pid, values }) =>
							`${name}@${pid} <- [${values.map(literalText).join(", ")}]`,
					)
					.join("; "),
			]),
		),
		"transitions.csv": csv(
			["From_State", "To_State", "Process", "Lines", "Instructions"],
			graph.edges.map((edge) => [
				edge.from,
				edge.to,
				edge.label,
				edge.lines.map((line) => `${line.file}:${line.line}`).join(" "),
				edge.instructions.join("; "),
			]),
		),
	});
