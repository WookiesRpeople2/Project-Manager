import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { z } from "zod";

const apiUrl = new URL(process.env.PROJECT_MANAGER_URL ?? "http://localhost:8080");
const token = process.env.PROJECT_MANAGER_TOKEN?.trim();

if (!token) {
  throw new Error("Set PROJECT_MANAGER_TOKEN to a Project Manager login token.");
}
if (!["http:", "https:"].includes(apiUrl.protocol) || apiUrl.username || apiUrl.password) {
  throw new Error("PROJECT_MANAGER_URL must be an HTTP(S) URL without embedded credentials.");
}

const errorResponse = z.object({ error: z.string() });
const destination = z.object({ id: z.uuid(), name: z.string() });
const board = z.object({ columns: z.array(destination) });
const priority = z.enum(["low", "medium", "high", "urgent"]);
const createdTask = z.object({
  id: z.uuid(),
  project_id: z.uuid(),
  column_id: z.uuid(),
  task_number: z.number(),
  title: z.string(),
  description: z.string(),
  priority,
});

const request = async <T>(
  path: string,
  schema: z.ZodType<T>,
  body?: Record<string, unknown>,
): Promise<T> => {
  const response = await fetch(new URL(path, apiUrl), {
    method: body ? "POST" : "GET",
    headers: {
      Authorization: `Bearer ${token}`,
      ...(body && { "Content-Type": "application/json" }),
    },
    body: body && JSON.stringify(body),
    redirect: "error",
    signal: AbortSignal.timeout(15_000),
  });
  const result: unknown = await response.json().catch(() => undefined);
  if (!response.ok) {
    const details = errorResponse.safeParse(result).data?.error;
    throw new Error(
      `Project Manager API returned HTTP ${response.status}${details ? `: ${details}` : ""}`,
    );
  }
  return schema.parse(result);
};

const toolResult = (data: unknown) => ({
  content: [{ type: "text" as const, text: JSON.stringify(data) }],
});

const server = new McpServer({ name: "project-manager", version: "0.1.0" });

server.registerTool(
  "list_task_destinations",
  {
    description:
      "List projects available to the signed-in user. Supply a project ID to list its board columns.",
    inputSchema: { project_id: z.uuid().optional() },
    annotations: { readOnlyHint: true },
  },
  async ({ project_id }) => {
    if (project_id) {
      const { columns } = await request(`/api/projects/${project_id}`, board);
      return toolResult({ columns });
    }
    const projects = await request("/api/projects", z.array(destination));
    return toolResult({ projects });
  },
);

server.registerTool(
  "create_task",
  {
    description:
      "Create a task in a Project Manager board column. Use list_task_destinations to find project and column IDs.",
    inputSchema: {
      project_id: z.uuid(),
      column_id: z.uuid(),
      title: z.string().trim().min(1),
      description: z.string().optional(),
      priority: priority.optional(),
    },
    annotations: { destructiveHint: false },
  },
  async ({ project_id, ...task }) =>
    toolResult(await request(`/api/projects/${project_id}/tasks`, createdTask, task)),
);

await server.connect(new StdioServerTransport());
