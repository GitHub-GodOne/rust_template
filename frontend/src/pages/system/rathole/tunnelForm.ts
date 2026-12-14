export type TunnelMode = "client" | "server";
export type TunnelFields = {
  controlHost: string;
  controlPort: number;
  token: string;
  protocol: "tcp" | "udp";
  firstPort: number;
  lastPort?: number;
  mappingHost: string;
  localPort?: number;
  serviceName?: string;
};

export const maxPorts = 128;
export const initialTunnel: TunnelFields = {
  controlHost: "",
  controlPort: 2333,
  token: "",
  protocol: "tcp",
  firstPort: 8080,
  lastPort: undefined,
  mappingHost: "127.0.0.1",
  localPort: 8080,
  serviceName: "",
};

export function validHost(value: string, listen: boolean) {
  const host = value.trim();
  if (host.includes(":")) {
    try {
      const address = host.startsWith("[") ? host : `[${host}]`;
      return (
        /^\[[\da-f:.]+\]$/i.test(address) &&
        Boolean(new URL(`http://${address}`).hostname)
      );
    } catch {
      return false;
    }
  }
  if (listen || /^[\d.]+$/.test(host)) {
    const parts = host.split(".");
    return (
      parts.length === 4 &&
      parts.every(
        (part) => /^(0|[1-9]\d{0,2})$/.test(part) && Number(part) < 256,
      )
    );
  }
  return (
    host.length <= 253 &&
    host
      .split(".")
      .every((label) => /^[a-z\d](?:[a-z\d-]{0,61}[a-z\d])?$/i.test(label))
  );
}

function address(host: string, port: number) {
  const h = host.trim();
  return JSON.stringify(
    `${h.includes(":") && !h.startsWith("[") ? `[${h}]` : h}:${port}`,
  );
}

// A service name is the pairing key in native Rathole. No new wire protocol.
export function tunnelToml(mode: TunnelMode, fields: TunnelFields) {
  const server = mode === "server";
  const { firstPort, protocol, controlPort, controlHost, mappingHost, token } =
    fields;
  const end = server ? (fields.lastPort ?? firstPort) : firstPort;
  if (
    !Number.isInteger(firstPort) ||
    !Number.isInteger(end) ||
    firstPort < 1 ||
    end > 65535 ||
    end < firstPort ||
    end - firstPort >= maxPorts
  )
    throw new RangeError("Invalid port range");
  const lines = [
    `[${mode}]`,
    `${server ? "bind_addr" : "remote_addr"} = ${address(controlHost, controlPort)}`,
    `default_token = ${JSON.stringify(token)}`,
  ];
  for (let port = firstPort; port <= end; port++) {
    const name =
      (end === firstPort && fields.serviceName?.trim()) ||
      `${protocol}_${port}`;
    if (!/^[a-zA-Z0-9_-]+$/.test(name))
      throw new TypeError("Invalid service name");
    lines.push(
      "",
      `[${mode}.services.${name}]`,
      `type = ${JSON.stringify(protocol)}`,
      `${server ? "bind_addr" : "local_addr"} = ${address(mappingHost, server ? port : (fields.localPort ?? 0))}`,
    );
  }
  if (!server && fields.serviceName) lines.push(`# mapping-port: ${firstPort}`);
  return `${lines.join("\n")}\n`;
}

// Only reopen a file as a form when every line can be reproduced. Keep custom
// transports, comments and other native settings in the lossless TOML editor.
export function parseTunnel(
  mode: string,
  text: string,
): TunnelFields | undefined {
  if (mode !== "server" && mode !== "client") return;
  const input = text.replace(/\r\n/g, "\n").trim();
  const lines = input.split("\n");
  const endpoint = /_addr = "(.+):(\d+)"$/;
  const control = lines[1]?.match(endpoint);
  const mapping = lines[6]?.match(endpoint);
  const service = lines[4]?.match(/\.services\.([\w-]+)\]$/)?.[1];
  const protocol = lines[5]?.match(/^type = "(tcp|udp)"$/)?.[1];
  if (
    !control ||
    !mapping ||
    !service ||
    (protocol !== "tcp" && protocol !== "udp")
  )
    return;
  const firstPort = Number(
    mode === "server"
      ? mapping[2]
      : (lines[7]?.match(/^# mapping-port: (\d+)$/)?.[1] ??
          service.match(/^(?:tcp|udp)_(\d+)$/)?.[1]),
  );
  const lastPort =
    mode === "server" ? Number(lines.at(-1)?.match(endpoint)?.[2]) : undefined;
  // A legacy named client has no public port in its config.
  if (
    !firstPort ||
    firstPort > 65535 ||
    (lastPort !== undefined && (!lastPort || lastPort > 65535))
  )
    return;
  try {
    const fields = {
      controlHost: control[1],
      controlPort: Number(control[2]),
      mappingHost: mapping[1],
      localPort: mode === "client" ? Number(mapping[2]) : undefined,
      protocol,
      firstPort,
      lastPort: lastPort === firstPort ? undefined : lastPort,
      serviceName:
        !lines[7] && service === `${protocol}_${firstPort}` ? "" : service,
      token: JSON.parse(lines[2].slice("default_token = ".length)),
    } satisfies TunnelFields;
    if (
      typeof fields.token === "string" &&
      tunnelToml(mode, fields).trim() === input
    )
      return fields;
  } catch {
    return;
  }
}
