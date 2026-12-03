import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:http";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

const projectId = "726ed816-9ad9-4eb6-b2cb-d4c397a29f0f";
const columnId = "82b9de66-814a-4631-bddd-77fc372edda6";
const taskId = "a39b2058-344c-44d0-bf77-e6145306ed5b";

test(
  "MCP discovers destinations and creates a task through the authenticated API",
  { timeout: 15_000 },
  async (t) => {
    const calls: unknown[] = [];
    const task = {
      id: taskId,
      project_id: projectId,
      column_id: columnId,
      task_number: 1,
      title: "Write release notes",
      description: "Summarize changes",
      priority: "high",
    };
    const api = createServer(async (req, res) => {
      res.setHeader("Content-Type", "application/json");
      calls.push([req.method, req.url, req.headers.authorization]);
      if (req.method === "POST") {
        let body = "";
        for await (const chunk of req) body += chunk;
        const payload = JSON.parse(body);
        calls.push(payload);
        if (payload.title === "Rejected task") {
          res.statusCode = 403;
          res.end(JSON.stringify({ error: "forbidden" }));
          return;
        }
        res.end(JSON.stringify(task));
      } else if (req.url === "/api/projects") {
        res.end(JSON.stringify([{ id: projectId, name: "Release" }]));
      } else {
        res.end(
          JSON.stringify({
            columns: [{ id: columnId, name: "Todo" }],
            members: [{ email: "private@example.test" }],
          }),
        );
      }
    }).listen(0, "127.0.0.1");
    t.after(() => api.close());
    await once(api, "listening");
    const address = api.address();
    assert.ok(address && typeof address === "object");

    const client = new Client({ name: "test-client", version: "1.0.0" });
    t.after(() => client.close());
    await client.connect(
      new StdioClientTransport({
        command: process.execPath,
        args: [fileURLToPath(new URL("./server.ts", import.meta.url))],
        env: {
          PROJECT_MANAGER_URL: `http://127.0.0.1:${address.port}`,
          PROJECT_MANAGER_TOKEN: "test-token",
        },
      }),
    );

    const { tools } = await client.listTools();
    assert.deepEqual(tools.map(({ name }) => name).sort(), [
      "create_task",
      "list_task_destinations",
    ]);
    const projects = await client.callTool({ name: "list_task_destinations", arguments: {} });
    assert.deepEqual(projects.content, [
      {
        type: "text",
        text: JSON.stringify({ projects: [{ id: projectId, name: "Release" }] }),
      },
    ]);
    const columns = await client.callTool({
      name: "list_task_destinations",
      arguments: { project_id: projectId },
    });
    assert.deepEqual(columns.content, [
      {
        type: "text",
        text: JSON.stringify({ columns: [{ id: columnId, name: "Todo" }] }),
      },
    ]);
    const created = await client.callTool({
      name: "create_task",
      arguments: {
        project_id: projectId,
        column_id: columnId,
        title: " Write release notes ",
        description: task.description,
        priority: task.priority,
      },
    });
    assert.deepEqual(created.content, [{ type: "text", text: JSON.stringify(task) }]);
    const rejected = await client.callTool({
      name: "create_task",
      arguments: { project_id: projectId, column_id: columnId, title: "Rejected task" },
    });
    assert.equal(rejected.isError, true);
    assert.match(JSON.stringify(rejected.content), /HTTP 403: forbidden/);
    assert.deepEqual(calls, [
      ["GET", "/api/projects", "Bearer test-token"],
      ["GET", `/api/projects/${projectId}`, "Bearer test-token"],
      ["POST", `/api/projects/${projectId}/tasks`, "Bearer test-token"],
      {
        column_id: columnId,
        title: task.title,
        description: task.description,
        priority: task.priority,
      },
      ["POST", `/api/projects/${projectId}/tasks`, "Bearer test-token"],
      { column_id: columnId, title: "Rejected task" },
    ]);
  },
);
