// @vanta-managed-pi-extension
// Jembatan otomatis tool MCP Vanta untuk sesi Pi (pi-acp).
// Tidak aktif saat Pi dijalankan di luar Vanta (tanpa env VANTA_MCP_*).
import net from "node:net";

const PORT_ENV = "VANTA_MCP_PORT";
const SECRET_ENV = "VANTA_MCP_SECRET";
const CONTEXT_ENV = "VANTA_MCP_CONTEXT";
const INIT_TIMEOUT_MS = 5000;

function normalizeSchema(schema) {
  const base = schema && typeof schema === "object" && !Array.isArray(schema) ? schema : {};
  return {
    ...base,
    type: base.type ?? "object",
    ...(base.properties === undefined ? { properties: {} } : {}),
  };
}

function normalizeContent(result, toolName) {
  const raw = Array.isArray(result?.content) ? result.content : [];
  const content = raw.map((block) => {
    if (block && block.type === "text") {
      return { type: "text", text: String(block.text ?? "") };
    }
    if (block && block.type === "image") {
      return {
        type: "image",
        data: String(block.data ?? ""),
        mimeType: String(block.mimeType ?? "image/png"),
      };
    }
    return { type: "text", text: typeof block === "string" ? block : JSON.stringify(block) };
  });
  if (content.length === 0) {
    content.push({
      type: "text",
      text: result?.isError ? `MCP tool vanta/${toolName} returned an error.` : "",
    });
  }
  return content;
}

class VantaMcpClient {
  constructor(port, secret, context) {
    this.port = port;
    this.secret = secret;
    this.context = context;
    this.socket = null;
    this.connectPromise = null;
    this.nextId = 1;
    this.pending = new Map();
    this.inFlight = 0;
    this.instructions = "";
    this.closed = false;
  }

  syncSocketRef(socket = this.socket) {
    if (!socket || socket.destroyed) return;
    if (this.inFlight > 0 || this.pending.size > 0) {
      if (typeof socket.ref === "function") socket.ref();
    } else if (typeof socket.unref === "function") {
      socket.unref();
    }
  }

  close() {
    this.closed = true;
    const socket = this.socket;
    this.socket = null;
    this.connectPromise = null;
    this.rejectAll(new Error("Vanta MCP connection closed."));
    if (socket) {
      try {
        socket.destroy();
      } catch {}
    }
  }

  rejectAll(error) {
    for (const entry of this.pending.values()) {
      entry.cleanup();
      entry.reject(error);
    }
    this.pending.clear();
  }

  async ensureConnected(timeoutMs) {
    if (this.closed) {
      throw new Error("Vanta MCP client is closed.");
    }
    if (this.socket && !this.socket.destroyed) {
      return this.socket;
    }
    if (this.connectPromise) {
      return this.connectPromise;
    }
    this.connectPromise = this.openAndInitialize(timeoutMs).finally(() => {
      this.connectPromise = null;
    });
    return this.connectPromise;
  }

  async openAndInitialize(timeoutMs) {
    const socket = await new Promise((resolve, reject) => {
      const conn = net.createConnection({ host: "127.0.0.1", port: this.port });
      let settled = false;
      const timer = timeoutMs
        ? setTimeout(() => {
            if (settled) return;
            settled = true;
            conn.destroy();
            reject(new Error("Timed out connecting to Vanta MCP server."));
          }, timeoutMs)
        : null;
      if (timer?.unref) timer.unref();

      const onConnect = () => {
        if (settled) return;
        settled = true;
        if (timer) clearTimeout(timer);
        conn.off("error", onError);
        resolve(conn);
      };
      const onError = (err) => {
        if (settled) return;
        settled = true;
        if (timer) clearTimeout(timer);
        conn.off("connect", onConnect);
        reject(err);
      };
      conn.once("connect", onConnect);
      conn.once("error", onError);
    });

    socket.setEncoding("utf8");

    let buffer = "";
    socket.on("data", (chunk) => {
      buffer += chunk;
      let idx;
      while ((idx = buffer.indexOf("\n")) !== -1) {
        const line = buffer.slice(0, idx).trim();
        buffer = buffer.slice(idx + 1);
        if (!line) continue;
        let msg;
        try {
          msg = JSON.parse(line);
        } catch {
          continue;
        }
        if (msg.id === undefined || msg.id === null) continue;
        const entry = this.pending.get(msg.id);
        if (!entry) continue;
        this.pending.delete(msg.id);
        entry.cleanup();
        this.syncSocketRef(socket);
        if (msg.error) {
          entry.reject(new Error(msg.error.message || JSON.stringify(msg.error)));
        } else {
          entry.resolve(msg.result);
        }
      }
    });

    const handleDisconnect = (err) => {
      if (this.socket === socket) {
        this.socket = null;
      }
      this.rejectAll(err || new Error("Vanta MCP connection closed."));
    };
    socket.on("error", handleDisconnect);
    socket.on("close", () => handleDisconnect());

    this.socket = socket;
    try {
      socket.write(`stdio\t${this.secret}\t${this.context}\n`);

      const init = await this.sendOnSocket(
        socket,
        "initialize",
        {
          protocolVersion: "2025-06-18",
          capabilities: {},
          clientInfo: { name: "vanta-pi-mcp", version: "1.0.0" },
        },
        { timeoutMs },
      );
      if (typeof init?.instructions === "string") {
        this.instructions = init.instructions.trim();
      }
      return socket;
    } catch (err) {
      if (this.socket === socket) {
        this.socket = null;
      }
      try {
        socket.destroy();
      } catch {}
      throw err;
    }
  }

  sendOnSocket(socket, method, params, { timeoutMs, signal } = {}) {
    if (signal?.aborted) {
      return Promise.reject(new Error("Tool call aborted."));
    }
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      let timer = null;
      const onAbort = () => {
        if (!this.pending.delete(id)) return;
        cleanup();
        this.syncSocketRef(socket);
        reject(new Error("Tool call aborted."));
      };
      const cleanup = () => {
        if (timer) clearTimeout(timer);
        if (signal) signal.removeEventListener("abort", onAbort);
      };
      if (timeoutMs) {
        timer = setTimeout(() => {
          if (!this.pending.delete(id)) return;
          cleanup();
          this.syncSocketRef(socket);
          reject(new Error(`Vanta MCP request "${method}" timed out.`));
        }, timeoutMs);
      }
      if (signal) {
        signal.addEventListener("abort", onAbort, { once: true });
      }
      this.pending.set(id, { resolve, reject, cleanup });
      this.syncSocketRef(socket);
      try {
        socket.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
      } catch (err) {
        this.pending.delete(id);
        cleanup();
        this.syncSocketRef(socket);
        reject(err);
      }
    });
  }

  async request(method, params, opts = {}) {
    this.inFlight += 1;
    this.syncSocketRef();
    try {
      const socket = await this.ensureConnected(opts.timeoutMs ?? INIT_TIMEOUT_MS);
      this.syncSocketRef(socket);
      return await this.sendOnSocket(socket, method, params, opts);
    } finally {
      this.inFlight = Math.max(0, this.inFlight - 1);
      this.syncSocketRef();
    }
  }
}

export default async function vantaMcpExtension(pi) {
  const port = Number(process.env[PORT_ENV]);
  const secret = process.env[SECRET_ENV];
  const context = process.env[CONTEXT_ENV];
  if (!Number.isInteger(port) || port <= 0 || !secret || !context) {
    return;
  }

  const client = new VantaMcpClient(port, secret, context);
  pi.on("session_shutdown", () => {
    client.close();
  });

  let tools;
  try {
    const list = await client.request("tools/list", {}, { timeoutMs: INIT_TIMEOUT_MS });
    tools = Array.isArray(list?.tools) ? list.tools : [];
  } catch {
    client.close();
    return;
  }

  for (const tool of tools) {
    if (!tool || typeof tool.name !== "string" || !tool.name) continue;
    const toolName = tool.name;
    pi.registerTool({
      name: toolName,
      label: `vanta/${toolName}`,
      description: typeof tool.description === "string" && tool.description.trim()
        ? tool.description.trim()
        : `Vanta MCP tool ${toolName}`,
      parameters: normalizeSchema(tool.inputSchema),
      async execute(_toolCallId, params, signal) {
        try {
          const result = await client.request(
            "tools/call",
            { name: toolName, arguments: params ?? {} },
            { signal },
          );
          return {
            content: normalizeContent(result, toolName),
            details: { server: "vanta", tool: toolName },
            ...(result?.isError ? { isError: true } : {}),
          };
        } catch (err) {
          const message = err instanceof Error ? err.message : String(err);
          return {
            content: [{ type: "text", text: message }],
            details: { server: "vanta", tool: toolName },
            isError: true,
          };
        }
      },
    });
  }

  if (client.instructions) {
    const instructions = client.instructions;
    pi.on("before_agent_start", (event) => {
      if (event?.systemPromptOptions?.sections && typeof event.systemPromptOptions.sections === "object") {
        event.systemPromptOptions.sections.vanta = instructions;
        return;
      }
      if (typeof event?.systemPrompt === "string") {
        return { systemPrompt: `${event.systemPrompt}\n\n${instructions}` };
      }
    });
  }
}
