import { reportLimits } from "../src/lib/report-fields.ts";
import { reportProjects } from "../src/lib/report-projects.ts";

// Accommodates both 4,000-character text fields in JSON, including multibyte text.
const MAX_BODY_BYTES = 32 * 1024;

function reply(status: number, message: string, headers?: Record<string, string>): Response {
  return Response.json({ message }, { status, headers: { "Cache-Control": "no-store", ...headers } });
}

async function readBody(request: Request): Promise<unknown> {
  if (Number(request.headers.get("content-length")) > MAX_BODY_BYTES) {
    throw new RangeError("Body too large");
  }
  const reader = request.body?.getReader();
  if (!reader) throw new SyntaxError("Missing body");
  const bytes = new Uint8Array(MAX_BODY_BYTES);
  let offset = 0;
  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    if (value.length > bytes.length - offset) {
      void reader.cancel();
      throw new RangeError("Body too large");
    }
    bytes.set(value, offset);
    offset += value.length;
  }
  return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes.subarray(0, offset)));
}

export function createReportHandler(env: NodeJS.ProcessEnv, save = fetch) {
  return async (request: Request): Promise<Response> => {
    if (request.method !== "POST") return reply(405, "Use POST to send a report.", { Allow: "POST" });
    if (request.headers.get("origin") !== new URL(request.url).origin) {
      return reply(403, "Open the reporting form to send a report.");
    }
    if (request.headers.get("content-type")?.split(";")[0]?.trim() !== "application/json") {
      return reply(415, "Send the report as JSON.");
    }

    let body: unknown;
    try {
      body = await readBody(request);
    } catch (error) {
      return error instanceof RangeError
        ? reply(413, "This report is too large.")
        : reply(400, "This report could not be read.");
    }
    if (!body || typeof body !== "object" || Array.isArray(body) || !("project" in body)) {
      return reply(400, "This report could not be read.");
    }
    if (typeof body.project !== "string" || !reportProjects.has(body.project)) {
      return reply(404, "Project not found.");
    }
    if (!("website" in body) || body.website !== "") {
      return reply(422, "This report could not be accepted. Reopen the form and try again.");
    }

    const values = body as Record<string, unknown>;
    const fields = Object.fromEntries(Object.keys(reportLimits).map((key) => [key, values[key]]));
    const report = { project: body.project, attempt: values.attempt, ...fields };
    const { REPORT_CONVEX_SITE_URL: site, REPORT_INTAKE_SECRET: secret } = env;
    if (!site || !secret || secret.length < 32) {
      console.error("Bug reports require REPORT_CONVEX_SITE_URL and REPORT_INTAKE_SECRET.");
      return reply(503, "Reporting is temporarily unavailable. Try again in a few minutes.");
    }
    try {
      const url = new URL("/bug-reports", site);
      const upstream = await save(url, {
        method: "POST",
        redirect: "error",
        headers: { Authorization: `Bearer ${secret}`, "Content-Type": "application/json" },
        body: JSON.stringify(report),
        // Leave time to return a retry response before a platform timeout.
        signal: AbortSignal.timeout(8000),
      });
      if ([200, 201, 400, 409, 413, 422, 429].includes(upstream.status)) {
        const result = await upstream.json();
        if (upstream.ok && result.saved === true) {
          return Response.json({ saved: true }, {
            status: upstream.status,
            headers: { "Cache-Control": "no-store" },
          });
        }
        if (!upstream.ok && typeof result.message === "string") {
          const retryAfter = upstream.headers.get("Retry-After");
          return reply(upstream.status, result.message, retryAfter ? { "Retry-After": retryAfter } : undefined);
        }
      }
      console.error("Bug report storage returned an unexpected response", upstream.status);
    } catch {
      console.error("Bug report storage could not be reached.");
    }
    return reply(503, "We couldn’t confirm your report. Try sending it again.");
  };
}

export default { fetch: createReportHandler(process.env) };
