import type {
  EmailTemplateRecord,
  MailProvider,
} from "../../../api/admin/emailTemplates";

export function templateLocals(variables: string): Record<string, string> {
  try {
    const parsed: unknown = JSON.parse(variables);
    const entries = Array.isArray(parsed) ? parsed : Object.keys(parsed ?? {});
    const names = entries
      .map((entry) => (typeof entry === "string" ? entry : entry?.name))
      .filter(
        (name): name is string => typeof name === "string" && name.length > 0,
      );
    return Object.fromEntries(names.map((name) => [name, "<" + name + ">"]));
  } catch {
    return {};
  }
}

export function templateCommands(
  origin: string,
  template: Pick<EmailTemplateRecord, "id" | "variables">,
  provider?: MailProvider,
) {
  const url = new URL(
    "/api/admin/email-templates/" + template.id + "/send",
    origin,
  ).href;
  const body = JSON.stringify({
    provider,
    to: "recipient@example.com",
    locals: templateLocals(template.variables),
  });
  const sh = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
  const ps = (value: string) => "'" + value.replaceAll("'", "''") + "'";
  return [
    {
      label: "cURL",
      command: [
        "curl --fail-with-body -X POST " + sh(url),
        '  -H "Authorization: Bearer $API_TOKEN"',
        "  -H 'Content-Type: application/json'",
        "  --data-binary " + sh(body),
      ].join(" \\\n"),
    },
    {
      label: "PowerShell",
      command: [
        "$body = " + ps(body),
        "Invoke-RestMethod -Method Post -Uri " +
          ps(url) +
          ' -Headers @{ Authorization = "Bearer $env:API_TOKEN" }' +
          ' -ContentType "application/json; charset=utf-8" -Body ([Text.Encoding]::UTF8.GetBytes($body))',
      ].join("\n"),
    },
  ];
}
