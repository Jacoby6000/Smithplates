import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:http";
import { test } from "node:test";
import type { ApiClients } from "generated/example/recordsApi/client/clientRegistry";

const safe = Number.MAX_SAFE_INTEGER;
const unsafe = safe + 1;
const longError = { name: "RangeError", message: "Smithy Long must be a safe JavaScript integer" };

export function testLongClient(makeClient: (url: string) => ApiClients): void {
  test("guards modeled Long values on both sides of the HTTP connection", async () => {
    let response = '{"records":[{"position":-9007199254740991,"index":{"missing":null,"hit":9007199254740991},'
      + '"document":{"position":9007199254740993},"measure":9007199254740994}]}';
    let status = 200;
    let responseHeader = "9007199254740991";
    const requests: Array<{ url: string | undefined; offset: string | undefined; body: string }> = [];
    const server = createServer(async (request, reply) => {
      const chunks: Buffer[] = [];
      for await (const chunk of request) {
        chunks.push(chunk);
      }
      requests.push({
        url: request.url,
        offset: request.headers["x-offset"] as string | undefined,
        body: Buffer.concat(chunks).toString(),
      });
      reply.writeHead(status, {
        "content-type": "application/json",
        "x-current-offset": responseHeader,
      });
      reply.end(response);
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    try {
      const address = server.address();
      assert(address !== null && typeof address !== "string");
      const { recordsClient: client } = makeClient(`http://127.0.0.1:${address.port}`);

      const result = await client.updateRecord(safe, safe, [0, -safe], {
        records: [{ position: safe, index: { hit: -safe } }],
      });
      assert.deepEqual(requests, [{
        url: "/records/9007199254740991?after=0&after=-9007199254740991",
        offset: "9007199254740991",
        body: '{"records":[{"position":9007199254740991,"index":{"hit":-9007199254740991}}]}',
      }]);
      assert.deepEqual(result, {
        records: [{
          position: -safe,
          index: { missing: null, hit: safe },
          document: { position: 9007199254740992 },
          measure: 9007199254740994,
        }],
        currentOffset: safe,
      });

      await assert.rejects(client.updateRecord(null, unsafe, null, {}), longError);
      await assert.rejects(client.updateRecord(null, 0, [1, -unsafe], {}), longError);
      await assert.rejects(client.updateRecord(unsafe, 0, null, {}), longError);
      await assert.rejects(client.updateRecord(null, 0, null, {
        records: [{ position: unsafe }],
      }), longError);
      await assert.rejects(client.updateRecord(null, 0, null, {
        records: [{ index: { hit: -unsafe } }],
      }), longError);
      await assert.rejects(client.updateRecord(null, 0, null, {
        records: [{ state: { current: unsafe } }],
      }), longError);
      await assert.rejects(client.updateRecord(null, 0, null, {
        records: [{ position: 1.5 }],
      }), longError);
      assert.equal(requests.length, 1);

      for (const record of [
        '{"position":9007199254740993}',
        '{"position":-9223372036854775808}',
        '{"previous_position":9223372036854775807}',
        '{"index":{"hit":9007199254740992}}',
        '{"state":{"current_offset":9007199254740993}}',
        '{"position":"9007199254740993"}',
      ]) {
        response = `{"records":[${record}]}`;
        await assert.rejects(client.inspectRecord(), longError);
      }

      response = '{"records":[]}';
      responseHeader = "9007199254740993";
      await assert.rejects(client.inspectRecord(), longError);

      status = 409;
      response = '{"conflicts":[{"position":9007199254740993}]}';
      await assert.rejects(client.inspectRecord(), longError);
    } finally {
      server.closeAllConnections();
      await new Promise<void>((resolve, reject) => {
        server.close(error => error ? reject(error) : resolve());
      });
    }
  });
}
